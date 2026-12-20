//! The domain's tables, read whole (SCENARIOS-DC1 CN1; TY4). `decide`'s spec is the policy table: shared/policy.json holds
//! CN1's rows as the scenario writes them, the page's tests read the same file, and every row is asked of `decide` for every
//! viewer. The file is kept in its written form: a table edited by hand and not written again fails.

use std::collections::BTreeSet;

use cratarr_domain::arrival::Arrival;
use cratarr_domain::ids::FolderId;
use cratarr_domain::can::{Action as A, ArrivalFacts, Decision, May, Record, RecordCopy, Scope, Target, Viewer, Why, can, decide};
use cratarr_rules::{holding::CopyFacts, holding::Fetcher, holding::Holding, holding::holding, holding::Library, holding::On};
use serde::{Deserialize, Serialize};

const POLICY: &str = include_str!("../../../../shared/policy.json");

// SCENARIOS-DC1's libraries, by their catalogue folders.
const MUSIC: FolderId = FolderId::from_raw(0);
const IN: FolderId = FolderId::from_raw(1);
const OWN_A: FolderId = FolderId::from_raw(2);
const OWN_B: FolderId = FolderId::from_raw(3);
const MORE: FolderId = FolderId::from_raw(4);
const IN2: FolderId = FolderId::from_raw(5);
const UPL: FolderId = FolderId::from_raw(6);

#[derive(Debug, Deserialize, Serialize)]
struct Table {
    about: String,
    viewers: Vec<String>,
    rows: Vec<Row>,
    /// An artist's rows (SCENARIOS-NAMES NAMES.7, OQ-NAMES-4 (a)): asked of the artist's `decide()`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    artists: Vec<Row>,
    /// A label's rows (SCENARIOS-DC3 LBL.2, OQ-DC3-2 (b)): asked of the label's `decide()`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    labels: Vec<Row>,
    /// The track's, the playlist's and the crate's rows (SCENARIOS-DC1b RI1), with their own viewers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sheets: Option<Sheets>,
}

#[derive(Debug, Deserialize, Serialize)]
struct Sheets {
    about: String,
    viewers: Vec<String>,
    rows: Vec<Row>,
}

#[derive(Debug, Deserialize, Serialize)]
struct Row {
    state: String,
    action: String,
    answers: Vec<String>,
}

/// The accounts: root (an administrator), the reading key (an API key root made, scope Read), alice and bob (users with
/// "Request albums", "Download in apps" and "Upload music", their own music OWN-A and OWN-B), carol (none of them).
fn viewer(name: &str) -> Viewer {
    let user = May { request: true, offline: true, playlists: true, share: true };
    match name {
        "root" => Viewer::new("root", true, None, May::default(), None),
        "key" => Viewer::new("root", true, Some(Scope::Read), May::default(), None),
        // Home Assistant's: an administrator's control key (CHECK-DC1's ruling 2, HA-CONTRACT-0.18).
        "control" => Viewer::new("root", true, Some(Scope::Control), May::default(), None),
        // Another administrator, signed in (ruling 3: any administrator undoes shared data).
        "admin2" => Viewer::new("admin2", true, None, May::default(), None),
        "alice" => Viewer::new("alice", false, None, user, Some(OWN_A)),
        "bob" => Viewer::new("bob", false, None, user, Some(OWN_B)),
        // SCENARIOS-DC1b's carol: Download, Change playlists and Share playlists off too (and none of DC1's rights).
        "carol" => Viewer::new("carol", false, None, May::default(), None),
        // Share playlists off only.
        "dave" => Viewer::new("dave", false, None, May { share: false, ..user }, None),
        other => panic!("a viewer the table does not know: {other}"),
    }
}

fn main_lib(folder: FolderId) -> Target {
    Target { folder, library: Library::Main }
}

fn own_lib(folder: FolderId, owner: &str) -> Target {
    Target { folder, library: Library::Own(owner.to_string()) }
}

fn incoming_lib(folder: FolderId, fetcher: Fetcher, uploader: Option<&str>) -> Target {
    Target { folder, library: Library::Incoming { fetcher, uploader: uploader.map(str::to_string) } }
}

fn copy(target: Target, added: i64) -> RecordCopy {
    RecordCopy { folder: target.folder, library: target.library, added, converting: false, arrival: None }
}

fn waiting(target: Target, asked_by: &[&str]) -> RecordCopy {
    let arrival = ArrivalFacts { state: Arrival::Waiting, asked_by: asked_by.iter().map(|a| a.to_string()).collect(), by: None };
    RecordCopy { arrival: Some(arrival), ..copy(target, 300) }
}

/// A record of these whole copies for one viewer, its holding by the rules (every library counted, as the requests read it).
fn record(copies: Vec<RecordCopy>, plays: Option<usize>, v: &Viewer) -> Record {
    let facts: Vec<CopyFacts> =
        copies.iter().map(|c| CopyFacts { folder: c.folder.number(), library: c.library.clone(), present: 10, paired: 10, went: None }).collect();
    Record { holding: holding(&facts, Some(10), &v.account, &On::all()), copies, plays, preview: false, open_requests: Vec::new(), rights: Vec::new() }
}

/// Each state of the table, for one viewer.
fn fixture(state: &str, v: &Viewer) -> Record {
    let not_had = Record { copies: Vec::new(), plays: None, preview: false, holding: Holding::NotHad, open_requests: Vec::new(), rights: Vec::new() };
    match state {
        "not had, Bandcamp page P7" => Record { preview: true, ..not_had },
        "not had, alice's request open" => Record { open_requests: vec!["alice".to_string()], ..not_had },
        "had, MUSIC" => record(vec![copy(main_lib(MUSIC), 10)], Some(0), v),
        "had only in OWN-A, alice's first" => record(vec![copy(own_lib(OWN_A, "alice"), 10)], Some(0), v),
        "MUSIC's copy converting" => record(vec![RecordCopy { converting: true, ..copy(main_lib(MUSIC), 10) }], Some(0), v),
        // "Two Rooms": MUSIC holds an older MP3.
        "arrival in IN, asked by alice" => {
            record(vec![copy(main_lib(MUSIC), 10), waiting(incoming_lib(IN, Fetcher::Lidarr, None), &["alice"])], Some(0), v)
        }
        "arrival in IN2, asked by nobody" => record(vec![waiting(incoming_lib(IN2, Fetcher::Soulseek, None), &[])], None, v),
        "bob's upload in UPL, waiting" => record(vec![waiting(incoming_lib(UPL, Fetcher::Uploads, Some("bob")), &[])], None, v),
        other => panic!("a state the table does not know: {other}"),
    }
}

