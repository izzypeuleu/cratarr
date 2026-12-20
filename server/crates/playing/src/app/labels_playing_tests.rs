//! `labels`' tests that read a record's page, moved up out of records for the split's phase 2: About's chips as the page
//! shows a record's labels (`playing::record_labels_shown_for_tests`), and two releases of one master opened through their
//! pages (`playing::page_at`). Both sit above records. Their bodies are as they were; `super::super::moment` is named from
//! the crate.

use std::sync::Arc;

use cratarr_records::app::labels::about;
use cratarr_records::{app::labels::tests::discogs_row, app::labels::tests::open_row};
use cratarr_store::catalogue::Catalogue;
use cratarr_store::catalogue::records::Ref;
use cratarr_library::ids;

/// A2.5.1, A2.5.2: About shows a label once. Discogs names Traum Schallplatten (2880) twice, once per catalogue number: one chip,
/// "TRAUM CD21, TRAUM SCHALLPLATTEN CD21". Two labels of one name with two Discogs ids: two chips. An entry with no id beside one
/// with an id of the same bare key: one, the id's. A record tied to one label with two catalogue numbers: one, both numbers.
#[test]
fn about_shows_a_label_once_with_its_catalogue_numbers() {
    let cat = Catalogue::open(None, Vec::new()).unwrap();
    let l = |name: &str, catno: Option<&str>, id: Option<u64>| cratarr_records::app::discogs::Label { name: name.into(), catno: catno.map(str::to_string), id, namesake: false };
    let traum = [l("Traum Schallplatten", Some("TRAUM CD21"), Some(2880)), l("Traum Schallplatten", Some("TRAUM SCHALLPLATTEN CD21"), Some(2880))];
    let shown = about(&cat, &traum, &[]).unwrap();
    assert_eq!(shown.len(), 1, "one chip: {shown:?}");
    assert_eq!(shown[0].catno.as_deref(), Some("TRAUM CD21, TRAUM SCHALLPLATTEN CD21"));
    let two = about(&cat, &[l("Source", Some("A"), Some(1)), l("Source", Some("B"), Some(2))], &[]).unwrap();
    assert_eq!(two.len(), 2, "two ids: two labels");
    let one = about(&cat, &[l("Warp", Some("W1"), None), l("Warp Records", Some("W2"), Some(23528))], &[]).unwrap();
    assert_eq!(one.len(), 1, "no id beside an id of the same bare key: one");
    assert_eq!(one[0].reference.as_ref().map(|r| r.id.as_str()), Some("23528"), "the id's");
    assert_eq!(one[0].catno.as_deref(), Some("W1, W2"));
    let mb = [cratarr_records::app::discogs::MbLabel { name: "Warp Records Ltd.".into(), mbid: "00000000-0000-4000-8000-000000000909".into(), catno: None }];
    assert_eq!(about(&cat, &[l("Warp", None, Some(23528))], &mb).unwrap().len(), 1, "MusicBrainz's of the same bare key: not again");
    assert_eq!(crate::app::playing::record_labels_shown_for_tests(&cat), (1, Some("TRAUM CD21, TRAUM SCHALLPLATTEN CD21".to_string())), "a record's: one, both numbers");
}

/// F15.1: a label's kept Discogs rows "Two Rooms" by Glass Harbour, releases 3600001 and 3600002, no master on the rows; each
/// release's read names master 5000001. Each row opened, each page's read settled: one live record holding both releases and the
/// master (`link`), the second open's id answering as the first's, one Discogs list kept (the first's), and the memory holding
/// both releases' master.
#[tokio::test]
async fn two_releases_of_one_master_become_one_record_once_the_master_is_known() {
    // Under the one test lock, as every page read's test (Y12): the read keys its job by the record (`al-<n>`, which every
    // test's catalogue numbers from 1, on the process's one runner) and asks the process-wide switches, so a peer's read of its
    // own record 2 found this one "running already" and the second's read never ran (the whole run's load).
    let _state = cratarr_records::app::references::TestState::set().await;
    let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
    let label = cat.label_for("Low Tide Records").unwrap();
    let rows = [discogs_row("3600001", "Two Rooms", "Glass Harbour", "LTR-21"), discogs_row("3600002", "Two Rooms", "Glass Harbour", "LTR-22")];
    cat.keep_label_rows(label, "discogs", &rows, None, true, 1).unwrap();
    let read = |r: Ref| {
        let track = |n: u32, t: &str| cratarr_domain::facts::RefTrack { side: None, disc: 1, position: n, title: t.into(), length_ms: Some(200_000), recording: None };
        let more = cratarr_records::app::references::ReadMore { also: vec![Ref::new("discogs", "master", "5000001")], ..Default::default() };
        std::future::ready(Ok(Some((vec![track(1, &format!("Lamplight {}", r.value)), track(2, "Morning")], None, more))))
    };
    let t = cratarr_store::app::moment::now_secs();
    let first = open_row(&cat, label, &rows[0]);
    crate::app::playing::open_at(&cat, first, t, read).await.unwrap();
    cratarr_records::app::references::page_read_settled(&cat, first).await;
    let second = open_row(&cat, label, &rows[1]);
    assert_ne!(second, first, "unknown at the open: a record of its own");
    crate::app::playing::open_at(&cat, second, t, read).await.unwrap();
    cratarr_records::app::references::page_read_settled(&cat, second).await;
    assert_eq!(cat.record(second).unwrap().unwrap().id, first, "the second answers as the first");
    let held: Vec<(String, String, String)> = cat.references_of(&ids::record(first)).unwrap().into_iter().filter(|(r, _)| r.source == "discogs").map(|(r, row)| (r.kind, r.value, row.how)).collect();
    for (kind, value) in [("release", "3600001"), ("release", "3600002"), ("master", "5000001")] {
        assert!(held.iter().any(|(k, v, _)| k == kind && v == value), "holds {kind} {value}: {held:?}");
    }
    assert!(held.iter().any(|(k, v, how)| k == "master" && v == "5000001" && how == "link"), "the master by `link`");
    let lists = cat.reference_tracks(first).unwrap();
    // VR7 (b), VR41 (OQ-VR-5 (b), changed by design): one list per release, the two releases' both kept on the merged record.
    assert_eq!(lists.iter().filter(|(s, _)| s == "discogs").count(), 2, "one Discogs list a release");
    assert!(lists.iter().any(|(s, l)| s == "discogs" && l.first().is_some_and(|t| t.title == "Lamplight 3600001")), "the first's");
    let remembered: i64 = cat.db_for_tests().query_row("SELECT count(*) FROM discogs_masters WHERE master = 5000001 AND release IN (3600001, 3600002)", [], |r| r.get(0)).unwrap();
    assert_eq!(remembered, 2, "the memory holds both releases' master");
    let live: i64 = cat.db_for_tests().query_row("SELECT count(*) FROM records WHERE merged_into IS NULL AND id IN (?1, ?2)", rusqlite::params![first, second], |r| r.get(0)).unwrap();
    assert_eq!(live, 1, "never two live records of one master");
}
