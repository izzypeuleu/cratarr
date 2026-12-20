//! A player's heart through the router `main` serves (issue #3): the players' own route (`/api/library/tracks/{track}/favourite`,
//! a Subsonic-style client's or the app's) hearts a track, and a crate kept on favourites alone has it at once, as after the page's
//! heart. The world is SCENARIOS-DC1b LC11's (`lists_dc1b`): alice's crate over Glass Harbour holds Night Ferry's track 3 and
//! Signal's. No outside service is asked.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::lists_dc1b::{Late, send, world};

/// alice's crate "Harbour" over Glass Harbour's tracks, kept on her favourites alone: its id.
async fn favourites_only(l: &Late) -> String {
    let alice = l.w.session("alice");
    let conditions = json!([{ "axis": "artist", "not": false, "value": { "kind": "any_of", "values": ["Glass Harbour"] } }]);
    let (status, made) = send(&l.w, &alice, Method::POST, "/api/crates", json!({ "name": "Harbour", "conditions": conditions })).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    let id = made["id"].as_str().unwrap_or_else(|| panic!("{made}")).to_string();
    let (status, set) = send(&l.w, &alice, Method::PUT, &format!("/api/crates/{id}/favourites"), json!({ "favourites": "only" })).await;
    assert_eq!(status, StatusCode::OK, "{set}");
    id
}

/// How many tracks the crate's rows hold for alice.
async fn rows(l: &Late, id: &str) -> u64 {
    let (status, rows) = send(&l.w, &l.w.session("alice"), Method::GET, &format!("/api/crates/{id}/rows?limit=500"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{rows}");
    rows["total"].as_u64().unwrap_or_else(|| panic!("a total: {rows}"))
}

/// Hearted by the players' route, Night Ferry's track 3 is in the favourites-only crate at once; unhearted, out again.
#[tokio::test]
async fn a_players_heart_reaches_a_favourites_crate_at_once() {
    let l = world("player-heart-crate").await;
    let id = favourites_only(&l).await;
    assert_eq!(rows(&l, &id).await, 0, "none a favourite yet");
    let (alice, path) = (l.w.session("alice"), format!("/api/library/tracks/{}/favourite", l.night_song));
    let (status, said) = send(&l.w, &alice, Method::POST, &path, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{said}");
    assert_eq!(rows(&l, &id).await, 1, "her favourite, Night Ferry's track 3");
    let (status, said) = send(&l.w, &alice, Method::DELETE, &path, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{said}");
    assert_eq!(rows(&l, &id).await, 0, "a favourite no more");
}
