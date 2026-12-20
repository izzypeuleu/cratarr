//! Lists per kind (SCENARIOS-DC1b LK1, LK5, LO1's rules half, LC9): each kind's list declared once as data and written to
//! shared/lists.json; the one order rule, its vectors in shared/order-vectors.json; the one "a record is on" rule, its vectors in
//! tests/vectors/record_on.json. The page's and the device's tests read the same files.

use cratarr_rules::lists::{self, Facts, KINDS, PLACES, kind, order, record_on};
use serde::{Deserialize, Serialize};

/// A table the rules hold, kept in shared/ in its written form: written where it differs, and the test fails until it is committed.
fn written(file: &str, table: &impl Serialize) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shared").join(file);
    let json = serde_json::to_string_pretty(table).unwrap() + "\n";
    let kept = std::fs::read_to_string(&path).unwrap_or_default().replace('\r', "");
    if kept != json {
        std::fs::write(&path, &json).unwrap();
        panic!("shared/{file} was not the table's written form: written now, commit it");
    }
}

/// LK1. Red first: three tables of switches (the page's SWITCHES and TRACK_SWITCHES, the server's `switches_of` and `switch_label`)
/// and none of them data both read.
#[test]
fn each_kinds_list_is_declared_once() {
    let switches = |k: &str| kind(k).unwrap_or_else(|| panic!("the {k} kind")).switches.iter().map(|s| (s.key, s.word)).collect::<Vec<_>>();
    assert_eq!(switches("record"), [("favourites", "Favourites only"), ("unplayed", "Unplayed only"), ("topRated", "4 stars and up"), (lists::HERE, "Available offline")]);
    // Every list of tracks (DOMAIN-CORE §9, LK2): Available offline too, as a record's.
    assert_eq!(
        switches("track"),
        [("favourites", "Favourites only"), ("unplayed", "Unplayed only"), ("missing", "Hide missing tracks"), (lists::HERE, "Available offline")]
    );
    assert_eq!(switches("playlist"), [("favourites", "Favourites only"), ("mine", "Mine only")]);
    assert_eq!(switches("crate"), [("no-built-in", "Hide built-in crates")]);
    // The device's own switch is never the server's.
    let record = kind("record").unwrap();
    assert_eq!(lists::server_switches(record).map(|s| s.key).collect::<Vec<_>>(), ["favourites", "unplayed", "topRated"]);
    assert_eq!(lists::server_switches(kind("track").unwrap()).map(|s| s.key).collect::<Vec<_>>(), ["favourites", "unplayed", "missing"]);
    // A switch's word is written once: one key, one word, in every kind that has it.
    for k in &KINDS {
        for s in k.switches {
            for other in KINDS.iter().flat_map(|o| o.switches) {
                assert!(other.key != s.key || other.word == s.word, "{}: two words", s.key);
            }
        }
    }
    // The Library's orders (pageView's ALBUM_ORDERS): the "most" ones start down (LK5).
    let orders: Vec<(&str, bool)> = record.orders.iter().map(|o| (o.key_name(), o.down)).collect();
    assert_eq!(
        orders,
        [("artist", false), ("title", false), ("year", false), ("added", false), ("plays", true), ("played", true), ("rating", true), ("quality", true), ("tracks", true), ("length", true)]
    );
    for k in &KINDS {
        let mut keys: Vec<&str> = k.switches.iter().map(|s| s.key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), k.switches.len(), "{}: a switch twice", k.kind);
        let mut order_keys: Vec<&str> = k.orders.iter().map(|o| o.key_name()).collect();
        order_keys.sort();
        order_keys.dedup();
        assert_eq!(order_keys.len(), k.orders.len(), "{}: an order twice", k.kind);
        // Every order a kind names is one the one order rule knows.
        for o in k.orders {
            assert!(order(o.key_name(), false, &[]).is_some(), "{}: {} has no rule", k.kind, o.key_name());
        }
        assert_eq!(KINDS.iter().filter(|o| o.kind == k.kind).count(), 1, "{} twice", k.kind);
    }
    for p in &PLACES {
        assert!(kind(p.kind).is_some(), "{}: its kind", p.place);
        assert_eq!(PLACES.iter().filter(|o| o.place == p.place).count(), 1, "{} twice", p.place);
    }
    #[derive(Serialize)]
    struct Table {
        about: &'static str,
        kinds: &'static [lists::Kind],
        places: &'static [lists::Place],
        lists: [lists::List; 2],
    }
    written(
        "lists.json",
        &Table {
            about: "Each kind's list, declared once (SCENARIOS-DC1b LK1; DOMAIN-CORE §9), written by cratarr-rules' tests: per kind its conditions, switches (key, word, section; `device`: only the device answers it; `hides`: on, it leaves out what it names, else keeps only what it names: the one engine, LK4), orders (key, word, `down`: starts most first) and views; per place its kind and the order of its own that comes first. The server's filter and the page read only this. `lists`: the request and Soulseek lists (SCENARIOS-DC2 LI1-LI5).",
            kinds: &KINDS,
            places: &PLACES,
            lists: [lists::SOULSEEK, lists::REQUESTS],
        },
    );
}