/// The arrival in IN after root's Add to MUSIC: its row's Undo.
fn kept_by_root(v: &Viewer) -> Record {
    let kept = ArrivalFacts { state: Arrival::Kept { into: MUSIC }, asked_by: vec!["alice".to_string()], by: Some("root".to_string()) };
    record(vec![copy(main_lib(MUSIC), 10), RecordCopy { arrival: Some(kept), ..copy(main_lib(MUSIC), 300) }], Some(0), v)
}

/// What each of the table's action cells asks, in its state.
fn actions(state: &str, action: &str) -> Vec<A> {
    match (state, action) {
        (_, "the preview's Play row") => vec![A::Play],
        // Play reads the record's tracks (a GET); the rest are queued or started on a player (a POST, never a reading key: ruling 1).
        (_, "Play") => vec![A::Play],
        (_, "Shuffle, Play next, Add to queue, Start radio") => vec![A::Shuffle, A::PlayNext, A::AddToQueue, A::StartRadio],
        (_, "Shuffle, Play next, Add to queue") => vec![A::Shuffle, A::PlayNext, A::AddToQueue],
        (_, "Want") => vec![A::Want],
        (_, "Requested") => vec![A::Requested],
        (_, "Favourite, Rating, Download\u{2026}, Sync, Delete, Edit") => {
            vec![A::Favourite, A::Rating, A::Download, A::Sync, A::Delete { copy: 0 }, A::Edit]
        }
        (_, "Share, Web search, Go to, View") => vec![A::Share, A::WebSearch, A::GoTo, A::View],
        (_, "Favourite, Rating") => vec![A::Favourite, A::Rating],
        (_, "Edit, Change cover, Missing tracks\u{2026}") => vec![A::Edit, A::ChangeCover, A::MissingTracks],
        (_, "Save to, Move to MORE, Replace in MUSIC") => vec![
            A::SaveTo { copy: 0, to: own_lib(OWN_B, "bob") },
            A::MoveTo { copy: 0, to: main_lib(MORE) },
            A::ReplaceIn { into: main_lib(MUSIC) },
        ],
        (_, "Move to IN, Move to IN2 (F34)") => vec![
            A::MoveTo { copy: 0, to: incoming_lib(IN, Fetcher::Lidarr, None) },
            A::MoveTo { copy: 0, to: incoming_lib(IN2, Fetcher::Soulseek, None) },
        ],
        (_, "Delete album") => vec![A::Delete { copy: 0 }],
        (_, "Download\u{2026}, Sync to this device") => vec![A::Download, A::Sync],
        (_, "Edit") => vec![A::Edit],
        (_, "Save to MUSIC") => vec![A::SaveTo { copy: 0, to: main_lib(MUSIC) }],
        (_, "Move, Replace, Delete of that copy") => {
            vec![A::MoveTo { copy: 0, to: main_lib(MORE) }, A::ReplaceIn { into: main_lib(MUSIC) }, A::Delete { copy: 0 }]
        }
        (_, "Cancel conversion") => vec![A::CancelConversion { copy: 0 }],
        (_, "Add to Your music (OWN-A, her default)") => vec![A::AddTo { copy: 1, to: own_lib(OWN_A, "alice") }],
        ("arrival in IN, asked by alice", "Add to MUSIC") => vec![A::AddTo { copy: 1, to: main_lib(MUSIC) }],
        ("arrival in IN, asked by alice", "Replace in MUSIC (better)") => vec![A::Replace { copy: 1, into: main_lib(MUSIC) }],
        ("arrival in IN, asked by alice", "Delete") => vec![A::DeleteArrival { copy: 1 }],
        (_, "Undo, after root's Add to MUSIC") => vec![A::Undo { copy: 1 }],
        (_, "Add to MUSIC") => vec![A::AddTo { copy: 0, to: main_lib(MUSIC) }],
        (_, "Delete") => vec![A::DeleteArrival { copy: 0 }],
        (_, "Add to (his default)") => vec![A::AddTo { copy: 0, to: own_lib(OWN_B, "bob") }],
        (_, "Replace in MUSIC (UP03.4)") => vec![A::Replace { copy: 0, into: main_lib(MUSIC) }],
        _ => panic!("an action the table names that this test does not know: {state} / {action}"),
    }
}

/// The table's words for an answer: "yes" Allow; "ask" AskFirst; "no: right" a 403; "no: state" a 409; "no" either;
/// "none" (and "none: hidden") not shown at all, a 404.
fn holds(answer: &str, d: Decision) -> bool {
    match answer {
        "yes" => d == Decision::Allow,
        "ask" => matches!(d, Decision::AskFirst(_)),
        "no: right" => matches!(d, Decision::Deny(Why::Right(_))),
        "no: state" => matches!(d, Decision::Deny(Why::State(_))),
        "no" => matches!(d, Decision::Deny(Why::Right(_) | Why::State(_))),
        "none" | "none: hidden" => d == Decision::Deny(Why::Hidden),
        other => panic!("an answer the table does not know: {other}"),
    }
}

/// CN1. Red first: no `decide` today; the rights are worked out in the page (`offersOf`, `mayEdit`, `copyPlaying`) and in
/// each handler apart (app/albums.rs:30-48, serve/copies.rs:185, api.rs:287-289).
#[test]
fn the_policy_table_is_the_spec() {
    let table: Table = serde_json::from_str(POLICY).unwrap();
    assert!(table.about.contains("CN1"));
    assert_eq!(table.viewers, ["root", "key", "control", "admin2", "alice", "bob", "carol"]);
    let states: BTreeSet<&str> = table.rows.iter().map(|r| r.state.as_str()).collect();
    assert_eq!((states.len(), table.rows.len()), (8, 30), "every state and row of CN1's table, the Play row split by ruling 1, the preview's queue row (0.19.7)");
    for row in &table.rows {
        assert_eq!(row.answers.len(), table.viewers.len(), "{row:?}");
        for (name, answer) in table.viewers.iter().zip(&row.answers) {
            // "—": no row for that viewer.
            if answer == "\u{2014}" {
                continue;
            }
            let v = viewer(name);
            let record = if row.action.starts_with("Undo") { kept_by_root(&v) } else { fixture(&row.state, &v) };
            for action in actions(&row.state, &row.action) {
                let d = decide(&v, &action, &record);
                assert!(holds(answer, d), "{} / {action:?} for {name}: the table says {answer}, decide gives {d:?}", row.state);
                // Never a reason without words.
                if let Decision::Deny(why) = d {
                    assert!(!why.words().is_empty(), "{why:?}");
                    assert!([403, 404, 409].contains(&why.status()));
                }
            }
        }
    }
}

