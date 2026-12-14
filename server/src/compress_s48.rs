//! SCENARIOS-S4 S4.8: answers compressed, through the router `main` serves (`whole_router::Whole`'s), asked raw so their headers
//! read. A list asked with gzip comes gzipped, said so and varied by it; a song's stream never is, whole or a range, its ranges kept;
//! an answer marked `no-store` (a new key, the sign-in page) never is (BREACH); the device index, gzipped by itself, once. And a
//! change sent again with its key, its answer compressed, is replayed and not made again (`idempotent::once` sees the plain answer).
//! LC11's world (`lists_dc1b::world`).

use std::io::Read;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::lists_dc1b::{Late, world};

/// An answer as it came: its status, its headers, its bytes as sent.
struct Raw {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    bytes: Vec<u8>,
}

impl Raw {
    fn header(&self, name: header::HeaderName) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }

    /// Its body gunzipped once.
    fn gunzipped(&self) -> Vec<u8> {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(&self.bytes[..]).read_to_end(&mut out).expect("gzip");
        out
    }
}

/// `path` asked by `cookie` (none: signed out) with these headers, `body` JSON where not null.
async fn raw(l: &Late, cookie: Option<&str>, method: Method, path: &str, extra: &[(&str, &str)], body: Value) -> Raw {
    let mut b = Request::builder().method(method).uri(path).header("accept", "application/json").header("content-type", "application/json");
    if let Some(c) = cookie {
        b = b.header("cookie", c);
    }
    for (name, value) in extra {
        b = b.header(*name, *value);
    }
    let body = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
    let r = l.w.router.clone().oneshot(b.body(body).unwrap()).await.unwrap();
    let (status, headers) = (r.status(), r.headers().clone());
    let bytes = axum::body::to_bytes(r.into_body(), 1 << 26).await.unwrap().to_vec();
    Raw { status, headers, bytes }
}

const GZIP: (&str, &str) = ("accept-encoding", "gzip");

/// S4.8, red first: the Library's list asked with gzip comes gzipped, said so, and varied by what was accepted.
#[tokio::test]
async fn a_list_asked_with_gzip_comes_gzipped() {
    let l = world("s48-list").await;
    let me = l.w.session("me");
    // The files' count made first (F27's `proposal`): an answer whose build has none counts in the background for the next answer,
    // so the two compared read one count.
    let served = l.w.served.clone();
    crate::run::spawn_blocking(move || cratarr_incoming::app::file_facts::proposal(&served, None)).await.unwrap().unwrap();
    let plain = raw(&l, Some(&me), Method::GET, "/api/albums", &[], Value::Null).await;
    assert_eq!(plain.status, StatusCode::OK);
    assert!(plain.bytes.len() > 512, "the list is over the 512 B floor: {} B", plain.bytes.len());
    assert_eq!(plain.header(header::CONTENT_ENCODING), None, "not asked: not compressed");
    let zipped = raw(&l, Some(&me), Method::GET, "/api/albums", &[GZIP], Value::Null).await;
    assert_eq!(zipped.status, StatusCode::OK);
    assert_eq!(zipped.header(header::CONTENT_ENCODING), Some("gzip"));
    assert!(zipped.headers.get_all(header::VARY).iter().any(|v| v.to_str().is_ok_and(|v| v.to_ascii_lowercase().contains("accept-encoding"))), "{:?}", zipped.headers);
    assert_eq!(zipped.gunzipped(), plain.bytes, "the same list");
}