#[derive(Deserialize)]
struct Vectors {
    about: String,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    items: Vec<Facts>,
    orders: Vec<Asked>,
}

#[derive(Deserialize)]
struct Asked {
    field: String,
    down: bool,
    ids: Vec<String>,
    titles: Vec<String>,
}

const ORDERS: &str = include_str!("../../../shared/order-vectors.json");

/// LK5 (T-DC1b-16) and LO1's rules half: one collation, unknowns last both ways, ties broken the same way, for every list's order.
/// Red first: four collations (AlbumShelf's, crateRecords' and PV's `localeCompare`, the server's `name_key`), Added with no
/// tie-break, Year and Length unknown first ascending; no one order in the rules.
#[test]
fn one_order_rule_for_every_list() {
    let v: Vectors = serde_json::from_str(ORDERS).unwrap();
    assert!(v.about.contains("LK5"));
    assert_eq!(v.cases.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["LK5", "LO1"]);
    for case in &v.cases {
        for asked in &case.orders {
            let at = order(&asked.field, asked.down, &case.items).unwrap_or_else(|| panic!("{}: no rule for {}", case.name, asked.field));
            let ids: Vec<&str> = at.iter().map(|i| case.items[*i].id.as_str()).collect();
            let titles: Vec<&str> = at.iter().map(|i| case.items[*i].title.as_deref().unwrap_or("")).collect();
            assert_eq!((ids, titles), (asked.ids.iter().map(String::as_str).collect::<Vec<_>>(), asked.titles.iter().map(String::as_str).collect::<Vec<_>>()), "{} {} {}", case.name, asked.field, if asked.down { "down" } else { "up" });
        }
    }
    // Never two collations for one order: the order's text compare is the one `collate`.
    assert_eq!(lists::collate("The Bellwether", "bellwether"), std::cmp::Ordering::Equal);
    assert_eq!(lists::collate("Été", "ete"), std::cmp::Ordering::Equal);
    assert_eq!(lists::collate("2 Rivers", "10,000 Nights"), std::cmp::Ordering::Less);
    assert!(order("nonsense", false, &[]).is_none(), "an order no list has");
}

#[derive(Deserialize)]
struct OnCase {
    name: String,
    /// The libraries its copies are in; none: it names none (a list with no libraries).
    libraries: Option<Vec<String>>,
    off: Vec<String>,
    on: bool,
}

const RECORD_ON: &str = include_str!("vectors/record_on.json");

/// LC9: "a record is on" is one rule. (a) Night Ferry in MUSIC and IN, MUSIC off: on (an Incoming copy counts); (b) Two Rooms only in
/// OWN-A, switched off for bob: off for bob, on for alice; (c) another server's album with its one `library` and no copies: by it;
/// (d) a list entry with no library: on. Red first: three implementations (copiesRule's `recordOn`, filter.rs's, crates' `on_for`).
#[test]
fn a_record_is_on_by_one_rule() {
    let cases: Vec<OnCase> = serde_json::from_str(RECORD_ON).unwrap();
    assert_eq!(cases.len(), 6, "LC9's cases");
    for c in &cases {
        let got = record_on(c.libraries.as_deref(), |l| !c.off.contains(l));
        assert_eq!(got, c.on, "{}", c.name);
    }
}