/// SCENARIOS-NAMES NAMES.7 (OQ-NAMES-4 (a)): renaming an artist, and its Reset, are an administrator's, any artist, wherever its
/// records lie (alice's own music's `ar-251` included); a key reads only; a Reset with no name set by hand has nothing to let go.
/// The table is the spec, as CN1's. Red first: no artist `decide()` (every right allowed).
#[test]
fn renaming_an_artist_is_for_administrators() {
    use cratarr_domain::artist::{Action, decide};
    let table: Table = serde_json::from_str(POLICY).unwrap();
    assert_eq!(table.artists.len(), 4, "NAMES.7's rows");
    for row in &table.artists {
        let hand = row.state.contains("set by hand");
        for (name, answer) in table.viewers.iter().zip(&row.answers) {
            let v = viewer(name);
            for action in row.action.split(", ") {
                let action = match action {
                    "Rename" => Action::Rename,
                    "Reset" => Action::Reset,
                    other => panic!("an artist action the table does not know: {other}"),
                };
                let d = decide(&v, action, hand);
                assert!(holds(answer, d), "{} / {action:?} for {name}: the table says {answer}, decide gives {d:?}", row.state);
                if let Decision::Deny(Why::Right(words)) = d {
                    assert_eq!(words, cratarr_domain::artist::said::RENAME, "NAMES.7's words, for every viewer refused");
                }
            }
        }
    }
}

/// SCENARIOS-DC3 LBL.2 (OQ-DC3-2 (b), the owner): the label's sheet is decided by the server, each row where `decide()` allows it,
/// the policy table's `labels` rows its spec: Play for anyone a track plays for; Shuffle and Add to queue for all but the reading key;
/// Add to playlist for "Change playlists"; Share, Web search and Go to label for anyone, Go to only where the sheet is opened from
/// elsewhere; Favourite for a signed-in account, its own, never a key. Never the page deciding a right; a heart offered to the reading
/// key. Red first: no label `decide()` (every right allowed).
#[test]
fn the_label_sheet_is_decided_by_the_server() {
    use cratarr_domain::label::{Action, decide};
    let table: Table = serde_json::from_str(POLICY).unwrap();
    assert_eq!(table.labels.len(), 8, "LBL.2's rows, LBL.7's Out and Take back, MATCH.8 (e)'s join");
    for row in &table.labels {
        let elsewhere = !row.state.contains("own page");
        for (name, answer) in table.viewers.iter().zip(&row.answers) {
            let v = viewer(name);
            for action in row.action.split(", ") {
                let action = match action {
                    "Play" => Action::Play,
                    "Shuffle" => Action::Shuffle,
                    "Add to queue" => Action::AddToQueue,
                    "Start radio" => Action::StartRadio,
                    "Add to playlist" => Action::AddToPlaylist,
                    "Share" => Action::Share,
                    "Web search" => Action::WebSearch,
                    "Go to label" => Action::GoTo,
                    "Favourite" => Action::Favourite,
                    "Out everywhere" => Action::Out,
                    "Take back" => Action::TakeBack,
                    "Join with…" => Action::Join,
                    other => panic!("a label action the table does not know: {other}"),
                };
                let d = decide(&v, action, elsewhere);
                assert!(holds(answer, d), "{} / {action:?} for {name}: the table says {answer}, decide gives {d:?}", row.state);
            }
        }
    }
}

/// The label sheet under the ruling (C) (2026-11-25; DC1b.1's T-DC1b-10): a key that controls acts as its user, so
/// over every row of the label table each account's control key gets what the account gets signed in, the control column (root's
/// control key) reads as root's, and Add to playlist is refused by "Change playlists" in the right's one refusal words
/// (`can::said::PLAYLISTS`). Red first: the label sheet refused a control key Add to playlist and Favourite
/// (`v.scope != Scope::Full`), in words of its own without the right's period. The rows TP12 and TP13 brought (batch 5) are asked
/// too: Start radio, Out everywhere and Take back as the account gets them; the join (MATCH.8 (e)) is the administrators' fenced
/// work, which the ruling keeps for a sign-in or a full key, so there each control key is refused and its account's answer stands.
#[test]
fn a_control_key_gets_the_label_sheet_its_account_gets() {
    use cratarr_domain::label::{Action, decide};
    let label_action = |name: &str| match name {
        "Play" => Action::Play,
        "Shuffle" => Action::Shuffle,
        "Add to queue" => Action::AddToQueue,
        "Add to playlist" => Action::AddToPlaylist,
        "Share" => Action::Share,
        "Web search" => Action::WebSearch,
        "Go to label" => Action::GoTo,
        "Favourite" => Action::Favourite,
        "Start radio" => Action::StartRadio,
        "Out everywhere" => Action::Out,
        "Take back" => Action::TakeBack,
        "Join with…" => Action::Join,
        other => panic!("a label action the table does not know: {other}"),
    };
    let table: Table = serde_json::from_str(POLICY).unwrap();
    let at = |name: &str| table.viewers.iter().position(|v| v == name).unwrap();
    let mut asked = 0;
    for row in &table.labels {
        let elsewhere = !row.state.contains("own page");
        if row.action == "Join with…" {
            // The administrators' fenced work: a sign-in or a full key, never a control key, whoever's.
            assert_eq!(row.answers[at("control")], "no: right", "{} / {}: root's control key is refused", row.state, row.action);
            for name in ["root", "admin2", "alice", "bob", "carol"] {
                assert_eq!(decide(&by_key(name), Action::Join, elsewhere), Decision::Deny(Why::Right(cratarr_domain::label::said::JOIN)), "{name}'s control key joins no label");
            }
            continue;
        }
        assert_eq!(row.answers[at("control")], row.answers[at("root")], "{} / {}: root's control key answers as root", row.state, row.action);
        for action in row.action.split(", ").map(label_action) {
            for name in ["root", "admin2", "alice", "bob", "carol"] {
                let (signed_in, app) = (viewer(name), by_key(name));
                let (theirs, its) = (decide(&signed_in, action, elsewhere), decide(&app, action, elsewhere));
                assert_eq!(its, theirs, "{} / {action:?}: {name}'s control key gets what {name} gets", row.state);
                if action == Action::AddToPlaylist && matches!(theirs, Decision::Deny(Why::Right(_))) {
                    assert_eq!(theirs, Decision::Deny(Why::Right(cratarr_domain::can::said::PLAYLISTS)), "{name}: the right's one refusal words");
                }
                asked += 1;
            }
        }
    }
    assert!(asked >= 40, "{asked}");
}

