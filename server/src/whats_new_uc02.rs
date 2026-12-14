//! What's New, the server's half (UC02, UC-Q2 (a), UC-Q3 (a)), through the router `main` serves: the running release's notes, unread for
//! each account until it marks this version seen, each account's own. Red first: no route answered `/api/whats-new` (found
//! 2026-12-03: the page's sheet and its dot never showed anything).

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::lists_dc1b::send;
use crate::whole_router::Whole;

/// Given a fresh install with two accounts; When one opens What's New and marks the running version seen; Then it reads the running
/// release's notes (one note, its version, never newer, its parts), unread until seen; the other account's stays unread; a device's
/// preference never sets what was seen; a mark with no version is refused.
#[tokio::test]
async fn the_running_releases_notes_are_unread_until_each_account_has_seen_them() {
    let w = Whole::open("uc02").await;
    w.served.users.from_directory("alice", false, None).unwrap();
    let (me, alice) = (w.session("me"), w.session("alice"));
    let running = env!("CARGO_PKG_VERSION");

    let (status, a) = send(&w, &me, Method::GET, "/api/whats-new", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{a}");
    assert_eq!(a["unread"], true, "a fresh account has not seen them: {a}");
    assert_eq!((&a["notes"][0]["version"], &a["notes"][0]["newer"]), (&json!(running), &json!(false)), "{a}");
    assert!(a["notes"][0]["parts"].as_array().is_some_and(|p| !p.is_empty() && p[0]["lines"].as_array().is_some_and(|l| !l.is_empty())), "its parts: {a}");

    let (status, s) = send(&w, &me, Method::POST, "/api/whats-new/seen", json!({ "version": running })).await;
    assert_eq!(status, StatusCode::OK, "{s}");
    let (_, a) = send(&w, &me, Method::GET, "/api/whats-new", Value::Null).await;
    assert_eq!(a["unread"], false, "seen: {a}");
    let (_, b) = send(&w, &alice, Method::GET, "/api/whats-new", Value::Null).await;
    assert_eq!(b["unread"], true, "another account's seen is its own: {b}");

    let (status, _) = send(&w, &me, Method::PUT, "/api/me/preferences/whats_new_seen", json!({ "value": "0.0.1", "changed": 1 })).await;
    assert!(!status.is_success(), "a device's preference never sets what was seen: {status}");
    let (status, _) = send(&w, &me, Method::POST, "/api/whats-new/seen", json!({ "version": " " })).await;
    assert!(!status.is_success(), "no version: refused ({status})");
    let (_, a) = send(&w, &me, Method::GET, "/api/whats-new", Value::Null).await;
    assert_eq!(a["unread"], false, "still seen: {a}");
}
