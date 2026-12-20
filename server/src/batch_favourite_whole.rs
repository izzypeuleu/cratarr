//! Several playlists hearted at once through the router `main` serves (issue #4): an id no playlist has is refused with why, as
//! a single heart's is, never answered done; the others are hearted. The world is SCENARIOS-DC1b LC11's (`lists_dc1b`): alice's
//! "Late". No outside service is asked.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::lists_dc1b::{send, world};

/// alice hearts "Late" and an id no playlist has: "Late" done, the other refused; her hearts hold "Late" alone.
#[tokio::test]
async fn a_batch_heart_refuses_an_id_no_playlist_has() {
    let l = world("batch-heart-none").await;
    let late = l.made(Some("alice"), "Late", &[l.night.clone(), l.two.clone()]).await;
    let alice = l.w.session("alice");
    let (status, hearted) = send(&l.w, &alice, Method::POST, "/api/batch/playlists/favorite", json!({ "ids": [late, "pl-none"], "on": true })).await;
    assert_eq!(status, StatusCode::OK, "{hearted}");
    assert_eq!(hearted["done"], json!([late]), "{hearted}");
    let failed: Vec<_> = hearted["failed"].as_array().into_iter().flatten().map(|f| f["id"].as_str()).collect();
    assert_eq!(failed, [Some("pl-none")], "{hearted}");
    let (_, hearts) = send(&l.w, &alice, Method::GET, "/api/playlists/favorites", Value::Null).await;
    assert_eq!((&hearts[&late], &hearts["pl-none"]), (&json!(true), &Value::Null), "{hearts}");
}