/// LBL.2 (DC3b.2), ENT.6's sheet: the label's sheet offers what `decide()` answers, every row of the policy table's `labels` for
/// every viewer: Play, Shuffle, Add to queue and Start radio (`Within::Label`), Add to playlist, Favourite, and Out everywhere or,
/// where the label is out already, Take back; each with its words from the one table and its address on the server. Ruling (C): a
/// control key acts as its account. Red first: no Start radio, Out everywhere or Take back on the sheet.
#[test]
fn a_labels_sheet_offers_what_decide_answers() {
    use cratarr_domain::label::{Action, actions, decide};
    let table: Table = serde_json::from_str(POLICY).unwrap();
    let rows = [
        (Action::Play, "play"),
        (Action::Shuffle, "shuffle"),
        (Action::AddToQueue, "add_to_queue"),
        (Action::StartRadio, "start_radio"),
        (Action::AddToPlaylist, "add_to_playlist"),
        (Action::Favourite, "favourite"),
    ];
    for name in &table.viewers {
        let v = viewer(name);
        for out in [false, true] {
            let mut want: Vec<&str> = rows.iter().filter(|(a, _)| decide(&v, *a, true) == Decision::Allow).map(|(_, n)| *n).collect();
            let (put, entry) = if out { (Action::TakeBack, "take_back") } else { (Action::Out, "out_everywhere") };
            if decide(&v, put, true) == Decision::Allow {
                want.push(entry);
            }
            let got = actions(&v, "la-301", true, false, out);
            assert_eq!(got.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), want, "{name}, out {out}: the sheet offers what decide() answers");
            for a in &got {
                let e = cratarr_domain::words::entry(&a.name);
                assert_eq!((a.title.as_str(), a.icon.as_str(), a.group), (e.title, e.icon, e.group), "{name}: {}'s words are the one table's", a.name);
            }
            let at = |n: &str| got.iter().find(|a| a.name == n).map(|a| (format!("{:?}", a.method), a.href.clone()));
            if !out && decide(&v, Action::Out, true) == Decision::Allow {
                assert_eq!(at("out_everywhere"), Some(("Put".into(), "/api/me/excluded-labels/la-301".into())), "{name}: Out everywhere by the label's id");
            }
            if out && decide(&v, Action::TakeBack, true) == Decision::Allow {
                assert_eq!(at("take_back"), Some(("Delete".into(), "/api/me/excluded-labels/la-301".into())), "{name}: Take back by the label's id");
            }
            if let Some(radio) = got.iter().find(|a| a.name == "start_radio") {
                assert_eq!((format!("{:?}", radio.method), radio.href.as_str()), ("Post".into(), "/api/radio/next"), "{name}: Start radio is the radio's");
                let what = radio.fields.as_ref().and_then(|f| f.what.as_ref()).map(|w| (w.kind.as_str(), w.source.as_str(), w.id.as_str()));
                assert_eq!(what, Some(("label", "cratarr", "la-301")), "{name}: a radio within the label (Within::Label)");
            }
        }
    }
}

/// TY4: the policy table as shared JSON, in its written form, for the page's tests to read (shared/policy.json; shared/words.json is
/// 0097's). Red first: the table sat beside the crate (crates/domain/tests/policy.json), where no page test reads it.
#[test]
fn the_tables_are_written_and_current() {
    let table: Table = serde_json::from_str(POLICY).unwrap();
    let written = serde_json::to_string_pretty(&table).unwrap() + "\n";
    assert_eq!(POLICY.replace('\r', ""), written, "shared/policy.json is not in its written form");
    let beside = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/policy.json");
    assert!(!beside.exists(), "one copy of a table: none beside the crate");
}

/// CN1's Never: an action on an upload offered to anyone the upload is hidden from.
#[test]
fn no_action_on_an_upload_reaches_whom_it_is_hidden_from() {
    for name in ["alice", "carol"] {
        let v = viewer(name);
        let upload = fixture("bob's upload in UPL, waiting", &v);
        let on_it = [
            A::AddTo { copy: 0, to: own_lib(OWN_A, "alice") },
            A::AddTo { copy: 0, to: main_lib(MUSIC) },
            A::Replace { copy: 0, into: main_lib(MUSIC) },
            A::DeleteArrival { copy: 0 },
            A::Delete { copy: 0 },
            A::PlayFrom { copy: 0 },
            A::SaveTo { copy: 0, to: main_lib(MUSIC) },
            A::MoveTo { copy: 0, to: main_lib(MORE) },
            A::CancelConversion { copy: 0 },
            A::Undo { copy: 0 },
        ];
        for action in on_it {
            assert_eq!(decide(&v, &action, &upload), Decision::Deny(Why::Hidden), "{action:?} for {name}");
            assert!(!can(&v, &action, &upload));
        }
        assert_eq!(Why::Hidden.status(), 404);
        // Her holding of it: not had, as if it were not there (HD6).
        assert_eq!(upload.holding, Holding::NotHad);
    }
}

/// A table the server's code holds, kept in shared/ in its written form for the page's tests (TY4): written where it differs, and
/// then the test fails until the written file is committed, so a table changed in code and not written again fails.
fn written(file: &str, table: &impl Serialize) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../shared").join(file);
    let json = serde_json::to_string_pretty(table).unwrap() + "\n";
    let kept = std::fs::read_to_string(&path).unwrap_or_default().replace('\r', "");
    if kept != json {
        std::fs::write(&path, &json).unwrap();
        panic!("shared/{file} was not the table's written form: written now, commit it");
    }
}

