//! The state follows the asking account's own player (found in S3 (e)'s review, 2026-11-28; the owner, question
//! tool: "In speed-7, red first"). `Playing::playing` asks each source what it plays in a task of its own (a `JoinSet`), and the
//! asking account was not carried into it (`who::current` none there), so Cratarr's own source followed whichever player was heard
//! last, from any account, and described its queue for no one. Through the router `main` serves; LC11's world, as `pool_s3e`'s.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::lists_dc1b::{Late, send, world};

/// `owner`'s player `name` online and playing `song` (`title`), reported now.
fn playing(name: &str, owner: &str, song: &str, title: &str) {
    let on = cratarr_playing::app::playon::PlayOn::instance().expect("Play On");
    on.keep_for_tests(name, json!({ "version": 1, "tracks": [{ "source": "cratarr", "id": song, "name": title, "entry": "e1" }], "entry": "e1", "playing": true, "owner": owner }));
    let mut told = on.connect(name, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
    tokio::spawn(async move { while tokio_stream::StreamExt::next(&mut told).await.is_some() {} });
    let version = on.get(name, &cratarr_core::serve::who::Acting::Cratarr).unwrap().queue_version;
    on.report(name, cratarr_playing::app::playon::Report { index: 0, version: Some(version), position_ms: 1_000, playing: true, ..Default::default() }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
}

async fn state_of(l: &Late, user: &str) -> Value {
    let (status, state) = send(&l.w, &l.w.session(user), Method::GET, "/api/state", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{user}: {state}");
    state
}

/// Red first: alice's player plays Night Ferry, then bob's plays Signal (heard last). Each account's state shows its own player's
/// track, never the other's.
#[tokio::test]
async fn the_state_follows_the_asking_accounts_own_player() {
    let l = world("state-who").await;
    cratarr_store::app::switches::read_from(l.w.served.userdata.clone());
    let _instance = crate::artists_dc3a2::Instance::set(&l.w).await;
    playing("state-who-alice", "alice", &l.night_song, "Night Ferry");
    playing("state-who-bob", "bob", &l.signal_song, "Signal");
    let alice = state_of(&l, "alice").await;
    assert_eq!(alice["now_playing"]["id"], l.night_song.as_str(), "alice sees her own player, not bob's: {alice}");
    let bob = state_of(&l, "bob").await;
    assert_eq!(bob["now_playing"]["id"], l.signal_song.as_str(), "bob sees his own: {bob}");
}

/// speed-13 (red first; the owner 2026-12-01, speed-12's gate: /api/state's p95 176 -> 723 ms): a state is kept for each account,
/// not one in all. alice asks, then bob, then alice again within the reuse: alice's is answered as kept, so two states are worked
/// out, not three (with one kept in all, bob's evicted hers and every ask waited out the other's work).
#[tokio::test]
async fn each_accounts_state_is_kept_apart() {
    let l = world("state-kept").await;
    cratarr_store::app::switches::read_from(l.w.served.userdata.clone());
    let _instance = crate::artists_dc3a2::Instance::set(&l.w).await;
    let before = l.w.app.playing.states_worked();
    state_of(&l, "alice").await;
    state_of(&l, "bob").await;
    state_of(&l, "alice").await;
    assert_eq!(l.w.app.playing.states_worked() - before, 2, "alice's state kept beside bob's, not worked out again");
}
