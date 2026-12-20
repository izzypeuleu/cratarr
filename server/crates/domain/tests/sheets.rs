//! SCENARIOS-DC1b's sheets, the domain's half (TK2, TK8, TK12, PK1, CT1, CT7): the track's, the playlist's and the crate's entries
//! worked out from what the store read, each one `decide()` allows, its words, icon, group and `away` mark the wording table's.

use std::collections::BTreeSet;

use cratarr_domain::can::subjects::{CrateFacts, CrateKind, InList, PlaylistFacts, TrackFacts, WordKind};
use cratarr_domain::can::{May, Record, RecordCopy, Scope, Viewer};
use cratarr_domain::ids::FolderId;
use cratarr_rules::{holding::CopyFacts, holding::holding, holding::Library, holding::On};
use cratarr_domain::sheet::{CrateOf, ListOf, Opened, PlaylistOf, Sheet, TrackOf, crate_sheet, playlist_sheet, track_sheet};
use cratarr_domain::view::{Method, Named};
use cratarr_domain::when::Section;

const MUSIC: FolderId = FolderId::from_raw(0);
const OWN_A: FolderId = FolderId::from_raw(2);

fn viewer(name: &str) -> Viewer {
    let user = May { request: true, offline: true, playlists: true, share: true };
    match name {
        "root" => Viewer::new("root", true, None, May::default(), None),
        "key" => Viewer::new("root", true, Some(Scope::Read), May::default(), None),
        "alice" => Viewer::new("alice", false, None, user, Some(OWN_A)),
        "bob" => Viewer::new("bob", false, None, user, Some(FolderId::from_raw(3))),
        "carol" => Viewer::new("carol", false, None, May::default(), None),
        other => panic!("{other}"),
    }
}

fn drive(mine: bool) -> ListOf {
    ListOf { id: "pl-a1".into(), name: "Drive".into(), playlist: Some(PlaylistFacts { mine, shared: true, gone: false }) }
}

/// `tr-423`, Night Ferry's track 3 by Glass Harbour, its record's genre Electronic (GEN's; its files say Dub too, a style), opened
/// in `list`.
fn tr423(list: Option<ListOf>) -> TrackOf {
    let in_list = list.as_ref().map(|l| match l.playlist {
        Some(p) => InList::Playlist { mine: p.mine },
        None => InList::Crate,
    });
    TrackOf {
        source: "cratarr".into(),
        id: "tr-423".into(),
        title: "Track 3".into(),
        credit: "Glass Harbour".into(),
        artists: vec![Named { id: "ar-7".into(), name: "Glass Harbour".into(), catno: None, picture: None }],
        record: Some("al-42".into()),
        word: "album".into(),
        genres: vec!["Electronic".into()],
        has_versions: true,
        facts: TrackFacts { has_track: true, missing: false, in_list },
        list,
    }
}

fn names(s: &Sheet) -> Vec<String> {
    s.actions.iter().map(|a| a.name.clone()).chain(s.links.iter().map(|l| l.name.clone())).collect()
}

fn titles(s: &Sheet) -> Vec<String> {
    s.actions.iter().map(|a| a.title.clone()).chain(s.links.iter().map(|l| l.title.clone())).collect()
}

fn has(s: &Sheet, name: &str) -> bool {
    names(s).iter().any(|n| n == name)
}