/// CRED.1 (T-CRED-1, T-CRED-7): the one roles table as shared JSON in its written form, for the page's and the device's tests: the
/// roles in the one order with their shown words, each source's word and the role it is, MusicBrainz's qualifiers and the
/// instruments a performer's detail names. Red first: no table.
#[test]
fn the_roles_table_is_written_and_current() {
    use cratarr_domain::credits::{INSTRUMENTS, QUALIFIERS, ROLES, TABLE};
    #[derive(Serialize)]
    struct Role {
        role: &'static str,
        word: &'static str,
    }
    #[derive(Serialize)]
    struct Said {
        source: &'static str,
        word: &'static str,
        role: &'static str,
    }
    #[derive(Serialize)]
    struct Roles {
        about: &'static str,
        roles: Vec<Role>,
        words: Vec<Said>,
        qualifiers: Vec<&'static str>,
        instruments: Vec<&'static str>,
    }
    written(
        "roles.json",
        &Roles {
            about: "The one roles table (SCENARIOS-CRED CRED.1, T-CRED-1, T-CRED-7), written by cratarr-domain's tests: the roles in the one order with their shown words; each source's word (the files' tag names, MusicBrainz's relationship types, Discogs' role strings, lower case) and the role it is; MusicBrainz's attributes that qualify and are never an instrument; the instruments a performer's detail names. A word no row names is a role of its own word, after these.",
            roles: ROLES.iter().map(|(role, word)| Role { role, word }).collect(),
            words: TABLE.iter().map(|(source, word, role)| Said { source, word, role }).collect(),
            qualifiers: QUALIFIERS.to_vec(),
            instruments: INSTRUMENTS.to_vec(),
        },
    );
}

/// SD1 for the requests' and Soulseek's words (DOMAIN-CORE C.6): the one wording table, as shared JSON in its written form.
#[test]
fn the_request_words_table_is_written_and_current() {
    #[derive(Serialize)]
    struct Words {
        about: &'static str,
        words: Vec<(&'static str, &'static str)>,
    }
    written(
        "request-states.json",
        &Words {
            about: "What a request and a Soulseek item say, by their standing (SCENARIOS-DC2 SD1; DOMAIN-CORE C.5, C.6), written by cratarr-domain's tests: each standing's words with their blanks; a time beside them is the page's to say.",
            words: cratarr_domain::wording::WORDS.to_vec(),
        },
    );
}

/// RS1: the when-table is data, read whole. The sections' one order, and a row a place: its context, the section right after the
/// head, its library set, whether View is offered. shared/when.json, for the page's check that each opener sends its `from`.
/// Red first: no when-table on the server (each sheet's own order, PlaylistView's and AlbumMenu's).
#[test]
fn the_when_table_is_read_whole() {
    use cratarr_domain::when::{Context, Libraries, ORDER, Section, WHEN};
    #[derive(Serialize)]
    struct Table {
        about: &'static str,
        order: Vec<Section>,
        places: Vec<cratarr_domain::when::When>,
    }
    let about = "The record sheet's when-table (SCENARIOS-DC1 RS1; decision 0104 point 6), written by cratarr-domain's tests: the sections' one order, and per place (its `from`) only what it adds: its context, the section right after the head, the libraries it counts, and whether View is offered.";
    assert_eq!(ORDER[0], Section::Head);
    assert_eq!(ORDER.len(), 13);
    let row = |from: &str| WHEN.iter().find(|w| w.from == from).unwrap();
    assert_eq!((row("crate").first, row("crate").context, row("crate").libraries), (Section::Context, Some(Context::Crate), Libraries::Crate));
    assert_eq!((row("incoming").first, row("problem").first, row("downloads").first), (Section::Arrival, Section::Health, Section::Device));
    assert_eq!(row("library").libraries, Libraries::Switch);
    assert!(!row("page").view);
    written("when.json", &Table { about, order: ORDER.to_vec(), places: WHEN.to_vec() });
}

/// TY4 for the record's words (RS2, RS23): the states' words and the entries, as shared JSON in their written form.
#[test]
fn the_words_tables_are_written_and_current() {
    use cratarr_domain::words::{ENTRIES, Entry, STATES, StateWords};
    #[derive(Serialize)]
    struct States {
        about: &'static str,
        states: Vec<StateWords>,
    }
    #[derive(Serialize)]
    struct Entries {
        about: &'static str,
        entries: Vec<Entry>,
    }
    written(
        "record-states.json",
        &States {
            about: "What each state of a record says (SCENARIOS-DC1 RS2), written by cratarr-domain's tests: its words with their blanks; a time beside them is the page's to say.",
            states: STATES.to_vec(),
        },
    );
    written(
        "entries.json",
        &Entries {
            about: "The record sheet's entries (SCENARIOS-DC1 RS23), written by cratarr-domain's tests: each one's name in the answers, its title with its blank ({type}, {name}, {library}), its icon and its group, in the menu's order.",
            entries: ENTRIES.to_vec(),
        },
    );
}

// SCENARIOS-DC1b RI1 and RI5: the playlist's, the crate's and the track's rights, their rows in shared/policy.json's `sheets`.

use cratarr_domain::can::subjects::{
    CrateAction as CA, CrateFacts, CrateKind, Door, InList, PlaylistAction as PA, PlaylistFacts, TrackAction as TA, TrackFacts, WordKind, crate_offers,
    decide_crate, decide_playlist, decide_track, playlist_offers, track_offers,
};

/// A subject of the sheets' rows, as one viewer sees it.
#[derive(Debug, Clone)]
enum Subject {
    Playlist(PlaylistFacts),
    Crate(CrateFacts),
    Track(TrackFacts),
}

#[derive(Debug, Clone, Copy)]
enum Act {
    P(PA),
    C(CA),
    T(TA),
}

fn sheet_decide(v: &Viewer, s: &Subject, a: Act) -> Decision {
    match (s, a) {
        (Subject::Playlist(p), Act::P(a)) => decide_playlist(v, a, p),
        (Subject::Crate(c), Act::C(a)) => decide_crate(v, a, c),
        (Subject::Track(t), Act::T(a)) => decide_track(v, a, t),
        other => panic!("an action of another kind: {other:?}"),
    }
}

/// A record with one copy, for a word crate's chip: in MUSIC (`al-42`), or only in alice's own music (`al-9`).
fn chip_record(v: &Viewer, own: bool) -> Record {
    let c = if own { copy(own_lib(OWN_A, "alice"), 10) } else { copy(main_lib(MUSIC), 10) };
    record(vec![c], Some(0), v)
}