/// S4.8: a song is never compressed: its file (the Android player's and the tape engine's, the world's WAV as it is) whole or as
/// a range, its ranges kept (seeking); and the browser's stream of it (decoded and sent as Opus).
#[tokio::test]
async fn a_song_is_never_compressed() {
    let l = world("s48-song").await;
    let me = l.w.session("me");
    let file = format!("/api/file/cratarr/{}", l.night_song);
    let whole = raw(&l, Some(&me), Method::GET, &file, &[GZIP], Value::Null).await;
    assert_eq!(whole.status, StatusCode::OK, "{file}");
    assert!(whole.header(header::CONTENT_TYPE).is_some_and(|t| t.starts_with("audio/")), "{:?}", whole.headers);
    assert!(whole.bytes.len() > 512, "over the floor: {} B", whole.bytes.len());
    assert_eq!(whole.header(header::CONTENT_ENCODING), None, "the file whole: not compressed");
    assert_eq!(whole.header(header::ACCEPT_RANGES), Some("bytes"), "the file whole: ranges kept");
    let part = raw(&l, Some(&me), Method::GET, &file, &[GZIP, ("range", "bytes=0-999")], Value::Null).await;
    assert_eq!(part.status, StatusCode::PARTIAL_CONTENT, "{file}");
    assert_eq!(part.header(header::CONTENT_ENCODING), None, "a range: not compressed");
    assert_eq!(part.header(header::ACCEPT_RANGES), Some("bytes"), "a range: ranges kept");
    assert_eq!(part.bytes.len(), 1_000);
    let stream = format!("/api/stream/cratarr/{}", l.night_song);
    let sent = raw(&l, Some(&me), Method::GET, &stream, &[GZIP], Value::Null).await;
    assert_eq!(sent.status, StatusCode::OK, "{stream}");
    assert_eq!(sent.header(header::CONTENT_ENCODING), None, "the stream: not compressed");
}

/// S4.8: what is marked `no-store` is never compressed (BREACH): a new key's answer, and the sign-in page.
#[tokio::test]
async fn a_no_store_answer_is_never_compressed() {
    let l = world("s48-key").await;
    let me = l.w.session("me");
    let made = raw(&l, Some(&me), Method::POST, "/api/auth/keys", &[GZIP], json!({ "name": "s48", "password": "pw" })).await;
    assert_eq!(made.status, StatusCode::OK, "{}", String::from_utf8_lossy(&made.bytes));
    assert_eq!(made.header(header::CACHE_CONTROL), Some("no-store"));
    assert_eq!(made.header(header::CONTENT_ENCODING), None, "a new key: not compressed");
    assert!(serde_json::from_slice::<Value>(&made.bytes).unwrap()["key"].is_string());
    // Over the floor, so only its mark keeps it plain.
    let page = raw(&l, None, Method::GET, "/signin", &[GZIP], Value::Null).await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(page.header(header::CACHE_CONTROL), Some("no-store"));
    assert!(page.bytes.len() > 512, "the page is over the floor: {} B", page.bytes.len());
    assert_eq!(page.header(header::CONTENT_ENCODING), None, "the sign-in page: not compressed");
}

/// S4.8: the device index, gzipped by itself, is gzipped once.
#[tokio::test]
async fn the_device_index_is_gzipped_once() {
    let l = world("s48-index").await;
    let me = l.w.session("me");
    let index = raw(&l, Some(&me), Method::GET, "/api/index", &[GZIP], Value::Null).await;
    assert_eq!(index.status, StatusCode::OK);
    assert_eq!(index.header(header::CONTENT_ENCODING), Some("gzip"));
    let once = index.gunzipped();
    assert!(once.starts_with(b"CRXI"), "gunzipped once, the index itself: {:?}", &once[..once.len().min(8)]);
}

