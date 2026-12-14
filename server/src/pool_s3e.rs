//! SCENARIOS-S3 (e), with SCENARIOS-S4 S4.3: the inline reads (d) left on the async workers. The state's records' types and the
//! playing track's plays, read while a track plays; Cratarr's own source's hearts, favourites and an album's rating; the asking
//! account's switch the playlists' view reads. Each on the blocking pool, never on an async worker (speed-3's async table). Through
//! the router `main` serves, as alice asks; each site says where it ran (`run::noted`, `run::on_pool`). LC11's world
//! (`lists_dc1b::world`), as `pool_s3d`'s.

use cratarr_domain::ids::AccountId;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::lists_dc1b::{Late, send, world};

/// Every run at `site` so far was on the blocking pool, and there was one.
fn on_pool_only(site: &str) {
    let at = crate::run::noted_at(site);
    assert!(!at.is_empty() && at.iter().all(|on| *on), "{site}: on the blocking pool each time: {at:?}");
}

async fn ok(l: &Late, method: Method, path: &str, body: Value) -> Value {
    let (status, answer) = send(&l.w, &l.w.session("alice"), method, path, body).await;
    assert_eq!(status, StatusCode::OK, "{path}: {answer}");
    answer
}

/// The test's library as the process's, as `main` sets it: Cratarr's own source and its reads read it.
async fn instance(l: &Late) -> crate::artists_dc3a2::Instance {
    cratarr_store::app::switches::read_from(l.w.served.userdata.clone());
    crate::artists_dc3a2::Instance::set(&l.w).await
}

/// Night Ferry's record's id.
fn night_album(l: &Late) -> String {
    l.w.served.library.songs_by_id(std::slice::from_ref(&l.night_song)).unwrap().pop().expect("Night Ferry's song").album_id
}

/// S3 (e), red first: with Night Ferry playing on alice's player, the state reads its record's type, and the track's plays, off the
/// workers; and the asking account's switch its playlists' counts take.
#[tokio::test]
async fn the_state_with_a_track_playing_reads_on_the_pool() {
    let l = world("pool-s3e-state").await;
    let _instance = instance(&l).await;
    // Play On's players as Cratarr's own source reads them (the process's first, `playon_base::players`): one of alice's, online,
    // playing Night Ferry. The state asks each source in a task of its own, where no one asks (`who::current`): the player followed
    // is any account's, the one heard playing last; so it reports just before.
    let on = cratarr_playing::app::playon::PlayOn::instance().expect("Play On");
    let name = "pool-s3e";
    let queue = json!({ "version": 1, "tracks": [{ "source": "cratarr", "id": l.night_song, "name": "Night Ferry", "entry": "e1" }], "entry": "e1", "playing": true, "owner": "alice" });
    on.keep_for_tests(name, queue);
    let mut told = on.connect(name, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
    tokio::spawn(async move { while tokio_stream::StreamExt::next(&mut told).await.is_some() {} });
    let version = on.get(name, &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
    on.report(name, cratarr_playing::app::playon::Report { index: 0, version: Some(version), position_ms: 1_000, playing: true, ..Default::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
    let state = ok(&l, Method::GET, "/api/state", Value::Null).await;
    assert_eq!(state["now_playing"]["id"], l.night_song.as_str(), "Night Ferry plays: {state}");
    on_pool_only("state record types");
    on_pool_only("track info plays");
    on_pool_only("playlists asking switch");
}

/// S3 (e), red first: Cratarr's own source's hearts on a list's rows, its favourite tracks and albums, and an album's rating, read
/// off the workers.
#[tokio::test]
async fn the_sources_hearts_and_ratings_read_on_the_pool() {
    let l = world("pool-s3e-hearts").await;
    let _instance = instance(&l).await;
    l.w.served.userdata.set_starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Song, std::slice::from_ref(&l.night_song), true).unwrap();
    ok(&l, Method::POST, "/api/favorites/cratarr", json!({ "ids": [l.night_song, l.signal_song] })).await;
    ok(&l, Method::GET, "/api/favorites/cratarr/tracks", Value::Null).await;
    ok(&l, Method::GET, "/api/favorites/cratarr/albums", Value::Null).await;
    ok(&l, Method::GET, &format!("/api/albums/cratarr/{}/rating", night_album(&l)), Value::Null).await;
    on_pool_only("source favorites");
    on_pool_only("source favourite tracks");
    on_pool_only("source favourite albums");
    on_pool_only("source album rating");
}
