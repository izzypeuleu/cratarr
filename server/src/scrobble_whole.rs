//! A listening service's switch and Disconnect through the router `main` serves (0.19.6, #1): Settings sends them to the
//! service's own address, `/api/scrobble/listenbrainz` and `/api/scrobble/lastfm`, the paths its sign-in is POSTed to.

use axum::body::Body;
use axum::http::{Method, StatusCode};
use serde_json::json;

use cratarr_domain::ids::AccountId;

use crate::whole_router::Whole;

const SERVICES: [&str; 2] = ["listenbrainz", "lastfm"];

/// Both services connected for the administrator `me`, and a session of theirs.
fn connected(w: &Whole) -> String {
    for service in SERVICES {
        w.served.userdata.set_scrobble_target(&AccountId::from_raw("me"), service, "me", "{}").unwrap();
    }
    w.session("me")
}

/// Whether `me`'s `service` is kept, and switched on.
fn kept_on(w: &Whole, service: &str) -> Option<bool> {
    w.served.userdata.scrobble_targets(&AccountId::from_raw("me")).unwrap().into_iter().find(|t| t.target.as_str() == service).map(|t| t.on)
}

#[tokio::test]
async fn a_service_is_switched_off_and_on() {
    let w = Whole::open("scrobble-switch").await;
    let me = connected(&w);
    for service in SERVICES {
        let path = format!("/api/scrobble/{service}");
        let off = w.send(("cookie", &me), Method::PUT, &path, Body::from(json!({ "on": false }).to_string())).await;
        assert_eq!(off.0, StatusCode::NO_CONTENT, "{service} off: {}", off.1);
        assert_eq!(kept_on(&w, service), Some(false), "{service} kept, off");
        let on = w.send(("cookie", &me), Method::PUT, &path, Body::from(json!({ "on": true }).to_string())).await;
        assert_eq!(on.0, StatusCode::NO_CONTENT, "{service} on: {}", on.1);
        assert_eq!(kept_on(&w, service), Some(true), "{service} on again");
    }
}

#[tokio::test]
async fn a_service_disconnected_is_gone() {
    let w = Whole::open("scrobble-forget").await;
    let me = connected(&w);
    for service in SERVICES {
        let gone = w.send(("cookie", &me), Method::DELETE, &format!("/api/scrobble/{service}"), Body::empty()).await;
        assert_eq!(gone.0, StatusCode::NO_CONTENT, "{service}: {}", gone.1);
        assert_eq!(kept_on(&w, service), None, "{service} gone");
    }
}
