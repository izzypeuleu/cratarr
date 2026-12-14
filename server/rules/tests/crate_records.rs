//! A crate shown as records (0.18.5, the owner 2026-12-02: "Server groups records"; Origins said "1 of 14 tracks" with three of its
//! tracks in the crate, the page grouping only the 200 rows it had). Hand tables.

use cratarr_rules::crate_records::{records, RecordOrder, Track};

fn t<'a>(album_id: Option<&'a str>, album: &'a str, artist: &'a str, year: Option<i64>, added: Option<i64>, secs: f64) -> Track<'a> {
    Track { album_id, album: Some(album), album_artist: None, artist: Some(artist), year, added, secs: Some(secs) }
}

fn titles(rs: &[cratarr_rules::crate_records::Record]) -> Vec<&str> {
    rs.iter().map(|r| r.title.as_str()).collect()
}

#[test]
fn every_track_of_a_record_is_its_records_whatever_comes_between() {
    // The favourites in Best match: Origins' three tracks apart, two records between.
    let tracks = [
        t(Some("al-1"), "Origins", "Skalpel", Some(2024), Some(300), 296.0),
        t(Some("al-2"), "Macro", "Brijean", Some(2024), Some(200), 240.0),
        t(Some("al-1"), "Origins", "Skalpel", Some(2024), Some(310), 249.0),
        t(Some("al-3"), "The Branches", "Long Arm", None, None, 180.0),
        t(Some("al-1"), "Origins", "Skalpel", Some(2023), Some(305), 164.0),
    ];
    let rs = records(&tracks, RecordOrder::Crate, false);
    assert_eq!(titles(&rs), ["Origins", "Macro", "The Branches"], "the crate's order: each record where its first track is");
    assert_eq!(rs[0].at, [0, 2, 4], "all three of Origins' tracks");
    assert_eq!((rs[0].year, rs[0].added, rs[0].secs), (Some(2023), Some(310), 709.0), "the earliest year, the latest added, their length");
    assert_eq!(titles(&records(&tracks, RecordOrder::Crate, true)), ["The Branches", "Macro", "Origins"], "turned round");
}

#[test]
fn a_track_with_no_album_id_is_its_albums_by_name_and_album_artist_loosely() {
    let mut a = t(None, "Café Del Mar", "Various", None, None, 1.0);
    a.album_artist = Some("José Padilla");
    let mut b = t(None, "  CAFE DEL MAR ", "Someone", None, None, 1.0);
    b.album_artist = Some("jose padilla");
    let c = t(None, "Café Del Mar", "Another", None, None, 1.0);
    let rs = records(&[a, b, c], RecordOrder::Crate, false);
    assert_eq!(rs.iter().map(|r| r.at.clone()).collect::<Vec<_>>(), [vec![0, 1], vec![2]], "one album artist one record; another artist another");
    assert_eq!((rs[0].title.as_str(), rs[0].artist.as_str()), ("Café Del Mar", "José Padilla"), "the first track's album and album artist");
}

#[test]
fn records_by_a_field_in_the_one_collation_unknowns_last_both_ways() {
    let tracks = [
        t(Some("a"), "Vol 10", "The Zombies", Some(1968), Some(5), 100.0),
        t(Some("b"), "Vol 2", "Air", None, Some(9), 300.0),
        t(Some("c"), "Moon Safari", "air", Some(1998), None, 200.0),
        t(Some("b"), "Vol 2", "Air", None, Some(9), 50.0),
        t(Some("d"), "", "", Some(1990), Some(1), 10.0),
    ];
    let by = |o: RecordOrder, down: bool| titles(&records(&tracks, o, down)).into_iter().map(str::to_string).collect::<Vec<_>>();
    assert_eq!(by(RecordOrder::Artist, false), ["Moon Safari", "Vol 2", "Vol 10", ""], "Air before Zombies, \"The\" aside; one artist by title; none last");
    assert_eq!(by(RecordOrder::Artist, true), ["Vol 10", "Vol 2", "Moon Safari", ""], "turned round, none still last; one artist's titles turned round too");
    assert_eq!(by(RecordOrder::Title, false), ["Moon Safari", "Vol 2", "Vol 10", ""], "numbers in number order");
    assert_eq!(by(RecordOrder::Year, false), ["Vol 10", "", "Moon Safari", "Vol 2"]);
    assert_eq!(by(RecordOrder::Year, true), ["Moon Safari", "", "Vol 10", "Vol 2"], "the unknown year last both ways");
    assert_eq!(by(RecordOrder::Added, true), ["Vol 2", "Vol 10", "", "Moon Safari"]);
    assert_eq!(by(RecordOrder::Tracks, true), ["Vol 2", "Vol 10", "Moon Safari", ""], "two tracks first; equals in the crate's order");
    assert_eq!(by(RecordOrder::Length, false), ["", "Vol 10", "Moon Safari", "Vol 2"], "Vol 2's two tracks together: 350 s");
}
