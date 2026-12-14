//! SCENARIOS-S3 O7: one MusicBrainz release read, kept, for every reader. A record's own reads ask a release once (its facts, works
//! and credits, its group's year and types, its group and labels for Discogs, all from the one answer, `works::INC`); incoming's
//! readers of its group ask nothing while the answer is kept and fresh; the kept answer survives a restart. Counted by the stand-ins,
//! each question by its source, path and query (the event reads' fixtures, `event_reads_tests`).

use std::collections::HashMap;
use std::sync::Arc;

use cratarr_store::catalogue::identity::Ref;
use cratarr_store::{app::reach::stand_ins::Asked, app::reach::stand_ins::StandIns};
use cratarr_library::ids;

use super::event_reads_tests::{arrival, release_id, release_json, served, settled};

/// MusicBrainz' answers for `releases` (each its `release_json`), Discogs' an empty object, every other ask 404.
async fn answering(releases: &[String]) -> StandIns {
    let paths: HashMap<String, String> = releases.iter().map(|r| (format!("/ws/2/release/{r}"), release_json(r))).collect();
    StandIns::set(Arc::new(move |a: &Asked| {
        Some(match (a.source, paths.get(&a.path)) {
            ("musicbrainz", Some(json)) => (200, json.clone()),
            ("discogs", _) => (200, "{}".to_string()),
            _ => (404, String::new()),
        })
    }))
    .await
}

/// How many times MusicBrainz was asked about release `r`, whatever its query.
fn asked_of(stand_ins: &StandIns, r: &str) -> usize {
    stand_ins.asked().iter().filter(|a| a.source == "musicbrainz" && a.path == format!("/ws/2/release/{r}")).count()
}

/// The record's own reads, begun as an arrival begins them, and ended.
async fn read(served: &Arc<cratarr_served::serve::Serve>, record: i64) {
    let task = cratarr_records::app::references::event_reads(served.clone(), record, cratarr_domain::event_reads::Event::Arrival).await;
    assert!(task.is_some(), "its reads begun");
    settled(record).await;
}

/// O7 (a), (b) (red first): a first start's read of a record holding one release asks MusicBrainz once (today twice: the works'
/// question and the group's); incoming's covers asking the release's group after it ask nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_release_is_asked_once_for_every_reader() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, false);
    let r = release_id(701);
    let stand_ins = answering(std::slice::from_ref(&r)).await;
    let served = served(77_000);
    let record = arrival(&served, "Tide Tables", 1, &r);
    read(&served, record).await;
    let after_read = asked_of(&stand_ins, &r);
    let group = cratarr_records::app::discogs::release_group_of(&served, &r, cratarr_outside::app::outside::By::for_tests()).await.unwrap();
    let after_covers = asked_of(&stand_ins, &r);
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, was);
    assert_eq!(after_read, 1, "(a) its release asked once for its facts, works and group: {:#?}", stand_ins.asked());
    assert_eq!(group, Some(format!("{r}-group")), "(b) its group, from the kept answer");
    assert_eq!(after_covers, after_read, "(b) incoming's covers asking its group ask nothing");
}

/// O7 (c) (red first): the kept answer survives a restart: the server opened again on the same data, a reader of the release's
/// group asks nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_kept_release_survives_a_restart() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, false);
    let dir = std::env::temp_dir().join(format!("cratarr-o7-restart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let r = release_id(702);
    let stand_ins = answering(std::slice::from_ref(&r)).await;
    let open = || {
        let serve = cratarr_served::serve::Serve::open(Some(&dir), cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        let cat = Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap());
        cat.number_above(77_100).unwrap();
        serve.attach_catalogue(cat);
        serve.library.set_kinds(vec![(0, cratarr_store::settings::LibraryKind::Main), (1, cratarr_store::settings::LibraryKind::Incoming)]);
        serve
    };
    let first = open();
    let record = arrival(&first, "Glass Harbour", 1, &r);
    read(&first, record).await;
    drop(first);
    let again = open();
    stand_ins.clear();
    let group = cratarr_records::app::discogs::release_group_of(&again, &r, cratarr_outside::app::outside::By::for_tests()).await.unwrap();
    let asked = asked_of(&stand_ins, &r);
    drop(again);
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, was);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(group, Some(format!("{r}-group")), "its group, from the answer kept before the restart");
    assert_eq!(asked, 0, "nothing asked after the restart: {:#?}", stand_ins.asked());
}

/// O7, the library's shape (red first): a record holding N releases, each with works and a group, and a Discogs release, asks
/// MusicBrainz N times, once a release, and Discogs as its readers need; no question asked twice (by source, path and query).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_record_asks_each_question_once() {
    const N: u32 = 2;
    let _state = cratarr_records::app::references::TestState::set().await;
    let releases: Vec<String> = (0..N).map(|n| release_id(710 + n)).collect();
    let stand_ins = answering(&releases).await;
    let served = served(77_200);
    let record = arrival(&served, "Low Water", 2, &releases[0]);
    for r in &releases[1..] {
        assert!(served.catalogue().set_reference(&ids::record(record), &Ref::new("musicbrainz", "release", r), "files").unwrap());
    }
    assert!(served.catalogue().set_reference(&ids::record(record), &Ref::new("discogs", "release", "7000123"), "files").unwrap());
    read(&served, record).await;
    let asked = stand_ins.asked();
    let mut each: HashMap<(&str, &str, &str), usize> = HashMap::new();
    for a in &asked {
        *each.entry((a.source, a.path.as_str(), a.query.as_str())).or_default() += 1;
    }
    let twice: Vec<_> = each.iter().filter(|(_, n)| **n > 1).collect();
    for r in &releases {
        assert_eq!(asked_of(&stand_ins, r), 1, "{r}: asked once: {asked:#?}");
    }
    assert_eq!(asked.iter().filter(|a| a.source == "musicbrainz").count(), N as usize, "MusicBrainz asked once a release: {asked:#?}");
    assert!(asked.iter().any(|a| a.source == "discogs"), "Discogs asked as its reader needs");
    assert!(twice.is_empty(), "no question asked twice: {twice:#?}");
}
