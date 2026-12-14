//! The UPG run (SCENARIOS-DC3 section 11): 0.18's step over every name-keyed store DC3a's parts `names` and `artists` do not hold, store
//! by store, through the whole router: UPG.1's frame, UPG.3 (the journal's Undo payloads), UPG.4 (crate conditions, seeds, Fit's
//! dismissals, filters and drafts; F54.7's crate-condition half), UPG.5 (stamps), UPG.6 (kept items, the server's half), UPG.7
//! (Autoplay within), UPG.8 (Discogs facts), UPG.11 (what stays by name) and UPG.12 (served ids that change). Each store's part is
//! decided by `cratarr_domain::upgrade` and only read and written here.

use cratarr_domain::ids::AccountId;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::app::core::upgrade;
use crate::artists_dc3a2::{SAL_DE, SAL_KR, accounts, ask, by_id, hendrix, holder, kept, more};
use crate::artists_dc3a3::{artist_is, as_in_017, songs_in, step};
use cratarr_rules::{crates::Condition, crates::Fit, crates::Value as Cv};
use crate::whole_router::Whole;

const CARIBOU: &str = "aaaa0000-0000-4000-8000-0000000a0321";

/// The step's store parts as main.rs runs them, after `names` and `artists`, nothing cut: their report (none: done before).
pub(crate) async fn stores(w: &Whole) -> Option<Value> {
    upgrade::step_018_stores(&w.app, Arc::new(|_: &str| Ok(()))).await.unwrap()
}

