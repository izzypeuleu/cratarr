//! 0.18's step's decisions (`tests/vectors/upgrade.json`): SCENARIOS-DC3 UPG.2-UPG.8, NAMES.13, F54.7. Red first: no rule (every
//! decision answered nothing).

use serde_json::Value;

use super::*;

const VECTORS: &str = include_str!("../../tests/vectors/upgrade.json");

fn vectors() -> Value {
    serde_json::from_str(VECTORS).expect("tests/vectors/upgrade.json reads")
}

fn library(v: &Value) -> Library017 {
    let mut lib = Library017::default();
    for t in v["library"]["tracks"].as_array().unwrap() {
        let (id, record, credits): (i64, i64, Vec<String>) = serde_json::from_value(t.clone()).unwrap();
        lib.tracks.insert(id, (record, credits));
    }
    for a in v["library"]["artists"].as_array().unwrap() {
        let (id, names, records): (i64, Vec<String>, BTreeSet<i64>) = serde_json::from_value(a.clone()).unwrap();
        lib.artists.insert(id, (names, records));
    }
    lib
}

fn rows<'v>(v: &'v Value, part: &str) -> &'v Vec<Value> {
    let rows = v[part].as_array().unwrap_or_else(|| panic!("{part}"));
    assert!(!rows.is_empty(), "{part}: its rows");
    rows
}

/// UPG.2, UPG.4, NAMES.13, F54.7 (OQ-DC3-6 (b), T-NAMES-7, T-NAMES-8): an entry becomes every artist all of whose records it matched
/// and whom it names, and the rest it matched as its own list, exactly; one that matched nothing stays by name. Never an entry
/// widened to records it did not match (Andorra for "Manitoba", Secede for "Kettel", Flutes for the compound).
#[test]
fn what_an_entry_hid_is_what_it_becomes() {
    let v = vectors();
    let lib = library(&v);
    for row in rows(&v, "hid") {
        let case = row["case"].as_str().unwrap();
        let key = cratarr_rules::excluded_artists::key(row["key"].as_str().unwrap());
        let got = hid(&lib, &key);
        if row["none"].as_bool() == Some(true) {
            assert_eq!(got, None, "{case}");
            continue;
        }
        let want = Hid {
            artists: serde_json::from_value(row["artists"].clone()).unwrap(),
            records: serde_json::from_value(row["records"].clone()).unwrap(),
            tracks: serde_json::from_value(row["tracks"].clone()).unwrap(),
        };
        assert_eq!(got.as_ref(), Some(&want), "{case}");
        // Exactly what it matched: its artists' records and its list hold every track it matched, and no other.
        let matched: BTreeSet<i64> = lib.tracks.iter().filter(|(_, (_, c))| cratarr_rules::excluded_artists::hid_in_017(c, &key)).map(|(t, _)| *t).collect();
        let records: BTreeSet<i64> = want.artists.iter().flat_map(|(_, r)| r.iter().copied()).chain(want.records.iter().copied()).collect();
        let held: BTreeSet<i64> = lib.tracks.iter().filter(|(t, (r, _))| records.contains(r) || want.tracks.contains(t)).map(|(t, _)| *t).collect();
        assert_eq!(held, matched, "{case}: exactly what it matched");
    }
}

/// UPG.4: Fit's dismissed artist trait stands for every artist of its key at the step, kept dismissed.
#[test]
fn a_dismissed_artist_trait_is_every_artist_of_its_key() {
    let v = vectors();
    let lib = library(&v);
    for row in rows(&v, "traits") {
        let want: Vec<i64> = serde_json::from_value(row["artists"].clone()).unwrap();
        assert_eq!(trait_artists(&lib, row["name"].as_str().unwrap()), want, "{}", row["case"]);
    }
}

