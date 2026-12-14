//! SCENARIOS-DC1b's step 6, "Live", through the router `main` serves: CT6 (crates change live, and a stale edit says so: the change
//! log's `crate` kind), TK11's server half (what an open track sheet reads again at the change log's changes), PK6's server half and
//! its guard (a playlist unshared or deleted while another's sheet is open: Copy, Play and the phone's next sync answer its gone
//! state, the phone keeps its files), and TK12's kept entities (the kept answer carries each kept entity with its `away` marks). LC11's
//! world (`lists_dc1b::world`): MUSIC (main) and IN (Incoming); Night Ferry's track 3 in both, Signal's only in IN, Two Rooms' only in
//! MUSIC.

use std::collections::BTreeSet;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::lists_dc1b::{Late, send, world};

/// Glass Harbour's tracks: Night Ferry's track 3 (MUSIC and IN) and Signal's (IN only).
fn glass_harbour() -> Value {
    json!([{ "axis": "artist", "not": false, "value": { "kind": "any_of", "values": ["Glass Harbour"] } }])
}

fn kite_theory() -> Value {
    json!([{ "axis": "artist", "not": false, "value": { "kind": "any_of", "values": ["Kite Theory"] } }])
}

/// alice's crate `name` over Glass Harbour: its id.
async fn crate_of(l: &Late, name: &str) -> String {
    let (status, made) = send(&l.w, &l.w.session("alice"), Method::POST, "/api/crates", json!({ "name": name, "conditions": glass_harbour() })).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    made["id"].as_str().unwrap().to_string()
}

/// The crate's entity as `cookie` reads it (the editor's and the sheet's one answer).
async fn crate_got(l: &Late, cookie: &str, id: &str) -> (StatusCode, Value) {
    send(&l.w, cookie, Method::GET, &format!("/api/crates/{id}"), Value::Null).await
}