/// 0.18's whole step over what 0.17 kept: `names`, `artists`, then every store's part.
async fn upgraded(w: &Whole) -> Option<Value> {
    step(w);
    stores(w).await
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

fn condition(axis: &str, not: bool, values: &[&str]) -> Condition {
    Condition::new(axis, not, Cv::AnyOf { values: values.iter().map(|v| v.to_string()).collect() })
}

/// A condition's values, as kept.
fn values(c: &Condition) -> Vec<String> {
    match &c.value {
        Cv::AnyOf { values } | Cv::AllOf { values } => sorted(values.clone()),
        _ => Vec::new(),
    }
}

/// A JSON condition's values, as a preference keeps it.
fn json_values(c: &Value) -> Vec<String> {
    sorted(c["value"]["values"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect())
}

/// `by`'s crate `id`'s rows of Cratarr's own library, each song's id.
async fn rows(w: &Whole, by: (&str, &str), id: &str) -> Vec<String> {
    let (status, v) = ask(w, by, Method::GET, &format!("/api/crates/{id}/rows?source=cratarr&limit=500"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    sorted(v["rows"].as_array().into_iter().flatten().filter_map(|r| r["id"].as_str().map(str::to_string)).collect())
}

fn ar(n: i64) -> String {
    format!("ar-{n}")
}

/// The stand-ins held, refusing every outside ask, for the test's length (as `artists_dc3a2::Instance` holds them): what a test here
/// would ask is never sent and never counted in another test's stand-ins (they are the process's, one test's at a time).
async fn quiet() -> cratarr_store::app::reach::stand_ins::StandIns {
    cratarr_store::app::reach::stand_ins::StandIns::set(Arc::new(|_: &cratarr_store::app::reach::stand_ins::Asked| None)).await
}

/// NAMES.12's way round (`group_first`) or NAMES.3's, as NAMES.3's state holds them: every file says "Jimi Hendrix", each beside its
/// own id, and MusicBrainz's answers kept (the person "Jimi Hendrix", the group "The Jimi Hendrix Experience"), as the 3a tests plant
/// them, so the step's `names` part names the group by its own name. (the person, the group).
fn hendrix_named(w: &Whole, group_first: bool) -> (i64, i64) {
    let (jh, jhe, _) = hendrix(w, group_first);
    kept(w, jh, Some("Jimi Hendrix"), 1_000);
    kept(w, jhe, Some("The Jimi Hendrix Experience"), 1_000);
    (jh, jhe)
}

/// UPG.4, with F54.7's crate-condition half's rule (T-DC3-36; crate conditions by id). alice's 0.17 crates: "Late" (Artist is
/// Salamanda, which matched both by credit text), "Not Kettel" (Artist is not Kettel), "Flames" (Artist is Manitoba, which matched
/// Up in Flames alone); her Sounds like of `ar-221` with Fit's dismissed `artist:jimi hendrix`; her filter "Artist is Björk" and her
/// draft "Artist is The Orb". The step: "Salamanda" to both Salamandas, kept by artist and named with their numbers, the crate holding
/// what it held; "Manitoba" to exactly Up in Flames' tracks as its own list (Andorra never); "not Kettel" to Kettel; the dismissal to
/// every artist of the key, still dismissed; the seed listed with what it played before (both Salamandas); the filter and the draft
/// the same way; the old file kept once as `crates.json.017`; the device's crates hold the same ids. After the upgrade a condition
/// saved by a name is kept by its artists. Never a condition dropped; a crate's tracks changed by the step. Red first: no part
/// (the conditions stay names).
#[tokio::test]
async fn crate_conditions_resolve_to_artists() {
    let w = Whole::open_own_with_data("upg-4").await;
    let _quiet = quiet().await;
    let who = accounts(&w);
    let alice = (who[1].1.0.as_str(), who[1].1.1.as_str());
    let (jh, jhe) = hendrix_named(&w, false);
    more(
        &w,
        &[
            by_id("Salamanda/Our Lair", "Our Lair", "Salamanda", Some(SAL_DE), 2),
            by_id("Salamanda/Allez", "Allez", "Salamanda", Some(SAL_KR), 1),
            by_id("Caribou/Andorra", "Andorra", "Caribou", Some(CARIBOU), 2),
            by_id("Caribou/Up in Flames", "Up in Flames", "Manitoba", Some(CARIBOU), 2),
            by_id("Kettel/Myam", "Myam", "Kettel", None, 2),
            by_id("Björk/Debut", "Debut", "Björk", None, 1),
            by_id("Bjork/Post", "Post", "Bjork", None, 1),
            by_id("The Orb/Adventures", "Adventures", "The Orb", None, 1),
            by_id("Orb/U.F.Orb", "U.F.Orb", "Orb", None, 1),
        ]
        .concat(),
    );
    as_in_017(&w, &[(jh, "Jimi Hendrix"), (jhe, "Jimi Hendrix")]);
    let cat = w.app.library.catalogue();
    let id = |name: &str| cat.artist_of(name).unwrap().unwrap_or_else(|| panic!("{name}"));
    let (sal_de, sal_kr, kettel) = (holder(&w, SAL_DE), holder(&w, SAL_KR), id("Kettel"));
    let (bjork, bjork2, orb, orb2) = (id("Björk"), id("Bjork"), id("The Orb"), id("Orb"));
    // As 0.17's crates.json held them.
    let store = w.app.playlists.crate_stores().of(Some("alice")).unwrap();
    let late = store.save(None, "Late", vec![condition("artist", false, &["Salamanda"])]).await.unwrap();
    let not_kettel = store.save(None, "Not Kettel", vec![condition("artist", true, &["Kettel"])]).await.unwrap();
    let flames = store.save(None, "Flames", vec![condition("artist", false, &["Manitoba"])]).await.unwrap();
    let seed = format!("like:{}", ar(sal_de));
    store.set_fit(&cratarr_domain::ids::CrateId::from_raw(seed.as_str()), Fit { rules: Vec::new(), dismissed: vec!["artist:jimi hendrix".into(), "tempo".into()] }).await.unwrap();
    let ud = &w.served.userdata;
    ud.set_preference(&AccountId::from_raw("alice"), "filters", &json!({ "library": { "conditions": [artist_is("Björk")], "on": [] } }), 1_000).unwrap();
    ud.set_preference(&AccountId::from_raw("alice"), "crate_drafts", &json!({ "new": { "name": "Orbs", "conditions": [artist_is("The Orb")] } }), 1_000).unwrap();
    // What they held in 0.17.
    let held_late = songs_in(&w, &["Salamanda/Our Lair", "Salamanda/Allez"]);
    let flames_songs = songs_in(&w, &["Caribou/Up in Flames"]);
    let kettels = songs_in(&w, &["Kettel/Myam"]);
    let report = upgraded(&w).await.expect("its first run");
    // Salamanda: both, by artist, named with their numbers; the crate holds what it held.
    let kept = store.list().await.unwrap();
    let def = |id: &str| kept.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("{id} kept")).clone();
    assert_eq!(values(&def(&late).conditions[0]), sorted(vec![ar(sal_de), ar(sal_kr)]), "Salamanda to both, by artist");
    assert_eq!(rows(&w, alice, &late).await, held_late, "the crate holds what it held");
    let (status, got) = ask(&w, alice, Method::GET, &format!("/api/crates/{late}"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{got}");
    let shown = sorted([ar(sal_de), ar(sal_kr)].iter().map(|a| got["names"][a]["name"].as_str().unwrap_or_default().to_string()).collect());
    assert_eq!(shown, ["Salamanda (1)", "Salamanda (2)"], "shown by name: {got}");
    // Manitoba: exactly Up in Flames, as its own list; Andorra never.
    assert_eq!(values(&def(&flames).conditions[0]), [album_of(&w, "Caribou/Up in Flames")], "Manitoba's own list");
    assert_eq!(rows(&w, alice, &flames).await, flames_songs, "exactly Up in Flames' tracks");
    // Not Kettel: by his id; the crate leaves out what it left out.
    assert_eq!((def(&not_kettel).conditions[0].not, values(&def(&not_kettel).conditions[0])), (true, vec![ar(kettel)]));
    let now = rows(&w, alice, &not_kettel).await;
    assert!(kettels.iter().all(|s| !now.contains(s)) && held_late.iter().all(|s| now.contains(s)), "not Kettel, as before");
    // Fit's dismissal: every artist of the key, still dismissed; the seed listed with what it played before.
    let fit = store.fit(&cratarr_domain::ids::CrateId::from_raw(seed.as_str())).await.unwrap();
    assert_eq!(sorted(fit.dismissed.clone()), sorted(vec![format!("artist:{}", ar(jh)), format!("artist:{}", ar(jhe)), "tempo".into()]), "kept dismissed, by artist");
    let crates = &report["crates"];
    let seeds = crates["seeds"].as_array().cloned().unwrap_or_default();
    assert!(
        seeds.iter().any(|s| s["seed"] == seed && json_values(&json!({ "value": { "values": s["before"] } })) == sorted(vec![ar(sal_de), ar(sal_kr)])),
        "the seed's narrowing reported: {crates}"
    );
    // The filter and the draft.
    let prefs = ud.preferences(&AccountId::from_raw("alice")).unwrap();
    assert_eq!(json_values(&prefs["filters"].value["library"]["conditions"][0]), sorted(vec![ar(bjork), ar(bjork2)]), "the filter");
    assert_eq!(json_values(&prefs["crate_drafts"].value["new"]["conditions"][0]), sorted(vec![ar(orb), ar(orb2)]), "the draft");
    // Never a condition dropped.
    for (id, n) in [(&late, 1), (&not_kettel, 1), (&flames, 1)] {
        assert_eq!(def(id).conditions.len(), n, "{id}: no condition dropped");
    }
    // The old file, once.
    let data = w.served.data_dir.clone().expect("a data folder");
    let old = std::fs::read_to_string(std::path::Path::new(&data).join("users/alice/crates.json.017")).expect("crates.json.017 kept");
    assert!(old.contains("\"Salamanda\"") && old.contains("artist:jimi hendrix"), "the 0.17 file as it was");
    // The device reads the same ids (0083's one list).
    // Asked as alice, as her device's `/api/index/own` asks it (her crates are the asking account's).
    let as_alice = cratarr_core::serve::who::Who { user: "alice".into(), admin: false, scope: cratarr_core::serve::who::Scope::Full, home: true };
    let own = serde_json::to_string(&w.app.crates.device_own("alice", &cratarr_core::serve::who::Acting::of(&as_alice)).await.unwrap()).unwrap();
    assert!(own.contains(&format!("\"{}\"", ar(sal_kr))) && !own.contains("\"Salamanda\""), "the device's crates by id: {own}");
    // After the upgrade: a condition saved by a name is kept by its artists.
    let (status, made) = ask(&w, alice, Method::POST, "/api/crates", json!({ "name": "Both", "conditions": [artist_is("Salamanda")] })).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    let both = made["id"].as_str().unwrap().to_string();
    let saved = store.list().await.unwrap().into_iter().find(|c| c.id == both).unwrap();
    assert_eq!(values(&saved.conditions[0]), sorted(vec![ar(sal_de), ar(sal_kr)]), "kept by its artists");
    assert!(upgrade::step_018_stores(&w.app, Arc::new(|_: &str| Ok(()))).await.unwrap().is_none(), "run again: nothing");
}

/// A built record's album id, by its folder.
fn album_of(w: &Whole, dir: &str) -> String {
    crate::credits_dc3a::album(w, dir)
}

/// The raw JSON of a 0.17 journal change, kept as 0.17 kept it: its undo token.
fn kept_017(w: &Whole, change: Value, account: &str) -> String {
    format!("c{}", w.app.journal.record_change_raw_for_tests(cratarr_store::app::moment::now_secs(), &change.to_string(), Some(account)))
}

/// `by` undoes `token`: its status and answer.
async fn undo(w: &Whole, by: (&str, &str), token: &str) -> (StatusCode, Value) {
    ask(w, by, Method::POST, "/api/undo", json!({ "tokens": [token] })).await
}

/// UPG.3 (T-DC3-19): the journal's Undo payloads. 0.17's: bob's Out of "Jimi Hendrix" (by its key); alice's crate change whose
/// conditions name Kettel; an `Added` (Not in this crate) naming him; a run of file changes whose record names its artist in words;
/// a payload the step cannot read. The step: each payload naming an artist rewritten to the ids its store's entries resolved to;
/// bob's Undo takes back both resolved entries; alice's puts back the resolved conditions; the run's `artist` stays words; the
/// payload it could not read is kept, its Undo refused with 409 "That can no longer be undone.". Never an Undo writing a name-keyed
/// Out entry or condition after the step; an entry lost. Red first: no part (bob's Undo finds his entry by its name gone).
#[tokio::test]
async fn a_pre_upgrade_undo_acts_on_ids() {
    let w = Whole::open_own_with_data("upg-3").await;
    let _quiet = quiet().await;
    let who = accounts(&w);
    let (alice, bob) = ((who[1].1.0.as_str(), who[1].1.1.as_str()), (who[2].1.0.as_str(), who[2].1.1.as_str()));
    let (jh, jhe) = hendrix_named(&w, false);
    more(&w, &by_id("Kettel/Myam", "Myam", "Kettel", None, 2));
    as_in_017(&w, &[(jh, "Jimi Hendrix"), (jhe, "Jimi Hendrix")]);
    let kettel = w.app.library.catalogue().artist_of("Kettel").unwrap().expect("Kettel");
    let ud = &w.served.userdata;
    let key = cratarr_rules::excluded_artists::key("Jimi Hendrix");
    ud.exclude_artist(&AccountId::from_raw("bob"), &key, "Jimi Hendrix").unwrap();
    let bobs = kept_017(&w, json!({ "kind": "artist_out", "user": "bob", "key": key, "name": "Jimi Hendrix", "out": true }), "bob");
    let store = w.app.playlists.crate_stores().of(Some("alice")).unwrap();
    let before = vec![condition("artist", false, &["Kettel"])];
    let id = store.save(None, "Kettel's", before.clone()).await.unwrap();
    let after = vec![condition("artist", false, &["Kettel"]), condition("genre", false, &["Electronic"])];
    store.save(Some(&cratarr_domain::ids::CrateId::from_raw(id.as_str())), "Kettel's", after.clone()).await.unwrap();
    let def = |conditions: &[Condition]| json!({ "id": id, "name": "Kettel's", "conditions": conditions });
    let alices = kept_017(&w, json!({ "kind": "crate", "before": def(&before), "after": def(&after) }), "alice");
    let added = kept_017(&w, json!({ "kind": "added", "crate_id": "genre:Jazz", "before": [], "after": [condition("artist", true, &["Kettel"])] }), "alice");
    let unread = kept_017(&w, json!({ "kind": "artist_out", "user": "bob", "out": true }), "bob");
    let run = crate::journal::FileRun {
        what: "types".into(),
        title: "Types".into(),
        records: vec![crate::journal::RunRecord { album: "al-1".into(), title: "Rainbow Bridge".into(), artist: "Jimi Hendrix".into() }],
        files: Vec::new(),
        failed: Vec::new(),
        planned: Vec::new(),
    };
    let run_id = w.app.journal.record_run(cratarr_store::app::moment::now_secs(), &run, None, 86_400).unwrap();
    let report = upgraded(&w).await.expect("its first run");
    // The payloads, by id.
    let raw = |token: &str| -> Value { serde_json::from_str(&w.app.journal.change_raw_for_tests(token[1..].parse().unwrap()).expect("kept")).unwrap() };
    let added_now = raw(&added);
    assert_eq!(json_values(&added_now["after"][0]), [ar(kettel)], "the Added payload by id: {added_now}");
    // bob's Undo takes back both resolved entries.
    assert_eq!(sorted(ud.excluded_artist_list(&AccountId::from_raw("bob")).unwrap().into_iter().map(|a| a.key).collect()), sorted(vec![ar(jh), ar(jhe)]), "his entry, resolved");
    let (status, v) = undo(&w, bob, &bobs).await;
    assert_eq!(status, StatusCode::OK, "bob's Undo: {v}");
    assert!(ud.excluded_artist_list(&AccountId::from_raw("bob")).unwrap().is_empty(), "both taken back, nothing by name written");
    // alice's puts back the resolved conditions.
    let (status, v) = undo(&w, alice, &alices).await;
    assert_eq!(status, StatusCode::OK, "alice's Undo: {v}");
    let now = store.list().await.unwrap().into_iter().find(|c| c.id == id).unwrap();
    assert_eq!((now.conditions.len(), values(&now.conditions[0])), (1, vec![ar(kettel)]), "the conditions before, by id");
    // The run's record keeps its words.
    assert_eq!(w.app.journal.file_run(run_id).unwrap().unwrap().0.records[0].artist, "Jimi Hendrix", "RunRecord.artist stays text");
    // What could not be rewritten: kept, refused in words.
    assert!(w.app.journal.change_raw_for_tests(unread[1..].parse().unwrap()).is_some(), "kept");
    let (status, v) = undo(&w, bob, &unread).await;
    assert_eq!((status, v["error"].as_str()), (StatusCode::CONFLICT, Some("That can no longer be undone.")), "{v}");
    assert!(report["journal"]["stale"].as_array().is_some_and(|s| s.len() == 1), "listed: {report}");
}

/// `path` asked by `by` with the change's time (`X-Cratarr-At`, epoch ms), as a device's outbox sends a change it made offline.
async fn at(w: &Whole, by: (&str, &str), method: Method, path: &str, ms: i64) -> (StatusCode, Value) {
    let req = Request::builder().method(method).uri(path).header(by.0, by.1).header("x-cratarr-at", ms.to_string()).header("accept", "application/json").body(Body::empty()).unwrap();
    let r = w.router.clone().oneshot(req).await.unwrap();
    let status = r.status();
    let body = axum::body::to_bytes(r.into_body(), 1 << 24).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

/// UPG.5 (0087): the change log and last-change-wins stamps. 0.17 kept alice's stamps of one artist under its id (t3) and under the
/// name 0.17 took for it (her offline heart by name, and the OpenSubsonic star logged by served name: one row, t2); a device read
/// the log at rev `before`. The step: one stamp per artist id, the latest kept (t3), the name's resolved into it as 0.17 took the
/// name (the key's first); the device's read since `before` gets the artist's row by id; an older replay (t0) loses to t3; a read
/// from before the log's floor is told to reset (LV9). After the step a heart by name and a Subsonic star are stamped by id. Never two
/// stamps for one artist. Red first: no part (two stamps, the name's row kept).
#[tokio::test]
async fn one_stamp_per_artist_after_the_step() {
    let w = Whole::open_own("upg-5").await;
    let _quiet = quiet().await;
    let who = accounts(&w);
    let alice = (who[1].1.0.as_str(), who[1].1.1.as_str());
    let (jh, jhe) = hendrix_named(&w, true);
    as_in_017(&w, &[(jh, "Jimi Hendrix"), (jhe, "Jimi Hendrix")]);
    let first = jh.min(jhe);
    use cratarr_library::change_log::{ChangeKind, Op, item_id};
    let ud = &w.served.userdata;
    ud.mark_changed(&AccountId::from_raw("alice"), ChangeKind::Favourite, &item_id("artist", "cratarr", &ar(first)), Op::Changed, 3_000).unwrap();
    ud.mark_changed(&AccountId::from_raw("alice"), ChangeKind::Favourite, &item_id("artist", "cratarr", "Jimi Hendrix"), Op::Changed, 2_000).unwrap();
    let before = ud.change_rev().unwrap();
    let report = upgraded(&w).await.expect("its first run");
    let stamps = ud.stamps_for_tests("alice");
    let artists: Vec<&(String, String, i64)> = stamps.iter().filter(|(k, item, _)| k == "favourite" && item.starts_with("artist:")).collect();
    assert_eq!(artists, [&("favourite".to_string(), item_id("artist", "cratarr", &ar(first)), 3_000)], "one stamp per artist, the latest: {stamps:?}");
    assert!(ud.change_is_older(&AccountId::from_raw("alice"), ChangeKind::Favourite, &item_id("artist", "cratarr", &ar(first)), 500).unwrap(), "a replay at t0 loses to t3");
    let (status, v) = ask(&w, alice, Method::GET, &format!("/api/changes?since={before}"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let items: Vec<String> = v["changes"].as_array().into_iter().flatten().filter(|c| c["kind"] == "favourite").filter_map(|c| c["id"].as_str().map(str::to_string)).collect();
    assert!(items.contains(&item_id("artist", "cratarr", &ar(first))) && !items.iter().any(|i| i.ends_with("/Jimi Hendrix")), "the device's read, by id: {v}");
    assert!(report["stamps"]["resolved"].as_u64().is_some_and(|n| n >= 1), "reported: {report}");
    // After the step: a heart by name is stamped by the artist the name is now (T-NAMES-6), never by the name.
    let (status, v) = at(&w, alice, Method::POST, "/api/artists/cratarr/favorite?name=Jimi%20Hendrix&on=true", 4_000).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let now = ud.stamps_for_tests("alice");
    assert!(now.iter().any(|(_, item, at)| *item == item_id("artist", "cratarr", &ar(jh)) && *at == 4_000) && !now.iter().any(|(_, item, _)| item.ends_with("/Jimi Hendrix")), "by id: {now:?}");
}

/// What `/api/kept` answers `by` for these items, one answer an item.
async fn kept_answers(w: &Whole, by: (&str, &str), items: Value) -> Vec<Value> {
    let (status, v) = ask(w, by, Method::POST, "/api/kept", json!({ "items": items })).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    v["items"].as_array().cloned().unwrap_or_default()
}

/// UPG.6 (the server's half): kept items. A device's first `/api/kept` after the upgrade asks for `('artist', 'cratarr', 'Jimi
/// Hendrix')` and `('artist', 'cratarr', 'Low Tide Choir')`, kept by name (NAMES.12's way round: the group the key's first in 0.17).
/// The server answers the first with the id it resolves to (`ar-201`, T-NAMES-6) and that artist's tracks, so the device rewrites it
/// by id; "Low Tide Choir" stays by name, kept, syncing nothing, and resolves once an artist of that name exists. An item kept by id
/// answers as itself. Never "Jimi Hendrix" kept as the group because it was the key's first; a kept item dropped. Red first: kept by
/// name, the answer names no id.
#[tokio::test]
async fn a_kept_artist_resolves_to_its_id() {
    let w = Whole::open_own("upg-6").await;
    let _quiet = quiet().await;
    let who = accounts(&w);
    let alice = (who[1].1.0.as_str(), who[1].1.1.as_str());
    let (jh, jhe) = hendrix_named(&w, true);
    as_in_017(&w, &[(jh, "Jimi Hendrix"), (jhe, "Jimi Hendrix")]);
    upgraded(&w).await;
    let item = |id: &str| json!({ "kind": "artist", "source": "cratarr", "id": id });
    let answers = kept_answers(&w, alice, json!([item("Jimi Hendrix"), item("Low Tide Choir")])).await;
    assert_eq!(answers.len(), 2, "no kept item dropped: {answers:?}");
    assert_eq!(answers[0]["resolved"], format!("artist:cratarr/{}", ar(jh)), "the person, never the group: {answers:?}");
    let tracks = |a: &Value| sorted(a["tracks"].as_array().into_iter().flatten().filter_map(|t| t["id"].as_str().map(str::to_string)).collect());
    assert_eq!(tracks(&answers[0]), songs_in(&w, &["Jimi Hendrix/Rainbow Bridge", "Jimi Hendrix/Both Sides"]), "its tracks");
    assert!(answers[1]["resolved"].is_null() && tracks(&answers[1]).is_empty() && answers[1]["key"] == "artist:cratarr/Low Tide Choir", "kept, syncing nothing: {answers:?}");
    more(&w, &by_id("Low Tide Choir/Shoals", "Shoals", "Low Tide Choir", None, 2));
    let ltc = w.app.library.catalogue().artist_of("Low Tide Choir").unwrap().expect("made by its files");
    let answers = kept_answers(&w, alice, json!([item("Low Tide Choir"), item(&ar(jh))])).await;
    assert_eq!(answers[0]["resolved"], format!("artist:cratarr/{}", ar(ltc)), "resolved once an artist of the name exists");
    assert!(answers[1]["resolved"].is_null() && !tracks(&answers[1]).is_empty(), "kept by id: as itself");
}

/// UPG.7 (T-DC3-22): Autoplay within an artist. 0.17's queues.json: one player playing "Are You Experienced?" (the group's, "Jimi
/// Hendrix" in 0.17) with Autoplay within `{ name: "Jimi Hendrix", id: None }`; another with nothing of that name playing. The step:
/// the first's within resolves to the artist credited on what it plays whose 0.17 name it was (the group), the second's to the bare
/// name's (the person); both listed; Autoplay still on; the file written, the old kept once as `queues.json.017`. Never Autoplay
/// switched off, emptied or moved to another artist's records. Red first: no part (the within keeps no id).
#[tokio::test]
async fn autoplay_within_resolves_to_what_it_plays() {
    let w = Whole::open_own_with_data("upg-7").await;
    let _quiet = quiet().await;
    let (jh, jhe) = hendrix_named(&w, false);
    as_in_017(&w, &[(jh, "Jimi Hendrix"), (jhe, "Jimi Hendrix")]);
    let group = songs_in(&w, &["Jimi Hendrix/Are You Experienced"]);
    let within = json!({ "mode": "artist", "within": { "kind": "artist", "source": "cratarr", "name": "Jimi Hendrix" } });
    let queue = |song: &str| json!({ "version": 1, "tracks": [{ "source": "cratarr", "id": song, "name": "a song", "entry": "e1" }], "autoplay": within, "entry": "e1" });
    w.app.play_on.keep_for_tests("Kitchen", queue(&group[0]));
    w.app.play_on.keep_for_tests("Hall", json!({ "version": 1, "tracks": [], "autoplay": within }));
    let report = upgraded(&w).await.expect("its first run");
    let within_of = |player: &str| w.app.play_on.saved_for_tests(player)["autoplay"]["within"].clone();
    assert_eq!(within_of("Kitchen")["id"], ar(jhe), "what it plays: the group's");
    assert_eq!(within_of("Hall")["id"], ar(jh), "nothing of the name plays: the bare name's");
    for player in ["Kitchen", "Hall"] {
        let within = within_of(player);
        assert_eq!((within["kind"].as_str(), within["name"].as_str()), (Some("artist"), Some("Jimi Hendrix")), "{player}: Autoplay still on, inside the artist");
    }
    assert_eq!(report["queues"]["resolved"].as_array().map(Vec::len), Some(2), "listed: {report}");
    let data = std::path::PathBuf::from(w.served.data_dir.clone().expect("a data folder"));
    let file = std::fs::read_to_string(data.join("queues.json")).expect("written");
    assert!(file.contains(&format!("\"{}\"", ar(jhe))), "the file by id");
    assert!(data.join("queues.json.017").exists(), "the old kept once");
}

/// UPG.8 (T-DC3-20, T-DC3-8): Discogs facts kept by a name's key. `artist:salamanda` (both Salamandas share it; facts of dc:500),
/// `artist:kelpe` (dc:231; two Kelpes, one holding dc:371), `artist:the orb` (dc:4141, while The Orb holds dc:41) and Carlos Niño &
/// Friends' (dc:105, which its artist holds). The step: a row to `artist:ar-<n>` where one artist of its key holds its id; the
/// others kept as unshown versions on each artist of the key, none shown; no relation derived; reported. Never a row lost; an artist
/// shown another's facts. Red first: no part (the rows stay by name).
#[tokio::test]
async fn discogs_facts_move_to_artist_ids() {
    let w = Whole::open_own("upg-8").await;
    let _quiet = quiet().await;
    more(
        &w,
        &[
            by_id("Salamanda/Our Lair", "Our Lair", "Salamanda", Some(SAL_DE), 1),
            by_id("Salamanda/Allez", "Allez", "Salamanda", Some(SAL_KR), 1),
            by_id("Kelpe/Fourth Hit", "Fourth Hit", "Kelpe", None, 1),
            by_id("The Orb/Adventures", "Adventures", "The Orb", None, 1),
            by_id("Carlos Niño & Friends/Going Home", "Going Home", "Carlos Niño & Friends", None, 1),
        ]
        .concat(),
    );
    let cat = w.app.library.catalogue();
    use crate::catalogue::records::Ref;
    let kelpe2 = cat.artist_by_reference(&Ref::new("discogs", "artist", "371"), "Kelpe", "search", false).unwrap();
    let orb = cat.artist_of("The Orb").unwrap().expect("The Orb");
    cat.set_reference(&ar(orb), &Ref::new("discogs", "artist", "41"), "link").unwrap();
    let friends = cat.artist_of("Carlos Niño & Friends").unwrap().expect("its artist");
    cat.set_reference(&ar(friends), &Ref::new("discogs", "artist", "105"), "link").unwrap();
    let (sal_de, sal_kr, kelpe) = (holder(&w, SAL_DE), holder(&w, SAL_KR), cat.artist_of("Kelpe").unwrap().expect("Kelpe"));
    let ud = &w.served.userdata;
    let now = cratarr_store::app::moment::now_secs();
    let facts = |id: u64, name: &str| json!({ "id": id, "name": name, "profile": "", "aliases": [], "variations": [], "members": [], "groups": [], "urls": [], "url": "" }).to_string();
    let subject = |name: &str| format!("artist:{}", cratarr_base::app::words::key(name));
    for (name, id) in [("Salamanda", 500), ("Kelpe", 231), ("The Orb", 4141), ("Carlos Niño & Friends", 105)] {
        ud.set_discogs_facts(&subject(name), Some(&facts(id, name)), now).unwrap();
    }
    let relations = cat.count_for_tests("SELECT count(*) FROM artist_relations WHERE kind <> 'alias'");
    let report = upgraded(&w).await.expect("its first run");
    let shown = |artist: i64| ud.discogs_facts(&format!("artist:{}", ar(artist))).unwrap().and_then(|(_, f)| f);
    assert!(shown(friends).is_some_and(|f| f.contains("\"id\":105")), "to the artist holding its id");
    for a in [sal_de, sal_kr, kelpe, kelpe2, orb] {
        assert_eq!(shown(a), None, "{}: never shown another's facts", ar(a));
    }
    let unshown = ud.discogs_facts_of("artist:").unwrap();
    let on = |artist: i64, id: u64| unshown.iter().any(|(s, f)| s.starts_with(&format!("artist:{}:", ar(artist))) && f.contains(&format!("\"id\":{id}")));
    assert!(on(sal_de, 500) && on(sal_kr, 500), "Salamanda's kept unshown on both: {unshown:?}");
    assert!(on(kelpe, 231) && on(kelpe2, 231), "Kelpe's on both");
    assert!(on(orb, 4141), "The Orb's unshown beside its own id");
    for name in ["Salamanda", "Kelpe", "The Orb", "Carlos Niño & Friends"] {
        assert_eq!(ud.discogs_facts(&subject(name)).unwrap(), None, "{name}: no row left by its name");
    }
    assert_eq!(cat.count_for_tests("SELECT count(*) FROM artist_relations WHERE kind <> 'alias'"), relations, "no relation derived");
    assert!(report["discogs"]["unshown"].as_u64().is_some_and(|n| n >= 5), "reported: {report}");
}

/// UPG.11 (kind 6): what stays by name, on purpose, each matched through `identity.rs` when read: Discover's answers and its found
/// lists, a request's artist and key, the scrobble queue, an arrival's review's album artist, Soulseek's search words. Never any of
/// these rewritten by the step. No red: a guard against a step that rewrites too much.
#[tokio::test]
async fn the_step_leaves_listed_and_outside_names_alone() {
    let w = Whole::open_own_with_data("upg-11").await;
    let _quiet = quiet().await;
    let (jh, jhe) = hendrix_named(&w, false);
    as_in_017(&w, &[(jh, "Jimi Hendrix"), (jhe, "Jimi Hendrix")]);
    let ud = &w.served.userdata;
    ud.exec_for_tests(
        "INSERT INTO discover_answer (user, album, artist, answer, at) VALUES ('alice', 'Are You Experienced?', 'artist:jimihendrix', 'no', 1);
         INSERT INTO discover_found (user, at, found) VALUES ('alice', 1, '[{\"artist\":\"Jimi Hendrix\",\"seed\":\"Like Jimi Hendrix\"}]');
         INSERT INTO request (user, album_key, artist_key, album, artist, at, status) VALUES ('alice', 'axis bold as love', 'jimihendrix', 'Axis: Bold as Love', 'Jimi Hendrix', 1, 'pending');
         INSERT INTO scrobble_queue (user, target, song, at) VALUES ('alice', 'lastfm', 'Jimi Hendrix - Fire', 1);
         INSERT INTO album_review (album, base, state, at, name, album_artist) VALUES ('al-9', 'b', 'new', 1, 'Band of Gypsys', 'Jimi Hendrix');",
    );
    let data = std::path::PathBuf::from(w.served.data_dir.clone().expect("a data folder"));
    std::fs::write(data.join("soulseek.json"), r#"{"items":[{"words":"Jimi Hendrix Band of Gypsys"}]}"#).unwrap();
    let tables = ["discover_answer", "discover_found", "request", "scrobble_queue", "album_review"];
    let before: Vec<Vec<String>> = tables.iter().map(|t| ud.dump_for_tests(t)).collect();
    upgraded(&w).await.expect("its first run");
    let after: Vec<Vec<String>> = tables.iter().map(|t| ud.dump_for_tests(t)).collect();
    assert_eq!(after, before, "Listed and outside names stay as written");
    assert_eq!(std::fs::read_to_string(data.join("soulseek.json")).unwrap(), r#"{"items":[{"words":"Jimi Hendrix Band of Gypsys"}]}"#, "Soulseek's words");
}

/// UPG.12 (T-NAMES-2): served ids that change. NAMES.12's way round: in 0.17 every song of the four Hendrix records was served as the
/// key's first's (the group's), so alice's star, rating and per-artist plays sit on it. DC1a's library by id lands and the step runs:
/// the stored rows stay on their ids; each song is credited by id from then on (the person's records to the person), what totals
/// read; the report lists, per pair of one 0.17 name split by id, the rows on each id; the device's index gets one `artist` row for
/// the artist whose served row changed, and no reset. Never a stored star, rating or play moved by a name; the index reset by the
/// step. Red first: no part (nothing reported).
#[tokio::test]
async fn served_ids_that_change_keep_their_rows() {
    let w = Whole::open_own("upg-12").await;
    let _quiet = quiet().await;
    let (jh, jhe) = hendrix_named(&w, true);
    as_in_017(&w, &[(jh, "Jimi Hendrix"), (jhe, "Jimi Hendrix")]);
    let first = jh.min(jhe);
    let ud = &w.served.userdata;
    use cratarr_store::userdata::Kind;
    ud.set_starred(&AccountId::from_raw("alice"), Kind::Artist, &[ar(first)], true).unwrap();
    ud.set_rating(&AccountId::from_raw("alice"), Kind::Artist, &ar(first), 4).unwrap();
    for _ in 0..3 {
        ud.count_play(&AccountId::from_raw("alice"), ("tr-0", "0"), "al-0", &[ar(first)], 1_000).unwrap();
    }
    let libraries = w.app.library.index_libraries(&w.served);
    let index = || cratarr_playing::app::device_index::whole_of(&w.served, &libraries, None).unwrap().0;
    let at = index().rev();
    let report = upgraded(&w).await.expect("its first run");
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    let a = ud.get(&AccountId::from_raw("alice"), Kind::Artist, &[ar(first)]).unwrap().get(&ar(first)).cloned().expect("its row");
    assert_eq!((a.play_count, a.rating), (3, 4), "the rows stay on their id");
    assert!(ud.starred(&AccountId::from_raw("alice"), Kind::Artist).unwrap().contains(&ar(first)), "the star stays");
    let person = songs_in(&w, &["Jimi Hendrix/Rainbow Bridge", "Jimi Hendrix/Both Sides"]);
    let songs = w.served.library.songs_by_id(&person).unwrap();
    assert!(!songs.is_empty() && songs.iter().all(|s| s.artist_id == ar(jh)), "each song credited by id from then on");
    let pairs = report["served"]["pairs"].as_array().cloned().unwrap_or_default();
    let pair = pairs.iter().find(|p| p["rows"].get(ar(first)).is_some()).unwrap_or_else(|| panic!("the pair listed: {report}"));
    assert_eq!((pair["rows"][ar(first)]["stars"].as_u64(), pair["rows"][ar(first)]["ratings"].as_u64(), pair["rows"][ar(first)]["plays"].as_u64()), (Some(1), Some(1), Some(3)), "{pair}");
    assert!(pair["rows"].get(ar(jh)).is_some(), "the other id listed too: {pair}");
    let now = index();
    let logged = w.app.library.catalogue().index_logged(at, now.rev()).unwrap();
    assert_eq!(logged.get("artist").cloned().unwrap_or_default(), vec![jhe], "one artist row, the renamed group's, and no reset");
}

/// UPG.1 (T-DC3-14): the step's part over the stores, store by store, each with its mark. A copy of 0.17's data with an entry in
/// each store (alice's crates, one by a name two artists share and one by a name none has; her filter; bob's 0.17 Out in the journal;
/// her heart's stamp by name; a queue's Autoplay within by name; Discogs' facts by a shared name). The parts run, cut off after the
/// second store; again; a third time. Each store's part is one transaction (a file written beside and renamed, the old kept once as
/// `.017`), its mark its last write: the cut leaves the third store as 0.17 left it; the second run resumes at the third store and
/// leaves the first two as they are; the third does nothing; no service is asked; the report lists per store the entries resolved to
/// one id, to several, left by name, kept unshown, and the served ids. Never a part cut off half done; a mark before its rows. Red
/// first: no part.
#[tokio::test]
async fn the_step_resolves_every_name_keyed_store_once() {
    use cratarr_store::{app::reach::stand_ins::Asked, app::reach::stand_ins::StandIns};
    let w = Whole::open_own_with_data("upg-1").await;
    // Held all test long (refusing), as `quiet`; counted from the stores' parts on.
    let stand_ins = StandIns::set(Arc::new(|_: &Asked| None)).await;
    accounts(&w);
    let (jh, jhe) = hendrix_named(&w, false);
    more(&w, &[by_id("Salamanda/Our Lair", "Our Lair", "Salamanda", Some(SAL_DE), 1), by_id("Salamanda/Allez", "Allez", "Salamanda", Some(SAL_KR), 1), by_id("Kelpe/Fourth Hit", "Fourth Hit", "Kelpe", None, 1)].concat());
    as_in_017(&w, &[(jh, "Jimi Hendrix"), (jhe, "Jimi Hendrix")]);
    let ud = &w.served.userdata;
    let store = w.app.playlists.crate_stores().of(Some("alice")).unwrap();
    let late = store.save(None, "Late", vec![condition("artist", false, &["Salamanda"])]).await.unwrap();
    let choir = store.save(None, "Choir", vec![condition("artist", false, &["Low Tide Choir"])]).await.unwrap();
    ud.set_preference(&AccountId::from_raw("alice"), "filters", &json!({ "library": { "conditions": [artist_is("Kelpe")], "on": [] } }), 1_000).unwrap();
    let key = cratarr_rules::excluded_artists::key("Jimi Hendrix");
    ud.exclude_artist(&AccountId::from_raw("bob"), &key, "Jimi Hendrix").unwrap();
    let bobs = kept_017(&w, json!({ "kind": "artist_out", "user": "bob", "key": key, "name": "Jimi Hendrix", "out": true }), "bob");
    use cratarr_library::change_log::{ChangeKind, Op, item_id};
    ud.mark_changed(&AccountId::from_raw("alice"), ChangeKind::Favourite, &item_id("artist", "cratarr", "Jimi Hendrix"), Op::Changed, 2_000).unwrap();
    let within = json!({ "mode": "artist", "within": { "kind": "artist", "source": "cratarr", "name": "Jimi Hendrix" } });
    w.app.play_on.keep_for_tests("Kitchen", json!({ "version": 1, "tracks": [], "autoplay": within }));
    let facts = json!({ "id": 500, "name": "Salamanda", "profile": "", "aliases": [], "variations": [], "members": [], "groups": [], "urls": [], "url": "" }).to_string();
    ud.set_discogs_facts(&format!("artist:{}", cratarr_base::app::words::key("Salamanda")), Some(&facts), cratarr_store::app::moment::now_secs()).unwrap();
    step(&w);
    stand_ins.clear();
    // Cut off after the second store: the third's rows and mark never written.
    let cut: upgrade::Cut = Arc::new(|part: &str| if part == upgrade::JOURNAL { anyhow::bail!("cut off") } else { Ok(()) });
    assert!(upgrade::step_018_stores(&w.app, cut).await.is_err(), "cut off");
    assert!(ud.migration_part(upgrade::CRATES).unwrap().is_some() && ud.migration_part(upgrade::PREFERENCES).unwrap().is_some(), "the first two marked");
    assert!(ud.migration_part(upgrade::JOURNAL).unwrap().is_none(), "the third not");
    let raw = || -> Value { serde_json::from_str(&w.app.journal.change_raw_for_tests(bobs[1..].parse().unwrap()).unwrap()).unwrap() };
    assert_eq!(raw()["key"], key, "the journal as 0.17 left it");
    assert!(ud.stamps_for_tests("alice").iter().any(|(_, item, _)| item.ends_with("/Jimi Hendrix")), "the stamps not yet");
    let crates_then = serde_json::to_value(store.list().await.unwrap()).unwrap();
    let late_then = values(&store.list().await.unwrap().into_iter().find(|c| c.id == late).unwrap().conditions[0]);
    assert_eq!(late_then.len(), 2, "the crates' part whole: {late_then:?}");
    // Again: it resumes at the third store.
    let report = stores(&w).await.expect("the rest");
    assert!(report.get("crates").is_none() && report.get("preferences").is_none(), "the first two left as they are: {report}");
    for part in ["journal", "stamps", "queues", "discogs", "served"] {
        assert!(report.get(part).is_some(), "{part} run: {report}");
    }
    assert_eq!(serde_json::to_value(store.list().await.unwrap()).unwrap(), crates_then, "the crates untouched by the second run");
    assert!(raw().get("key").is_none(), "the journal's payload by id now: {}", raw());
    // A third time: nothing.
    assert!(stores(&w).await.is_none(), "the third run does nothing");
    assert!(stand_ins.asked().is_empty(), "no service asked: {:?}", stand_ins.asked().iter().map(|a| a.path.clone()).collect::<Vec<_>>());
    // The report, per store; every part's mark.
    let crates = ud.migration_part(upgrade::CRATES).unwrap().unwrap();
    assert_eq!((crates["several"].as_u64(), crates["by name"].as_u64()), (Some(1), Some(1)), "Salamanda to two, Low Tide Choir by name: {crates}");
    assert_eq!(values(&store.list().await.unwrap().into_iter().find(|c| c.id == choir).unwrap().conditions[0]), ["Low Tide Choir"], "left by name (T-NAMES-8)");
    assert!(report["discogs"]["unshown"].as_u64().is_some_and(|n| n == 2), "kept unshown on both Salamandas: {report}");
    assert!(report["served"]["pairs"].is_array(), "the served ids: {report}");
    for part in upgrade::STORES {
        assert!(ud.migration_part(part).unwrap().is_some(), "{part}: its mark");
    }
    let data = std::path::PathBuf::from(w.served.data_dir.clone().expect("a data folder"));
    assert!(data.join("users/alice/crates.json.017").exists() && data.join("queues.json.017").exists(), "the old files kept once");
}