/// UPG.4 (T-DC3-15): what a seed played in 0.17, every artist of its name; UPG.5: what 0.17 took a name for, the key's first.
#[test]
fn a_seeds_namesakes_and_a_names_first_are_0_17s() {
    let v = vectors();
    for row in rows(&v, "namesakes") {
        let names: Vec<(i64, String)> = serde_json::from_value(row["names"].clone()).unwrap();
        let want: Vec<i64> = serde_json::from_value(row["artists"].clone()).unwrap();
        assert_eq!(namesakes_017(&names, row["of"].as_i64().unwrap()), want, "{}", row["case"]);
    }
    for row in rows(&v, "first") {
        let names: Vec<(i64, String)> = serde_json::from_value(row["names"].clone()).unwrap();
        assert_eq!(first_of_017(&names, row["name"].as_str().unwrap()), row["artist"].as_i64(), "{}", row["case"]);
    }
}

/// UPG.8 (T-DC3-20): a Discogs facts row by a name's key goes to the one artist holding its id, or the key's one artist holding none;
/// else it is kept unshown on each artist of the key; with none, it is left by name. Never an artist shown another's facts.
#[test]
fn a_discogs_row_goes_where_its_id_is_held() {
    let v = vectors();
    for row in rows(&v, "discogs") {
        let artists: Vec<(i64, Option<u64>)> = serde_json::from_value(row["artists"].clone()).unwrap();
        assert_eq!(discogs_place(row["row"].as_u64(), &artists), place(row), "{}", row["case"]);
    }
}

/// A place as a case says it: `place` ("shown", "unshown", else left) and the artists it is `on`.
fn place(v: &Value) -> Place {
    let on: Vec<i64> = serde_json::from_value(v["on"].clone()).unwrap();
    match v["place"].as_str().unwrap() {
        "shown" => Place::Shown(on[0]),
        "unshown" => Place::Unshown(on),
        _ => Place::Left,
    }
}

/// UPG.8 (T-DC3-20), the step's rows together: an artist shows one row's facts; a later row that would show there too is kept
/// unshown on it, never replacing the first. Red first: each row placed alone, the second shown over the first.
#[test]
fn an_artist_shows_one_rows_facts() {
    let v = vectors();
    for row in rows(&v, "discogs_rows") {
        let given: Vec<(Option<u64>, Vec<(i64, Option<u64>)>)> = serde_json::from_value(row["rows"].clone()).unwrap();
        let want: Vec<Place> = row["places"].as_array().unwrap().iter().map(place).collect();
        assert_eq!(discogs_places(&given), want, "{}", row["case"]);
    }
}

/// UPG.7 (T-DC3-22): Autoplay's within resolves to the artist credited on what plays whose 0.17 name it was, else the bare name's.
#[test]
fn autoplays_within_follows_what_plays() {
    let v = vectors();
    for row in rows(&v, "within") {
        let playing: Vec<(i64, Vec<String>)> = serde_json::from_value(row["playing"].clone()).unwrap();
        assert_eq!(within_017(row["name"].as_str().unwrap(), &playing, row["bare"].as_i64()), row["artist"].as_i64(), "{}", row["case"]);
    }
}

/// UPG.5 (0087): one stamp per artist, the latest of those resolved to it.
#[test]
fn one_stamp_per_artist_the_latest() {
    let v = vectors();
    for row in rows(&v, "stamps") {
        let stamps: Vec<(i64, i64)> = serde_json::from_value(row["stamps"].clone()).unwrap();
        let kept: Vec<(i64, i64)> = serde_json::from_value(row["kept"].clone()).unwrap();
        assert_eq!(latest_stamps(&stamps), kept.into_iter().collect::<BTreeMap<_, _>>(), "{}", row["case"]);
    }
}