/// The subjects a row's state names, for one viewer: whose playlist or crate is the viewer's by the account.
fn sheet_subjects(state: &str, action: &str, v: &Viewer) -> Vec<Subject> {
    let is = |who: &str| v.account == who;
    let playlist = |owner: &str, shared: bool| Subject::Playlist(PlaylistFacts { mine: is(owner), shared, gone: false });
    let fixed = |kind: CrateKind| Subject::Crate(CrateFacts::of(kind, true));
    let word_from = |own: bool| Subject::Crate(CrateFacts { from: Some(chip_record(v, own)), ..CrateFacts::of(CrateKind::Word(WordKind::Genre), true) });
    match state {
        "alice's \"Drive\", shared" => vec![playlist("alice", true)],
        "alice's \"Late\", not shared" => vec![playlist("alice", false)],
        "root's \"Evening\", not shared" => vec![playlist("root", false)],
        "carol's \"Old\"" => vec![playlist("carol", false)],
        "dave's \"Run\"" => vec![playlist("dave", false)],
        "dave's \"Walk\", shared" => vec![playlist("dave", true)],
        "`tr-423`, opened from Drive" => vec![Subject::Track(TrackFacts { has_track: true, missing: false, in_list: Some(InList::Playlist { mine: is("alice") }) })],
        "Drive's unresolved line" => vec![Subject::Track(TrackFacts { has_track: false, missing: false, in_list: Some(InList::Playlist { mine: is("alice") }) })],
        "alice's crate \"Dub\"" => vec![Subject::Crate(CrateFacts::of(CrateKind::Own, is("alice")))],
        "carol's crate \"Old Dub\"" => vec![Subject::Crate(CrateFacts::of(CrateKind::Own, is("carol")))],
        "`unlisted`, `home:new`, `like:al-42`" if action.starts_with("Save as playlist") => vec![fixed(CrateKind::Permanent), fixed(CrateKind::Home)],
        "`unlisted`, `home:new`, `like:al-42`" => vec![fixed(CrateKind::Permanent), fixed(CrateKind::Home), fixed(CrateKind::Like)],
        "`like:al-42`" => vec![fixed(CrateKind::Like)],
        "`genre:Electronic` (a genre crate is a crate)" => vec![fixed(CrateKind::Word(WordKind::Genre))],
        "`style:Dub`" => vec![fixed(CrateKind::Word(WordKind::Style))],
        "`genre:Electronic` from `al-42`'s chip (MUSIC)" => vec![word_from(false)],
        "`genre:Electronic` from `al-9`'s chip (only in OWN-A)" => vec![word_from(true)],
        other => panic!("a state the sheets' table does not know: {other}"),
    }
}

/// The actions a row's cell names, in its order.
fn sheet_actions(action: &str) -> Vec<Act> {
    use Act::{C, P, T};
    match action {
        "Play, Shuffle, Start radio" => vec![P(PA::Play), P(PA::Shuffle), P(PA::StartRadio), C(CA::Play), C(CA::Shuffle), C(CA::StartRadio)],
        "View, Info, Share (its link)" => vec![P(PA::View), P(PA::Info), P(PA::Share)],
        "Favourite, Pin" => vec![P(PA::Favourite), P(PA::Pin)],
        "Copy to my playlists" => vec![P(PA::CopyToMine)],
        "Rename, Spoken as\u{2026}, Edit, Repair\u{2026}" => vec![P(PA::Rename), P(PA::SpokenAs), P(PA::Edit), P(PA::Repair)],
        "Delete playlist" => vec![P(PA::Delete)],
        "Shared with other users (to off)" => vec![P(PA::SharedWithUsers { on: false })],
        "Shared with other users (to on)" => vec![P(PA::SharedWithUsers { on: true })],
        "Download\u{2026}, Sync to this device" => vec![P(PA::Download), P(PA::Sync)],
        "Sync\u{2026} (media servers)" | "Sync\u{2026}" => vec![P(PA::SyncLinks)],
        "Play, View, Favourite, Pin" => vec![P(PA::Play), P(PA::View), P(PA::Favourite), P(PA::Pin)],
        "Rename, Spoken as\u{2026}, Edit, Repair\u{2026}, Delete playlist" => vec![P(PA::Rename), P(PA::SpokenAs), P(PA::Edit), P(PA::Repair), P(PA::Delete)],
        "Download\u{2026}, Sync to this device; Shared with other users (to on)" => vec![P(PA::Download), P(PA::Sync), P(PA::SharedWithUsers { on: true })],
        "Rename, Edit, Delete playlist" => vec![P(PA::Rename), P(PA::Edit), P(PA::Delete)],
        "Play next, Add to queue, Start radio" => vec![T(TA::PlayNext), T(TA::AddToQueue), T(TA::StartRadio)],
        "Go to \u{2026}, Sounds like this, Other versions, Share, Info, Web search, Genius search" => {
            vec![T(TA::GoTo), T(TA::SoundsLike), T(TA::OtherVersions), T(TA::Share), T(TA::Info), T(TA::WebSearch), T(TA::GeniusSearch)]
        }
        "Favourite; Exclude this track everywhere; Exclude Glass Harbour everywhere" => vec![T(TA::Favourite), T(TA::ExcludeEverywhere), T(TA::ExcludeArtistEverywhere)],
        "Add to playlist" => vec![T(TA::AddToPlaylist)],
        "Download\u{2026}" => vec![T(TA::Download)],
        "Remove from Drive" => vec![T(TA::RemoveFromList)],
        "Edit (its words), Find a better copy\u{2026}" => vec![T(TA::Edit), T(TA::FindBetterCopy)],
        "Play next, Add to queue, Favourite, Add to playlist, Download\u{2026}" => {
            vec![T(TA::PlayNext), T(TA::AddToQueue), T(TA::Favourite), T(TA::AddToPlaylist), T(TA::Download)]
        }
        "Play, Shuffle, Start radio, View, Share, Edit, Delete crate, Save as playlist, Download\u{2026}, Sync" => vec![
            C(CA::Play),
            C(CA::Shuffle),
            C(CA::StartRadio),
            C(CA::View),
            C(CA::Share),
            C(CA::Edit),
            C(CA::Delete),
            C(CA::SaveAsPlaylist),
            C(CA::Download),
            C(CA::Sync),
        ],
        "Play, View, Edit, Delete crate" => vec![C(CA::Play), C(CA::View), C(CA::Edit), C(CA::Delete)],
        "Save as playlist; Download\u{2026}, Sync" => vec![C(CA::SaveAsPlaylist), C(CA::Download), C(CA::Sync)],
        "View, Share" => vec![C(CA::View), C(CA::Share)],
        "Not in this crate, Exclude from it (each account's own lists)" => vec![C(CA::NotInCrate), C(CA::ExcludeFromCrate)],
        "Save as playlist (`unlisted`, `home:new`)" => vec![C(CA::SaveAsPlaylist)],
        "Download\u{2026}, Sync" => vec![C(CA::Download), C(CA::Sync)],
        "Edit, Delete crate" => vec![C(CA::Edit), C(CA::Delete)],
        "Its picture (each account's own picture of it, T-DC1b-31)" => vec![C(CA::Picture)],
        "Start a crate from it" => vec![C(CA::StartCrate)],
        "Save as playlist (a like crate starts a crate instead, as today: CM:205-206)" => vec![C(CA::SaveAsPlaylist)],
        "Grab a crate; Save as playlist; Sync" => vec![C(CA::GrabCrate), C(CA::SaveAsPlaylist), C(CA::Sync)],
        "Rename everywhere, Merge into\u{2026}" => vec![C(CA::RenameWord), C(CA::MergeWord)],
        "Remove from this record" => vec![C(CA::RemoveFromRecord)],
        other => panic!("an action the sheets' table does not know: {other}"),
    }
}

