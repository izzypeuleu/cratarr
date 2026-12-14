//! CU22, its server's half, through the router `main` serves: Basic or Advanced in Settings kept on the account and answered to its
//! devices. Red first: the key was refused, so the page took the account's none (Advanced) after every switch to Basic (found
//! 2026-12-03; the owner: 0.19's changes).

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::lists_dc1b::send;
use crate::whole_router::Whole;

/// Given an account; When one of its devices switches Settings to Basic; Then the account keeps it and answers it to the others;
/// a value that is no yes or no is refused.
#[tokio::test]
async fn basic_is_kept_on_the_account_and_followed() {
    let w = Whole::open("cu22").await;
    let me = w.session("me");
    let (status, kept) = send(&w, &me, Method::PUT, "/api/me/preferences/settings_advanced", json!({ "value": false, "changed": 1 })).await;
    assert_eq!(status, StatusCode::OK, "Basic kept: {kept}");
    let (_, values) = send(&w, &me, Method::GET, "/api/me/preferences", Value::Null).await;
    assert_eq!(values["values"]["settings_advanced"]["value"], json!(false), "another device reads Basic: {values}");
    let (status, _) = send(&w, &me, Method::PUT, "/api/me/preferences/settings_advanced", json!({ "value": "basic", "changed": 2 })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "a yes or a no only");
}
