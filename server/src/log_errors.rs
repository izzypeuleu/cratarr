//! SCENARIOS-LOG through the whole router. LOG.1: every error answer a person sees is one line in its request's span, with the words
//! the page shows, the route's pattern (never the raw query), the status and who asked, both in the log the server prints and in
//! Cratarr's own (diagnostics). LOG.2's server half: an error the page made itself (`POST /api/log/page`) logged once, with who and
//! the device.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::diagnostics::{Printed, level_of, printed};
use crate::whole_router::Whole;

/// `path` asked as request `id`, by `by` (a header), with `body`: the answer's status and its body as JSON.
async fn ask(w: &Whole, id: &str, by: Option<(&str, &str)>, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(path).header("x-request-id", id).header("accept", "application/json").header("content-type", "application/json");
    if let Some((name, value)) = by {
        req = req.header(name, value);
    }
    let r = w.router.clone().oneshot(req.body(body.map_or_else(Body::empty, |b| Body::from(b.to_string()))).unwrap()).await.unwrap();
    assert_eq!(r.headers()["x-request-id"], id);
    let status = r.status();
    let bytes = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// What one error answer's line says.
struct Said<'a> {
    id: &'a str,
    route: &'a str,
    status: u16,
    who: &'a str,
    words: &'a str,
    level: &'a str,
}

/// The answer's one line: printed in its request's span with its words, route, status and who, at its level, and no other line of
/// the request says its status; kept as a row of Cratarr's own log with the same.
fn one_line(log: &Printed, s: &Said) {
    let lines = log.of_request(s.id);
    let said: Vec<&String> = lines.iter().filter(|l| l.contains(&format!("status={}", s.status))).collect();
    assert_eq!(said.len(), 1, "{} {}: one line for the answer, not {}: {lines:#?}", s.route, s.status, said.len());
    let line = said[0];
    assert!(line.contains(s.words), "{}: its words {:?}: {line}", s.route, s.words);
    assert!(line.contains(&format!("path=\"{}\"", s.route)), "{}: its route's pattern: {line}", s.route);
    assert!(line.contains(&format!("who=\"{}\"", s.who)), "{}: who asked, {}: {line}", s.route, s.who);
    assert_eq!(level_of(line), s.level, "{}: {line}", s.route);
    let rows = log.rows();
    let row = rows.iter().find(|r| r.fields["request"] == s.id && r.fields["status"] == s.status).unwrap_or_else(|| panic!("{}: no row kept: {rows:#?}", s.route));
    assert_eq!((row.area.as_str(), row.level.as_str()), ("server", s.level.to_lowercase().as_str()), "{}", s.route);
    assert_eq!((row.fields["reason"].as_str(), row.fields["path"].as_str(), row.fields["who"].as_str()), (Some(s.words), Some(s.route), Some(s.who)), "{}", s.route);
}