/// An answer of the sheets' table: as CN1's, "hidden" a 404, "(a POST)" a note.
fn sheet_holds(answer: &str, d: Decision) -> bool {
    match answer.split(" (").next().unwrap_or(answer) {
        "hidden" => d == Decision::Deny(Why::Hidden),
        other => holds(other, d),
    }
}

/// The subject kind's actions, every one: what a hidden subject refuses whole.
fn every_action(s: &Subject) -> Vec<Act> {
    match s {
        Subject::Playlist(_) => PA::ALL.into_iter().filter(|a| *a != PA::Make).map(Act::P).collect(),
        Subject::Crate(_) => CA::ALL.into_iter().map(Act::C).collect(),
        Subject::Track(_) => TA::ALL.into_iter().map(Act::T).collect(),
    }
}

fn applies(s: &Subject, a: Act) -> bool {
    matches!((s, a), (Subject::Playlist(_), Act::P(_)) | (Subject::Crate(_), Act::C(_)) | (Subject::Track(_), Act::T(_)))
}

/// RI1. Red first: no rows for these kinds (the record's `decide` alone; the page decides the sheets' entries, TM's `{#if}`s,
/// PM's, CM's), and `decide` for them unruled.
#[test]
fn the_policy_table_holds_tracks_playlists_and_crates() {
    let table: Table = serde_json::from_str(POLICY).unwrap();
    let sheets = table.sheets.expect("RI1's rows in shared/policy.json");
    assert!(sheets.about.contains("RI1"));
    assert_eq!(sheets.viewers, ["root", "key", "alice", "bob", "carol", "dave"]);
    assert_eq!(sheets.rows.len(), 42, "every row of RI1's table");
    let drive: Vec<&Row> = sheets.rows.iter().filter(|r| r.state == "alice's \"Drive\", shared").collect();
    for row in &sheets.rows {
        // Never: Adjust BPM anywhere in the table.
        assert!(!row.action.contains("BPM"), "{row:?}");
        assert_eq!(row.answers.len(), sheets.viewers.len(), "{row:?}");
        for (at, (name, answer)) in sheets.viewers.iter().zip(&row.answers).enumerate() {
            let v = viewer(name);
            let subjects = sheet_subjects(&row.state, &row.action, &v);
            // "as Drive's": alice's own Late answers as her Drive does, row by row.
            if answer == "as Drive's" {
                for d in &drive {
                    for a in sheet_actions(&d.action).into_iter().filter(|a| applies(&subjects[0], *a)) {
                        let got = sheet_decide(&v, &subjects[0], a);
                        assert!(sheet_holds(&d.answers[at], got), "Late / {a:?} for {name}: as Drive's, {}; decide gives {got:?}", d.answers[at]);
                    }
                }
                continue;
            }
            for s in &subjects {
                let acts: Vec<Act> =
                    if row.action == "every action" { every_action(s) } else { sheet_actions(&row.action).into_iter().filter(|a| applies(s, *a)).collect() };
                assert!(!acts.is_empty(), "{row:?}");
                let parts: Vec<&str> = answer.split("; ").collect();
                assert!(parts.len() == 1 || parts.len() == acts.len(), "{row:?}");
                for (i, a) in acts.iter().enumerate() {
                    let said = if parts.len() > 1 { parts[i] } else { parts[0] };
                    let got = sheet_decide(&v, s, *a);
                    assert!(sheet_holds(said, got), "{} / {a:?} for {name}: the table says {said}, decide gives {got:?}", row.state);
                    // Never a refusal without words.
                    if let Decision::Deny(why) = got {
                        assert!(!why.words().is_empty(), "{why:?}");
                        assert!([403, 404, 409].contains(&why.status()));
                    }
                }
                // Never: another account's unshared playlist or own crate answered as anything but not there, whatever is asked.
                if answer == "hidden" {
                    for a in every_action(s) {
                        assert_eq!(sheet_decide(&v, s, a), Decision::Deny(Why::Hidden), "{} / {a:?} for {name}", row.state);
                    }
                }
            }
        }
    }
    // Never a row the compiler lets pass unmatched: each kind's `decide` matches its actions whole, no catch-all arm.
    let source = cratarr_test_utils::code::production(include_str!("../src/can/subjects.rs"));
    for f in ["pub fn decide_playlist(", "pub fn decide_crate(", "pub fn decide_track("] {
        let body = &source[source.find(f).unwrap()..];
        let body = &body[..body.find("\n}\n").unwrap()];
        assert!(!body.contains("_ =>"), "{f} has a catch-all arm");
    }
    assert!(!source.contains("Bpm") && !source.contains("BPM"), "no Adjust BPM");
}

