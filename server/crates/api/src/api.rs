//! HTTP API.

mod records;
mod library;
mod playing;
// Its editor's definition is the crate entity's (serve::views::sheets, its generated type).
pub(crate) mod crates;
mod playlists;
mod listening;
mod incoming;
mod settings;
mod common;
mod router;

pub use self::router::{router, request_ids};
pub use self::records::{TrackFile, FileTag};
pub use self::common::ApiError;
pub use self::settings::RESTART;
pub(crate) use self::records::artist_picture;
pub(crate) use self::common::form_decode;
#[cfg(test)]
pub(crate) use self::records::waveform_for;

#[cfg(test)]
use crate::ctx::ChangeAt;
#[cfg(test)]
use self::settings::ExportRequest;
#[cfg(test)]
use self::common::{applied, bandcamp_failed, bandcamp_relay};
#[cfg(test)]
use self::records::cover_unread;
#[cfg(test)]
use self::listening::{listening_service_return, spotify_return, urlencoding_lite};
#[cfg(test)]
use self::router::route_of;

#[cfg(test)]
mod tests {
    use super::{ExportRequest, form_decode};

    /// M4 (the review of 1.2): a cover not read now for a reason of Cratarr's own is 503 with Retry-After, which the page asks again;
    /// never the 404 "no cover" it keeps for the record.
    #[test]
    fn a_cover_not_read_now_is_asked_again_never_no_cover() {
        let r = super::cover_unread("al-1", "the catalogue is busy");
        assert_eq!(r.status(), axum::http::StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(r.headers().get(axum::http::header::RETRY_AFTER).and_then(|v| v.to_str().ok()), Some("5"));
        // Each route's internal failures go there (the source's own check: no Err or failed task reads as "no cover").
        let src = cratarr_test_utils::code::module(concat!(env!("CARGO_MANIFEST_DIR"), "/src/api.rs")).unwrap();
        for route in ["async fn cover(ctx", "async fn album_cover(ctx"] {
            let body = &src[src.find(route).unwrap()..];
            let body = &body[..body.find("
}
").unwrap()];
            assert!(!body.contains(".ok().flatten()") && !body.contains("unwrap_or_else(|e|"), "{route}: an error read as none");
            assert!(body.contains("cover_unread("), "{route}");
        }
    }

    #[test]
    fn the_sign_ins_come_back_where_the_table_of_addresses_says() {
        // The one table of the page's addresses (shared/addresses.json, 2026-11-02), as the page and the app check it too.
        let table: serde_json::Value = serde_json::from_str(include_str!("../../../../shared/addresses.json")).unwrap();
        let link = |name: &str, service: &str| {
            let l = &table["links"][name];
            let view = super::urlencoding_lite(&l["view"].as_str().unwrap().replace("{service}", service));
            format!("/#/{}?view={view}&{}=", l["page"].as_str().unwrap(), l["word"].as_str().unwrap())
        };
        assert_eq!(super::listening_service_return("lastfm", "&scrobble="), link("listening_service", "lastfm"));
        assert_eq!(super::spotify_return("&spotify_error="), link("spotify_account", ""));
    }

    #[test]
    fn a_condition_that_cannot_be_answered_is_unprocessable() {
        // 0.13, decision 0088: all of on a year.
        use axum::response::IntoResponse;
        let r = super::ApiError(cratarr_store::app::error::ToggleError::Unanswerable("Year takes one value, not all of several.".into())).into_response();
        assert_eq!(r.status(), axum::http::StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[test]
    fn an_answer_says_whether_the_change_was_made_only_where_the_device_sent_its_time() {
        use super::{ChangeAt, applied};
        let v = || serde_json::json!({ "favorite": true });
        let body = |at, made| serde_json::to_value(applied(v(), at, made).0).unwrap();
        assert_eq!(body(ChangeAt(Some(5)), false), serde_json::json!({ "favorite": true, "applied": false }));
        assert_eq!(body(ChangeAt(Some(5)), true), serde_json::json!({ "favorite": true, "applied": true }));
        assert_eq!(body(ChangeAt(None), true), v(), "as before without it");
    }

    /// SCENARIOS-DC2 SD3 (SB1; DEL's server half): no approval words. A Want goes ahead with no one's yes since 0.17 (AL02), so no route
    /// answers requests yes or no (`/api/requests/decide` goes), and the one wording table (C.5, C.6) has no "Approved" and no "Queue"
    /// for any standing. The page's half (its fallbacks to "Approved", the empty list's "Requests you approve come here") is the page
    /// lane's. Red first: the route is there.
    #[test]
    fn no_approval_words_remain() {
        let code = cratarr_test_utils::code::module(concat!(env!("CARGO_MANIFEST_DIR"), "/src/api.rs")).unwrap().leak();
        let routes: Vec<&str> = code.lines().filter(|l| l.trim_start().starts_with(".route(\"")).filter_map(|l| l.split('"').nth(1)).collect();
        assert!(routes.len() > 100, "the table was not read: {}", routes.len());
        assert!(!routes.contains(&"/api/requests/decide"), "no one's yes answers a request: /api/requests/decide goes");
        for (key, words) in cratarr_domain::wording::WORDS {
            let said = format!("{key} {words}").to_lowercase();
            assert!(!said.contains("approv") && !said.contains("queue"), "an approval word in the wording table: {key}: {words}");
        }
    }

    #[test]
    fn no_path_and_method_is_routed_twice() {
        let mut seen = std::collections::HashSet::new();
        for line in cratarr_test_utils::code::module(concat!(env!("CARGO_MANIFEST_DIR"), "/src/api.rs")).unwrap().leak().lines().filter(|l| l.trim_start().starts_with(".route(\"")) {
            let path = line.split('"').nth(1).unwrap();
            for (i, _) in line.match_indices('(') {
                let word = line[..i].rsplit(|c: char| !c.is_ascii_alphabetic()).next().unwrap();
                if ["get", "post", "put", "delete", "patch"].contains(&word) {
                    assert!(seen.insert((path.to_string(), word.to_string())), "{word} {path} is routed twice");
                }
            }
        }
        assert!(seen.len() > 100, "the table was not read: {}", seen.len());
    }

    /// Y11 (O1): a Bandcamp read that failed tells anyone but an administrator a plain word (its bot check in its own words), an
    /// administrator its cause, on every route that reads Bandcamp. No test builds those routes, so each read of Bandcamp's in this
    /// file is looked at here: its failure goes through `bandcamp_failed`.
    #[tokio::test]
    async fn a_users_bandcamp_failure_is_plain_on_every_route() {
        use cratarr_core::{serve::who::Scope, serve::who::Who};
        let cause = || anyhow::anyhow!("192.168.1.20 refused the connection").context("cannot reach Bandcamp");
        let user = || Who { user: "bob".into(), admin: false, scope: Scope::Full, home: true };
        let admin = Who { user: "ann".into(), admin: true, scope: Scope::Full, home: true };
        assert_eq!(async { super::bandcamp_failed(None, &cause(), &cratarr_core::serve::who::Acting::of(&user())) }.await, "Bandcamp could not be read");
        let check = anyhow::Error::from(cratarr_outside::bandcamp::NotRead);
        assert_eq!(async { super::bandcamp_failed(None, &check, &cratarr_core::serve::who::Acting::of(&user())) }.await, check.to_string(), "its bot check in its own words");
        assert!(async { super::bandcamp_failed(None, &cause(), &cratarr_core::serve::who::Acting::of(&admin)) }.await.contains("192.168.1.20"), "an administrator its cause");
        let code: Vec<&str> = cratarr_test_utils::code::module(concat!(env!("CARGO_MANIFEST_DIR"), "/src/api.rs")).unwrap().leak().lines().collect();
        let reads = ["::get().album(", "::get().stream(", "discover::bandcamp_artist("];
        let mut seen = 0;
        for (i, line) in code.iter().enumerate().filter(|(_, l)| reads.iter().any(|r| l.contains(r))) {
            let read = code[i..(i + 3).min(code.len())].concat();
            assert!(read.contains("bandcamp_failed") || read.contains(".ok()"), "line {}: its failure is not made plain: {line}", i + 1);
            seen += 1;
        }
        assert!(seen >= 5, "the reads were not found: {seen}");
    }

    /// SCENARIOS-S4 S4.6 (red first): two requests to a whole-library route at once, the second begins only when the first has
    /// answered; two to another route run side by side. S4.11 (red first): the search waits its turn too. S4.15 (red first): the
    /// turn weighs memory: two insights still one at a time, two searches side by side within its budget.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn whole_requests_go_one_at_a_time() {
        use axum::body::Body;
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        use tower::ServiceExt;
        static IN: AtomicUsize = AtomicUsize::new(0);
        static MOST: AtomicUsize = AtomicUsize::new(0);
        async fn held() -> &'static str {
            MOST.fetch_max(IN.fetch_add(1, SeqCst) + 1, SeqCst);
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            IN.fetch_sub(1, SeqCst);
            "ok"
        }
        // On one line: the route table's scan (`no_path_and_method_is_routed_twice`) reads lines that begin `.route(`.
        let app = axum::Router::new().route("/api/insights", axum::routing::get(held)).route("/api/search", axum::routing::get(held)).route("/api/state", axum::routing::get(held)).layer(axum::middleware::from_fn(super::request_ids));
        let ask = |p: &str| axum::http::Request::get(p).body(Body::empty()).unwrap();
        for (path, most) in [("/api/insights", 1), ("/api/search", 2), ("/api/state", 2)] {
            MOST.store(0, SeqCst);
            let (a, b) = tokio::join!(app.clone().oneshot(ask(path)), app.clone().oneshot(ask(path)));
            assert!(a.unwrap().status().is_success() && b.unwrap().status().is_success(), "{path}");
            assert_eq!(MOST.load(SeqCst), most, "{path}: at most {most} at once");
        }
    }

    #[tokio::test]
    async fn every_answer_carries_its_request_id() {
        use axum::body::Body;
        use tower::ServiceExt;
        let app = axum::Router::new().route("/x", axum::routing::get(|| async { "ok" })).layer(axum::middleware::from_fn(super::request_ids));
        let id_of = |r: axum::response::Response| r.headers()["x-request-id"].to_str().unwrap().to_string();
        let ask = |id: Option<&str>| {
            let mut b = axum::http::Request::get("/x");
            if let Some(id) = id {
                b = b.header("x-request-id", id);
            }
            b.body(Body::empty()).unwrap()
        };
        // A proxy's id is kept; without one, or with one that is not a plain token, Cratarr makes its own.
        assert_eq!(id_of(app.clone().oneshot(ask(Some("caddy-42"))).await.unwrap()), "caddy-42");
        let own = id_of(app.clone().oneshot(ask(None)).await.unwrap());
        assert!(own.len() == 16 && own.bytes().all(|b| b.is_ascii_hexdigit()), "{own}");
        assert_ne!(id_of(app.clone().oneshot(ask(Some("a b"))).await.unwrap()), "a b");
        assert_ne!(own, id_of(app.oneshot(ask(None)).await.unwrap()));
    }

    #[tokio::test]
    async fn a_slow_answer_is_named_by_its_method_and_route() {
        use axum::body::Body;
        use tower::ServiceExt;
        // Where request_ids runs (a layer around the routes), the route that took the request is known.
        let seen = |req: &axum::extract::Request| super::route_of(req.method(), req.extensions().get::<axum::extract::MatchedPath>().map(|m| m.as_str()), req.uri().path());
        // On one line: `no_path_and_method_is_routed_twice` reads each line that starts with a route as the table's.
        let wind = axum::Router::new().route("/api/stream/{source}/{id}/wind", axum::routing::get(|| async { "ok" }));
        let app = wind
            .fallback(|| async { "page" })
            .layer(axum::middleware::from_fn(move |req: axum::extract::Request, next: axum::middleware::Next| async move {
                let route = seen(&req);
                let mut res = next.run(req).await;
                res.headers_mut().insert("x-route", axum::http::HeaderValue::from_str(&route).unwrap());
                res
            }));
        let route = |uri: &str| {
            let app = app.clone();
            let uri = uri.to_string();
            async move { app.oneshot(axum::http::Request::get(uri.as_str()).body(Body::empty()).unwrap()).await.unwrap().headers()["x-route"].to_str().unwrap().to_string() }
        };
        assert_eq!(route("/api/stream/cratarr/tr-1/wind?dir=back").await, "GET /api/stream/{source}/{id}/wind");
        assert_eq!(route("/albums/some/where/deep").await, "GET /albums/some/where", "no route: the path's first three parts");
        assert_eq!(super::route_of(&axum::http::Method::PUT, Some("/api/players/{name}"), "/api/players/Phone"), "PUT /api/players/{name}");
    }

    /// SCENARIOS-LOG LOG.1's Never and its upstream Given: no secret in an error's line. An upstream failure (502) whose cause names
    /// an address with its key in the query, asked with a cookie, a key, a password and a query of its own: no line carries any of
    /// them, and the answer is one line at ERROR in the request's span, with its route, status, who and words (the query cut). Its
    /// body's words have the query cut too (LOG.4 (a)).
    #[tokio::test]
    async fn no_secret_reaches_an_error_line() {
        use axum::body::Body;
        use tower::ServiceExt;
        let failed = || async {
            let cause = anyhow::anyhow!("error sending request for url (http://192.168.1.20:8686/api/v1/system?apikey=SECRETAPIKEY)").context("Lidarr could not be read");
            Err::<(), super::ApiError>(cratarr_store::app::error::ToggleError::Upstream(cause).into())
        };
        let app = axum::Router::new().route("/api/lidarr/{id}", axum::routing::post(failed)).layer(axum::middleware::from_fn(super::request_ids));
        let log = cratarr_core::diagnostics::printed();
        let req = axum::http::Request::post("/api/lidarr/7?token=SECRETQUERY")
            .header("x-request-id", "logs01")
            .header("cookie", "cratarr_session=SECRETCOOKIE")
            .header("authorization", "Bearer cratarr_SECRETBEARER")
            .header("content-type", "application/json")
            .body(Body::from(r#"{"password":"SECRETPASSWORD"}"#))
            .unwrap();
        let r = app.oneshot(req).await.unwrap();
        assert_eq!(r.status(), axum::http::StatusCode::BAD_GATEWAY);
        let body: serde_json::Value = serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap()).unwrap();
        // Changed by design (LOG.4 (a)): the answer's own words carry no query either, cut as its line cuts them.
        let shown = "Lidarr could not be read: error sending request for url (http://192.168.1.20:8686/api/v1/system?…)";
        assert_eq!(body["error"], shown, "the body, its query cut");
        let lines = log.lines();
        for secret in ["SECRETAPIKEY", "SECRETQUERY", "SECRETCOOKIE", "SECRETBEARER", "SECRETPASSWORD"] {
            assert!(lines.iter().all(|l| !l.contains(secret)), "{secret} in the log: {lines:#?}");
        }
        let said = log.of_request("logs01");
        assert_eq!(said.len(), 1, "one line for the answer: {said:#?}");
        let line = &said[0];
        assert_eq!(cratarr_core::diagnostics::level_of(line), "ERROR", "{line}");
        for part in ["path=\"POST /api/lidarr/{id}\"", "status=502", "who=\"not signed in\"", "Lidarr could not be read: error sending request for url (http://192.168.1.20:8686/api/v1/system?…)"] {
            assert!(line.contains(part), "{part}: {line}");
        }
        let rows = log.rows();
        assert!(rows.iter().all(|r| !r.fields.to_string().contains("SECRET")), "{rows:#?}");
    }

    #[test]
    fn the_export_address_names_playlists_and_options() {
        let r = ExportRequest::from_query("playlist=Chill&playlist=Caf%C3%A9+Jazz&tracks=1&flat=1&combine=Chill+%2B+Jazz");
        assert_eq!(r.playlists, ["Chill", "Café Jazz"]);
        assert!(r.tracks && r.flat);
        assert_eq!(r.combine.as_deref(), Some("Chill + Jazz"));
        assert_eq!(form_decode("100%"), "100%", "a lone % stays");
        let o = ExportRequest::from_query("playlist=A&flat=1").options().ok().unwrap();
        assert_eq!(o.arrange, cratarr_base::export::Arrange::Library, "one folder only applies with tracks");
        assert!(ExportRequest::from_query("tracks=1").options().is_err(), "no playlist");
        assert!(ExportRequest::from_query("playlist=A&combine=+").options().is_err(), "a blank combined name");
    }

    /// A fake Bandcamp: an album whose first track streams `frames` MP3 frames (128 kb/s, 417 bytes each) from its media hosts,
    /// answered by the server's own fake (G4) as Bandcamp's media hosts answer, a range too. The album is taken as read: no page is
    /// asked for. The server, its outside services the fake's.
    async fn fake_bandcamp(page: &str, frames: usize) -> (String, Vec<u8>, std::sync::Arc<cratarr_served::serve::Serve>) {
        use axum::http::{StatusCode, header};
        let mut mp3: Vec<u8> = Vec::new();
        for _ in 0..frames {
            let mut f = vec![0xFF, 0xFB, 0x90, 0x64];
            f.resize(417, 0);
            mp3.extend(f);
        }
        let stream = "https://t4.bcbits.com/stream/fake/1".to_string();
        let fake = cratarr_outside::app::fake::Fake::new(std::sync::Arc::new(|_: &cratarr_outside::app::fake::Asked| Some((404, String::new()))));
        let (body, at) = (mp3.clone(), stream.clone());
        fake.answer_whole(std::sync::Arc::new(move |req: &reqwest::Request| {
            if req.url().as_str() != at {
                return None;
            }
            let from = req.headers().get(header::RANGE).and_then(|v| v.to_str().ok()?.strip_prefix("bytes=")?.strip_suffix('-')?.parse::<usize>().ok());
            let r = match from {
                Some(f) => axum::http::Response::builder()
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_TYPE, "audio/mpeg")
                    .header(header::CONTENT_RANGE, format!("bytes {f}-{}/{}", body.len() - 1, body.len()))
                    .body(body[f..].to_vec()),
                None => axum::http::Response::builder().status(StatusCode::OK).header(header::CONTENT_TYPE, "audio/mpeg").header(header::ACCEPT_RANGES, "bytes").body(body.clone()),
            };
            Some(reqwest::Response::from(r.expect("a stream's answer")))
        }));
        let served = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        assert!(served.attach_outside(cratarr_outside::app::outside::Outside::faked(fake)), "the fake attached before their first use");
        cratarr_outside::bandcamp::Bandcamp::get().keep(cratarr_outside::bandcamp::Album {
            url: page.into(),
            title: "Fake".into(),
            artist: "Faker".into(),
            cover: None,
            tracks: vec![cratarr_outside::bandcamp::Track { n: 1, title: "One".into(), artist: None, duration_secs: Some(12.5), stream: Some(stream), page: None }],
            released: None,
            label: None,
            account: None,
            about: None,
            credits: None,
            tags: Vec::new(),
        });
        (cratarr_outside::bandcamp::track_id(page, 1), mp3, served)
    }

    async fn body(r: axum::response::Response) -> Vec<u8> {
        axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap().to_vec()
    }

    /// What `/api/stream/bandcamp/{id}` and `/api/file/bandcamp/{id}` answer, whatever form a player asks for (`as`,
    /// `whole`): the preview relayed as it is.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_preview_streams_through_cratarr_as_it_is_with_its_ranges() {
        use axum::http::StatusCode;
        // A stream reads Bandcamp's switch (Y12).
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let page = "https://relay.bandcamp.com/album/fake";
        let (id, mp3, served) = fake_bandcamp(page, 60).await;
        // From its start: its MP3, its length from its page, Bandcamp's own length and ranges.
        let r = super::bandcamp_relay(Some(&served), &id, None, 0, &cratarr_core::serve::who::Acting::Cratarr).await;
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(r.headers()["content-type"], "audio/mpeg");
        assert_eq!(r.headers()["x-duration-ms"], "12500");
        assert_eq!(r.headers()["accept-ranges"], "bytes");
        assert_eq!(body(r).await, mp3);
        // A player's own range (the app's, Kodi's) passed on, and Bandcamp's answer to it.
        let r = super::bandcamp_relay(Some(&served), &id, Some("bytes=1000-"), 0, &cratarr_core::serve::who::Acting::Cratarr).await;
        assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(r.headers()["content-range"], format!("bytes 1000-{}/{}", mp3.len() - 1, mp3.len()).as_str());
        assert_eq!(body(r).await, &mp3[1000..]);
        // From a moment (the page's seek, `from_ms`): one second is 16000 bytes in, the next whole frame (the 40th) 263
        // bytes on, 16 ms later; no length of its own.
        let r = super::bandcamp_relay(Some(&served), &id, Some("bytes=5-"), 1000, &cratarr_core::serve::who::Acting::Cratarr).await;
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(r.headers()["x-start-ms"], "1016");
        assert!(r.headers().get("content-range").is_none());
        assert_eq!(body(r).await, &mp3[39 * 417..]);
        // Not a preview's track: nothing asked of Bandcamp.
        assert_eq!(super::bandcamp_relay(Some(&served), "bc.!!", None, 0, &cratarr_core::serve::who::Acting::Cratarr).await.status(), StatusCode::NOT_FOUND);
        let album = cratarr_outside::bandcamp::track_id(page, 0);
        assert_eq!(super::bandcamp_relay(Some(&served), &album, None, 0, &cratarr_core::serve::who::Acting::Cratarr).await.status(), StatusCode::NOT_FOUND, "the album is no track");
    }
}
