//! SCENARIOS-S3 (c), with SCENARIOS-S4 S4.3: the crates' list (its cards, each crate's counts and stats), a crate's crates alike and
//! search's crates by their tracks do their heavy work on the blocking pool, never on an async worker; the account's layer of the one
//! similarity, which their selections build, with them. Through the router `main` serves, as alice asks; each site of heavy work says
//! where it ran (`app::crates::noted`, `run::on_pool`). LC11's world (`lists_dc1b::world`), as `pool_s3b`'s.

use cratarr_domain::ids::AccountId;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::lists_dc1b::{Late, send, world};

/// Every run at `site` so far was on the blocking pool, and there was one.
fn on_pool_only(site: &str) {
    let at = cratarr_crates::app::crates::noted_at(site);
    assert!(!at.is_empty() && at.iter().all(|on| *on), "{site}: on the blocking pool each time: {at:?}");
}

/// alice's playlists, Late (Night Ferry, Two Rooms) and Signals (Night Ferry, Signal), Night Ferry starred; and her crate Harbour
/// (Glass Harbour's tracks): its id.
async fn lists_and_a_crate(l: &Late) -> String {
    l.made(Some("alice"), "Late", &[l.night.clone(), l.two.clone()]).await;
    l.made(Some("alice"), "Signals", &[l.night.clone(), l.signal.clone()]).await;
    l.w.served.userdata.set_starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Song, std::slice::from_ref(&l.night_song), true).unwrap();
    let harbour = json!([{ "axis": "artist", "not": false, "value": { "kind": "any_of", "values": ["Glass Harbour"] } }]);
    let (status, made) = send(&l.w, &l.w.session("alice"), Method::POST, "/api/crates", json!({ "name": "Harbour", "conditions": harbour })).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    made["id"].as_str().unwrap().to_string()
}

async fn ok(l: &Late, path: &str) -> Value {
    let (status, answer) = send(&l.w, &l.w.session("alice"), Method::GET, path, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{path}: {answer}");
    answer
}

/// S3 (c), red first: the Crates page's list works out every crate's cards (its counts per setting, its stats over every file) and the
/// account's layer of the one similarity off the workers.
#[tokio::test]
async fn the_crates_list_works_on_the_pool() {
    let l = world("pool-s3c-list").await;
    let harbour = lists_and_a_crate(&l).await;
    let list = ok(&l, "/api/crates").await;
    assert!(list.as_array().is_some_and(|c| c.iter().any(|c| c["id"] == harbour.as_str())), "{list}");
    on_pool_only("crate cards");
    on_pool_only("alike layer");
}

/// S3 (c), red first: a crate's crates alike read every crate's cards, and each crate's tracks, off the workers.
#[tokio::test]
async fn a_crates_similar_works_on_the_pool() {
    let l = world("pool-s3c-similar").await;
    // The switches read as `main` names them (`switches::read_from`).
    cratarr_store::app::switches::read_from(l.w.served.userdata.clone());
    let _instance = crate::artists_dc3a2::Instance::set(&l.w).await;
    let harbour = lists_and_a_crate(&l).await;
    ok(&l, &format!("/api/crates/{harbour}/similar")).await;
    on_pool_only("crate cards");
    on_pool_only("alike layer");
}

/// S3 (c), red first: search's crates by a track found work out every crate's tracks off the workers.
#[tokio::test]
async fn searchs_crates_by_their_tracks_work_on_the_pool() {
    let l = world("pool-s3c-search").await;
    lists_and_a_crate(&l).await;
    ok(&l, "/api/search?q=Night%20Ferry&limit=100").await;
    on_pool_only("crate members");
    on_pool_only("alike layer");
}
