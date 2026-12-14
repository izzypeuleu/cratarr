//! SCENARIOS-S3 (b), with SCENARIOS-S4 S4.3: a list's Similar and a crate's fit do their heavy work on the blocking pool, never on an
//! async worker (the gate fails an answer whose `async_ms` passes 100: the server's few workers taken, no request is even begun).
//! Through the router `main` serves, as alice asks; each site of heavy work says where it ran (`app::crates::noted`, `run::on_pool`).
//! LC11's world (`lists_dc1b::world`): alice's playlists over Night Ferry, Signal and Two Rooms, one song of hers starred.

use cratarr_domain::ids::AccountId;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::lists_dc1b::{Late, send, world};

/// Every run at `site` so far was on the blocking pool, and there was one.
fn on_pool_only(site: &str) {
    let at = cratarr_crates::app::crates::noted_at(site);
    assert!(!at.is_empty() && at.iter().all(|on| *on), "{site}: on the blocking pool each time: {at:?}");
}

/// alice's two playlists, Late (Night Ferry, Two Rooms) and Signal's (Night Ferry, Signal), Night Ferry starred: their ids.
async fn lists(l: &Late) -> (String, String) {
    let late = l.made(Some("alice"), "Late", &[l.night.clone(), l.two.clone()]).await;
    let other = l.made(Some("alice"), "Signals", &[l.night.clone(), l.signal.clone()]).await;
    l.w.served.userdata.set_starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Song, std::slice::from_ref(&l.night_song), true).unwrap();
    (late, other)
}

async fn ok(l: &Late, method: Method, path: &str, body: Value) -> Value {
    let (status, answer) = send(&l.w, &l.w.session("alice"), method, path, body).await;
    assert_eq!(status, StatusCode::OK, "{path}: {answer}");
    answer
}

/// S3 (b), red first: a playlist's, a crate's and an album's Similar mark the account's favourites on its index off the workers
/// (`radio::ready`: a copy of the whole index, every song marked).
#[tokio::test]
async fn a_lists_similar_works_on_the_pool() {
    let l = world("pool-s3b-similar").await;
    // The switches read as `main` names them (`switches::read_from`).
    cratarr_store::app::switches::read_from(l.w.served.userdata.clone());
    let _instance = crate::artists_dc3a2::Instance::set(&l.w).await;
    let (late, _) = lists(&l).await;
    ok(&l, Method::GET, &format!("/api/playlists/{late}/similar"), Value::Null).await;
    let album = l.w.served.library.songs_by_id(std::slice::from_ref(&l.night_song)).unwrap().pop().expect("Night Ferry's song").album_id;
    ok(&l, Method::GET, &format!("/api/albums/cratarr/{album}/similar"), Value::Null).await;
    let harbour = json!([{ "axis": "artist", "not": false, "value": { "kind": "any_of", "values": ["Glass Harbour"] } }]);
    let (status, made) = send(&l.w, &l.w.session("alice"), Method::POST, "/api/crates", json!({ "name": "Harbour", "conditions": harbour })).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    ok(&l, Method::GET, &format!("/api/crates/{}/similar", made["id"].as_str().unwrap()), Value::Null).await;
    on_pool_only("radio marks");
}

/// S3 (b), red first: the Sounds like curve, Best match's fits and a curve within Fits your taste read the account's playlists and
/// pick the fitting tracks off the workers. (The account's layer of the one similarity is built on the pool here, but the crates'
/// list and members build it on a worker too: S3 (c), so it is not asked of this test, whose `noted` is shared.)
#[tokio::test]
async fn a_sounds_like_curve_and_best_match_work_on_the_pool() {
    let l = world("pool-s3b-curve").await;
    lists(&l).await;
    ok(&l, Method::GET, &format!("/api/like-curve?of={}&source=cratarr", l.night_song), Value::Null).await;
    ok(&l, Method::POST, "/api/me/taste/fits", json!({ "ids": [l.night_song, l.signal_song] })).await;
    let fit = json!([{ "axis": "fit", "not": false, "value": { "kind": "yes" } }]);
    ok(&l, Method::POST, "/api/like-curve?source=cratarr", json!({ "of": [l.signal_song], "conditions": fit })).await;
    on_pool_only("membership");
    on_pool_only("fits selection");
}

/// S3 (b), red first: a Sounds like crate's fit (its Not for sheet), its rules set, and Settings' every fit read what was turned
/// down over the account's playlists off the workers.
#[tokio::test]
async fn a_crates_fit_works_on_the_pool() {
    let l = world("pool-s3b-fit").await;
    let (late, _) = lists(&l).await;
    let like = format!("{}{}{late}", cratarr_rules::crates::LIKE, cratarr_rules::crates::LIST);
    let two = l.w.app.library.catalogue().track_of_line(&l.two).expect("Two Rooms' song");
    ok(&l, Method::POST, &format!("/api/crates/{like}/left-out"), json!({ "source": "cratarr", "ids": [two] })).await;
    ok(&l, Method::GET, &format!("/api/crates/{like}/fit"), Value::Null).await;
    ok(&l, Method::PUT, &format!("/api/crates/{like}/fit"), json!({ "rules": [], "dismissed": [] })).await;
    let fits = ok(&l, Method::GET, "/api/crates/fits", Value::Null).await;
    assert!(fits.as_array().is_some_and(|f| f.iter().any(|f| f["crate"] == like.as_str())), "{fits}");
    on_pool_only("membership");
}