/// One case of the engine: a kind, the switches on, what the item is by each key (absent: not held where it asks), and whether it
/// shows, else the keys it is left out by.
struct Switched {
    kind: &'static str,
    on: &'static [&'static str],
    is: &'static [(&'static str, bool)],
    out: &'static [&'static str],
    unanswered: &'static [&'static str],
}

const fn case(kind: &'static str, on: &'static [&'static str], is: &'static [(&'static str, bool)], out: &'static [&'static str]) -> Switched {
    Switched { kind, on, is, out, unanswered: &[] }
}

/// LK4, by hand: each switch of every kind once on an item it keeps and once on one it leaves out, the device's alone, a switch the
/// asker cannot answer, and two on at once.
const SWITCHED: &[Switched] = &[
    case("record", &["favourites"], &[("favourites", false)], &["favourites"]),
    case("record", &["favourites"], &[("favourites", true)], &[]),
    case("record", &["unplayed"], &[("unplayed", false)], &["unplayed"]),
    case("record", &["unplayed"], &[("unplayed", true)], &[]),
    case("record", &["topRated"], &[("topRated", false)], &["topRated"]),
    case("record", &["topRated"], &[("topRated", true)], &[]),
    // Available offline: held on this device or not, the device alone answering, Cratarr away too.
    case("record", &["here"], &[("here", false)], &["here"]),
    case("record", &["here"], &[("here", true)], &[]),
    case("record", &["favourites", "unplayed"], &[("favourites", false), ("unplayed", false)], &["favourites", "unplayed"]),
    case("record", &[], &[("favourites", false)], &[]),
    case("track", &["favourites"], &[("favourites", false)], &["favourites"]),
    case("track", &["unplayed"], &[("unplayed", true)], &[]),
    case("track", &["missing"], &[("missing", true)], &["missing"]),
    case("track", &["missing"], &[("missing", false)], &[]),
    case("track", &["here"], &[("here", false)], &["here"]),
    case("playlist", &["favourites"], &[("favourites", true)], &[]),
    case("playlist", &["mine"], &[("mine", false)], &["mine"]),
    // Hide built-in crates: the Crates page's, the page's alone before.
    case("crate", &["no-built-in"], &[("no-built-in", true)], &["no-built-in"]),
    case("crate", &["no-built-in"], &[("no-built-in", false)], &[]),
    case("artist", &["topRated"], &[("topRated", false)], &["topRated"]),
    case("artist", &["favourites"], &[("favourites", true)], &[]),
    case("artist", &["unplayed"], &[("unplayed", false)], &["unplayed"]),
    // Discover's: a source kept leaves out what came from it; a leave-out leaves out what it names.
    case("discover", &["no-source:ListenBrainz"], &[("no-source:ListenBrainz", true)], &["no-source:ListenBrainz"]),
    case("discover", &["no-source:ListenBrainz"], &[("no-source:ListenBrainz", false)], &[]),
    case("discover", &["no-source:Last.fm"], &[("no-source:Last.fm", true)], &["no-source:Last.fm"]),
    case("discover", &["no-source:MusicBrainz"], &[("no-source:MusicBrainz", true)], &["no-source:MusicBrainz"]),
    case("discover", &["no-favourite-artists"], &[("no-favourite-artists", true)], &["no-favourite-artists"]),
    case("discover", &["no-library-artists"], &[("no-library-artists", true)], &["no-library-artists"]),
    case("discover", &["no-library-artists"], &[("no-library-artists", false)], &[]),
    case("discover", &["no-unplayable"], &[("no-unplayable", true)], &["no-unplayable"]),
    case("discover", &["no-monitored"], &[("no-monitored", true)], &["no-monitored"]),
    case("discover", &["no-monitored"], &[("no-monitored", false)], &[]),
    case("spotify", &["no-in"], &[("no-in", true)], &["no-in"]),
    case("spotify", &["no-partly"], &[("no-partly", true)], &["no-partly"]),
    case("spotify", &["no-requested"], &[("no-requested", true)], &["no-requested"]),
    case("spotify", &["no-requested"], &[("no-requested", false)], &[]),
    // A record's stars on a device: not held there, so it leaves nothing out and is said; Unplayed beside it still answers.
    Switched { kind: "record", on: &["topRated", "unplayed"], is: &[("unplayed", false)], out: &["unplayed"], unanswered: &["topRated"] },
];

/// LK4. Red first: Discover's seven switches, Spotify's three, Hide built-in crates and Available offline applied by the page alone
/// (L/listFilter.svelte.ts:151, :171; W/Crates.svelte:48-49), in 0.17's words; no engine in the rules.
#[test]
fn every_switch_is_the_engines() {
    for c in SWITCHED {
        let kind = kind(c.kind).unwrap_or_else(|| panic!("the {} kind", c.kind));
        let on: Vec<String> = c.on.iter().map(|k| k.to_string()).collect();
        let judged = lists::judge(kind, &on, |k| c.is.iter().find(|(key, _)| *key == k).map(|(_, is)| *is)).unwrap_or_else(|k| panic!("{}: {k} refused", c.kind));
        assert_eq!((judged.out.as_slice(), judged.unanswered.as_slice()), (c.out, c.unanswered), "{} {:?} {:?}", c.kind, c.on, c.is);
    }
    // Every switch of every kind is the engine's: each is in a case, on.
    for k in &KINDS {
        for s in k.switches {
            assert!(SWITCHED.iter().any(|c| c.kind == k.kind && c.on.contains(&s.key)), "{} {}: no case", k.kind, s.key);
        }
    }
    // A key the kind has not is refused, never passed over.
    let asked = vec!["no-monitored".to_string()];
    assert_eq!(lists::judge(kind("record").unwrap(), &asked, |_| Some(true)), Err("no-monitored"), "a Discover key on a record");
    // Their words are the had rule's (DOMAIN-CORE §9).
    let words = |k: &str| kind(k).unwrap().switches.iter().map(|s| (s.key, s.word)).collect::<Vec<_>>();
    assert_eq!(
        words("discover"),
        [
            ("no-source:ListenBrainz", "ListenBrainz"),
            ("no-source:Last.fm", "Last.fm"),
            ("no-source:MusicBrainz", "MusicBrainz"),
            ("no-favourite-artists", "Favourite artists"),
            ("no-library-artists", "In your library"),
            ("no-unplayable", "Unplayable"),
            ("no-monitored", "Requested"),
        ]
    );
    assert_eq!(words("spotify"), [("no-in", "In your library"), ("no-partly", "Partly there"), ("no-requested", "Requested")]);
    for k in &KINDS {
        for s in k.switches {
            assert!(!["Monitored", "Artists you have", "In the library", "Partly here"].contains(&s.word), "{} {}: 0.17's word {}", k.kind, s.key, s.word);
        }
    }
}

/// A Discover card for the doors' cases: its sources, and which of favourite, had, playable and requested it is.
fn card<'a>(sources: &'a [String], favourite: bool, had: bool, playable: bool, requested: bool) -> lists::Card<'a> {
    lists::Card { sources, favourite, had, playable, requested }
}

/// LK4's doors (TP16), by hand: what each of Discover's, Spotify's and the Crates page's switches names of an item, so the server's
/// answers leave out by the one engine what the page left out alone (W/Discover.svelte:130-136, L/spotify.svelte.ts:29-34,
/// W/Crates.svelte:48-49). Red first: no door says what its switches name (each `*_is` answers none, so nothing is left out).
#[test]
fn each_door_says_what_its_switches_name() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    let discover = kind("discover").unwrap();
    let (lb, lb_fm, none) = (s(&["ListenBrainz"]), s(&["ListenBrainz", "Last.fm"]), s(&[]));
    // (switches on, the card, left out)
    let cases: &[(&[&str], lists::Card, bool)] = &[
        (&["no-source:ListenBrainz"], card(&lb, false, false, true, false), true),
        // Also suggested by Last.fm, which is kept: it stays.
        (&["no-source:ListenBrainz"], card(&lb_fm, false, false, true, false), false),
        (&["no-source:ListenBrainz", "no-source:Last.fm"], card(&lb_fm, false, false, true, false), true),
        (&["no-source:Last.fm"], card(&lb, false, false, true, false), false),
        // Suggested by no service (the library's discographies): no source leaves it out.
        (&["no-source:ListenBrainz", "no-source:Last.fm", "no-source:MusicBrainz"], card(&none, false, false, true, false), false),
        (&["no-favourite-artists"], card(&lb, true, false, true, false), true),
        (&["no-favourite-artists"], card(&lb, false, false, true, false), false),
        (&["no-library-artists"], card(&lb, false, true, true, false), true),
        (&["no-library-artists"], card(&lb, false, false, true, false), false),
        (&["no-unplayable"], card(&lb, false, false, false, false), true),
        (&["no-unplayable"], card(&lb, false, false, true, false), false),
        (&["no-monitored"], card(&lb, false, false, true, true), true),
        (&["no-monitored"], card(&lb, false, false, true, false), false),
        (&[], card(&lb, true, true, false, true), false),
    ];
    for (on, c, out) in cases {
        let on = s(on);
        assert_eq!(lists::leaves_out(discover, &on, |k| lists::discover_is(k, c, &on)), Ok(*out), "discover {on:?} {c:?}");
    }
    let spotify = kind("spotify").unwrap();
    let cases: &[(&[&str], &str, bool)] = &[
        (&["no-in"], "in", true),
        (&["no-in"], "partly", false),
        (&["no-partly"], "partly", true),
        (&["no-partly"], "missing", false),
        (&["no-requested"], "requested", true),
        (&["no-requested"], "in", false),
        (&["no-in", "no-partly", "no-requested"], "missing", false),
    ];
    for (on, status, out) in cases {
        let on = s(on);
        assert_eq!(lists::leaves_out(spotify, &on, |k| lists::spotify_is(k, status)), Ok(*out), "spotify {on:?} {status}");
    }
    let crates = kind("crate").unwrap();
    let on = s(&["no-built-in"]);
    assert_eq!(lists::leaves_out(crates, &on, |k| lists::crate_is(k, true)), Ok(true), "a built-in crate hidden");
    assert_eq!(lists::leaves_out(crates, &on, |k| lists::crate_is(k, false)), Ok(false), "one's own stays");
    // A key the door's kind has not is refused, never passed over.
    let wrong = s(&["no-in"]);
    assert_eq!(lists::leaves_out(crates, &wrong, |k| lists::crate_is(k, true)), Err("no-in"));
}

/// UG1 (T-DC1b-32), the rule the step and the 0.18 page read a 0.17 copy by: each 0.17 filter lands on its place (`library` → the
/// Library, `playlists` → the Playlists page, `playlist` → a playlist's tracks, `discover` and `spotify` as they are), its switches
/// kept by their keys and its conditions as written (a pin: the step's other parts move their ids); the stale `crate` dropped and
/// named; nothing dropped without being named; the Library's filter never another place's. Red first: nothing mapped, nothing named.
#[test]
fn the_017_filters_land_on_their_places() {
    use lists::{Dropped, Filter, filters_018};
    use serde_json::{Value, json};
    let f = |conditions: Vec<Value>, on: &[&str]| Filter::<Value> { conditions, on: on.iter().map(|s| s.to_string()).collect() };
    let types = json!({ "axis": "type", "not": false, "value": { "kind": "any_of", "values": ["album", "ep"] } });
    let records = json!({ "axis": "album", "not": false, "value": { "kind": "any_of", "values": ["al-12", "al-14"] } });
    let old = std::collections::BTreeMap::from([
        ("library".to_string(), f(vec![types.clone(), records.clone()], &["favourites", "here", "lossless"])),
        ("playlists".to_string(), f(vec![], &["mine"])),
        ("playlist".to_string(), f(vec![], &["unplayed"])),
        ("discover".to_string(), f(vec![records.clone()], &["no-monitored", "no-library-artists"])),
        ("spotify".to_string(), f(vec![], &["no-in", "no-partly"])),
        ("crate".to_string(), f(vec![types.clone()], &[])),
        ("artist".to_string(), f(vec![], &["favourites"])),
        ("album".to_string(), f(vec![], &["missing"])),
    ]);
    let got = filters_018(old);
    let places: Vec<&str> = got.filters.keys().map(String::as_str).collect();
    assert_eq!(places, ["album", "discover", "library", "playlist", "playlists", "spotify"], "each on its place; the stale keys gone");
    let on = |p: &str| got.filters[p].on.clone();
    assert_eq!(on("library"), ["favourites", "here"], "the Library's switches by their keys; one its kind has not dropped");
    assert_eq!(got.filters["library"].conditions, [types.clone(), records.clone()], "its conditions as written (a pin)");
    assert_eq!((on("playlists"), on("playlist")), (vec!["mine".to_string()], vec!["unplayed".to_string()]));
    assert_eq!(on("discover"), ["no-monitored", "no-library-artists"], "Discover's keys as kept (the words changed, LK4)");
    assert!(got.filters["discover"].conditions.is_empty(), "Discover takes no conditions");
    assert_eq!(on("spotify"), ["no-in", "no-partly"]);
    assert_eq!(on("album"), ["missing"], "a key that names a place stays that place's");
    assert!(!got.filters.contains_key("artist_records") && !got.filters.contains_key("artist_tracks"), "the Library's filter never another place's");
    let dropped = |key: &str| got.dropped.iter().find(|d| d.key == key).cloned();
    assert_eq!(dropped("crate"), Some(Dropped { key: "crate".into(), ..Dropped::default() }), "the stale crate key dropped and named");
    assert_eq!(dropped("artist"), Some(Dropped { key: "artist".into(), ..Dropped::default() }), "a key that is no place, named");
    assert_eq!(dropped("library"), Some(Dropped { key: "library".into(), place: Some("library".into()), switches: vec!["lossless".into()], conditions: 0 }));
    assert_eq!(dropped("discover"), Some(Dropped { key: "discover".into(), place: Some("discover".into()), switches: vec![], conditions: 1 }));
    assert_eq!(got.dropped.len(), 4, "nothing else named: {:?}", got.dropped);
    // Each key of the hand table lands where it says, and names a place.
    for (key, place) in lists::FILTERS_017 {
        assert!(place.is_none_or(|p| PLACES.iter().any(|x| x.place == p)), "{key}: its place is one");
    }
}

/// Best match (the owner: the Library's records only, as only long lists filter, decision 0111): the Library's place offers it while
/// words are typed, and opens on it then, least first as a rank reads; no other place has one. Red first.
#[test]
fn the_librarys_records_offer_best_match_while_words_are_typed() {
    let searched = |p: &str| PLACES.iter().find(|x| x.place == p).unwrap_or_else(|| panic!("the {p} place")).searched.map(|o| (o.key_name(), o.word, o.down));
    assert_eq!(searched("library"), Some(("bestMatch", "Best match", false)));
    for p in PLACES.iter().map(|p| p.place).filter(|p| *p != "library") {
        assert_eq!(searched(p), None, "{p}: none");
    }
}

/// 0.19's one table, T5: each kind's order keys are one closed type, the page's generated from it: every key its orders and its
/// places' own orders name is the type's, and the type holds no other. Red first: the four types hold no key.
#[test]
fn each_kinds_order_keys_are_one_type() {
    use std::collections::BTreeSet;
    let named = |k: &str| -> BTreeSet<&'static str> {
        let kind = kind(k).unwrap_or_else(|| panic!("the {k} kind"));
        let own = PLACES.iter().filter(|p| p.kind == k).flat_map(|p| p.own.into_iter().chain(p.searched));
        kind.orders.iter().copied().chain(own).map(|o| o.key_name()).collect()
    };
    let typed = |all: &[&'static str]| all.iter().copied().collect::<BTreeSet<_>>();
    assert_eq!(typed(&lists::RecordOrderKey::ALL.iter().map(|k| k.as_str()).collect::<Vec<_>>()), named("record"), "the record's");
    assert_eq!(typed(&lists::TrackOrderKey::ALL.iter().map(|k| k.as_str()).collect::<Vec<_>>()), named("track"), "the track's");
    assert_eq!(typed(&lists::PlaylistOrderKey::ALL.iter().map(|k| k.as_str()).collect::<Vec<_>>()), named("playlist"), "the playlist's");
    assert_eq!(typed(&lists::CrateOrderKey::ALL.iter().map(|k| k.as_str()).collect::<Vec<_>>()), named("crate"), "the crate's");
    assert_eq!(typed(&lists::ArtistOrderKey::ALL.iter().map(|k| k.as_str()).collect::<Vec<_>>()), named("artist"), "the artist's");
}

/// 0.19's one table, T3: a place that takes only some of its kind's orders says which, its own among them, in the order it shows
/// them; each is its kind's or its own. Add to playlist: Name, Tracks, Ticked first. Red first: no place says.
#[test]
fn a_place_offers_what_it_knows() {
    let offered = |p: &str| lists::place(p).unwrap_or_else(|| panic!("the {p} place")).offers.iter().map(|k| k.as_str()).collect::<Vec<_>>();
    assert_eq!(offered("add_to_playlist"), ["name", "tracks", "playing"], "Add to playlist: Name, Tracks, Ticked first");
    assert!(offered("playlists").is_empty(), "the Playlists page offers every one");
    for p in &PLACES {
        let kind = kind(p.kind).unwrap();
        for k in p.offers {
            let known = kind.orders.iter().chain(p.own.iter()).any(|o| o.key == *k);
            assert!(known, "{}: {} is not its kind's or its own", p.place, k.as_str());
        }
    }
}

/// 0.19's one table: what an order reads beside the rows is the table's. The record's Plays, Last played and Rating read how the
/// account used it; the playlist's Length and Last played, facts read after the list. Red first: no order says.
#[test]
fn an_order_says_what_it_reads() {
    let reading = |k: &str, reads: lists::Reads| kind(k).unwrap().orders.iter().filter(|o| o.reads == Some(reads)).map(|o| o.key_name()).collect::<Vec<_>>();
    assert_eq!(reading("record", lists::Reads::Use), ["plays", "played", "rating"]);
    assert_eq!(reading("playlist", lists::Reads::Facts), ["length", "lastPlayed"]);
    let others = KINDS.iter().filter(|k| k.kind != "record" && k.kind != "playlist").flat_map(|k| k.orders).filter(|o| o.reads.is_some()).count();
    assert_eq!(others, 0, "no other order reads beside its rows");
}

/// 0.19's one table, C1-C3: every list's columns are the table's, kept under the preferences' key they were saved as; a column
/// that orders its list names its kind's order; the Quality column is `quality`, its order's key. Red first: no kind has columns.
#[test]
fn each_kinds_columns_are_the_tables() {
    let columns = |k: &str| kind(k).unwrap().columns.unwrap_or_else(|| panic!("the {k} kind's columns"));
    let ids = |k: &str| columns(k).list.iter().map(|c| c.id).collect::<Vec<_>>();
    assert_eq!(columns("record").saved_as, "albums");
    assert_eq!(ids("record"), ["year", "tracks", "length", "added", "plays", "lastPlayed", "quality", "rating"]);
    assert_eq!(columns("track").saved_as, "tracks");
    assert_eq!(ids("track"), ["album", "tempo", "plays", "lastPlayed", "added", "year", "albumArtist"]);
    assert_eq!(columns("playlist").saved_as, "playlists");
    assert_eq!(ids("playlist"), ["length", "genres", "lastPlayed", "changed", "unplayed", "missing"]);
    assert_eq!(columns("artist").saved_as, "composers");
    assert_eq!(ids("artist"), ["records"]);
    let order = |k: &str, id: &str| columns(k).list.iter().find(|c| c.id == id).and_then(|c| c.order).map(|o| o.as_str());
    assert_eq!(order("record", "quality"), Some("quality"), "the Quality column orders by Quality");
    assert_eq!(order("record", "lastPlayed"), Some("played"));
    assert_eq!(order("playlist", "genres"), None, "Genres orders nothing");
    for k in KINDS.iter().filter(|k| k.columns.is_some()) {
        for c in k.columns.unwrap().list {
            if let Some(o) = c.order {
                assert!(k.orders.iter().any(|x| x.key == o), "{}: {}'s order is not its kind's", k.kind, c.id);
            }
        }
    }
}
