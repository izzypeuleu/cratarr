//! DC3b's label half (lane D, D1), through the whole router (TS item 5's in-process harness): SCENARIOS-DC3 RLB.1-.4 (with
//! SCENARIOS-LOOKUPS LK.D6), A17.1-.3. A label's GET reads only what's stored and asks no source; its ids and rows are kept by its
//! open's job (`POST /api/labels/open { label }`), any account's, once while its rows are fresh; a label's Discogs id comes from the
//! house's own facts first; a record not had takes its labels from the answers its open's job reads, tied by reference alone. The
//! stand-ins count what each source is asked; MusicBrainz's web service is theirs too while they are set.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use cratarr_store::{app::reach::stand_ins::Asked, app::reach::stand_ins::StandIns};
use crate::catalogue::records::Ref;
use crate::whole_router::Whole;

/// Warp (`la-301`): its MusicBrainz id, and the Discogs id MusicBrainz's link names (`dc:L23`).
const WARP_MB: &str = "d3000000-0000-4000-8000-00000000a301";
const WARP_DC: u64 = 23;
/// Leaving Records (`la-304`): the MusicBrainz id its name's search finds, and the Discogs id MusicBrainz's link would give (`dc:L4x`);
/// the house's facts name `dc:L4`.
const LEAVING_MB: &str = "d3000000-0000-4000-8000-00000000a304";
const LEAVING_DC: u64 = 4;
const LEAVING_LINKED: u64 = 44;
/// Macadam Mambo (`la-305`): `mb:lab-mm`, `dc:L71`.
const MM_MB: &str = "d3000000-0000-4000-8000-00000000a305";
const MM_DC: u64 = 71;
/// Label A (`mb:A`, `dc:LA`) and Label B (`dc:LB`), RLB.2's.
const A_MB: &str = "d3000000-0000-4000-8000-00000000a0a1";
const A_DC: u64 = 7001;
const B_DC: u64 = 7002;
/// "The End II" by Pieter Kock: its release group and release (RLB.1).
const RG_END2: &str = "d3000000-0000-4000-8000-0000000b0371";
const REL_END2: &str = "d3000000-0000-4000-8000-0000000c0371";

/// `path` asked by that way in with `body` (null: none): the answer's status and JSON.
async fn ask(w: &Whole, by: (&str, &str), method: Method, path: &str, body: Value) -> (StatusCode, Value) {
    let body = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
    w.send(by, method, path, body).await
}

/// Waits (bounded) until `done` holds, or fails naming `what`.
async fn until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..1500 {
        if done() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("waited for {what}");
}

/// Whether the runner has no label's read, record's read and no Discogs job running or waiting.
fn idle() -> bool {
    crate::runner::runner().rows().iter().all(|r| !r.kind.starts_with("label") && r.kind != cratarr_records::app::references::READ_KIND && !r.kind.contains("discogs") && !r.kind.contains("credits"))
}

/// Settles a while (a GET's or a job's background asks would land in it), then until the runner is idle.
async fn settled() {
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    until("the jobs to end", idle).await;
}

