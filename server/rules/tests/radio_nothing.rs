//! SCENARIOS-RD1 RD1.1: why Radio found nothing, one rule, the reasons as data (W1-W6, by hand). The index: artist A's three tracks
//! (A1-A3, 1990, genre 1), artist B's two (B1, B2 hearted; 2020, genre 2), and L1, a lone track of a third artist (1950, genre 3):
//! nothing alike by artist, era, genre or sound across them.

use std::collections::{HashMap, HashSet};

use cratarr_rules::Rng;
use cratarr_rules::radio::{Ask, Index, Mode, RadioBy, Song, Why, choose, choose_among, nothing_why, nothing_why_among};
use cratarr_rules::similarity::Track;

fn song(id: &str, album: u32, artist: u32, genre: u32, year: u32, favourite: bool) -> Song {
    Song {
        id: id.into(),
        title: id.into(),
        album: format!("album {album}"),
        album_id: format!("al-{album}"),
        album_n: album,
        like: Track { artists: vec![artist], genres: vec![genre], year: Some(year), ..Track::default() },
        folders: vec![0],
        favourite,
        ..Song::default()
    }
}

fn index() -> Index {
    Index::new(vec![
        song("A1", 1, 1, 1, 1990, false),
        song("A2", 1, 1, 1, 1990, false),
        song("A3", 2, 1, 1, 1990, false),
        song("B1", 3, 2, 2, 2020, false),
        song("B2", 4, 2, 2, 2020, true),
        song("L1", 5, 3, 3, 1950, false),
    ])
}

fn radio(seed: &str, by: RadioBy, queue: &[&str], skip_favourites: bool) -> Ask {
    Ask {
        mode: Mode::Radio,
        seed: vec![seed.into()],
        exclude: queue.iter().map(|q| q.to_string()).collect(),
        last: Some(seed.into()),
        count: Some(1),
        by,
        skip_favourites,
        ..Ask::default()
    }
}

#[test]
fn radio_says_why_it_found_nothing() {
    let index = index();
    let none = HashMap::new();
    let picked = |a: &Ask| choose(&index, a, &none, None, &mut Rng::seeded(1)).into_iter().map(|i| index.songs[i].id.clone()).collect::<Vec<_>>();
    let rows: [(&str, Ask, Option<Why>, &[&str]); 6] = [
        ("W1", radio("X", RadioBy::Track, &["X"], false), Some(Why::NotHere), &[]),
        ("W2", radio("A1", RadioBy::Artist, &["A1", "A2", "A3"], false), Some(Why::AllQueued), &[]),
        ("W3", radio("B1", RadioBy::Artist, &["B1"], true), Some(Why::Favourites), &[]),
        ("W4", radio("B1", RadioBy::Artist, &["B1"], false), None, &["B2"]),
        ("W5", radio("L1", RadioBy::Era, &["L1"], false), Some(Why::NoneAlike), &[]),
        ("W6", radio("A1", RadioBy::Artist, &["A1", "A2", "A3"], true), Some(Why::AllQueued), &[]),
    ];
    for (row, ask, why, tracks) in rows {
        let got = picked(&ask);
        assert_eq!(got, tracks.iter().map(|t| t.to_string()).collect::<Vec<_>>(), "{row}: the picker's answer");
        if let Some(why) = why {
            assert_eq!(nothing_why(&index, &ask, &none, None), why, "{row}");
        }
    }
    // The reason is data, its word the answer's (`why`).
    assert_eq!(serde_json::to_value(Why::AllQueued).unwrap(), serde_json::json!("all_queued"));
    assert_eq!((serde_json::to_value(Why::NoneHere).unwrap(), Why::NoneHere.word()), (serde_json::json!("none_here"), "none_here"));
}

/// RD1.1 on a device with Cratarr away (the app's offline choice, the page's own device answers): the picker chooses among what
/// plays here (`choose_among`), so the reason does too. H1 is the row the plain rule gets wrong: B2 is like B1 but doesn't play on
/// this device, so there are tracks like it but none here (`NoneHere`), not "all queued"; H5's lone track has none like it at all.
#[test]
fn radio_says_why_among_what_plays_here() {
    let index = index();
    let none = HashMap::new();
    let here = |ids: &[&str]| -> HashSet<usize> { index.find(&ids.iter().map(|s| s.to_string()).collect::<Vec<_>>()).into_iter().collect() };
    let rows: [(&str, Ask, &[&str], Why); 5] = [
        ("H1", radio("B1", RadioBy::Artist, &["B1"], false), &["B1"], Why::NoneHere),
        ("H2", radio("A1", RadioBy::Artist, &["A1", "A2", "A3"], false), &["A1", "A2", "A3"], Why::AllQueued),
        ("H3", radio("B1", RadioBy::Artist, &["B1"], true), &["B1", "B2"], Why::Favourites),
        ("H4", radio("X", RadioBy::Track, &["X"], false), &[], Why::NotHere),
        ("H5", radio("L1", RadioBy::Era, &["L1"], false), &["L1"], Why::NoneAlike),
    ];
    for (row, ask, on_device, why) in rows {
        let here = here(on_device);
        assert!(choose_among(&index, &ask, &none, None, Some(&here), &mut Rng::seeded(1)).is_empty(), "{row}: nothing picked here");
        assert_eq!(nothing_why_among(&index, &ask, &none, None, Some(&here)), why, "{row}");
    }
    // With no bound on what plays, it is the rule above.
    let w2 = radio("A1", RadioBy::Artist, &["A1", "A2", "A3"], false);
    assert_eq!(nothing_why_among(&index, &w2, &none, None, None), nothing_why(&index, &w2, &none, None));
}