/// What changed since `since` of these kinds, as `cookie`'s device asks: (kind, id, op).
async fn changes(l: &Late, cookie: &str, since: i64, kinds: &str) -> Vec<(String, String, String)> {
    let (status, a) = send(&l.w, cookie, Method::GET, &format!("/api/changes?since={since}&kinds={kinds}"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{a}");
    a["changes"].as_array().unwrap_or_else(|| panic!("changes, not a reset: {a}")).iter().map(|c| (c["kind"].as_str().unwrap().to_string(), c["id"].as_str().unwrap().to_string(), c["op"].as_str().unwrap().to_string())).collect()
}

fn rev(l: &Late) -> i64 {
    l.w.served.userdata.change_rev().unwrap()
}

/// alice's crate cards as her Crates page reads them: (id, name, count).
async fn cards(l: &Late, cookie: &str) -> Vec<(String, String, u64)> {
    let (status, cards) = send(&l.w, cookie, Method::GET, "/api/crates", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{cards}");
    cards.as_array().unwrap().iter().map(|c| (c["id"].as_str().unwrap().to_string(), c["name"].as_str().unwrap_or_default().to_string(), c["counts"]["all"].as_u64().unwrap_or(0))).collect()
}

/// CT6, the change log's `crate` kind. Given alice's crates Dub and Night (Glass Harbour), read on her tablet; When on her phone she
/// renames Dub to "Dub Nights" and changes its conditions (Kite Theory), then deletes Night; Then the change log holds a `crate` row of
/// alice's for each (item the crate's id: Dub changed, Night deleted), which her tablet reads since its rev; the tablet's Crates page
/// and open sheet read again at it: "Dub Nights" with its new count, Night gone and its sheet in its gone state. bob's device is told
/// neither. Never the Crates page waiting for a playlist's change to show a crate's. Red first: no `crate` kind in the change log.
#[tokio::test]
async fn a_crate_change_is_logged_for_its_account() {
    let l = world("ct6-log").await;
    let (alice, bob) = (l.w.session("alice"), l.w.session("bob"));
    let (dub, night) = (crate_of(&l, "Dub").await, crate_of(&l, "Night").await);
    let (status, read) = crate_got(&l, &alice, &dub).await;
    assert_eq!(status, StatusCode::OK, "{read}");
    let since = rev(&l);
    // On her phone.
    let edit = json!({ "name": "Dub Nights", "conditions": kite_theory(), "rev": read["rev"] });
    let (status, saved) = send(&l.w, &alice, Method::PUT, &format!("/api/crates/{dub}"), edit).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (status, gone) = send(&l.w, &alice, Method::DELETE, &format!("/api/crates/{night}"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{gone}");
    // Stored: the change log's rows, alice's.
    let told = changes(&l, &alice, since, "crate").await;
    assert!(told.contains(&("crate".into(), dub.clone(), "changed".into())), "Dub's change, alice's: {told:?}");
    assert!(told.contains(&("crate".into(), night.clone(), "deleted".into())), "Night deleted, alice's: {told:?}");
    assert!(changes(&l, &bob, since, "crate").await.is_empty(), "bob's device is told none of alice's crates");
    // Her tablet reads again at it.
    let now = cards(&l, &alice).await;
    let dub_card = now.iter().find(|(id, _, _)| *id == dub).unwrap_or_else(|| panic!("Dub among {now:?}"));
    assert_eq!((dub_card.1.as_str(), dub_card.2), ("Dub Nights", 1), "the new name and count (Kite Theory's one track): {now:?}");
    assert!(!now.iter().any(|(id, _, _)| *id == night), "Night gone from her Crates page: {now:?}");
    let (status, sheet) = crate_got(&l, &alice, &night).await;
    assert_eq!((status, sheet["error"].as_str()), (StatusCode::NOT_FOUND, Some("That crate is gone.")), "Night's open sheet: its gone state: {sheet}");
}

/// CT6, the stale edit (T-DC1b-19). Given Dub's editor open on alice's tablet (read at its rev); When on her phone she renames Dub to
/// "Dub Nights" and changes its conditions, then the tablet saves "Dub Evening"; Then the tablet's save is refused as a playlist's stale
/// edit is, in a crate's words, and Dub stays as the phone left it; the editor reads the newer name and conditions, and a save at that
/// rev lands. Never the tablet's save silently replacing the phone's change, a save saying no rev among them. Red first: `crate_save`
/// replaced whole.
#[tokio::test]
async fn a_stale_crate_edit_is_refused() {
    let l = world("ct6-stale").await;
    let alice = l.w.session("alice");
    let dub = crate_of(&l, "Dub").await;
    let (_, tablet) = crate_got(&l, &alice, &dub).await;
    let (_, phone) = crate_got(&l, &alice, &dub).await;
    let (status, saved) = send(&l.w, &alice, Method::PUT, &format!("/api/crates/{dub}"), json!({ "name": "Dub Nights", "conditions": kite_theory(), "rev": phone["rev"] })).await;
    assert_eq!(status, StatusCode::OK, "the phone's save: {saved}");
    assert!(saved["rev"].as_i64().is_some_and(|r| r > phone["rev"].as_i64().unwrap()), "its answer carries the rev it made: {saved}");
    let stale = json!({ "name": "Dub Evening", "conditions": glass_harbour(), "rev": tablet["rev"] });
    let (status, refused) = send(&l.w, &alice, Method::PUT, &format!("/api/crates/{dub}"), stale).await;
    assert_eq!((status, refused["error"].as_str()), (StatusCode::CONFLICT, Some("The crate changed meanwhile: look at it again.")), "the tablet's save refused: {refused}");
    let kept = l.w.app.playlists.crate_stores().of(Some("alice")).unwrap().list().await.unwrap().into_iter().find(|c| c.id == dub).unwrap();
    assert_eq!(kept.name, "Dub Nights", "stored: the phone's change kept");
    // "Artist is" kept by the artist's id (UPG.4), named by the answer's `names`.
    let stored = serde_json::to_value(&kept.conditions).unwrap()[0]["value"]["values"].clone();
    let (status, none) = send(&l.w, &alice, Method::PUT, &format!("/api/crates/{dub}"), json!({ "name": "Dub Evening", "conditions": glass_harbour() })).await;
    assert!(!status.is_success(), "a save saying no rev never replaces: {status} {none}");
    let (_, again) = crate_got(&l, &alice, &dub).await;
    assert_eq!(again["name"], "Dub Nights", "the editor reads the newer name: {again}");
    assert_eq!(again["conditions"][0]["value"]["values"], stored, "and the newer conditions, as stored: {again}");
    let named: Vec<&str> = stored.as_array().unwrap().iter().filter_map(|id| again["names"][id.as_str().unwrap()]["name"].as_str()).collect();
    assert_eq!(named, ["Kite Theory"], "stored: the phone's conditions, Kite Theory: {again}");
    let (status, saved) = send(&l.w, &alice, Method::PUT, &format!("/api/crates/{dub}"), json!({ "name": "Dub Evening", "conditions": kite_theory(), "rev": again["rev"] })).await;
    assert_eq!(status, StatusCode::OK, "a save at the rev it read lands: {saved}");
}

/// CT6 closes DC1b.3's IS2 gap. Given alice's Insights read (Listed in crates counting her crate Dub's Glass Harbour tracks); When she
/// changes Dub to Kite Theory; Then Insights answers fresh at once: Listed counts Kite Theory's one track. Never Listed stale after a
/// crate's edit. Red first: a crate's change moved no rev, and Insights kept its report.
#[tokio::test]
async fn insights_listed_follows_a_crate_edit_at_once() {
    let l = world("ct6-is2").await;
    let alice = l.w.session("alice");
    let dub = crate_of(&l, "Dub").await;
    let insights = || async {
        let (status, i) = send(&l.w, &alice, Method::GET, "/api/insights", Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{i}");
        i["playlists"]["library_tracks_in_crates"].clone()
    };
    assert_eq!(insights().await, 2, "Dub's Glass Harbour tracks: Night Ferry's and Signal's");
    let (_, read) = crate_got(&l, &alice, &dub).await;
    let (status, saved) = send(&l.w, &alice, Method::PUT, &format!("/api/crates/{dub}"), json!({ "name": "Dub", "conditions": kite_theory(), "rev": read["rev"] })).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(insights().await, 1, "Listed in crates counted at once: Kite Theory's one track");
}

/// A track's state as a sheet reads it (`/api/track/{source}/{id}/playlists`): its heart, and the playlists it may tick with each one's
/// tick.
async fn track_state(l: &Late, cookie: &str, song: &str) -> (Option<bool>, Vec<(String, bool)>) {
    let (status, s) = send(&l.w, cookie, Method::GET, &format!("/api/track/cratarr/{song}/playlists"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{s}");
    (s["favorite"].as_bool(), s["playlists"].as_array().unwrap().iter().map(|p| (p["id"].as_str().unwrap().to_string(), p["member"].as_bool().unwrap())).collect())
}

/// TK11's server half. Given alice's sheet for Night Ferry's track 3 open on her tablet, at Add to playlist; When on her phone she
/// hearts it, adds it to Late, then deletes Late; Then each change is in the change log for her tablet to read again at (`favourite`
/// `track:cratarr/<id>`, `playlist` Late changed, then deleted), and the state the sheet reads again shows the heart on, Late ticked,
/// then Late gone; a tick on Late sent after its deletion is answered by its gone state, and nothing is made. Never a gone playlist
/// ticked without its gone answer. Red first: a tick on a deleted playlist's id reached a playlist named by the id.
#[tokio::test]
async fn an_open_track_sheet_follows_its_track() {
    let l = world("tk11").await;
    // As `main` sets it: Cratarr's own source answers a track (its state, its heart) from the server's view.
    let _instance = wired(&l).await;
    let alice = l.w.session("alice");
    let song = l.night_song.clone();
    let (status, made) = send(&l.w, &alice, Method::POST, "/api/playlists", json!({ "name": "Late" })).await;
    assert!(status.is_success(), "{made}");
    let late = made["playlist"].as_str().unwrap().to_string();
    let (heart, ticks) = track_state(&l, &alice, &song).await;
    assert_eq!((heart, ticks.clone()), (Some(false), vec![(late.clone(), false)]), "the tablet's sheet at open");
    let since = rev(&l);
    // On her phone: the heart.
    let (status, a) = send(&l.w, &alice, Method::POST, &format!("/api/track/cratarr/{song}/favorite?on=true"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{a}");
    let told = changes(&l, &alice, since, "favourite,playlist").await;
    assert!(told.contains(&("favourite".into(), format!("track:cratarr/{song}"), "changed".into())), "the heart told: {told:?}");
    assert_eq!(track_state(&l, &alice, &song).await.0, Some(true), "the heart on, read again");
    // Added to Late.
    let since = rev(&l);
    let (status, a) = send(&l.w, &alice, Method::POST, &format!("/api/track/cratarr/{song}/playlists/{late}?member=true"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{a}");
    assert!(changes(&l, &alice, since, "playlist").await.contains(&("playlist".into(), late.clone(), "changed".into())), "Late's change told");
    assert_eq!(track_state(&l, &alice, &song).await.1, vec![(late.clone(), true)], "Late ticked, read again");
    // Late deleted.
    let since = rev(&l);
    let (status, a) = send(&l.w, &alice, Method::DELETE, &format!("/api/playlists/{late}"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{a}");
    assert!(changes(&l, &alice, since, "playlist").await.contains(&("playlist".into(), late.clone(), "deleted".into())), "Late's deletion told");
    assert!(track_state(&l, &alice, &song).await.1.is_empty(), "Late gone from the step, read again");
    // The tablet's tick, sent between the deletion and its update.
    let (status, a) = send(&l.w, &alice, Method::POST, &format!("/api/track/cratarr/{song}/playlists/{late}?member=true"), Value::Null).await;
    assert_eq!((status, a["error"].as_str()), (StatusCode::NOT_FOUND, Some("That playlist is gone.")), "the tick answered by Late's gone state: {a}");
    let own = l.w.app.playlists.lib().store_for(Some("alice")).unwrap().snapshot().await.unwrap().into_iter().map(|(n, _, _)| n).collect::<Vec<_>>();
    assert!(own.is_empty(), "nothing made by the tick: {own:?}");
}

/// PK6's server half and its guard. Given alice's sheet for bob's Gym (shared) open, Gym kept on her phone; When bob unshares Gym (one
/// run) or deletes it (another), and alice taps Copy to my playlists, then Play; Then her device is told Gym gone (the change log's
/// `playlist` kind, deleted for her), its sheet's answer is not there, Copy and Play are answered by the gone state: nothing copied,
/// nothing to play; her phone's next sync is answered with Gym's gone state and no tracks, so it keeps the files it holds (T-DC1b-27).
/// Never a copy made of a playlist no longer shared with her; a sync answer that empties what the phone holds. Guard: `reach`'s refusal.
#[tokio::test]
async fn a_playlist_gone_while_its_sheet_is_open() {
    for (run, gone) in [("pk6-unshare", false), ("pk6-delete", true)] {
        let l = world(run).await;
        // As `main` wires it: a playlist's writes are logged by the hook its library gives each store (decision 0087).
        let _instance = wired(&l).await;
        let (alice, bob) = (l.w.session("alice"), l.w.session("bob"));
        let gym = l.made(Some("bob"), "Gym", &[l.signal.clone(), l.night.clone()]).await;
        l.w.served.userdata.set_playlist_shared(&cratarr_domain::ids::PlaylistKey::Id(cratarr_domain::ids::PlaylistId::from_raw(gym.clone())), true).unwrap();
        let (status, sheet) = send(&l.w, &alice, Method::GET, &format!("/api/playlists/{gym}"), Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{run}: alice's sheet for Gym: {sheet}");
        let kept = json!({ "items": [{ "kind": "playlist", "source": "cratarr", "id": gym }] });
        let (status, synced) = send(&l.w, &alice, Method::POST, "/api/kept", kept.clone()).await;
        assert!(status.is_success() && synced["items"][0]["tracks"].as_array().is_some_and(|t| !t.is_empty()), "{run}: Gym kept on her phone: {synced}");
        let since = rev(&l);
        let (status, a) = if gone {
            send(&l.w, &bob, Method::DELETE, &format!("/api/playlists/{gym}"), Value::Null).await
        } else {
            send(&l.w, &bob, Method::PUT, &format!("/api/playlists/{gym}/shared"), json!({ "shared": false })).await
        };
        assert!(status.is_success(), "{run}: {a}");
        assert!(changes(&l, &alice, since, "playlist").await.contains(&("playlist".into(), gym.clone(), "deleted".into())), "{run}: her device told Gym gone");
        let (status, sheet) = send(&l.w, &alice, Method::GET, &format!("/api/playlists/{gym}"), Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{run}: her sheet's answer: not there: {sheet}");
        let before = l.w.app.playlists.lib().store_for(Some("alice")).unwrap().snapshot().await.unwrap().into_iter().map(|(n, _, _)| n).collect::<Vec<_>>();
        let (status, copy) = send(&l.w, &alice, Method::POST, &format!("/api/playlists/{gym}/copy"), Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{run}: Copy answered by the gone state: {copy}");
        assert_eq!(l.w.app.playlists.lib().store_for(Some("alice")).unwrap().snapshot().await.unwrap().into_iter().map(|(n, _, _)| n).collect::<Vec<_>>(), before, "{run}: nothing copied");
        let ask = json!({ "what": { "kind": "playlist", "id": gym }, "how": "play" });
        let (status, play) = send(&l.w, &alice, Method::POST, "/api/play?source=cratarr", ask).await;
        assert!(!status.is_success() && play["tracks"].as_array().is_none_or(Vec::is_empty), "{run}: Play answered by the gone state, nothing to play: {status} {play}");
        let (status, synced) = send(&l.w, &alice, Method::POST, "/api/kept", kept).await;
        assert!(status.is_success(), "{run}: {synced}");
        let item = &synced["items"][0];
        assert!(item["error"].is_string() && item.get("tracks").is_none() && item.get("version").is_none(), "{run}: the next sync: Gym's gone state, no tracks, so the phone keeps its files: {item}");
    }
}

/// The names of an entity's actions and links marked as working away.
fn away(e: &Value) -> BTreeSet<String> {
    ["actions", "links"]
        .iter()
        .flat_map(|k| e[*k].as_array().cloned().unwrap_or_default())
        .filter(|a| a["away"] == true)
        .filter_map(|a| a["name"].as_str().map(str::to_string))
        .collect()
}

/// TK12's kept entities. Given alice keeps Drive (Night Ferry's track 3, Two Rooms') and her crate Dub on her phone; she opened Night
/// Ferry's track's sheet while reachable, never Two Rooms'; When the phone syncs (`/api/kept`), Then each kept item's answer carries
/// its own entity (Drive's, Dub's) and each kept track's entity as its list opens it, with the server's `away` marks: Two Rooms' track,
/// never opened, offers today's whole away set as Night Ferry's does (Play next, Add to queue, Go to its record and artist, Favourite,
/// Rating, the two Excludes, Add to playlist, Remove from Drive, the web searches), and Not in this crate from Dub. Each kept entity
/// is the one the track's route answers. Never an entry marked away that the route's entity doesn't mark. Red first: the kept answer
/// carried tracks and a version, no entity.
#[tokio::test]
async fn the_kept_answer_carries_each_kept_entity() {
    let l = world("tk12-kept").await;
    let alice = l.w.session("alice");
    let drive = l.made(Some("alice"), "Drive", &[l.night.clone(), l.two.clone()]).await;
    let dub = crate_of(&l, "Dub").await;
    let two_song = l.w.app.library.catalogue().track_of_line(&l.two).unwrap();
    let ask = json!({ "items": [{ "kind": "playlist", "source": "cratarr", "id": drive }, { "kind": "crate", "source": "cratarr", "id": dub }] });
    let (status, kept) = send(&l.w, &alice, Method::POST, "/api/kept", ask).await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    let (drive_kept, dub_kept) = (&kept["items"][0], &kept["items"][1]);
    assert_eq!(drive_kept["entity"]["class"], "playlist", "Drive's own entity: {drive_kept}");
    let marked = away(&drive_kept["entity"]);
    for name in ["play", "view", "favourite", "rename"] {
        assert!(marked.contains(name), "Drive's {name} works away: {marked:?}");
    }
    let whole = ["play_next", "add_to_queue", "go_record", "go_artist", "favourite", "rating", "exclude_everywhere", "exclude_artist_everywhere", "add_to_playlist", "remove_from_list", "web_search", "genius_search"];
    for song in [&l.night_song, &two_song] {
        let e = &drive_kept["entities"][song.as_str()];
        assert_eq!(e["class"], "track", "{song}'s entity kept with Drive: {drive_kept}");
        let marked = away(e);
        for name in whole {
            assert!(marked.contains(name), "{song} from Drive: {name} works away: {marked:?}");
        }
        let (status, route) = send(&l.w, &alice, Method::GET, &format!("/api/tracks/cratarr/{song}?from=playlist&in={drive}"), Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{route}");
        assert_eq!((&e["actions"], &e["links"], &e["sections"]), (&route["actions"], &route["links"], &route["sections"]), "{song}: the kept entity is the route's");
    }
    assert_eq!(dub_kept["entity"]["class"], "crate", "Dub's own entity: {dub_kept}");
    let night = &dub_kept["entities"][l.night_song.as_str()];
    assert!(away(night).contains("not_in_crate"), "Glass Harbour not in this crate, from Dub, works away: {night}");
}

/// The world as `main` wires it: the switches its server's (`switches::read_from`); its playlists' write hook its library's (each store
/// the Library makes tells its server's change log, decision 0087); the stand-ins' one-test lock held (`Instance`).
async fn wired(l: &Late) -> crate::artists_dc3a2::Instance {
    cratarr_store::app::switches::read_from(l.w.served.userdata.clone());
    crate::artists_dc3a2::Instance::set(&l.w).await
}

/// alice saves Dub as `name` at the rev `read` (the editor's): the answer's status and body.
async fn save_at(l: &Late, read: &Value, dub: &str, name: &str) -> (StatusCode, Value) {
    send(&l.w, &l.w.session("alice"), Method::PUT, &format!("/api/crates/{dub}"), json!({ "name": name, "conditions": kite_theory(), "rev": read })).await
}

/// alice's crate `id`'s name as stored.
async fn stored(l: &Late, id: &str) -> String {
    l.w.app.playlists.crate_stores().of(Some("alice")).unwrap().list().await.unwrap().into_iter().find(|c| c.id == id).unwrap().name
}

/// DC1b.4's leftover (CT6, T-DC1b-19): the stale check and the write are one step. Given Dub's editor open on alice's phone and her
/// tablet, both read at one rev; When both save at once; Then one lands and the other is refused as stale, in a crate's words, and Dub
/// is the one that landed. Never two saves read at one rev both passing. Red first: the rev was read, then the crate saved, each in
/// its own step (crates.rs `crate_edit`).
#[tokio::test]
async fn two_saves_at_once_never_both_pass() {
    let l = world("ct6-once").await;
    let alice = l.w.session("alice");
    let dub = crate_of(&l, "Dub").await;
    let (_, read) = crate_got(&l, &alice, &dub).await;
    let ((a, a_said), (b, b_said)) = tokio::join!(save_at(&l, &read["rev"], &dub, "Dub Phone"), save_at(&l, &read["rev"], &dub, "Dub Tablet"));
    let mut statuses = vec![a, b];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT], "one lands, one is refused: {a_said} {b_said}");
    let refused = if a == StatusCode::CONFLICT { &a_said } else { &b_said };
    assert_eq!(refused["error"].as_str(), Some("The crate changed meanwhile: look at it again."), "{refused}");
    let landed = if a == StatusCode::OK { "Dub Phone" } else { "Dub Tablet" };
    assert_eq!(stored(&l, &dub).await, landed, "stored: the one that landed");
}

/// DC1b.4's leftover (CT6, T-DC1b-19): a pruned `crate` row never reads as "never changed". Given Dub's editor open on alice's tablet
/// (read at its rev), and her phone's rename landed since; When the change log is pruned past the rename (its 30 days gone) and the
/// tablet saves; Then the save is refused as stale (the log can't tell what changed below its floor), and a save read after the prune
/// lands. Never a save read before the floor replacing a change unseen. Red first: no row read as no change (`live::stale`).
#[tokio::test]
async fn a_pruned_crate_row_never_reads_as_never_changed() {
    let l = world("ct6-pruned").await;
    let alice = l.w.session("alice");
    let dub = crate_of(&l, "Dub").await;
    let (_, tablet) = crate_got(&l, &alice, &dub).await;
    let (_, phone) = crate_got(&l, &alice, &dub).await;
    let (status, saved) = save_at(&l, &phone["rev"], &dub, "Dub Nights").await;
    assert_eq!(status, StatusCode::OK, "the phone's rename: {saved}");
    let later = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 + 31 * 24 * 3600;
    assert!(l.w.served.userdata.forget_old_offline(later).unwrap() > 0, "the log pruned past the rename");
    let (status, refused) = save_at(&l, &tablet["rev"], &dub, "Dub Evening").await;
    assert_eq!((status, refused["error"].as_str()), (StatusCode::CONFLICT, Some("The crate changed meanwhile: look at it again.")), "the tablet's save, read below the floor: {refused}");
    assert_eq!(stored(&l, &dub).await, "Dub Nights", "stored: the phone's rename kept");
    let (_, again) = crate_got(&l, &alice, &dub).await;
    let (status, saved) = save_at(&l, &again["rev"], &dub, "Dub Evening").await;
    assert_eq!(status, StatusCode::OK, "a save read after the prune lands: {saved}");
}

/// `cookie` sets (`Some`) or removes (`None`) its picture of crate `id`: the status.
async fn picture(l: &Late, cookie: &str, id: &str, png: Option<&[u8]>) -> StatusCode {
    let req = axum::http::Request::builder()
        .method(if png.is_some() { Method::PUT } else { Method::DELETE })
        .uri(format!("/api/crates/{id}/image"))
        .header("cookie", cookie)
        .header("content-type", "image/png")
        .body(axum::body::Body::from(png.map(<[u8]>::to_vec).unwrap_or_default()))
        .unwrap();
    tower::ServiceExt::oneshot(l.w.router.clone(), req).await.unwrap().status()
}

/// DC1b.4's leftover (CT6, CT4): a crate's picture is kept of it, so its change is a `crate` row. Given alice's Dub and the fixed crate
/// Unlisted, read on her tablet; When on her phone she sets Dub's picture, then her own of Unlisted, then removes Dub's; Then the change
/// log holds a `crate` row of alice's for each, which her tablet reads since its rev; bob's device is told none. Never a picture
/// changed with no row (the tablet's card showing the old one). Red first: only writes through crates.json told the log.
#[tokio::test]
async fn a_crates_picture_change_is_logged() {
    let l = world("ct6-picture").await;
    let (alice, bob) = (l.w.session("alice"), l.w.session("bob"));
    let dub = crate_of(&l, "Dub").await;
    let png = crate::entities_dc1b::TINY_PNG;
    let since = rev(&l);
    assert!(picture(&l, &alice, &dub, Some(&png)).await.is_success());
    let told = changes(&l, &alice, since, "crate").await;
    assert!(told.contains(&("crate".into(), dub.clone(), "changed".into())), "Dub's picture set, alice's row: {told:?}");
    let since = rev(&l);
    assert!(picture(&l, &alice, "unlisted", Some(&png)).await.is_success());
    assert_eq!(changes(&l, &alice, since, "crate").await, [("crate".to_string(), "unlisted".to_string(), "changed".to_string())], "her own picture of a fixed crate");
    let since = rev(&l);
    assert!(picture(&l, &alice, &dub, None).await.is_success());
    assert_eq!(changes(&l, &alice, since, "crate").await, [("crate".to_string(), dub.clone(), "changed".to_string())], "Dub's picture removed");
    assert!(changes(&l, &bob, 0, "crate").await.iter().all(|(_, id, _)| *id != dub && id != "unlisted"), "bob's device told none of alice's pictures");
}

/// DC1b.4's leftover (T-DC1b-7, PK3): Not in this crate and the other crate doors say a crate's words for a crate that isn't there.
/// Given alice's crate Night, deleted since her sheet read it; When her sheet's doors are asked of it (Not in this crate, its take
/// back, its rows, Save as playlist, what it left out by hand, its fit, its favourites, its picture), and a Sounds like crate whose
/// seed isn't there; Then each answers "That crate is gone.", 404. Never "unknown playlist" for a crate. Red first: crates.rs:1635,
/// :1659, :103.
#[tokio::test]
async fn the_crate_doors_say_a_gone_crate_is_gone() {
    let l = world("ct6-doors").await;
    let alice = l.w.session("alice");
    let night = crate_of(&l, "Night").await;
    let (status, gone) = send(&l.w, &alice, Method::DELETE, &format!("/api/crates/{night}"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{gone}");
    let doors: [(Method, String, Value); 9] = [
        (Method::POST, format!("/api/crates/{night}/not-artist"), json!({ "name": "Glass Harbour" })),
        (Method::DELETE, format!("/api/crates/{night}/not-artist/glass%20harbour"), Value::Null),
        (Method::GET, format!("/api/crates/{night}"), Value::Null),
        (Method::GET, format!("/api/crates/{night}/rows"), Value::Null),
        (Method::POST, format!("/api/crates/{night}/playlist"), json!({ "name": "From Night" })),
        (Method::GET, format!("/api/crates/{night}/left-out"), Value::Null),
        (Method::GET, format!("/api/crates/{night}/fit"), Value::Null),
        (Method::PUT, format!("/api/crates/{night}/favourites"), json!({ "favourites": "only" })),
        (Method::GET, "/api/crates/like:al-999999".to_string(), Value::Null),
    ];
    let mut said = Vec::new();
    for (method, path, body) in doors {
        let (status, a) = send(&l.w, &alice, method.clone(), &path, body).await;
        said.push(format!("{method} {path}: {status} {a}"));
        assert!(!a.to_string().contains("unknown playlist"), "never a playlist's words: {method} {path}: {a}");
        assert_eq!((status, a["error"].as_str()), (StatusCode::NOT_FOUND, Some("That crate is gone.")), "{method} {path}: {a}");
    }
    assert_eq!(picture(&l, &alice, &night, Some(&crate::entities_dc1b::TINY_PNG)).await, StatusCode::NOT_FOUND, "its picture: {said:?}");
}