/// UPG.9's pure core (T-DC3-20, L17): where each row of 0.17's photo store goes. `mbid:ced3` to Salamanda (2), who holds it;
/// `mbid:caribou` and `name:caribou` both to Caribou (one artist of the name, holding its id), its page's row (`mbid:caribou`) first
/// though Home's builder read the other first; `name:alfa mist` and `mbid:alfa` both to Alfa Mist, its page's (`mbid:alfa`) first;
/// `name:kelpe` unshown on both Kelpes; `name:salamanda` unshown on both Salamandas (each holding its own id); `name:night ferry band`
/// to the one of that name holding no id; an id two hold, unshown on both; a name and an id no artist here has, left (a Listed
/// artist's, as Discover read it). Never a row lost; a namesake shown another's photo. Red first: the stub leaves every row.
#[test]
fn a_photo_row_goes_to_its_artist() {
    let artist = |id: i64, mbids: &[&str], names: &[&str], page: &str| PhotoArtist { id, mbids: mbids.iter().map(|m| m.to_string()).collect(), names: names.iter().map(|n| n.to_string()).collect(), page: page.into() };
    let artists = [
        artist(221, &["c18f"], &["Salamanda"], "mbid:c18f"),
        artist(222, &["ced3"], &["Salamanda"], "mbid:ced3"),
        artist(231, &[], &["Kelpe"], "name:kelpe"),
        artist(371, &[], &["Kelpe"], "name:kelpe"),
        artist(261, &["nfb"], &["Night Ferry Band"], "mbid:nfb"),
        artist(262, &[], &["The Night Ferry Band", "Night Ferry Band"], "name:the night ferry band"),
        artist(293, &["alfa"], &["Alfa Mist"], "mbid:alfa"),
        artist(321, &["caribou"], &["Caribou", "Manitoba"], "mbid:caribou"),
        artist(401, &["twice"], &["Twice"], "mbid:twice"),
        artist(402, &["twice"], &["Twice (2)"], "mbid:twice"),
    ];
    let rows: Vec<(String, i64)> = [
        ("mbid:ced3", 100),
        ("name:caribou", 200),
        ("mbid:caribou", 300),
        ("name:alfa mist", 10),
        ("mbid:alfa", 20),
        ("name:kelpe", 50),
        ("name:salamanda", 60),
        ("name:night ferry band", 70),
        ("mbid:twice", 80),
        ("name:low tide choir", 5),
        ("mbid:gone", 6),
    ]
    .into_iter()
    .map(|(k, at)| (k.to_string(), at))
    .collect();
    let want = [
        (Place::Shown(222), 100),
        (Place::Shown(321), 201),
        (Place::Shown(321), 200),
        (Place::Shown(293), 11),
        (Place::Shown(293), 10),
        (Place::Unshown(vec![231, 371]), 50),
        (Place::Unshown(vec![221, 222]), 60),
        (Place::Shown(262), 70),
        (Place::Unshown(vec![401, 402]), 80),
        (Place::Left, 5),
        (Place::Left, 6),
    ];
    let got = photo_places(&rows, &artists);
    assert_eq!(got.len(), rows.len(), "Never a row lost");
    for ((row, got), want) in rows.iter().zip(&got).zip(want) {
        assert_eq!(got, &want, "{}", row.0);
    }
    for (key, _) in &rows {
        assert_eq!(photo_place(key, &artists), got[rows.iter().position(|(k, _)| k == key).unwrap()].0, "{key}: one row alone, as together");
    }
    // Each row's source by its credit, as 0.17 kept it: TheAudioDB's uncredited, Commons' and Discogs' credited with their pages.
    assert_eq!(photo_source_017(None), "theaudiodb");
    assert_eq!(photo_source_017(Some("https://commons.wikimedia.org/wiki/File:Salamanda.jpg")), "commons");
    assert_eq!(photo_source_017(Some("https://www.discogs.com/artist/361-Sigur-Ros")), "discogs");
}

/// UG4 (T-DC1b-31), by hand: a fixed crate's picture to every account; an own crate's to the one account holding its id, or to each of
/// several; one no account holds, unclaimed. Never one account's picture given to an account whose crate has another id. Red first:
/// every picture unclaimed.
#[test]
fn a_017_crate_picture_goes_to_its_accounts() {
    let every = ["me", "alice", "bob"];
    let to = |v: &[&str]| PictureFate::To(v.iter().map(|s| s.to_string()).collect());
    let table: [(&str, bool, &[&str], PictureFate); 5] = [
        ("unlisted", true, &[], to(&every)),
        ("genre:Electronic, alice holding none", true, &["alice"], to(&every)),
        ("alice's own", false, &["alice"], to(&["alice"])),
        ("one id two hold", false, &["alice", "bob"], to(&["alice", "bob"])),
        ("no one's", false, &[], PictureFate::Unclaimed),
    ];
    for (case, fixed, holders, fate) in table {
        assert_eq!(picture_018(fixed, holders, &every), fate, "{case}");
    }
}