/// RI5's domain half (T-DC1b-34): a reading key is offered only what reads, never a POST, Play included; what a sheet offers is
/// `decide`'s, so its route never refuses what it was offered. Red first: unruled, the key is offered Play.
#[test]
fn a_reading_key_is_offered_no_change() {
    let key = viewer("key");
    let drive = PlaylistFacts { mine: false, shared: true, gone: false };
    let evening = PlaylistFacts { mine: true, shared: false, gone: false };
    for p in [drive, evening] {
        let offered = playlist_offers(&key, &p);
        assert!(offered.iter().all(|a| a.door() == Door::Read), "{p:?}: {offered:?}");
        assert_eq!(offered, [PA::View, PA::Info, PA::Share], "{p:?}");
    }
    let tr = TrackFacts { has_track: true, missing: false, in_list: Some(InList::Playlist { mine: false }) };
    let offered = track_offers(&key, &tr);
    assert!(offered.iter().all(|a| a.door() == Door::Read), "{offered:?}");
    for never in [TA::PlayNext, TA::AddToQueue, TA::StartRadio] {
        assert!(!offered.contains(&never), "{never:?}");
    }
    for read in [TA::GoTo, TA::Share, TA::Info, TA::WebSearch, TA::GeniusSearch] {
        assert!(offered.contains(&read), "{read:?}");
    }
    for kind in [CrateKind::Permanent, CrateKind::Home, CrateKind::Like, CrateKind::Word(WordKind::Genre)] {
        let offered = crate_offers(&key, &CrateFacts::of(kind, true));
        assert!(offered.iter().all(|a| a.door() == Door::Read), "{kind:?}: {offered:?}");
        assert!(offered.contains(&CA::View) && !offered.contains(&CA::Play), "{kind:?}");
    }
    // Never an action offered that its decide refuses.
    for name in ["root", "alice", "bob", "carol", "dave"] {
        let v = viewer(name);
        for a in playlist_offers(&v, &drive) {
            assert!(!matches!(decide_playlist(&v, a, &drive), Decision::Deny(_)), "{name}: {a:?}");
        }
    }
}

/// T-DC1b-10 beside RI1 and RI2: a key that controls acts as its account. An OpenSubsonic app asks as its account with a control
/// scope (api/serve/routes.rs: "An app controls"), as Home Assistant's key does (the pin home_assistant_still_reads_every_field_it_uses
/// makes a playlist with an administrator's): each changes its account's own playlists by "Change playlists", as OpenSubsonic's
/// createPlaylist, updatePlaylist and deletePlaylist always did (OpenSubsonic's reading of the same right); without the right it
/// changes none, in the right's words; a reading key changes none (RI1's key column, RI5). Red first: RI1's green asked a sign-in or
/// a full key of every change, so every app's was refused "This key can't change anything."
#[test]
fn a_control_key_changes_playlists_by_the_right() {
    const PLAYLISTS: &str = "Changing playlists is not on for this account.";
    const KEY: &str = "This key can't change anything.";
    let own = PlaylistFacts { mine: true, shared: false, gone: false };
    let theirs = PlaylistFacts { mine: false, shared: true, gone: false };
    let line = TrackFacts { has_track: true, missing: false, in_list: Some(InList::Playlist { mine: true }) };
    for v in [viewer("control"), by_key("alice")] {
        for a in [PA::Make, PA::Edit, PA::Rename, PA::SpokenAs, PA::Repair] {
            assert_eq!(decide_playlist(&v, a, &own), Decision::Allow, "{a:?} by {v:?}");
        }
        assert!(matches!(decide_playlist(&v, PA::Delete, &own), Decision::AskFirst(_)), "Delete by {v:?}");
        assert_eq!(decide_playlist(&v, PA::CopyToMine, &theirs), Decision::Allow, "Copy by {v:?}");
        assert_eq!(decide_track(&v, TA::AddToPlaylist, &line), Decision::Allow, "Add to playlist by {v:?}");
        assert_eq!(decide_track(&v, TA::RemoveFromList, &line), Decision::Allow, "Remove from it by {v:?}");
        assert_eq!(decide_crate(&v, CA::SaveAsPlaylist, &CrateFacts::of(CrateKind::Permanent, true)), Decision::Allow, "Save as playlist by {v:?}");
    }
    for a in [PA::Make, PA::Edit, PA::Rename, PA::Delete] {
        assert_eq!(decide_playlist(&by_key("carol"), a, &own), Decision::Deny(Why::Right(PLAYLISTS)), "{a:?} by carol's app");
        assert_eq!(decide_playlist(&viewer("key"), a, &own), Decision::Deny(Why::Right(KEY)), "{a:?} by a reading key");
    }
}

/// `name`'s account by a key that controls (an OpenSubsonic app, Home Assistant's key): `viewer`'s, its scope Control.
fn by_key(name: &str) -> Viewer {
    let v = viewer(name);
    Viewer::new(&v.account, v.role.administers(), Some(Scope::Control), v.may, v.own)
}

/// The rule whole, over RI1's table: for every state, every account and every action of its kind, the account's control key gets
/// what the account gets signed in (a key that controls acts as its user: no refusal RI1 added outside the reading key's column),
/// but the administrators' own work behind their fence (a playlist's media servers' links, a word renamed, merged or removed
/// everywhere, a track's words, Find a better copy) and a record's Edit (Remove from this record), which take a sign-in or a full
/// key: there a control key is refused "This key can't change anything." after the same states and hiding.
#[test]
fn a_control_key_gets_what_its_account_gets() {
    let fenced = |a: Act| {
        matches!(
            a,
            Act::P(PA::SyncLinks) | Act::C(CA::RenameWord | CA::MergeWord | CA::RemoveWord | CA::RemoveFromRecord) | Act::T(TA::Edit | TA::FindBetterCopy)
        )
    };
    let table: Table = serde_json::from_str(POLICY).unwrap();
    let sheets = table.sheets.expect("RI1's rows in shared/policy.json");
    let mut asked = 0;
    for row in &sheets.rows {
        for name in ["root", "alice", "bob", "carol", "dave"] {
            let (signed_in, app) = (viewer(name), by_key(name));
            for s in sheet_subjects(&row.state, &row.action, &signed_in) {
                let mut acts = every_action(&s);
                if matches!(s, Subject::Playlist(_)) {
                    acts.push(Act::P(PA::Make));
                }
                for a in acts {
                    let (theirs, its) = (sheet_decide(&signed_in, &s, a), sheet_decide(&app, &s, a));
                    let want = match theirs {
                        Decision::Deny(Why::Hidden | Why::State(_)) => theirs,
                        _ if fenced(a) => Decision::Deny(Why::Right("This key can't change anything.")),
                        _ => theirs,
                    };
                    assert_eq!(its, want, "{} / {a:?}: {name} signed in gets {theirs:?}", row.state);
                    asked += 1;
                }
            }
        }
    }
    assert!(asked > 1000, "{asked}");
}