/// TK2's domain half: the track's sheet by place, each entry `decide()`'s, in the sheets' sections' one order (head, play,
/// context, go, feel, collect, take, know, change). alice from her Drive: Remove from Drive in the context; bob from it, none
/// (not the list's owner); from a crate, "Glass Harbour not in this crate" in the context and "Exclude from Dub" in Feel; from
/// the record's own panel no Go to its record; Edit and Find a better copy… the administrators' (never the page's `me.admin`);
/// every entry TrackMenu draws (the snippet strip, Rating, Other versions, Info, the searches). A reading key is offered no POST.
/// Red first: no sheet (the page decides every entry, TM:470-549).
#[test]
fn a_tracks_sheet_is_decided_by_place() {
    let (alice, bob, root) = (viewer("alice"), viewer("bob"), viewer("root"));
    let s = track_sheet(&alice, &tr423(Some(drive(true))), Opened::List);
    for name in [
        "play_next",
        "add_to_queue",
        "start_radio",
        "snippet",
        "remove_from_list",
        "go_record",
        "go_artist",
        "go_genre",
        "sounds_like",
        "other_versions",
        "favourite",
        "rating",
        "exclude_everywhere",
        "exclude_artist_everywhere",
        "add_to_playlist",
        "download",
        "share",
        "info",
        "web_search",
        "genius_search",
    ] {
        assert!(has(&s, name), "alice from Drive: {name} in {:?}", names(&s));
    }
    for never in ["edit", "find_better_copy", "not_in_crate", "exclude_from_crate"] {
        assert!(!has(&s, never), "alice from Drive: no {never}");
    }
    let t = titles(&s);
    for words in ["Remove from Drive", "Go to album", "Go to Glass Harbour", "Go to Electronic", "Exclude Glass Harbour everywhere"] {
        assert!(t.iter().any(|x| x == words), "{words} in {t:?}");
    }
    assert_eq!(
        s.sections,
        [Section::Head, Section::Play, Section::Context, Section::Go, Section::Feel, Section::Collect, Section::Take, Section::Know],
        "the sheets' one order"
    );
    let remove = s.actions.iter().find(|a| a.name == "remove_from_list").unwrap();
    assert_eq!(remove.section, Section::Context);
    // Each action's address on the server (a track's rating: OpenSubsonic's `setRating`, today's one door).
    assert!(s.actions.iter().all(|a| a.href.starts_with("/api/") || a.href.starts_with("/rest/")), "each action's address on the server");

    let bobs = track_sheet(&bob, &tr423(Some(drive(false))), Opened::List);
    assert!(!has(&bobs, "remove_from_list") && !bobs.sections.contains(&Section::Context), "bob from Drive: no context action");

    let dub = ListOf { id: "c19a0000001".into(), name: "Dub".into(), playlist: None };
    let s = track_sheet(&alice, &tr423(Some(dub)), Opened::List);
    let t = titles(&s);
    assert!(t.iter().any(|x| x == "Glass Harbour not in this crate"), "{t:?}");
    assert!(t.iter().any(|x| x == "Exclude from Dub"), "{t:?}");
    assert_eq!(s.actions.iter().find(|a| a.name == "not_in_crate").unwrap().section, Section::Context);
    assert_eq!(s.actions.iter().find(|a| a.name == "exclude_from_crate").unwrap().section, Section::Feel, "a crate's Excludes in Feel only");

    let s = track_sheet(&root, &tr423(None), Opened::Record);
    assert!(!has(&s, "go_record"), "from the record's panel: no Go to its record");
    assert!(has(&s, "edit") && has(&s, "find_better_copy"), "the administrators' change");
    assert_eq!(s.sections.last(), Some(&Section::Change));
    assert!(has(&track_sheet(&root, &tr423(None), Opened::Search), "go_record"), "from search: Go to album");

    let key = track_sheet(&viewer("key"), &tr423(None), Opened::Search);
    assert!(key.actions.iter().all(|a| a.method == Method::Get), "a reading key: no POST {:?}", names(&key));
    assert!(!has(&key, "play_next") && has(&key, "info") && has(&key, "web_search"));
}

/// TK8's domain half: a line with no track (Drive's line 4, "Not matched yet") and a line whose file is gone (line 5, its record
/// remembered) each have a sheet: Remove from Drive (alice's), Repair… (her playlist), Web search; Go to album only where the
/// remembered record is (line 5). bob, from Drive shared: Web search only. Never Play, Play next, Add to queue, Favourite, Add to
/// playlist or Download… for a line with no playable file. Red first: no sheet (PV:2999 returns before the menu).
#[test]
fn a_line_without_a_track_has_a_sheet() {
    let line4 = |mine: bool| TrackOf {
        source: "cratarr".into(),
        title: "Nothing/01.mp3".into(),
        facts: TrackFacts { has_track: false, missing: false, in_list: Some(InList::Playlist { mine }) },
        list: Some(drive(mine)),
        word: "record".into(),
        ..TrackOf::default()
    };
    let line5 = TrackOf {
        title: "Tidewater".into(),
        id: "tr-499".into(),
        facts: TrackFacts { has_track: true, missing: true, in_list: Some(InList::Playlist { mine: true }) },
        ..tr423(Some(drive(true)))
    };
    let set = |s: &Sheet| names(s).into_iter().collect::<BTreeSet<String>>();
    let want = |n: &[&str]| n.iter().map(|x| x.to_string()).collect::<BTreeSet<String>>();
    let alice = viewer("alice");
    assert_eq!(set(&track_sheet(&alice, &line4(true), Opened::List)), want(&["remove_from_list", "repair", "web_search"]), "line 4");
    assert_eq!(set(&track_sheet(&alice, &line5, Opened::List)), want(&["remove_from_list", "repair", "go_record", "web_search"]), "line 5");
    assert_eq!(set(&track_sheet(&viewer("bob"), &line4(false), Opened::List)), want(&["web_search"]), "bob: Web search only");
}