/// UG3, by hand: a choice kept by a playlist's 0.15 key is kept by the id the key leads to; an id, a crate's id and a key no playlist
/// was brought in by stay. A pin's place holds; one pinned by its key and its id is kept once, where it came first. Red first: every
/// key stays (the step moved none: L/follow.svelte.ts followed them on the Playlists page alone).
#[test]
fn a_017_playlist_key_follows_to_its_id() {
    let moved: BTreeMap<String, String> =
        [("Evening", "pl-0000000000e1"), ("alice/Drive", "pl-0000000000d1"), ("Calm", "pl-0000000000e1")].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let table: [(&str, Option<&str>); 6] = [
        ("Evening", Some("pl-0000000000e1")),
        ("alice/Drive", Some("pl-0000000000d1")),
        ("Calm", Some("pl-0000000000e1")),
        ("pl-0000000000d1", None),
        ("c19a0000001", None),
        ("Never brought in", None),
    ];
    for (key, want) in table {
        assert_eq!(playlist_key_018(key, &moved), want, "{key}");
    }
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let pins: [(&str, Vec<String>, Vec<String>); 5] = [
        ("by keys, in their places", s(&["Evening", "genre:Electronic", "alice/Drive"]), s(&["pl-0000000000e1", "genre:Electronic", "pl-0000000000d1"])),
        ("by its key and its id: once, first", s(&["pl-0000000000d1", "alice/Drive"]), s(&["pl-0000000000d1"])),
        ("two old names of one playlist", s(&["Calm", "Evening"]), s(&["pl-0000000000e1"])),
        ("nothing to move", s(&["c19a0000001", "pl-0000000000d1"]), s(&["c19a0000001", "pl-0000000000d1"])),
        ("none pinned", s(&[]), s(&[])),
    ];
    for (case, pinned, want) in pins {
        assert_eq!(pinned_018(&pinned, &moved), want, "{case}");
    }
}

/// UG3's link half, by hand (the ruling, DC1b.6): a sync row 0.17 kept by the first administrator's playlist's name is kept
/// by that playlist's id: the one there now before one set aside; of two set aside, the later; an id stays; a name no playlist had is
/// dropped. Red first: every key stays (the step left the links by name: DC1b-5-REPORT.md's contradiction).
#[test]
fn a_017_sync_link_follows_its_playlists_name_to_its_id() {
    let p = |id: &str, name: &str, gone: bool| Playlist018 { id: id.into(), name: name.into(), gone };
    // As the user data lists them: there now first, then set aside, latest first.
    let playlists = [
        p("pl-0000000000e1", "Evening", false),
        p("pl-0000000000a1", "Dusk", false),
        p("pl-0000000000e0", "Evening", true),
        p("pl-0000000000b2", "Gone", true),
        p("pl-0000000000b1", "Gone", true),
    ];
    let to = |id: &str| LinkKey018::To(id.to_string());
    let table: [(&str, LinkKey018); 6] = [
        ("Evening", to("pl-0000000000e1")),
        ("Dusk", to("pl-0000000000a1")),
        ("Gone", to("pl-0000000000b2")),
        ("pl-0000000000a1", LinkKey018::Kept),
        ("pl-0000000000b1", LinkKey018::Kept),
        ("Never a playlist", LinkKey018::Dropped),
    ];
    for (key, want) in table {
        assert_eq!(link_key_018(key, &playlists), want, "{key}");
    }
    assert_eq!(link_key_018("evening", &playlists), LinkKey018::Dropped, "a name is matched as kept, case and all");
}