/// S4.8 (red first): a change sent again with its key, its answer over the floor and asked with gzip, is replayed, not made again,
/// and its replay is the same answer, said and compressed the same way. A preference's change answers what is kept, the whole value.
#[tokio::test]
async fn a_change_sent_again_is_replayed_compressed() {
    let l = world("s48-again").await;
    let me = l.w.session("me");
    let drafts: Vec<String> = (0..40).map(|i| format!("A crate's draft whose name is long enough, number {i}")).collect();
    let changed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let change = json!({ "value": drafts, "changed": changed });
    let (path, headers) = ("/api/me/preferences/crate_drafts", [GZIP, ("idempotency-key", "s48-sent-twice")]);
    let first = raw(&l, Some(&me), Method::PUT, path, &headers, change.clone()).await;
    assert_eq!(first.status, StatusCode::OK, "{}", String::from_utf8_lossy(&first.bytes));
    assert_eq!(first.header(header::CONTENT_ENCODING), Some("gzip"), "over the floor: compressed");
    let answer = first.gunzipped();
    assert!(answer.len() > 512, "the answer is over the floor: {} B", answer.len());
    let again = raw(&l, Some(&me), Method::PUT, path, &headers, change).await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.headers.get("idempotent-replayed").and_then(|v| v.to_str().ok()), Some("true"), "replayed, not made again: {:?}", again.headers);
    assert_eq!(again.header(header::CONTENT_ENCODING), Some("gzip"));
    assert_eq!(again.gunzipped(), answer, "the same answer");
}

/// S4.20 (red first): a big answer asked of with both gzip and Brotli comes gzipped, made on the blocking pool (the layer alone
/// would choose Brotli, on the async worker), its bytes the same; a small one goes as the layer gives it; one marked `no-store`
/// stays plain, however big.
#[tokio::test]
async fn a_big_answer_is_gzipped_off_the_workers() {
    use axum::routing::get;
    let big = serde_json::to_string(&(0..12_000).map(|i| json!({ "id": i, "title": format!("A record's title {i}") })).collect::<Vec<_>>()).unwrap();
    let small = serde_json::to_string(&(0..60).map(|i| json!({ "id": i, "title": format!("A record's title {i}") })).collect::<Vec<_>>()).unwrap();
    let (b, s) = (big.clone(), small.clone());
    let secret = big.clone();
    // Its paths by name: a route written out here would be one the whole router's sweep counts as the server's.
    const BIG: &str = "/big";
    const SMALL: &str = "/small";
    const SECRET: &str = "/secret";
    let app = axum::Router::new()
        .route(BIG, get(move || async move { ([(header::CONTENT_TYPE, "application/json")], b) }))
        .route(SMALL, get(move || async move { ([(header::CONTENT_TYPE, "application/json")], s) }))
        .route(SECRET, get(move || async move { ([(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "no-store")], secret) }))
        .layer(axum::middleware::from_fn(crate::big_compressed))
        .layer(crate::compression());
    let ask = |path: &str| {
        let app = app.clone();
        let path = path.to_string();
        async move {
            let r = app.oneshot(Request::get(path).header("accept-encoding", "gzip, br").body(Body::empty()).unwrap()).await.unwrap();
            let (status, headers) = (r.status(), r.headers().clone());
            let bytes = axum::body::to_bytes(r.into_body(), 1 << 26).await.unwrap().to_vec();
            Raw { status, headers, bytes }
        }
    };
    let got = ask("/big").await;
    assert!(big.len() as u64 >= 64 << 10, "over the floor: {} B", big.len());
    assert_eq!((got.status, got.header(header::CONTENT_ENCODING)), (StatusCode::OK, Some("gzip")), "big: gzipped on the pool");
    assert_eq!(got.gunzipped(), big.as_bytes(), "the same answer");
    assert!(got.headers.get_all(header::VARY).iter().any(|v| v.to_str().is_ok_and(|v| v.contains("accept-encoding"))));
    let got = ask("/small").await;
    assert_eq!(got.header(header::CONTENT_ENCODING), Some("br"), "small: as the layer gives it");
    let got = ask("/secret").await;
    assert_eq!(got.header(header::CONTENT_ENCODING), None, "no-store: plain");
    assert!(crate::takes_gzip("br, gzip;q=0.5") && !crate::takes_gzip("gzip;q=0, br") && !crate::takes_gzip("br"));
}