/// LOG.1: each answer the page can show with words, through the router `main` serves, signing in required: one line each, in its
/// request's span, with the words, route, status and who; 4xx at WARN (0.19, observability). A refusal at the door has its `signin:` line, and no second.
/// An image's "no photo" 404 (the page shows a placeholder) is DEBUG, never INFO; a 2xx is no error's.
#[tokio::test]
async fn every_error_a_person_sees_is_logged_with_its_words() {
    let w = Whole::open("log-errors").await;
    w.served.users.create("alice", "alice pw", false).unwrap();
    let (root, alice, key) = (w.session("me"), w.session("alice"), w.key("me", "read"));
    let (by_root, by_alice, by_key) = (Some(("cookie", root.as_str())), Some(("cookie", alice.as_str())), Some(("authorization", key.as_str())));
    let log = printed();

    // Change cover, refused at once (COU.21): an address not https.
    let (status, a) = ask(&w, "logq01", by_root, Method::POST, "/api/albums/cratarr/al-1/covers", Some(json!({ "url": "http://example.org/cover.jpg" }))).await;
    assert_eq!((status, a["error"].as_str()), (StatusCode::CONFLICT, Some("Only https addresses")), "{a}");
    one_line(&log, &Said { id: "logq01", route: "POST /api/albums/{source}/{album}/covers", status: 409, who: "me", words: "Only https addresses", level: "WARN" });
    // 0.19, observability: the refusal names the record it refused, by the route's own parameters, in the line and in the row kept.
    let line = log.of_request("logq01").into_iter().find(|l| l.contains("status=409")).unwrap_or_default();
    assert!(line.contains("ids=\"source=cratarr album=al-1\""), "the album refused, by its id: {line}");
    let rows = log.rows();
    let row = rows.iter().find(|r| r.fields["request"] == "logq01" && r.fields["status"] == 409).expect("its row");
    assert_eq!(row.fields["ids"].as_str(), Some("source=cratarr album=al-1"));

    // Alice on an administrators' route.
    let (status, a) = ask(&w, "logq02", by_alice, Method::PUT, "/api/settings/floor", Some(json!({ "gb": 10 }))).await;
    assert_eq!((status, a["error"].as_str()), (StatusCode::FORBIDDEN, Some("This is for administrators.")), "{a}");
    one_line(&log, &Said { id: "logq02", route: "PUT /api/settings/floor", status: 403, who: "alice", words: "This is for administrators.", level: "WARN" });

    // A composer not found, its key in the route and its query never in the line.
    let (status, a) = ask(&w, "logq03", by_alice, Method::GET, "/api/classical/composers/nobody?from=search", None).await;
    assert_eq!((status, a["error"].as_str()), (StatusCode::NOT_FOUND, Some("No such composer.")), "{a}");
    one_line(&log, &Said { id: "logq03", route: "GET /api/classical/composers/{key}", status: 404, who: "alice", words: "No such composer.", level: "WARN" });
    let lines = log.of_request("logq03");
    assert!(lines.iter().all(|l| !l.contains("from=search") && !l.contains("/composers/nobody")), "never the raw path or query");
    assert!(lines.iter().any(|l| l.contains("ids=\"key=nobody\"")), "its key, by the route's own parameter (0.19, observability)");

    // A bad settings body.
    let (status, a) = ask(&w, "logq04", by_root, Method::PUT, "/api/settings/floor", Some(json!({ "gb": "x" }))).await;
    assert_eq!((status, a["error"].as_str()), (StatusCode::BAD_REQUEST, Some("Give the floor in GB, from 0.")), "{a}");
    one_line(&log, &Said { id: "logq04", route: "PUT /api/settings/floor", status: 400, who: "me", words: "Give the floor in GB, from 0.", level: "WARN" });

    // A key that only reads, refused at the door.
    let (status, a) = ask(&w, "logq05", by_key, Method::PUT, "/api/settings/floor", Some(json!({ "gb": 10 }))).await;
    assert_eq!((status, a["error"].as_str()), (StatusCode::FORBIDDEN, Some("This key only reads.")), "{a}");
    one_line(&log, &Said { id: "logq05", route: "PUT /api/settings/floor", status: 403, who: "key a client", words: "This key only reads.", level: "WARN" });

    // No sign-in: its `signin:` line is the one.
    let (status, a) = ask(&w, "logq06", None, Method::GET, "/api/library", None).await;
    assert_eq!((status, a["error"].as_str()), (StatusCode::UNAUTHORIZED, Some("Sign in to Cratarr.")), "{a}");
    let lines = log.of_request("logq06");
    let said: Vec<&String> = lines.iter().filter(|l| l.contains("status=401")).collect();
    assert_eq!(said.len(), 1, "one line, the sign-in's: {lines:#?}");
    assert!(said[0].contains("signin: request refused"), "{}", said[0]);

    // An image's "no photo": DEBUG only.
    let (status, a) = ask(&w, "logq07", by_root, Method::GET, "/api/artists/ar-1/photo", None).await;
    assert_eq!((status, a["error"].as_str()), (StatusCode::NOT_FOUND, Some("no photo")), "{a}");
    let lines = log.of_request("logq07");
    let said: Vec<&String> = lines.iter().filter(|l| l.contains("status=404")).collect();
    assert_eq!(said.len(), 1, "one line: {lines:#?}");
    assert_eq!(level_of(said[0]), "DEBUG", "{}", said[0]);
    assert!(said[0].contains("no photo") && said[0].contains("path=\"GET /api/artists/{id}/photo\""), "{}", said[0]);

    // A 2xx: no error's line.
    let (status, _) = ask(&w, "logq08", by_root, Method::GET, "/api/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(log.of_request("logq08").iter().all(|l| !l.contains("status=")), "{:#?}", log.of_request("logq08"));
}

/// LOG.2's server half: a page's own error, sent once (`POST /api/log/page {words, where, at}`), logged at WARN as a `page:` line in
/// its request's span, with who and the device, and kept in Cratarr's own log; at most 20 a device a minute (the rest counted in one
/// line at the minute's end: the cap's own test).
#[tokio::test]
async fn a_page_error_is_logged_once_with_who() {
    let w = Whole::open("log-page").await;
    w.served.users.create("alice", "alice pw", false).unwrap();
    let alice = w.session("alice");
    let by_alice = Some(("cookie", alice.as_str()));
    let log = printed();
    let shown = json!({ "words": "Cratarr can't be reached", "where": "Library · Player", "at": 1_763_800_000_000i64 });
    let (status, a) = ask(&w, "logp01", by_alice, Method::POST, "/api/log/page", Some(shown.clone())).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{a}");
    let lines = log.of_request("logp01");
    let page: Vec<&String> = lines.iter().filter(|l| l.contains(" page: ")).collect();
    assert_eq!(page.len(), 1, "once: {lines:#?}");
    assert_eq!(level_of(page[0]), "WARN", "{}", page[0]);
    for part in ["Cratarr can't be reached", "Library · Player", "1763800000000", "who=\"alice\"", "device=\"the sweep\""] {
        assert!(page[0].contains(part), "{part}: {}", page[0]);
    }
    let rows = log.rows();
    let row = rows.iter().find(|r| r.area == "page" && r.fields["request"] == "logp01").unwrap_or_else(|| panic!("kept: {rows:#?}"));
    assert_eq!((row.level.as_str(), row.fields["words"].as_str(), row.fields["who"].as_str()), ("warn", Some("Cratarr can't be reached"), Some("alice")));
    // A burst from one device: 20 lines a minute, the rest held.
    for n in 2..=30 {
        let (status, _) = ask(&w, &format!("logp{n:02}"), by_alice, Method::POST, "/api/log/page", Some(shown.clone())).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{n}");
    }
    let said = log.lines().iter().filter(|l| l.contains(" page: ") && l.contains("Cratarr can't be reached")).count();
    assert_eq!(said, 20, "20 a device a minute");
}

/// SCENARIOS-PF (the owner, 2026-12-06: a play that does not start says so, and is logged with the record and its reason): the
/// page's line for a play that did not start comes with its `play` part (record, track, reason), and is logged at WARN as one
/// `play:` line in its request's span, with the record, the track, the reason, the words shown, where, who and the device, kept in
/// Cratarr's own log; not as a `page:` line beside it. Red first: the part is dropped and the line is a `page:` one, with no record.
#[tokio::test]
async fn a_play_that_did_not_start_is_logged_with_its_record() {
    let w = Whole::open("log-play").await;
    // Bob, not alice: the cap counts each device's lines a minute, and alice's burst is the test above's.
    w.served.users.create("bob", "bob pw", false).unwrap();
    let bob = w.session("bob");
    let log = printed();
    let shown = json!({
        "words": "Late Set did not start: The server could not read this album.",
        "where": "Library · Play",
        "at": 1_765_039_287_000i64,
        "play": { "record": "al-7", "track": null, "reason": "refused" }
    });
    let (status, a) = ask(&w, "logpf1", Some(("cookie", bob.as_str())), Method::POST, "/api/log/page", Some(shown)).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{a}");
    let lines = log.of_request("logpf1");
    let play: Vec<&String> = lines.iter().filter(|l| l.contains(" play: ")).collect();
    assert_eq!(play.len(), 1, "one play line: {lines:#?}");
    assert_eq!(level_of(play[0]), "WARN", "{}", play[0]);
    for part in ["record=\"al-7\"", "reason=\"refused\"", "The server could not read this album.", "Library · Play", "who=\"bob\"", "device=\"the sweep\""] {
        assert!(play[0].contains(part), "{part}: {}", play[0]);
    }
    assert!(lines.iter().all(|l| !l.contains(" page: ")), "not a page line beside it: {lines:#?}");
    let rows = log.rows();
    let row = rows.iter().find(|r| r.area == "play" && r.fields["request"] == "logpf1").unwrap_or_else(|| panic!("kept: {rows:#?}"));
    assert_eq!((row.level.as_str(), row.fields["record"].as_str(), row.fields["reason"].as_str()), ("warn", Some("al-7"), Some("refused")));
    // A code the server doesn't know: logged all the same, as `unknown`, its words beside it; never refused.
    let odd = json!({ "words": "Late Set did not start: something new.", "where": "Library · Play", "play": { "record": "al-7", "reason": "made-up" } });
    let (status, a) = ask(&w, "logpf2", Some(("cookie", bob.as_str())), Method::POST, "/api/log/page", Some(odd)).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{a}");
    let lines = log.of_request("logpf2");
    let play: Vec<&String> = lines.iter().filter(|l| l.contains(" play: ")).collect();
    assert_eq!(play.len(), 1, "{lines:#?}");
    assert!(play[0].contains("reason=\"unknown\"") && play[0].contains("raw=\"made-up\""), "{}", play[0]);
}

// From here on the tests build routers of their own. The route sweep (`whole_router::named_routes`) reads a file's routes only up to
// its first test marker, so one stands here, though the whole module is the tests'.

/// LOG.4 (a): no answer's `error` carries an address's query, in the answer itself as in its line, in the request layer every answer
/// passes (`api::request_ids`). An upstream failure (502) whose cause names an address with its key in the query; a refusal built as
/// JSON by hand (409), its other fields kept; an answer whose line was written already (`Logged`). Each shows the page its words with
/// the query cut to "?…", and nothing else of them changed; the upstream failure's line has no query either.
#[cfg(test)]
#[tokio::test]
async fn no_answer_carries_a_query_string() {
    use axum::response::IntoResponse;
    let upstream = || async {
        let cause = anyhow::anyhow!("error sending request for url (http://192.168.1.20:8686/api/v1/system?apikey=SECRETAPIKEY)").context("Lidarr could not be read");
        Err::<(), crate::api::ApiError>(cratarr_store::app::error::ToggleError::Upstream(cause).into())
    };
    let by_hand = || async {
        (StatusCode::CONFLICT, axum::Json(json!({ "error": "That image is not one of the album's covers: https://example.org/cover.jpg?sig=SECRETSIG", "taken": true })))
    };
    let logged = || async {
        let mut r = (StatusCode::BAD_REQUEST, axum::Json(json!({ "error": "Not read: https://example.org/a.jpg?token=SECRETTOKEN&x=1 (try again)" }))).into_response();
        r.extensions_mut().insert(crate::diagnostics::Logged);
        r
    };
    let app = axum::Router::new()
        .route("/api/lidarr/{id}", axum::routing::post(upstream))
        .route("/api/by-hand", axum::routing::post(by_hand))
        .route("/api/logged", axum::routing::post(logged))
        .layer(axum::middleware::from_fn(crate::api::request_ids));
    let log = printed();
    let answer = |id: &'static str, uri: &'static str| {
        let app = app.clone();
        async move {
            let req = Request::post(uri).header("x-request-id", id).header("content-type", "application/json").body(Body::empty()).unwrap();
            let r = app.oneshot(req).await.unwrap();
            let status = r.status();
            (status, serde_json::from_slice::<Value>(&axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap()).unwrap())
        }
    };
    let (status, body) = answer("logc01", "/api/lidarr/7").await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(body["error"], "Lidarr could not be read: error sending request for url (http://192.168.1.20:8686/api/v1/system?…)", "{body}");
    let (status, body) = answer("logc02", "/api/by-hand").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body, json!({ "error": "That image is not one of the album's covers: https://example.org/cover.jpg?…", "taken": true }));
    let (status, body) = answer("logc03", "/api/logged").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "Not read: https://example.org/a.jpg?… (try again)", "{body}");
    assert!(log.lines().iter().all(|l| !l.contains("SECRET")), "{:#?}", log.lines());
    assert!(log.of_request("logc03").iter().all(|l| !l.contains("status=")), "a line written already has no second");
}

