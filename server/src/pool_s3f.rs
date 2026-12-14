//! SCENARIOS-S3, after (e): the three reads of Cratarr's own source (e) left on the async workers. A record's plays the album page
//! reads, the favourite artists and each account's play data on a song (a Replace's). Each on the blocking pool, never on an
//! async worker (speed-3's async table); each site says where it ran (`run::noted`, `run::on_pool`). LC11's world
//! (`lists_dc1b::world`), as `pool_s3e`'s.

use cratarr_domain::ids::AccountId;
use axum::http::{Method, StatusCode};
use serde_json::Value;

use crate::lists_dc1b::{Late, send, world};

/// Every run at `site` so far was on the blocking pool, and there was one.
fn on_pool_only(site: &str) {
    let at = crate::run::noted_at(site);
    assert!(!at.is_empty() && at.iter().all(|on| *on), "{site}: on the blocking pool each time: {at:?}");
}

async fn ok(l: &Late, method: Method, path: &str) -> Value {
    let (status, answer) = send(&l.w, &l.w.session("alice"), method, path, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{path}: {answer}");
    answer
}

/// The test's library as the process's, as `main` sets it: Cratarr's own source and its reads read it.
async fn instance(l: &Late) -> crate::artists_dc3a2::Instance {
    cratarr_store::app::switches::read_from(l.w.served.userdata.clone());
    crate::artists_dc3a2::Instance::set(&l.w).await
}

/// Night Ferry's record's id and its artist's name.
fn night(l: &Late) -> (String, String) {
    let song = l.w.served.library.songs_by_id(std::slice::from_ref(&l.night_song)).unwrap().pop().expect("Night Ferry's song");
    (song.album_id, song.artist)
}

/// Red first: a record's page reads its plays off the workers.
#[tokio::test]
async fn a_records_plays_read_on_the_pool() {
    let l = world("pool-s3f-album").await;
    let _instance = instance(&l).await;
    ok(&l, Method::GET, &format!("/api/albums/cratarr/{}", night(&l).0)).await;
    on_pool_only("source album listening");
}

/// Red first: the favourite artists are read off the workers, Night Ferry's artist among them once hearted.
#[tokio::test]
async fn the_favourite_artists_read_on_the_pool() {
    let l = world("pool-s3f-artists").await;
    let _instance = instance(&l).await;
    let (_, artist) = night(&l);
    ok(&l, Method::POST, &format!("/api/artists/cratarr/favorite?name={}&on=true", artist.replace(' ', "%20"))).await;
    let hearted = ok(&l, Method::GET, "/api/favorites/cratarr/artists").await;
    assert!(hearted.as_array().is_some_and(|a| a.iter().any(|n| n == artist.as_str())), "{artist} hearted: {hearted}");
    on_pool_only("source favourite artists");
}

/// Red first: each account's play data on a song, as a Replace keeps it, is read off the workers. No route asks Cratarr's own
/// source for it (a Replace asks the other servers; Cratarr's tracks stay), so the source is asked as the library holds it.
#[tokio::test]
async fn each_accounts_play_data_reads_on_the_pool() {
    let l = world("pool-s3f-users").await;
    let _instance = instance(&l).await;
    l.w.served.userdata.set_starred(&AccountId::from_raw("alice"), cratarr_store::userdata::Kind::Song, std::slice::from_ref(&l.night_song), true).unwrap();
    let (_, source) = l.w.app.library.connected_sources().into_iter().find(|(id, _)| id == crate::source::cratarr::KIND.id).expect("Cratarr's own source");
    let users = source.user_data(&l.night_song).await.unwrap();
    assert!(users.iter().any(|(user, data)| user == "alice" && !data["starred_at"].is_null()), "alice's star: {users:?}");
    on_pool_only("source user data");
}