/// SCENARIOS-DC1's accounts: root (the harness's administrator `me`), alice and bob (users), carol (a user with no rights), and
/// root's reading key, each as its way in.
struct Accounts {
    root: (&'static str, String),
    alice: (&'static str, String),
    bob: (&'static str, String),
    carol: (&'static str, String),
    key: (&'static str, String),
}

fn accounts(w: &Whole) -> Accounts {
    for (name, admin) in [("alice", false), ("bob", false), ("carol", false)] {
        w.served.users.from_directory(name, admin, None).unwrap();
    }
    Accounts {
        root: ("cookie", w.session("me")),
        alice: ("cookie", w.session("alice")),
        bob: ("cookie", w.session("bob")),
        carol: ("cookie", w.session("carol")),
        key: ("authorization", w.key("me", "read")),
    }
}

fn by<'a>(way: &'a (&'static str, String)) -> (&'static str, &'a str) {
    (way.0, way.1.as_str())
}

/// The server's Discogs key and secret saved (the server's key).
fn discogs_key(w: &Whole) {
    w.served.userdata.set_import_choice(cratarr_records::app::discogs::KEY, "abcdefgh12345678").unwrap();
    w.served.userdata.set_import_choice(cratarr_records::app::discogs::SECRET, "abcdefgh87654321").unwrap();
}

/// The house's Discogs facts of an album (`album:<id>`), naming these labels at Discogs: (name as Discogs writes it, its id). Kept as
/// a read keeps them: a namesake's "(n)" taken off its name and said by its mark.
fn house_facts(w: &Whole, album: &str, labels: &[(&str, Option<u64>)]) {
    let labels: Vec<Value> = labels
        .iter()
        .map(|(name, id)| {
            let (bare, namesake) = match name.rsplit_once(" (") {
                Some((bare, n)) if n.strip_suffix(')').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) => (bare, true),
                _ => (*name, false),
            };
            json!({ "name": bare, "catno": "LR-1", "id": id, "namesake": namesake })
        })
        .collect();
    let facts = json!({ "genres": [], "styles": [], "labels": labels, "tracks": [] });
    w.served.userdata.set_discogs_facts(&format!("album:{album}"), Some(&facts.to_string()), cratarr_store::app::moment::now_secs()).unwrap();
}

/// The asks of `source` whose path starts with `path` (and whose query holds `query`, where given).
fn asks(stand_ins: &StandIns, source: &str, path: &str, query: &str) -> usize {
    stand_ins.asked().iter().filter(|a| a.source == source && a.path.starts_with(path) && a.query.contains(query)).count()
}

/// A MusicBrainz release as its browse and its own answer list it: three tracks, its labels (`label-info`), its links.
fn mb_release(id: &str, title: &str, labels: &[(&str, &str, &str)], links: &[String]) -> Value {
    let tracks: Vec<Value> = (1..=3u32)
        .map(|t| json!({ "id": format!("{id}-t{t}"), "position": t, "number": t.to_string(), "title": format!("Track {t}"), "length": 200_000,
            "recording": { "id": format!("{id}-r{t}"), "title": format!("Track {t}"), "length": 200_000 },
            "artist-credit": [{ "name": "Pieter Kock", "joinphrase": "", "artist": { "id": "d3000000-0000-4000-8000-00000000c381", "name": "Pieter Kock" } }] }))
        .collect();
    let info: Vec<Value> = labels.iter().map(|(mbid, name, catno)| json!({ "catalog-number": catno, "label": { "id": mbid, "name": name } })).collect();
    let relations: Vec<Value> = links.iter().map(|u| json!({ "type": "discogs", "url": { "resource": u } })).collect();
    json!({ "id": id, "title": title, "date": "2021", "status": "Official",
        "artist-credit": [{ "name": "Pieter Kock", "joinphrase": "", "artist": { "id": "d3000000-0000-4000-8000-00000000c381", "name": "Pieter Kock" } }],
        "label-info": info, "relations": relations,
        "media": [{ "position": 1, "format": "Digital Media", "track-count": 3, "tracks": tracks }] })
}

/// A Discogs release: three tracks, its labels (name as Discogs writes it, id, catalogue number).
fn dc_release(id: u64, title: &str, labels: &[(&str, u64, &str)], master: Option<u64>) -> Value {
    let tracklist: Vec<Value> = (1..=3u32).map(|t| json!({ "position": t.to_string(), "type_": "track", "title": format!("Track {t}"), "duration": "3:20" })).collect();
    let labels: Vec<Value> = labels.iter().map(|(name, l, catno)| json!({ "name": name, "id": l, "catno": catno })).collect();
    json!({ "id": id, "title": title, "year": 2021, "master_id": master.unwrap_or(0), "artists": [{ "id": 90381, "name": "Pieter Kock" }],
        "labels": labels, "genres": [], "styles": [], "tracklist": tracklist })
}

/// A Discogs label's list page: its rows (id, title, catalogue number), one page.
fn dc_label_list(rows: &[(u64, &str, &str)]) -> Value {
    let releases: Vec<Value> = rows.iter().map(|(id, title, catno)| json!({ "id": id, "title": title, "artist": "Glass Harbour", "year": 2001, "catno": catno, "format": "LP, Album", "type": "release" })).collect();
    json!({ "pagination": { "page": 1, "pages": 1, "per_page": 100, "items": rows.len() }, "releases": releases })
}

/// MusicBrainz's list of a label from `offset`: `count` releases in all, a hundred a page, each its own release group.
fn mb_label_list(label: &str, count: usize, offset: usize) -> Value {
    let releases: Vec<Value> = (offset..count.min(offset + 100))
        .map(|i| json!({ "id": format!("{label}-rel-{i}"), "title": format!("Record {i}"),
            "release-group": { "id": format!("d3000000-0000-4000-8000-{:012}", 700_000 + i), "title": format!("Record {i}"), "first-release-date": "2001", "primary-type": "Album" },
            "artist-credit": [{ "name": "Glass Harbour", "joinphrase": "" }] }))
        .collect();
    json!({ "releases": releases, "release-count": count, "release-offset": offset })
}

/// The stand-ins' answers for this file's fixtures; anything else 404 (never a server's error, which would hold a source back).
fn answers(a: &Asked) -> Option<(u16, String)> {
    let ok = |v: Value| Some((200, v.to_string()));
    let offset = a.query.split('&').find_map(|p| p.strip_prefix("offset=")).and_then(|o| o.parse::<usize>().ok()).unwrap_or(0);
    match (a.source, a.path.as_str()) {
        ("musicbrainz", "/ws/2/label") if a.query.contains("Warp") => ok(json!({ "labels": [{ "id": WARP_MB, "name": "Warp", "score": 100 }] })),
        ("musicbrainz", "/ws/2/label") if a.query.contains("Leaving") => ok(json!({ "labels": [{ "id": LEAVING_MB, "name": "Leaving Records", "score": 100 }] })),
        ("musicbrainz", "/ws/2/label") => ok(json!({ "labels": [] })),
        ("musicbrainz", p) if p == format!("/ws/2/label/{WARP_MB}") => ok(json!({ "id": WARP_MB, "relations": [{ "type": "discogs", "url": { "resource": format!("https://www.discogs.com/label/{WARP_DC}-Warp-Records") } }] })),
        ("musicbrainz", p) if p == format!("/ws/2/label/{LEAVING_MB}") => ok(json!({ "id": LEAVING_MB, "relations": [{ "type": "discogs", "url": { "resource": format!("https://www.discogs.com/label/{LEAVING_LINKED}") } }] })),
        ("musicbrainz", "/ws/2/release") if a.query.contains(&format!("label={WARP_MB}")) => ok(mb_label_list(WARP_MB, 150, offset)),
        ("musicbrainz", "/ws/2/release") if a.query.contains("label=") => ok(mb_label_list("other", 2, offset)),
        ("musicbrainz", "/ws/2/release") => {
            // A release group's releases: its one release, the group's id with "0b" as "0c".
            let group = a.query.split('&').find_map(|p| p.strip_prefix("release-group="))?.to_string();
            let release = group.replace("-0000000b", "-0000000c");
            ok(json!({ "releases": [{ "id": release, "status": "Official", "media": [{ "track-count": 3 }] }] }))
        }
        ("musicbrainz", p) if p.starts_with("/ws/2/release/") => release_answer(&p["/ws/2/release/".len()..]).map(|v| (200, v.to_string())).or(Some((404, String::new()))),
        ("discogs", p) if p == format!("/labels/{WARP_DC}/releases") => ok(dc_label_list(&[(5101, "Selected Ambient Works 85-92", "WARP LP 21"), (5102, "Analord 10", "ANALORD 10")])),
        ("discogs", p) if p == format!("/labels/{LEAVING_DC}/releases") => ok(dc_label_list(&[(5401, "Flutes, Echoes, It's All Happening!", "LR-1")])),
        ("discogs", p) if p.starts_with("/labels/") => ok(dc_label_list(&[])),
        ("discogs", p) if p.starts_with("/releases/") => p["/releases/".len()..].parse::<u64>().ok().and_then(discogs_release).map(|v| (200, v.to_string())).or(Some((404, String::new()))),
        ("discogs", "/masters/6001") => ok(json!({ "id": 6001, "title": "Record X", "main_release": 6010, "year": 2021, "artists": [{ "id": 90381, "name": "Pieter Kock" }] })),
        _ => Some((404, String::new())),
    }
}

/// The release groups of RLB's records, each with its one release (the group's id with "0b" as "0c").
fn group(n: u32) -> String {
    format!("d3000000-0000-4000-8000-0000000b{n:04}")
}

fn release_of(n: u32) -> String {
    format!("d3000000-0000-4000-8000-0000000c{n:04}")
}

/// MusicBrainz's answer for each of RLB's releases: "The End II" names Macadam Mambo; X, Y, Z and W name Label A, and Y, Z, W link
/// their Discogs release (which names Label B); M names Macadam Mambo and links its Discogs release; N names "[no label]" and links one
/// that names "Not On Label".
fn release_answer(id: &str) -> Option<Value> {
    let discogs = |r: u64| vec![format!("https://www.discogs.com/release/{r}-x")];
    Some(match id {
        REL_END2 => mb_release(REL_END2, "The End II", &[(MM_MB, "Macadam Mambo", "MMLPXXX101")], &[]),
        x if x == release_of(1) => mb_release(x, "Record X", &[(A_MB, "Label A", "A-1")], &[]),
        x if x == release_of(2) => mb_release(x, "Record Y", &[(A_MB, "Label A", "A-2")], &discogs(6020)),
        x if x == release_of(3) => mb_release(x, "Record Z", &[(A_MB, "Label A", "A-3")], &discogs(6030)),
        x if x == release_of(4) => mb_release(x, "Record W", &[(A_MB, "Label A", "A-4")], &discogs(6040)),
        x if x == release_of(5) => mb_release(x, "Record M", &[(MM_MB, "Macadam Mambo", "MMLPXXX505")], &discogs(6050)),
        x if x == release_of(7) => mb_release(x, "Record N", &[("d3000000-0000-4000-8000-00000000a0ff", "[no label]", "")], &discogs(6070)),
        _ => return None,
    })
}

/// Discogs' answer for each of RLB's releases.
fn discogs_release(id: u64) -> Option<Value> {
    Some(match id {
        6010 => dc_release(6010, "Record X", &[("Label A", A_DC, "A-1")], Some(6001)),
        6020 | 6030 | 6040 => dc_release(id, "Record", &[("Label B", B_DC, "B-1")], None),
        6050 => dc_release(6050, "Record M", &[("Macadam Mambo", MM_DC, "MMLPXXX505")], None),
        6060 => dc_release(6060, "Record Ninja", &[("Ninja Tune (2)", 2, "ZEN-2")], None),
        6070 => dc_release(6070, "Record N", &[("Not On Label", 1818, "none")], None),
        _ => return None,
    })
}

/// The stand-ins set for this file (MusicBrainz's web service theirs too), with every source switched on.
async fn stand_ins() -> StandIns {
    StandIns::set(Arc::new(answers)).await.with_musicbrainz_ws()
}

/// A label's references as kept: (source, value, how).
fn kept_refs(w: &Whole, label: i64) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> =
        w.app.library.catalogue().references_of(&cratarr_library::ids::label(label)).unwrap().into_iter().map(|(r, row)| (r.source, r.value, row.how)).collect();
    out.sort();
    out
}

/// A label's kept rows, by source.
fn kept_rows(w: &Whole, label: i64, source: &str) -> usize {
    w.app.library.catalogue().label_kept(label).unwrap().map_or(0, |k| k.rows.iter().filter(|(l, _)| l.reference.source == source).count())
}

/// Every label's references and rows, and the change log's rev: what a GET must leave as it was.
fn store_state(w: &Whole) -> (i64, i64, i64, i64) {
    let cat = w.app.library.catalogue();
    let db = cat.db_for_tests();
    let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    (
        count("SELECT count(*) FROM \"references\" WHERE subject LIKE 'la-%'"),
        count("SELECT count(*) FROM label_rows"),
        count("SELECT count(*) FROM labels"),
        count("SELECT count(*) FROM record_labels"),
    )
}

/// A label's entity for `by`.
async fn label_entity(w: &Whole, by_: (&str, &str), label: &str) -> Value {
    let (status, v) = ask(w, by_, Method::GET, &format!("/api/labels/{label}?from=search"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{label}: {v}");
    v
}

/// The titles of a label entity's lists, in order: (list name, titles).
fn listed(v: &Value) -> Vec<(String, Vec<String>)> {
    v["lists"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| (l["name"].as_str().unwrap_or_default().to_string(), l["rows"].as_array().into_iter().flatten().filter_map(|r| r["title"].as_str().map(str::to_string)).collect()))
        .collect()
}

/// What a label entity says of its source's list: (read at all, what it said: `off`, `unanswered`; none: answered or not read yet).
fn read_of(v: &Value, source: &str) -> (bool, Option<String>) {
    let r = v["reads"].as_array().into_iter().flatten().find(|r| r["source"] == source).unwrap_or_else(|| panic!("no read of {source}: {v}"));
    (r["at"].as_i64().is_some(), r["said"].as_str().map(str::to_string))
}

/// SCENARIOS-DC3 RLB.4 with SCENARIOS-LOOKUPS LK.D6 (the owner's rule of 04:43; T-LK-8, T-LK-10; OQ-LK-5 (a)): a label's ids and rows
/// are kept by its open's job, never by a GET. `la-301` Warp holds `mb:warp` alone; `la-304` Leaving Records holds nothing, the house's
/// Discogs facts naming `dc:L4` for it; `la-341`/`la-342` share the bare name "Orbit". (a) alice, carol, the reading key and root GET
/// each label, Warp with `?more=musicbrainz` too, before anyone opens one: 200, nothing asked, no reference, row or tie kept, no change
/// logged, its lists said not read yet. (b) root GETs the record's Discogs GET and Health's two plans: nothing asked. (c) alice's open
/// answers at once with its task; its job keeps Warp's Discogs id by MusicBrainz's link (`how` link) and reads each list once, the rows
/// kept; carol's open asks nothing (fresh); More's POST reads MusicBrainz's next hundred once. (d) `la-304` keeps `dc:L4` from the
/// house's facts, MusicBrainz's link never asked, its Discogs list read by it; `la-341` asks nothing (X8). (e) 31 days on, MusicBrainz
/// off, bob's open reads Discogs' list again by the kept id, MusicBrainz nothing, its part "off". Never a reference, row or fact kept
/// by a GET; a source asked under a GET, More included; a list read again while fresh; a source searched by a shared bare name; a
/// read while its source is off; an open waiting on a source.
#[tokio::test]
async fn a_labels_ids_and_rows_are_kept_by_its_open_not_a_get() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open("rlb-4").await;
    let a = accounts(&w);
    discogs_key(&w);
    let cat = w.app.library.catalogue();
    let warp = cat.open_label(&Ref::new("musicbrainz", "label", WARP_MB), "Warp", true).unwrap();
    let leaving = cat.label_for("Leaving Records").unwrap();
    let (orbit, orbit_two) = {
        let db = cat.db_for_tests();
        for _ in 0..2 {
            db.execute("INSERT INTO labels (born, name, key) VALUES (1, 'Orbit', ?1)", [cratarr_domain::identity::bare_key("Orbit")]).unwrap();
        }
        let ids: Vec<i64> = db.prepare("SELECT id FROM labels WHERE name = 'Orbit' ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        (ids[0], ids[1])
    };
    house_facts(&w, "al-9001", &[("Leaving Records", Some(LEAVING_DC))]);
    house_facts(&w, "al-9002", &[("Leaving Records", Some(LEAVING_DC))]);
    let stand_ins = stand_ins().await;
    let id = |l: i64| cratarr_library::ids::label(l);

    // (a) Every GET answers what is stored; nothing asked, nothing kept, nothing logged.
    let before = (store_state(&w), w.served.userdata.change_rev().unwrap());
    for viewer in [&a.alice, &a.carol, &a.key, &a.root] {
        for path in [format!("/api/labels/{}", id(warp)), format!("/api/labels/{}?more=musicbrainz", id(warp)), format!("/api/labels/{}", id(leaving)), format!("/api/labels/{}", id(orbit))] {
            let (status, v) = ask(&w, by(viewer), Method::GET, &path, Value::Null).await;
            assert_eq!(status, StatusCode::OK, "(a) {path}: {v}");
        }
    }
    settled().await;
    assert_eq!(stand_ins.asked(), [], "(a) a GET asked a source");
    assert_eq!((store_state(&w), w.served.userdata.change_rev().unwrap()), before, "(a) a GET kept a reference, a row or a tie, or logged a change");
    let v = label_entity(&w, by(&a.alice), &id(warp)).await;
    assert_eq!((read_of(&v, "musicbrainz"), read_of(&v, "discogs")), ((false, None), (false, None)), "(a) its lists said not read yet: {v}");

    // (b) The record's Discogs GET and Health's two plans ask nothing.
    let record = cat.record_for_tests("Selected Ambient Works 85-92", 0);
    for path in [format!("/api/albums/cratarr/al-{record}/discogs"), "/api/file-changes/plans/fix:library:genre".to_string(), "/api/file-changes/plans/fix:library:year".to_string()] {
        let (status, v) = ask(&w, by(&a.root), Method::GET, &path, Value::Null).await;
        assert!(status.is_success(), "(b) {path}: {status} {v}");
    }
    settled().await;
    assert_eq!(stand_ins.asked(), [], "(b) asked under a GET");

    // (c) alice's open answers at once; its job keeps Warp's Discogs id by MusicBrainz's link and reads each list once.
    let (status, opened) = ask(&w, by(&a.alice), Method::POST, "/api/labels/open", json!({ "label": id(warp) })).await;
    assert_eq!((status, opened["id"].as_str()), (StatusCode::OK, Some(id(warp).as_str())), "(c) alice's open: {opened}");
    settled().await;
    assert_eq!(kept_refs(&w, warp), [("discogs".to_string(), WARP_DC.to_string(), "link".to_string()), ("musicbrainz".to_string(), WARP_MB.to_string(), "link".to_string())], "(c) dc:L23 kept by the job");
    assert_eq!((kept_rows(&w, warp, "musicbrainz"), kept_rows(&w, warp, "discogs")), (100, 2), "(c) the first hundred of each, kept");
    assert_eq!(asks(&stand_ins, "musicbrainz", &format!("/ws/2/label/{WARP_MB}"), ""), 1, "(c) MusicBrainz's link once");
    assert_eq!(asks(&stand_ins, "musicbrainz", "/ws/2/release", &format!("label={WARP_MB}")), 1, "(c) MusicBrainz's list once");
    assert_eq!(asks(&stand_ins, "discogs", &format!("/labels/{WARP_DC}/releases"), ""), 1, "(c) Discogs' list once");
    assert_eq!(asks(&stand_ins, "musicbrainz", "/ws/2/label", "query="), 0, "(c) no search: the label holds its MusicBrainz id");
    stand_ins.clear();
    let (status, _) = ask(&w, by(&a.carol), Method::POST, "/api/labels/open", json!({ "label": id(warp) })).await;
    assert_eq!(status, StatusCode::OK);
    settled().await;
    assert_eq!(stand_ins.asked(), [], "(c) carol's open: the rows are fresh");
    let (status, _) = ask(&w, by(&a.alice), Method::POST, "/api/labels/open", json!({ "label": id(warp), "more": "musicbrainz" })).await;
    assert_eq!(status, StatusCode::OK);
    settled().await;
    assert_eq!(asks(&stand_ins, "musicbrainz", "/ws/2/release", "offset=100"), 1, "(c) More: MusicBrainz's next hundred, once");
    assert_eq!(stand_ins.asked().len(), 1, "(c) More asked nothing else");
    assert_eq!(kept_rows(&w, warp, "musicbrainz"), 150, "(c) the next hundred kept");
    let v = label_entity(&w, by(&a.alice), &id(warp)).await;
    assert_eq!((read_of(&v, "musicbrainz"), read_of(&v, "discogs")), ((true, None), (true, None)), "(c) both lists read: {v}");

    // (d) Leaving Records: its Discogs id from the house's facts, no outside ask for it; the Orbits: nothing asked.
    stand_ins.clear();
    let (status, _) = ask(&w, by(&a.alice), Method::POST, "/api/labels/open", json!({ "label": id(leaving) })).await;
    assert_eq!(status, StatusCode::OK);
    settled().await;
    assert!(kept_refs(&w, leaving).contains(&("discogs".to_string(), LEAVING_DC.to_string(), "link".to_string())), "(d) dc:L4 from the house's facts: {:?}", kept_refs(&w, leaving));
    assert_eq!(asks(&stand_ins, "musicbrainz", "/ws/2/label/", ""), 0, "(d) MusicBrainz's link never asked for an id the house's facts give");
    assert_eq!(asks(&stand_ins, "discogs", &format!("/labels/{LEAVING_DC}/releases"), ""), 1, "(d) its Discogs list read by it");
    assert_eq!(asks(&stand_ins, "discogs", "/database/search", ""), 0, "(d) Discogs never searched by a name");
    stand_ins.clear();
    let (status, _) = ask(&w, by(&a.alice), Method::POST, "/api/labels/open", json!({ "label": id(orbit) })).await;
    assert_eq!(status, StatusCode::OK);
    settled().await;
    assert_eq!(stand_ins.asked(), [], "(d) a bare name two labels share: no source searched by it (X8, T-LK-10)");
    assert!(kept_refs(&w, orbit).is_empty() && kept_refs(&w, orbit_two).is_empty(), "(d) no id taken for either Orbit");

    // (e) 31 days on, the rows let go (C56), MusicBrainz off: bob's open reads Discogs again by the kept id; MusicBrainz nothing.
    {
        let db = cat.db_for_tests();
        db.execute("UPDATE label_rows SET at = at - 31 * 86400", []).unwrap();
        db.execute("UPDATE label_reads SET at = at - 31 * 86400", []).unwrap();
    }
    cat.forget_label_rows(cratarr_store::app::moment::now_secs()).unwrap();
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::MUSICBRAINZ, false);
    stand_ins.clear();
    let (status, _) = ask(&w, by(&a.bob), Method::POST, "/api/labels/open", json!({ "label": id(warp) })).await;
    assert_eq!(status, StatusCode::OK);
    settled().await;
    assert_eq!(asks(&stand_ins, "discogs", &format!("/labels/{WARP_DC}/releases"), ""), 1, "(e) Discogs' list again by dc:L23");
    assert_eq!(stand_ins.count("musicbrainz"), 0, "(e) MusicBrainz off: asked nothing");
    assert_eq!(kept_rows(&w, warp, "musicbrainz"), 0, "(e) its rows kept before are gone");
    let v = label_entity(&w, by(&a.bob), &id(warp)).await;
    assert_eq!(read_of(&v, "musicbrainz").1.as_deref(), Some("off"), "(e) its part says off: {v}");
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::MUSICBRAINZ, true);
}

/// SCENARIOS-DC3 A17.1: a label's Discogs id comes from the house's own facts first. `la-304` Leaving Records holds no Discogs id; the
/// house's Discogs facts of two albums name "Leaving Records" with `dc:L4`, unmarked; MusicBrainz's link would name `dc:L4x`. alice's
/// open's job keeps `dc:L4` on it (`how` link), no outside call made for it: MusicBrainz isn't asked for the Discogs id. Never Discogs
/// searched by a name; an outside call made to learn what the house's facts say. Red first (by construction): no open by a label's id.
#[tokio::test]
async fn a_labels_discogs_id_comes_from_the_houses_facts_first() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open("a17-1").await;
    let a = accounts(&w);
    discogs_key(&w);
    let cat = w.app.library.catalogue();
    let leaving = cat.label_for("Leaving Records").unwrap();
    house_facts(&w, "al-9001", &[("Leaving Records", Some(LEAVING_DC))]);
    house_facts(&w, "al-9002", &[("Leaving Records", Some(LEAVING_DC)), ("Not On Label", None)]);
    let stand_ins = stand_ins().await;
    let (status, opened) = ask(&w, by(&a.alice), Method::POST, "/api/labels/open", json!({ "label": cratarr_library::ids::label(leaving) })).await;
    assert_eq!(status, StatusCode::OK, "{opened}");
    settled().await;
    let discogs: Vec<(String, String)> = kept_refs(&w, leaving).into_iter().filter(|(s, ..)| s == "discogs").map(|(_, v, how)| (v, how)).collect();
    assert_eq!(discogs, [(LEAVING_DC.to_string(), "link".to_string())], "dc:L4, from the house's facts");
    assert_eq!(asks(&stand_ins, "musicbrainz", "/ws/2/label/", ""), 0, "MusicBrainz isn't asked for the Discogs id");
    assert_eq!(asks(&stand_ins, "discogs", "/database/search", ""), 0, "Discogs never searched by a name");
}

/// SCENARIOS-DC3 A17.2 (kind 1; guards): where the house's facts give none. In turn: two Discogs ids for one bare name; a namesake-marked
/// name ("Bleep (2)"); "Not On Label"; facts kept before C46, with no id; an id another label holds; two labels here of one bare name
/// with one id in the facts (L11). No id from the facts in each case; the fifth's id stays its holder's (never two labels on one
/// reference); the last goes to neither label by the name (X8), and no source is searched by it; the second is never searched by its
/// name either (the reading: Discogs' "(2)" says the bare name is shared). Never any of these giving an id.
/// Pins: `a_label_is_named_by_what_its_album_kept`, `discogs_labels_are_named_once_and_not_on_label_is_no_label`.
#[tokio::test]
async fn where_the_houses_facts_give_no_id_none_is_taken_from_them() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open("a17-2").await;
    let a = accounts(&w);
    discogs_key(&w);
    let cat = w.app.library.catalogue();
    let two = cat.label_for("Two Ids").unwrap();
    let marked = cat.label_for("Bleep").unwrap();
    let older = cat.label_for("Blue Note").unwrap();
    let holder = cat.open_label(&Ref::new("discogs", "label", "8100"), "Held Elsewhere", true).unwrap();
    let taker = cat.label_for("Taker").unwrap();
    let (orbit, orbit_two) = {
        let db = cat.db_for_tests();
        for _ in 0..2 {
            db.execute("INSERT INTO labels (born, name, key) VALUES (1, 'Orbit', ?1)", [cratarr_domain::identity::bare_key("Orbit")]).unwrap();
        }
        let ids: Vec<i64> = db.prepare("SELECT id FROM labels WHERE name = 'Orbit' ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        (ids[0], ids[1])
    };
    house_facts(&w, "al-9101", &[("Two Ids", Some(8001)), ("Bleep (2)", Some(8002)), ("Blue Note", None), ("Taker", Some(8100)), ("Orbit", Some(8200))]);
    house_facts(&w, "al-9102", &[("Two Ids Records", Some(8011)), ("Not On Label", Some(1818))]);
    let stand_ins = stand_ins().await;
    for label in [two, marked, older, taker, orbit] {
        let (status, opened) = ask(&w, by(&a.alice), Method::POST, "/api/labels/open", json!({ "label": cratarr_library::ids::label(label) })).await;
        assert_eq!(status, StatusCode::OK, "la-{label}: {opened}");
        settled().await;
    }
    let from_facts = |label: i64| kept_refs(&w, label).into_iter().filter(|(s, v, _)| s == "discogs" && ["8001", "8011", "8002", "8100", "8200", "1818"].contains(&v.as_str())).count();
    for (label, case) in [(two, "two ids for one bare name"), (marked, "a namesake-marked name"), (older, "facts with no id"), (taker, "an id another label holds"), (orbit, "a name two labels share"), (orbit_two, "a name two labels share")] {
        assert_eq!(from_facts(label), 0, "{case}: no id from the facts");
    }
    assert_eq!(kept_refs(&w, holder), [("discogs".to_string(), "8100".to_string(), "link".to_string())], "the holder keeps its id");
    assert_eq!(asks(&stand_ins, "musicbrainz", "/ws/2/label", "Orbit"), 0, "no source searched by a name two labels share");
    // Case 2 (the reading, 2026-11-22): Discogs' "(2)" says the bare name is shared, so MusicBrainz is never searched by it.
    assert_eq!(asks(&stand_ins, "musicbrainz", "/ws/2/label", "Bleep"), 0, "a namesake-marked name: never a search by it (X8, on the mark's word)");
    let not_on_label: i64 = cat.db_for_tests().query_row("SELECT count(*) FROM labels WHERE key = ?1", [cratarr_domain::identity::bare_key("Not On Label")], |r| r.get(0)).unwrap();
    assert_eq!(not_on_label, 0, "\"Not On Label\" no label");
}

/// SCENARIOS-DC3 A17.3 (kind 3, T-DC3-13): MusicBrainz names another id later. `la-304` holds MusicBrainz's `mb:ltr`, its MusicBrainz
/// list read already, and no Discogs id; alice's open's job asks MusicBrainz's link (held), and meanwhile `dc:L4` is kept on it (another way: the house's facts, a record's
/// read). The link then answers `dc:L4x`: `dc:L4` stays (the first to answer stays); `dc:L4x` is shown among the label's references as
/// a source that differs, none chosen until a hand picks; the list is read by `dc:L4`. Never a kept id replaced by a later read. Red
/// first (by construction): no open by a label's id.
#[tokio::test]
async fn a_labels_kept_discogs_id_stays() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open("a17-3").await;
    let a = accounts(&w);
    discogs_key(&w);
    let cat = w.app.library.catalogue();
    let leaving = cat.open_label(&Ref::new("musicbrainz", "label", LEAVING_MB), "Leaving Records", true).unwrap();
    // Its MusicBrainz list read already: the open's one question to MusicBrainz is the link, the one held. A list read beside it
    // would take MusicBrainz's one place first (PC2), the link waiting behind it while it is held.
    cat.keep_label_rows(leaving, "musicbrainz", &[], None, true, cratarr_store::app::moment::now_secs()).unwrap();
    let stand_ins = stand_ins().await;
    stand_ins.hold("musicbrainz");
    let (status, opened) = ask(&w, by(&a.alice), Method::POST, "/api/labels/open", json!({ "label": cratarr_library::ids::label(leaving) })).await;
    assert_eq!(status, StatusCode::OK, "the open answers while MusicBrainz is held: {opened}");
    until("MusicBrainz's link asked", || asks(&stand_ins, "musicbrainz", &format!("/ws/2/label/{LEAVING_MB}"), "") == 1).await;
    assert!(cat.set_reference(&cratarr_library::ids::label(leaving), &Ref::new("discogs", "label", &LEAVING_DC.to_string()), "link").unwrap());
    stand_ins.let_go();
    settled().await;
    let discogs: Vec<String> = kept_refs(&w, leaving).into_iter().filter(|(s, ..)| s == "discogs").map(|(_, v, _)| v).collect();
    assert_eq!(discogs, [LEAVING_DC.to_string()], "dc:L4 stays");
    assert_eq!(asks(&stand_ins, "discogs", &format!("/labels/{LEAVING_DC}/releases"), ""), 1, "the list read by dc:L4");
    let v = label_entity(&w, by(&a.alice), &cratarr_library::ids::label(leaving)).await;
    let refs: Vec<(String, String, bool)> = v["properties"]["references"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["source"] == "discogs")
        .map(|r| (r["value"].as_str().unwrap_or_default().to_string(), r["by"].as_str().unwrap_or_default().to_string(), r["differs"].as_bool().unwrap_or(false)))
        .collect();
    assert_eq!(refs, [(LEAVING_DC.to_string(), "link".to_string(), false), (LEAVING_LINKED.to_string(), "musicbrainz".to_string(), true)], "dc:L4x shown as a source that differs: {v}");
}

/// A record's labels as its answer names them, for `by`: (label id, name, catalogue numbers), and the sources its labels fact names.
async fn record_labels(w: &Whole, by_: (&str, &str), record: i64) -> (Vec<(String, String, String)>, Vec<String>) {
    let (status, v) = ask(w, by_, Method::GET, &format!("/api/records/al-{record}?from=library"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let labels = v["properties"]["labels"]["value"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| (l["id"].as_str().unwrap_or_default().to_string(), l["name"].as_str().unwrap_or_default().to_string(), l["catno"].as_str().unwrap_or_default().to_string()))
        .collect();
    let by_ = v["properties"]["labels"]["by"].as_array().into_iter().flatten().filter_map(|b| b.as_str().map(str::to_string)).collect();
    (labels, by_)
}

/// The label holding a reference here.
fn holding(w: &Whole, source: &str, value: &str) -> Option<i64> {
    w.app.library.catalogue().labels_shown(&[(Some(Ref::new(source, "label", value)), String::new())]).unwrap()[0]
}

/// A record opened by alice (`POST /api/records/open`) and its open's jobs run: its id.
async fn opened(w: &Whole, way: (&str, &str), body: Value) -> i64 {
    let (status, v) = ask(w, way, Method::POST, "/api/records/open", body.clone()).await;
    assert_eq!(status, StatusCode::OK, "{body}: {v}");
    settled().await;
    cratarr_library::ids::record_number(v["record"].as_str().unwrap_or_default()).unwrap_or_else(|| panic!("{v}"))
}

/// SCENARIOS-DC3 RLB.1 (T-DC3-27): "The End II", not kept yet, opened by alice from a Discover card carrying its release group: the job
/// her open starts reads its release and takes its labels: `la-305` is made by `mb:lab-mm` (no label holds it, none of its bare name)
/// and tied to the record with MMLPXXX101, the tie's source MusicBrainz. Its RS01 reads "Macadam Mambo · MMLPXXX101", a chip that
/// opens `label:la-305`, for alice, carol and the reading key alike; the label's page lists "The End II". Never a label made by the
/// name "Macadam Mambo"; a chip that opens nothing. Red first: the open's read ties no label (MusicBrainz's release labels are read
/// only for About).
#[tokio::test]
async fn a_records_labels_are_tied_by_its_opens_job() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open("rlb-1").await;
    let a = accounts(&w);
    discogs_key(&w);
    let _stand_ins = stand_ins().await;
    let end2 = opened(&w, by(&a.alice), json!({ "release_group": RG_END2, "title": "The End II", "artist": "Pieter Kock" })).await;
    let mm = holding(&w, "musicbrainz", MM_MB).expect("la-305 made by mb:lab-mm");
    let cat = w.app.library.catalogue();
    assert_eq!(cat.label(mm).unwrap().map(|l| l.name).as_deref(), Some("Macadam Mambo"));
    let ties: Vec<(i64, String, String)> = {
        let db = cat.db_for_tests();
        db.prepare("SELECT label, catno, how FROM record_labels WHERE record = ?1").unwrap().query_map([end2], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect()
    };
    assert_eq!(ties, [(mm, "MMLPXXX101".to_string(), "musicbrainz".to_string())], "tied by the job, its source MusicBrainz");
    let want = vec![(cratarr_library::ids::label(mm), "Macadam Mambo".to_string(), "MMLPXXX101".to_string())];
    for viewer in [&a.alice, &a.carol, &a.key] {
        assert_eq!(record_labels(&w, by(viewer), end2).await.0, want, "the chip opens label:la-305 for every viewer");
    }
    let v = label_entity(&w, by(&a.carol), &cratarr_library::ids::label(mm)).await;
    assert!(listed(&v).iter().any(|(_, titles)| titles.iter().any(|t| t == "The End II")), "the label's page lists The End II: {v}");
}

/// SCENARIOS-DC3 RLB.2 (kind 2; the owner's Discogs rule, widened to labels): any account's open reads both sources; a GET reads and
/// makes none. (1) A Beyond row with `mb:rg-x` and Discogs' master: alice's open's job reads MusicBrainz's release (Label A, `mb:A`)
/// and the master's main release (Label A, `dc:LA`) and ties A holding both. (2) A record with its release group alone: MusicBrainz's
/// release names A and links its Discogs release, which names B (`dc:LB`): A and B tied, B made by `dc:LB`, Discogs asked once. (c) A
/// GET of (2)'s RS01: nothing asked, nothing made or tied. (d) carol (no rights) opens a third like (2): A and B tied. (e) root's GET
/// of a fourth no one opened: Discogs asked nothing, nothing made or tied. (f) The fourth's read on the server's schedule ties A and B.
/// Never a GET starting a read for labels; a non-administrator's open read otherwise than an administrator's. Red first: no read ties
/// a label.
#[tokio::test]
async fn a_records_label_reads_are_any_openers_and_no_gets() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open("rlb-2").await;
    let a = accounts(&w);
    discogs_key(&w);
    let stand_ins = stand_ins().await;
    let cat = w.app.library.catalogue();
    let tied = |record: i64| -> Vec<i64> {
        let mut l: Vec<i64> = cat.record_labels(record).unwrap().into_iter().map(|(l, _)| l.id).collect();
        l.dedup();
        l
    };
    // (1)
    let x = opened(&w, by(&a.alice), json!({ "release_group": group(1), "discogs_master": 6001, "title": "Record X", "artist": "Pieter Kock" })).await;
    let label_a = holding(&w, "musicbrainz", A_MB).expect("(1) Label A made by mb:A");
    assert_eq!(holding(&w, "discogs", &A_DC.to_string()), Some(label_a), "(1) one Label A, holding mb:A and dc:LA");
    assert_eq!(tied(x), [label_a], "(1) A tied");
    // (2)
    stand_ins.clear();
    let y = opened(&w, by(&a.alice), json!({ "release_group": group(2), "title": "Record Y", "artist": "Pieter Kock" })).await;
    let label_b = holding(&w, "discogs", &B_DC.to_string()).expect("(2) Label B made by dc:LB");
    let mut want = vec![label_a, label_b];
    want.sort();
    assert_eq!(tied(y), want, "(2) A and B tied");
    assert_eq!(asks(&stand_ins, "discogs", "/releases/6020", ""), 1, "(2) Discogs asked once, through MusicBrainz's link");
    // (c)
    stand_ins.clear();
    let before = store_state(&w);
    record_labels(&w, by(&a.alice), y).await;
    settled().await;
    assert_eq!((stand_ins.asked(), store_state(&w)), (Vec::new(), before), "(c) a GET: nothing asked, made or tied");
    // (d)
    let z = opened(&w, by(&a.carol), json!({ "release_group": group(3), "title": "Record Z", "artist": "Pieter Kock" })).await;
    assert_eq!(tied(z), want, "(d) carol's job does as alice's");
    // (e)
    let listing = crate::catalogue::records::Listing { title: "Record W".into(), artist: "Pieter Kock".into(), refs: vec![Ref::new("musicbrainz", "release-group", &group(4))], ..Default::default() };
    let wr = cat.keep_listing(None, &[listing], "link").unwrap()[0];
    stand_ins.clear();
    let before = store_state(&w);
    record_labels(&w, by(&a.root), wr).await;
    settled().await;
    assert_eq!((stand_ins.asked(), store_state(&w)), (Vec::new(), before), "(e) root's GET: nothing asked, made or tied");
    // (f)
    let reader = {
        let served = w.served.clone();
        move |r| cratarr_records::app::references_door::read(Some(&served), r, cratarr_outside::app::outside::By::for_tests())
    };
    cratarr_records::app::references::read_due(&cat, &w.served.outside(), wr, cratarr_store::app::moment::now_secs(), reader).await.unwrap();
    settled().await;
    assert_eq!(tied(wr), want, "(f) the due read ties A and B");
}

/// SCENARIOS-DC3 RLB.3 (kind 3): two sources, a namesake, no label. (a) MusicBrainz names Macadam Mambo `mb:lab-mm` and Discogs `dc:L71`,
/// both held by `la-305`: one chip, both sources named. (b) Discogs names "Ninja Tune (2)" `dc:L2`, held by `la-303`: `la-303` by its
/// reference, never `la-302` (of the files' "Ninja Tune") by the name. (c) MusicBrainz names "[no label]" and Discogs "Not On Label": no
/// label, no chip. Never a namesake joined by a name; "Not On Label" a label. Red first: no read ties a label.
#[tokio::test]
async fn a_records_labels_follow_references_alone() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let w = Whole::open("rlb-3").await;
    let a = accounts(&w);
    discogs_key(&w);
    let cat = w.app.library.catalogue();
    let mm = cat.open_label(&Ref::new("musicbrainz", "label", MM_MB), "Macadam Mambo", true).unwrap();
    assert!(cat.set_reference(&cratarr_library::ids::label(mm), &Ref::new("discogs", "label", &MM_DC.to_string()), "link").unwrap());
    let ninja = cat.label_for("Ninja Tune").unwrap();
    let ninja_two = cat.open_label(&Ref::new("discogs", "label", "2"), "Ninja Tune", false).unwrap();
    assert_ne!(ninja, ninja_two);
    let _stand_ins = stand_ins().await;
    let labels_before: i64 = cat.db_for_tests().query_row("SELECT count(*) FROM labels", [], |r| r.get(0)).unwrap();
    // (a)
    let m = opened(&w, by(&a.alice), json!({ "release_group": group(5), "title": "Record M", "artist": "Pieter Kock" })).await;
    let (chips, sources) = record_labels(&w, by(&a.alice), m).await;
    assert_eq!(chips, [(cratarr_library::ids::label(mm), "Macadam Mambo".to_string(), "MMLPXXX505".to_string())], "(a) one chip");
    assert!(sources.contains(&"musicbrainz".to_string()) && sources.contains(&"discogs".to_string()), "(a) both sources named: {sources:?}");
    // (b)
    let n = opened(&w, by(&a.alice), json!({ "discogs_release": 6060, "title": "Record Ninja", "artist": "Pieter Kock" })).await;
    let tied: Vec<i64> = cat.record_labels(n).unwrap().into_iter().map(|(l, _)| l.id).collect();
    assert_eq!(tied, [ninja_two], "(b) la-303 by its reference, never la-302 by the name");
    // (c)
    let none = opened(&w, by(&a.alice), json!({ "release_group": group(7), "title": "Record N", "artist": "Pieter Kock" })).await;
    assert!(cat.record_labels(none).unwrap().is_empty(), "(c) no label");
    assert!(record_labels(&w, by(&a.alice), none).await.0.is_empty(), "(c) no chip");
    let labels_after: i64 = cat.db_for_tests().query_row("SELECT count(*) FROM labels", [], |r| r.get(0)).unwrap();
    assert_eq!(labels_after, labels_before, "no label made: \"[no label]\" and \"Not On Label\" are none");
}

/// A label's heart set by `way`, at `at_ms` where its device made it then (`X-Cratarr-At`): the answer's status and JSON.
async fn heart(w: &Whole, way: (&str, &str), label: &str, on: bool, at_ms: Option<i64>) -> (StatusCode, Value) {
    use tower::ServiceExt;
    let mut req = axum::http::Request::builder()
        .method(Method::POST)
        .uri(format!("/api/labels/{label}/favorite?on={on}"))
        .header(way.0, way.1)
        .header("accept", "application/json")
        .header("content-type", "application/json");
    if let Some(at) = at_ms {
        req = req.header("x-cratarr-at", at.to_string());
    }
    let r = w.router.clone().oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
    let status = r.status();
    let body = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

/// The label rows the change log holds for `way`'s account since `rev`: (item, op).
async fn label_rows(w: &Whole, way: (&str, &str), rev: i64) -> Vec<(String, String)> {
    let (status, v) = ask(w, way, Method::GET, &format!("/api/changes?since={rev}&kinds=label"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    v["changes"].as_array().into_iter().flatten().filter(|c| c["kind"] == "label").map(|c| (c["id"].as_str().unwrap_or_default().to_string(), c["op"].as_str().unwrap_or_default().to_string())).collect()
}

/// Now, in milliseconds (a device's `X-Cratarr-At`).
fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

/// SCENARIOS-DC3 LBL.6 (OQ-DC3-2 (b); 0087; T-DC3-24): a heart on a label, kept by label id, per account. alice hearts `la-301` from
/// its sheet; offline, she unhearts it on her phone at t and hearts it on her tablet at t + 5, the replays arriving in the other
/// order: on (the device's time, the last change wins). bob's and carol's are their own; the reading key is refused in words. The
/// label's entity carries `favorite` for the viewer alone; the change log logs `(label, la-301)` for each account's own. A heart has
/// no Undo. Never a label hearted by a name; one account's heart shown to another. Red first: no heart for a label.
#[tokio::test]
async fn a_label_heart_is_kept_by_label_id() {
    let w = Whole::open("lbl-6").await;
    let a = accounts(&w);
    let warp = w.app.library.catalogue().label_for("Warp").unwrap();
    let id = cratarr_library::ids::label(warp);
    let rev = w.served.userdata.change_rev().unwrap();
    let favorite = |v: &Value| v["properties"]["favorite"].as_bool();
    let (status, v) = heart(&w, by(&a.alice), &id, true, None).await;
    assert_eq!((status, v["favorite"].as_bool()), (StatusCode::OK, Some(true)), "alice's heart: {v}");
    assert!(v.get("undo").is_none(), "a heart has no Undo: {v}");
    let t = now_ms() - 60_000;
    let (status, _) = heart(&w, by(&a.alice), &id, true, Some(t + 5)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, v) = heart(&w, by(&a.alice), &id, false, Some(t)).await;
    assert_eq!((status, v["favorite"].as_bool()), (StatusCode::OK, Some(true)), "the phone's older unheart, arriving last, loses: {v}");
    for viewer in [&a.bob, &a.carol] {
        assert_eq!(heart(&w, by(viewer), &id, true, None).await.0, StatusCode::OK);
    }
    let (status, v) = heart(&w, by(&a.key), &id, true, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the reading key: {v}");
    assert!(v["error"].as_str().is_some_and(|e| !e.is_empty()), "refused in words: {v}");
    assert_eq!(favorite(&label_entity(&w, by(&a.alice), &id).await), Some(true), "alice's");
    assert_eq!(favorite(&label_entity(&w, by(&a.root), &id).await), Some(false), "root's own: none");
    let (_, v) = heart(&w, by(&a.bob), &id, false, None).await;
    assert_eq!(v["favorite"].as_bool(), Some(false));
    assert_eq!(favorite(&label_entity(&w, by(&a.carol), &id).await), Some(true), "carol's stays hers");
    assert_eq!(favorite(&label_entity(&w, by(&a.alice), &id).await), Some(true), "alice's stays hers");
    assert!(label_rows(&w, by(&a.alice), rev).await.contains(&(id.clone(), "changed".to_string())), "logged for alice");
    assert!(label_rows(&w, by(&a.root), rev).await.is_empty(), "nobody else's heart logged for root");
}

/// A search's Labels rows for `way`: (subject, title, sub).
async fn label_hits(w: &Whole, way: (&str, &str), q: &str) -> Vec<(String, String, String)> {
    label_hits_without(w, way, q, None).await
}

/// `label_hits`, with a library switched off as the page sends it (`without`, `<source>/<library>`).
async fn label_hits_without(w: &Whole, way: (&str, &str), q: &str, without: Option<&str>) -> Vec<(String, String, String)> {
    let off = without.map(|l| format!("&without={l}")).unwrap_or_default();
    let (status, v) = ask(w, way, Method::GET, &format!("/api/search?q={}&kinds=label{off}", q.replace(' ', "%20")), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    v["groups"]["label"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|i| (i["subject"].as_str().unwrap_or_default().to_string(), i["title"].as_str().unwrap_or_default().to_string(), i["sub"].as_str().unwrap_or_default().to_string()))
        .collect()
}

/// SCENARIOS-DC3 LBL.3 (OQ-DC3-3 (a), T-DC3-11; L5): search's Labels open the label's page. `la-301` Warp (its files' "Warp" and "Warp
/// Records"); `la-302` and `la-303`, both "Ninja Tune"; "Mo Wax" (`dc:L9` in the house's facts, no label row); "Blue Note" (a name
/// with no id and no row). alice searches "warp" and "warp records": one row, `label:la-301`, "Warp", its line its records in her set;
/// "ninja": "Ninja Tune (1)" `label:la-302` and "Ninja Tune (2)" `label:la-303`; "mo wax": a Listed label row carrying `dc:L9`, opened
/// through `POST /api/labels/open`; "blue note": no row. With MUSIC off, Warp has nothing in her set and isn't listed. The group is
/// built from the labels and the house's kept label references, by bare key, not from the crates' word index. Never
/// `crate:label:<name>` as a row's subject; a label made by search. Red first: search's Labels are word crates by name.
#[tokio::test]
async fn search_opens_a_labels_page() {
    let w = Whole::open_own("lbl-3").await;
    let a = accounts(&w);
    let files = [
        crate::credits_dc3a::record_files("Aphex Twin/SAW", "Selected Ambient Works 85-92", &[("albumartist", "Aphex Twin"), ("artist", "Aphex Twin"), ("label", "Warp")], &[vec![], vec![]]),
        crate::credits_dc3a::record_files("AFX/Analord", "Analord 10", &[("albumartist", "AFX"), ("artist", "AFX"), ("label", "Warp Records")], &[vec![], vec![]]),
        crate::credits_dc3a::record_files("Bonobo/Black Sands", "Black Sands", &[("albumartist", "Bonobo"), ("artist", "Bonobo"), ("label", "Ninja Tune")], &[vec![], vec![]]),
        crate::credits_dc3a::record_files("DJ Shadow/Endtroducing", "Endtroducing", &[("albumartist", "DJ Shadow"), ("artist", "DJ Shadow")], &[vec![], vec![]]),
        crate::credits_dc3a::record_files("Jimi Hendrix/Rainbow Bridge", "Rainbow Bridge", &[("albumartist", "Jimi Hendrix"), ("artist", "Jimi Hendrix")], &[vec![], vec![]]),
    ]
    .concat();
    crate::credits_dc3a::plant(&w, &files);
    let cat = w.app.library.catalogue();
    let warp = cat.label_for("Warp").unwrap();
    let ninja = cat.label_for("Ninja Tune").unwrap();
    let ninja_two = cat.open_label(&Ref::new("discogs", "label", "2"), "Ninja Tune", false).unwrap();
    let album = |dir: &str| crate::credits_dc3a::album(&w, dir);
    house_facts(&w, &album("DJ Shadow/Endtroducing"), &[("Mo Wax", Some(9))]);
    house_facts(&w, &album("Jimi Hendrix/Rainbow Bridge"), &[("Blue Note", None)]);
    let labels_before: i64 = cat.db_for_tests().query_row("SELECT count(*) FROM labels", [], |r| r.get(0)).unwrap();
    let ids = |hits: &[(String, String, String)]| hits.iter().map(|(s, t, _)| (s.clone(), t.clone())).collect::<Vec<_>>();
    let warp_hits = label_hits(&w, by(&a.alice), "warp").await;
    assert_eq!(ids(&warp_hits), [(format!("label:la-{warp}"), "Warp".to_string())], "one row, the label's page");
    assert!(warp_hits[0].2.contains('2'), "its line: its two records in her set: {warp_hits:?}");
    assert_eq!(ids(&label_hits(&w, by(&a.alice), "warp records").await), [(format!("label:la-{warp}"), "Warp".to_string())], "one bare key");
    assert_eq!(
        ids(&label_hits(&w, by(&a.alice), "ninja").await),
        [(format!("label:la-{ninja}"), "Ninja Tune (1)".to_string()), (format!("label:la-{ninja_two}"), "Ninja Tune (2)".to_string())],
        "two of one name, numbered"
    );
    assert_eq!(ids(&label_hits(&w, by(&a.alice), "mo wax").await), [("label-open:discogs/9".to_string(), "Mo Wax".to_string())], "a Listed label by its reference");
    assert!(label_hits(&w, by(&a.alice), "blue note").await.is_empty(), "a name with no id and no row: none");
    for q in ["warp", "ninja", "mo wax"] {
        assert!(label_hits(&w, by(&a.alice), q).await.iter().all(|(s, ..)| !s.starts_with("crate:label:")), "{q}: never a word crate");
    }
    let labels_after: i64 = cat.db_for_tests().query_row("SELECT count(*) FROM labels", [], |r| r.get(0)).unwrap();
    assert_eq!(labels_after, labels_before, "no label made by search");
    // MUSIC off (as the page sends its switches): Warp has nothing in her set.
    let music = w.music_library();
    assert!(label_hits_without(&w, by(&a.alice), "warp", Some(&music)).await.is_empty(), "MUSIC off: a label with nothing in her set isn't listed");
}

/// SCENARIOS-DC3 LVA.1, its label twin: every change a label's view shows is logged, one row (its latest) `(label, la-n, changed)` at
/// a rev above every rev before, owed by triggers on the tables the view reads (labels, record_labels, label_rows, label_reads, a
/// label's references; in the user data its hearts): a list read; a record tied; a reference kept; alice's heart, for her account
/// alone; and a forget, `(label, la-n, deleted)`. Never a change a label view shows with no row. Red first: no `label` kind.
#[tokio::test]
async fn every_change_a_label_shows_is_logged() {
    let w = Whole::open("lva-1-label").await;
    let a = accounts(&w);
    let cat = w.app.library.catalogue();
    let warp = cat.label_for("Warp").unwrap();
    let films = cat.open_label(&Ref::new("discogs", "label", "500"), "Warp Films", true).unwrap();
    let (warp_id, films_id) = (cratarr_library::ids::label(warp), cratarr_library::ids::label(films));
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    let rev = || w.served.userdata.change_rev().unwrap();
    let changed = vec![(warp_id.clone(), "changed".to_string())];
    // A list read.
    let at = rev();
    let row = crate::catalogue::labels::LabelListed { reference: Ref::new("discogs", "master", "3001"), title: "Night Walks".into(), artist: "Kite Theory".into(), ..Default::default() };
    cat.keep_label_rows(warp, "discogs", &[row], None, true, cratarr_store::app::moment::now_secs()).unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    assert_eq!(label_rows(&w, by(&a.alice), at).await, changed, "a list read");
    assert!(rev() > at, "at a rev above every rev before");
    // A record tied.
    let at = rev();
    let record = cat.record_for_tests("Two Labels", 0);
    cat.tie_label(record, warp, "W-1").unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    assert_eq!(label_rows(&w, by(&a.alice), at).await, changed, "a record tied");
    // A reference kept.
    let at = rev();
    assert!(cat.set_reference(&warp_id, &Ref::new("musicbrainz", "label", WARP_MB), "link").unwrap());
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    assert_eq!(label_rows(&w, by(&a.alice), at).await, changed, "a reference kept");
    // alice's heart: hers alone.
    let at = rev();
    assert_eq!(heart(&w, by(&a.alice), &warp_id, true, None).await.0, StatusCode::OK);
    assert_eq!(label_rows(&w, by(&a.alice), at).await, changed, "alice's heart, for her");
    assert!(label_rows(&w, by(&a.bob), at).await.is_empty(), "not for bob");
    // A forget.
    let at = rev();
    let protected: std::collections::BTreeSet<i64> = [warp].into();
    assert_eq!(cat.forget_quiet_labels(cratarr_store::app::moment::now_secs() + 2 * 86_400, &protected).unwrap(), [films]);
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    assert_eq!(label_rows(&w, by(&a.alice), at).await, [(films_id, "deleted".to_string())], "a forget");
}