/// The one line of an answer a page shows no words of (a picture or bytes not there): at DEBUG, "no words", its route's pattern.
fn one_quiet_line(log: &Printed, id: &str, route: &str, status: u16) {
    let lines = log.of_request(id);
    let said: Vec<&String> = lines.iter().filter(|l| l.contains(&format!("status={status}"))).collect();
    assert_eq!(said.len(), 1, "{route}: one line: {lines:#?}");
    assert_eq!(level_of(said[0]), "DEBUG", "{route}: {}", said[0]);
    assert!(said[0].contains("no words") && said[0].contains(&format!("path=\"{route}\"")), "{route}: {}", said[0]);
}

/// LOG.4 (b): an error the page shows in plain text, or with no words, is logged too, in the same one place (`api::request_ids`). The
/// plain-text 403 of a sign-in from another site, with its words, its body as it was; a bare status with "no words": a method the
/// route has not, the guest gate's "nothing here", the bare 500 `access::require` answers when its check fails, a Subsonic client's
/// stream not there. Each one line at its level. A picture or bytes not there are DEBUG: a track's waveform not worked out, a
/// Subsonic client's picture (`getCoverArt`, `getAvatar`), told by the path's method, as the route is one for every method.
#[tokio::test]
async fn a_plain_text_or_bare_error_is_logged_too() {
    let w = Whole::open("log-bare").await;
    let root = w.session("me");
    let by_root = Some(("cookie", root.as_str()));
    let log = printed();

    // A sign-in from another site: plain text.
    let req = Request::builder()
        .method(Method::POST)
        .uri("/signin")
        .header("x-request-id", "logb01")
        .header("host", "192.168.1.10:8080")
        .header("origin", "https://example.org")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from("username=me&password=wrong"))
        .unwrap();
    let r = w.router.clone().oneshot(req).await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    let text = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
    assert_eq!(&text[..], b"A sign-in from another site is refused.", "its body as it was");
    one_line(&log, &Said { id: "logb01", route: "POST /signin", status: 403, who: "not signed in", words: "A sign-in from another site is refused.", level: "WARN" });

    // A method the route has not: a bare 405.
    let (status, a) = ask(&w, "logb02", by_root, Method::PATCH, "/api/settings/floor", Some(json!({ "gb": 10 }))).await;
    assert_eq!((status, a), (StatusCode::METHOD_NOT_ALLOWED, Value::Null));
    one_line(&log, &Said { id: "logb02", route: "PATCH /api/settings/floor", status: 405, who: "me", words: "no words", level: "WARN" });

    // The guest gate's "nothing here": a page someone opened, INFO.
    let (status, _) = ask(&w, "logb03", None, Method::GET, "/api/guest/now", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    one_line(&log, &Said { id: "logb03", route: "GET /api/guest/now", status: 404, who: "not signed in", words: "no words", level: "WARN" });

    // A track's waveform not worked out: the seekbar draws none, DEBUG.
    let (status, _) = ask(&w, "logb04", by_root, Method::GET, "/api/track/cratarr/tr-404/waveform", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    one_quiet_line(&log, "logb04", "GET /api/track/{source}/{id}/waveform", 404);

    // In the same one place: the bare 500 `access::require` answers, and a Subsonic client's 404s, one route for every method.
    let bare = axum::Router::new()
        .route("/api/fails", axum::routing::get(|| async { StatusCode::INTERNAL_SERVER_ERROR }))
        .route("/rest/{method}", axum::routing::get(|| async { StatusCode::NOT_FOUND }))
        .layer(axum::middleware::from_fn(crate::api::request_ids));
    let asked = |id: &'static str, uri: &'static str| {
        let bare = bare.clone();
        async move { bare.oneshot(Request::get(uri).header("x-request-id", id).body(Body::empty()).unwrap()).await.unwrap().status() }
    };
    assert_eq!(asked("logb05", "/api/fails").await, StatusCode::INTERNAL_SERVER_ERROR);
    one_line(&log, &Said { id: "logb05", route: "GET /api/fails", status: 500, who: "not signed in", words: "no words", level: "ERROR" });
    assert_eq!(asked("logb06", "/rest/stream.view?id=tr-1&u=me").await, StatusCode::NOT_FOUND);
    one_line(&log, &Said { id: "logb06", route: "GET /rest/{method}", status: 404, who: "not signed in", words: "no words", level: "WARN" });
    for (id, uri) in [("logb07", "/rest/getCoverArt.view?id=al-1&u=me"), ("logb08", "/rest/getCoverArt?id=ar-1"), ("logb09", "/rest/getAvatar?username=me")] {
        assert_eq!(asked(id, uri).await, StatusCode::NOT_FOUND);
        one_quiet_line(&log, id, "GET /rest/{method}", 404);
    }
    assert!(log.lines().iter().all(|l| !l.contains("u=me") && !l.contains("username=")), "never a query");
}
