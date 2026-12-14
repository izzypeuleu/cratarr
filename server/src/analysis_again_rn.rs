//! The 0.19 foundation's "analyse again" job, its server's half through the router `main` serves: an administrator's chosen tracks
//! analysed again by the pass, as a job of their own (the runner's, followed by its task); refused to an account that is not an
//! administrator, and with no track named. Red first: no such route.

use axum::http::{Method, StatusCode};
use serde_json::json;

use crate::lists_dc1b::send;
use crate::whole_router::Whole;

/// Given an administrator; When they ask a track analysed again; Then a job of its own answers its task (202, as long work begun); asked with no track, the
/// question is refused; an account that is not an administrator is refused.
#[tokio::test]
async fn chosen_tracks_are_analysed_again_as_a_job() {
    let w = Whole::open("rn-again").await;
    let me = w.session("me");
    let (status, task) = send(&w, &me, Method::POST, "/api/analysis/again", json!({ "tracks": ["tr-1"] })).await;
    assert_eq!(status, StatusCode::ACCEPTED, "a job: {task}");
    assert_eq!(task["task"]["kind"], json!("analyse-again"), "its task, which the page follows: {task}");
    let (status, _) = send(&w, &me, Method::POST, "/api/analysis/again", json!({ "tracks": [] })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "no track named");
    w.served.users.from_directory("alice", false, None).unwrap();
    let alice = w.session("alice");
    let (status, _) = send(&w, &alice, Method::POST, "/api/analysis/again", json!({ "tracks": ["tr-1"] })).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "administrators only");
}
