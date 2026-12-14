//! SCENARIOS-S3 (d), with SCENARIOS-S4 S4.3: the Filter sheet, the state, the Library's list, a device's own index, a playlist's
//! covers and a record's health do their heavy work, and their reads of the stores, on the blocking pool, never on an async worker
//! (speed-3's async table). Through the router `main` serves, as alice asks; each site says where it ran (`run::noted`,
//! `run::on_pool`). LC11's world (`lists_dc1b::world`), as `pool_s3b`'s.

use cratarr_domain::ids::AccountId;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::lists_dc1b::{Late, send, world};

/// Every run at `site` so far was on the blocking pool, and there was one.
fn on_pool_only(site: &str) {
    let at = crate::run::noted_at(site);
    assert!(!at.is_empty() && at.iter().all(|on| *on), "{site}: on the blocking pool each time: {at:?}");
}

/// alice's playlists, Late (Night Ferry, Two Rooms) and Signals (Night Ferry, Signal), Night Ferry starred; and her crate Harbour
/// (Glass Harbour's tracks): Late's id and Harbour's.
async fn lists_and_a_crate(l: &Late) -> (String, String) {
    let late = l.made(Some("alice"), "Late", &[l.night.clone(), l.two.clone()]).await;
    l.made(Some("alice"), "Signals", &[l.night.clone(), l.signal.clone()]).await;
    l.w.served.userdata.set_starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Song, std::slice::from_ref(&l.night_song), true).unwrap();
    let harbour = json!([{ "axis": "artist", "not": false, "value": { "kind": "any_of", "values": ["Glass Harbour"] } }]);
    let (status, made) = send(&l.w, &l.w.session("alice"), Method::POST, "/api/crates", json!({ "name": "Harbour", "conditions": harbour })).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    (late, made["id"].as_str().unwrap().to_string())
}

async fn ok(l: &Late, method: Method, path: &str, body: Value) -> Value {
    let (status, answer) = send(&l.w, &l.w.session("alice"), method, path, body).await;
    assert_eq!(status, StatusCode::OK, "{path}: {answer}");
    answer
}

/// The test's library as the process's, as `main` sets it: Cratarr's own source, radio and the stars read it.
async fn instance(l: &Late) -> crate::artists_dc3a2::Instance {
    cratarr_store::app::switches::read_from(l.w.served.userdata.clone());
    crate::artists_dc3a2::Instance::set(&l.w).await
}

/// Night Ferry's record's id.
fn night_album(l: &Late) -> String {
    l.w.served.library.songs_by_id(std::slice::from_ref(&l.night_song)).unwrap().pop().expect("Night Ferry's song").album_id
}

/// S3 (d), red first: the Filter sheet on the Library (4 stars and up), on the playlists (Favourites only), on a playlist and on a
/// crate judges every item, counts the axes and groups the records' files off the workers; the stars and the hearts it reads
/// too.
#[tokio::test]
async fn the_filter_works_on_the_pool() {
    let l = world("pool-s3d-filter").await;
    let _instance = instance(&l).await;
    let (late, harbour) = lists_and_a_crate(&l).await;
    let genre = json!([{ "axis": "genre", "not": true, "value": { "kind": "any_of", "values": ["Polka"] } }]);
    for list in [
        json!({ "list": { "kind": "library" }, "switches": ["topRated"], "conditions": genre }),
        json!({ "list": { "kind": "playlists" }, "switches": ["favourites"], "conditions": genre }),
        json!({ "list": { "kind": "playlist", "id": late }, "conditions": genre }),
        json!({ "list": { "kind": "crate", "id": harbour }, "conditions": genre }),
    ] {
        ok(&l, Method::POST, "/api/filter", list).await;
    }
    on_pool_only("filter albums");
    on_pool_only("filter judged");
    on_pool_only("filter axes");
    on_pool_only("source album uses");
    on_pool_only("source playlist hearts");
}

/// S3 (d), red first: the state reads the playlists' sharing, links and spoken names off the workers.
#[tokio::test]
async fn the_state_reads_on_the_pool() {
    let l = world("pool-s3d-state").await;
    let _instance = instance(&l).await;
    lists_and_a_crate(&l).await;
    ok(&l, Method::GET, "/api/state", Value::Null).await;
    on_pool_only("playlists view reads");
}

/// S3 (d), red first: the Library's list says every copy and folds a record's copies off the workers; a record's health stands its
/// copies against the others there too.
#[tokio::test]
async fn the_library_and_a_records_health_work_on_the_pool() {
    let l = world("pool-s3d-albums").await;
    let _instance = instance(&l).await;
    lists_and_a_crate(&l).await;
    ok(&l, Method::GET, "/api/albums", Value::Null).await;
    // A record's health is an administrator's.
    l.w.served.users.from_directory("olive", true, None).unwrap();
    let path = format!("/api/albums/cratarr/{}/health", night_album(&l));
    let (status, health) = send(&l.w, &l.w.session("olive"), Method::GET, &path, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{path}: {health}");
    on_pool_only("albums listed");
    on_pool_only("albums folded");
    on_pool_only("health standing");
}

/// S3 (d), red first: a device's own index (every crate as it would be made, the lists by their tracks) is made and written off
/// the workers.
#[tokio::test]
async fn a_devices_own_index_is_made_on_the_pool() {
    let l = world("pool-s3d-own").await;
    let _instance = instance(&l).await;
    lists_and_a_crate(&l).await;
    let (status, _) = send(&l.w, &l.w.session("alice"), Method::GET, "/api/index/own", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    on_pool_only("own index");
    on_pool_only("own index json");
}

/// S3 (d), red first: a playlist's covers place each track's file off the workers.
#[tokio::test]
async fn a_playlists_covers_place_their_tracks_on_the_pool() {
    let l = world("pool-s3d-covers").await;
    let _instance = instance(&l).await;
    let (late, _) = lists_and_a_crate(&l).await;
    ok(&l, Method::GET, &format!("/api/playlists/{late}/covers"), Value::Null).await;
    on_pool_only("track place");
}
