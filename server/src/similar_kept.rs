//! #5, a crate's crates alike (the owner, 2026-12-14, by question): every crate's tracks are read once for the account and kept,
//! with each crate's answer, until the crates or the library change. An ask after the first, of the same crate or another, reads no
//! crate again; a crate made lets what was kept go. Through the router `main` serves, as alice asks; LC11's world
//! (`lists_dc1b::world`), as `pool_s3c`'s.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::lists_dc1b::{Late, send, world};

/// How many crates alice has: enough that reading them all on every ask is what #5 saw.
const MANY: usize = 12;

/// One of alice's crates, by the artist `artist`: its id.
async fn crate_of(l: &Late, name: &str, artist: &str) -> String {
    let conditions = json!([{ "axis": "artist", "not": false, "value": { "kind": "any_of", "values": [artist] } }]);
    let (status, made) = send(&l.w, &l.w.session("alice"), Method::POST, "/api/crates", json!({ "name": name, "conditions": conditions })).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    made["id"].as_str().unwrap().to_string()
}

/// alice's crates alike `id`.
async fn alike(l: &Late, id: &str) -> Value {
    let path = format!("/api/crates/{id}/similar");
    let (status, answer) = send(&l.w, &l.w.session("alice"), Method::GET, &path, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{path}: {answer}");
    answer
}

/// #5, red first: with many crates, the first ask reads each crate's tracks; a second ask of the same crate, and one of another,
/// come from what was kept and read none; a crate made, the next ask reads them again.
#[tokio::test]
async fn a_second_ask_of_crates_alike_comes_from_what_was_kept() {
    let l = world("similar-kept").await;
    // The switches read as `main` names them (`switches::read_from`).
    cratarr_store::app::switches::read_from(l.w.served.userdata.clone());
    let _instance = crate::artists_dc3a2::Instance::set(&l.w).await;
    let mut ids = Vec::new();
    for n in 0..MANY {
        let artist = if n % 2 == 0 { "Glass Harbour" } else { "Kite Theory" };
        ids.push(crate_of(&l, &format!("Crate {n}"), artist).await);
    }
    let read = || cratarr_playing::app::similar::crates_read(&l.w.served);
    alike(&l, &ids[0]).await;
    let first = read();
    assert!(first >= MANY, "the first ask reads every crate: {first} read");
    alike(&l, &ids[0]).await;
    alike(&l, &ids[MANY / 2]).await;
    assert_eq!(read(), first, "the second ask, and one of another crate, come from what was kept");
    crate_of(&l, "Crate made", "Glass Harbour").await;
    alike(&l, &ids[0]).await;
    assert!(read() > first, "a crate made lets what was kept go: {} read, {first} before", read());
}