/// TK12's domain half (T-DC1b-35): every action and link the server sends says whether it works with Cratarr away, the wording
/// table's mark; a kept track's sheet holds today's whole away set (WORKS_AWAY, menuTable.ts:299-322) marked so: Play next, Add to
/// queue, Go to its record, artist and genre, Favourite, Rating, Exclude this track everywhere, Exclude Glass Harbour everywhere,
/// Add to playlist, Remove from Drive, Web search, Genius search; and Glass Harbour not in this crate from a crate; a playlist's
/// Play, View, Favourite and Rename. Never an entry marked away that needs Cratarr (Start radio, Download…, Info, Edit). Red
/// first: no sheet, no mark.
#[test]
fn every_action_says_whether_it_works_away() {
    let alice = viewer("alice");
    let away = |s: &Sheet| -> BTreeSet<String> {
        s.actions.iter().filter(|a| a.away).map(|a| a.name.clone()).chain(s.links.iter().filter(|l| l.away).map(|l| l.name.clone())).collect()
    };
    let from_drive = track_sheet(&alice, &tr423(Some(drive(true))), Opened::List);
    let whole = [
        "play_next",
        "add_to_queue",
        "go_record",
        "go_artist",
        "go_genre",
        "favourite",
        "rating",
        "exclude_everywhere",
        "exclude_artist_everywhere",
        "add_to_playlist",
        "remove_from_list",
        "web_search",
        "genius_search",
    ];
    let marked = away(&from_drive);
    for name in whole {
        assert!(marked.contains(name), "{name} works away: {marked:?}");
    }
    for never in ["start_radio", "download", "info", "snippet", "other_versions", "sounds_like", "share"] {
        assert!(!marked.contains(never), "{never} needs Cratarr");
    }
    let dub = ListOf { id: "c19a0000001".into(), name: "Dub".into(), playlist: None };
    assert!(away(&track_sheet(&alice, &tr423(Some(dub)), Opened::List)).contains("not_in_crate"));
    let drive_sheet = playlist_sheet(&alice, &PlaylistOf { id: "pl-a1".into(), name: "Drive".into(), facts: PlaylistFacts { mine: true, shared: true, gone: false } });
    let marked = away(&drive_sheet);
    for name in ["play", "view", "favourite", "rename"] {
        assert!(marked.contains(name), "Drive's {name} works away: {marked:?}");
    }
    for never in ["start_radio", "download", "sync", "delete", "edit", "repair"] {
        assert!(!marked.contains(never), "Drive's {never} needs Cratarr");
    }
}

/// PK1's domain half: bob's Gym, shared, as alice opens it: Play, Shuffle, Start radio, View, Favourite, Pin, Copy to my
/// playlists, Download…, Sync to this device, Share, Info; none of Rename, Spoken as…, Edit, Repair…, Delete, Shared with other
/// users. bob, its owner, has those; Delete asks first. Red first: no sheet.
#[test]
fn a_playlists_sheet_is_decided() {
    let gym = PlaylistOf { id: "pl-b1".into(), name: "Gym".into(), facts: PlaylistFacts { mine: false, shared: true, gone: false } };
    let s = playlist_sheet(&viewer("alice"), &gym);
    let got: BTreeSet<String> = names(&s).into_iter().collect();
    let want: BTreeSet<String> =
        ["play", "shuffle", "start_radio", "view", "favourite", "pin", "copy_to_mine", "download", "sync", "share", "info"].iter().map(|x| x.to_string()).collect();
    assert_eq!(got, want, "alice on Gym");
    assert!(titles(&s).iter().any(|t| t == "View playlist"));
    let own = PlaylistOf { facts: PlaylistFacts { mine: true, shared: true, gone: false }, ..gym };
    let s = playlist_sheet(&viewer("bob"), &own);
    for name in ["rename", "spoken_as", "edit", "repair", "delete", "shared_with_users"] {
        assert!(has(&s, name), "bob's own: {name}");
    }
    assert!(!has(&s, "copy_to_mine"), "his own already");
    let delete = s.actions.iter().find(|a| a.name == "delete").unwrap();
    assert_eq!((delete.title.as_str(), delete.confirm.as_ref().map(Vec::len)), ("Delete playlist", Some(1)), "asks first");
    assert!(!has(&playlist_sheet(&viewer("carol"), &PlaylistOf { id: "pl-c1".into(), name: "Old".into(), facts: PlaylistFacts { mine: true, shared: false, gone: false } }), "rename"), "carol: no Change playlists");
}

