//! SCENARIOS-DC1b UG3 (the choices keyed by a playlist follow to its id at 0.18's step), its server's half, through the router `main`
//! serves: the account's `pinned` kept by a 0.15 key (a playlist's name, `owner/name` another's) is kept by the playlist's id once
//! the step runs, and so is the sync's link (the ruling, DC1b.6); what a device keeps by a key (its `crateViews`) stays the device's, followed at its first read
//! by what `GET /api/playlists/moved` answers.

use cratarr_domain::ids::AccountId;
use axum::http::{Method, StatusCode};
use cratarr_store::sync_state::Kind;
use serde_json::{Value, json};

use crate::lists_dc1b::send;
use crate::whole_router::Whole;

/// Each account's `pinned` as kept.
fn pinned(w: &Whole) -> Vec<(String, Value)> {
    w.served.userdata.preference_rows(&["pinned"]).unwrap().into_iter().map(|(a, _, v)| (a, v)).collect()
}

/// UG3. Given a 0.17 server: root's Evening and alice's Drive, brought in by 0.16 from their 0.15 keys (`Evening`, `alice/Drive`);
/// root's `pinned` holding `Evening` beside a word crate, alice's holding `alice/Drive` and her crate Dub; Evening shared with the
/// media servers by a link 0.17 kept by its name, with its copy in an account's (a row of `links`), and a link of a name no playlist
/// had. When the step runs; Then each `pinned` holds the playlists' ids in their places (the crates' as they were); the links are kept
/// by Evening's id (the ruling, DC1b.6), the nameless one dropped and listed; Evening's sheet shows its link, and after
/// a rename to Dusk the link is still kept by its id and shown on Dusk's sheet (the sync reads the name now from the id; the server
/// copy's rename is sync.rs's `a_link_is_kept_by_the_playlists_id_and_a_rename_carries_it`, with the stand-in). The device's half is
/// answered: `GET /api/playlists/moved` still leads alice's `alice/Drive` to Drive's id. A second run moves nothing. Never a choice
/// followed only when the Playlists page first shows; a device's `crateViews` sent to the server to be keyed (no preference of that
/// name is kept); a link read by a name. Red first: the step leaves the links by name (DC1b-5-REPORT.md).
#[tokio::test]
async fn the_017_playlist_keys_follow_to_ids_at_the_step() {
    let w = Whole::open_own_with_data("ug3").await;
    w.served.users.from_directory("alice", false, None).unwrap();
    let (root_store, alice_store) = (w.app.playlists.lib().store_for(None).unwrap(), w.app.playlists.lib().store_for(Some("alice")).unwrap());
    root_store.create("Evening").await.unwrap();
    alice_store.create("Drive").await.unwrap();
    let (evening, drive) = (root_store.key("Evening").as_str().to_string(), alice_store.key("Drive").as_str().to_string());
    let ud = w.app.playlists.lib().playlists_db().clone();
    ud.moved_for_tests("Evening", &cratarr_domain::ids::PlaylistId::from_raw(evening.clone())).unwrap();
    ud.moved_for_tests("alice/Drive", &cratarr_domain::ids::PlaylistId::from_raw(drive.clone())).unwrap();
    let root = w.served.users.owner().expect("the first administrator");
    w.served.userdata.set_preference(&AccountId::from_raw(root.clone()) /* I2: server next */, "pinned", &json!(["Evening", "genre:Electronic"]), 1).unwrap();
    w.served.userdata.set_preference(&AccountId::from_raw("alice"), "pinned", &json!(["c19a0000001", "alice/Drive"]), 1).unwrap();
    let state = w.app.playlists.sync().state_for_tests();
    state.put_017_target_for_tests("Evening", &Kind::Shared);
    state.put_017_link_for_tests("srv", "bob", "Evening");
    state.put_017_target_for_tests("Never a playlist", &Kind::Shared);

    let report = crate::artists_upg::stores(&w).await.expect("the step ran");

    let now = pinned(&w);
    let of = |who: &str| now.iter().find(|(a, _)| a == who).map(|(_, v)| v.clone()).unwrap_or_default();
    assert_eq!(of(&root), json!([evening, "genre:Electronic"]), "root's pin of Evening by its id, in its place: {now:?}");
    assert_eq!(of("alice"), json!(["c19a0000001", drive]), "alice's pin of Drive by its id, her crate's as it was: {now:?}");
    // The links: by Evening's id, the nameless one dropped and listed.
    assert_eq!((state.target_keys_for_tests(), state.link_keys_for_tests()), (vec![evening.clone()], vec![evening.clone()]), "the links kept by Evening's id: {report}");
    assert_eq!(report["playlist_keys"]["links"], json!({ "moved": 2, "dropped": ["Never a playlist"] }), "{report}");
    let shown = |e: &Value| e["properties"]["links"].as_array().is_some_and(|l| l.iter().any(|k| k["target"] == "shared"));
    let (status, e) = send(&w, &w.session("me"), Method::GET, &format!("/api/playlists/{evening}"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{e}");
    assert!(shown(&e), "Evening's sheet shows its link: {e}");
    // A rename after the step keeps the link (by its id) and shows it on Dusk's sheet.
    let (status, r) = send(&w, &w.session("me"), Method::POST, &format!("/api/playlists/{evening}/rename"), json!({ "to": "Dusk" })).await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(state.target_keys_for_tests(), vec![evening.clone()], "a rename leaves the link by its id");
    assert!(state.targets().unwrap().iter().any(|t| t.playlist == "Dusk" && t.kind == Kind::Shared), "read by its name now: Dusk");
    let (_, e) = send(&w, &w.session("me"), Method::GET, &format!("/api/playlists/{evening}"), Value::Null).await;
    assert!(e["properties"]["name"] == "Dusk" && shown(&e), "Dusk's sheet shows the link: {e}");
    // The device's half: what it keeps by a key (its `crateViews`) it follows at its first read, by what the server answers.
    let (status, moved) = send(&w, &w.session("alice"), Method::GET, "/api/playlists/moved", Value::Null).await;
    assert_eq!((status, moved["alice/Drive"].as_str()), (StatusCode::OK, Some(drive.as_str())), "{moved}");
    let (status, _) = send(&w, &w.session("alice"), Method::PUT, "/api/me/preferences/crateViews", json!({ "value": {}, "changed": 1 })).await;
    assert!(!status.is_success(), "a device's crate views are never kept by the server: {status}");
    // Once.
    assert!(crate::artists_upg::stores(&w).await.is_none(), "done once");
    assert_eq!(pinned(&w), now, "a second run moves nothing");
    assert_eq!(state.target_keys_for_tests(), vec![evening], "nor the links");
}