fn crate_of(id: &str, name: &str, kind: CrateKind, word: Option<(&str, &str)>) -> CrateOf {
    CrateOf { id: id.into(), name: name.into(), facts: CrateFacts::of(kind, true), word: word.map(|(k, w)| (k.to_string(), w.to_string())), record: None }
}

/// CT1's domain half (T-DC1b-4): one crate sheet for every kind, each entry `decide()`'s: an own crate's Edit and Delete; a fixed
/// one's none; a genre crate offers what a word crate's does, Save as playlist and Sync to this device among them; a Sounds like
/// crate starts a crate instead of Save as playlist; a word's Rename everywhere and Merge into… the administrators'. Red first: no
/// sheet (CM:52, menuTable.ts:153-163 hides a genre's Save as playlist and Sync).
#[test]
fn every_crate_kind_has_its_sheet() {
    let alice = viewer("alice");
    let own = crate_sheet(&alice, &crate_of("c19a0000001", "Dub", CrateKind::Own, None));
    for name in ["play", "shuffle", "start_radio", "view", "share", "edit", "delete", "save_as_playlist", "download", "sync"] {
        assert!(has(&own, name), "Dub: {name}");
    }
    let unlisted = crate_sheet(&alice, &crate_of("unlisted", "Unlisted", CrateKind::Permanent, None));
    assert!(!has(&unlisted, "edit") && !has(&unlisted, "delete") && has(&unlisted, "save_as_playlist"));
    let genre = crate_sheet(&alice, &crate_of("genre:Electronic", "Electronic", CrateKind::Word(WordKind::Genre), Some(("genre", "Electronic"))));
    for name in ["save_as_playlist", "sync", "grab_crate", "download"] {
        assert!(has(&genre, name), "a genre crate is a crate: {name}");
    }
    assert!(titles(&genre).iter().any(|t| t == "View genre"));
    let like = crate_sheet(&alice, &crate_of("like:al-42", "Sounds like Night Ferry", CrateKind::Like, None));
    assert!(has(&like, "start_crate") && !has(&like, "save_as_playlist"));
    let style = crate_of("style:Dub", "Dub", CrateKind::Word(WordKind::Style), Some(("style", "Dub")));
    assert!(has(&crate_sheet(&viewer("root"), &style), "rename_word") && has(&crate_sheet(&viewer("root"), &style), "merge_word"));
    assert!(!has(&crate_sheet(&alice, &style), "rename_word"));
    for s in [&own, &unlisted, &genre, &like] {
        assert_eq!(s.sections.first(), Some(&Section::Head));
        assert!(s.actions.iter().all(|a| a.href.starts_with("/api/")));
    }
}

fn record_in(folder: FolderId, library: Library, v: &Viewer) -> Record {
    let copy = RecordCopy { folder, library: library.clone(), added: 10, converting: false, arrival: None };
    let facts = [CopyFacts { folder: folder.number(), library, present: 10, paired: 10, went: None }];
    Record { holding: holding(&facts, Some(10), &v.account, &On::all()), copies: vec![copy], plays: Some(0), preview: false, open_requests: Vec::new(), rights: Vec::new() }
}

/// CT7's domain half (T-DC1b-5): "Remove from this record" on `genre:Electronic` opened from a record's chip is offered exactly
/// where CN5's Edit right allows: root on Night Ferry (MUSIC) and Two Rooms (only in OWN-A, alice's); alice on Two Rooms alone;
/// bob on neither. Red first: no sheet (the page: administrators only, CM:72).
#[test]
fn remove_from_this_record_is_offered_by_edit() {
    let offered = |name: &str, owner: Option<&str>| {
        let v = viewer(name);
        let record = match owner {
            None => record_in(MUSIC, Library::Main, &v),
            Some(o) => record_in(OWN_A, Library::Own(o.to_string()), &v),
        };
        let mut c = crate_of("genre:Electronic", "Electronic", CrateKind::Word(WordKind::Genre), Some(("genre", "Electronic")));
        (c.facts.from, c.record) = (Some(record), Some("al-42".into()));
        has(&crate_sheet(&v, &c), "remove_from_record")
    };
    assert!(offered("root", None) && offered("root", Some("alice")), "root on both");
    assert!(!offered("alice", None) && offered("alice", Some("alice")), "alice on Two Rooms alone");
    assert!(!offered("bob", None) && !offered("bob", Some("alice")), "bob on neither");
}
