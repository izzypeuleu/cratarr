use std::sync::Arc;
use axum::{Json, Router};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use cratarr_app::app::App;
use super::common::{Cause, plain_id};

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .merge(super::records::routes())
        .merge(super::library::routes())
        .merge(super::playing::routes())
        .merge(super::crates::routes())
        .merge(super::playlists::routes())
        .merge(super::listening::routes())
        .merge(super::incoming::routes())
        .merge(super::settings::routes())

        // The Library's Tracks, everyone's (it sat with the administrators' by mistake since 0.9.4).
        // The administrators' (decision 0051): the server's settings, what comes in, the library's changes and its
        // health, the folders, the diagnostics.
        .merge(
            Router::new()
            .merge(super::records::admin_routes())
            .merge(super::library::admin_routes())
            .merge(super::playing::admin_routes())
            .merge(super::playlists::admin_routes())
            .merge(super::incoming::admin_routes())
            .merge(super::settings::admin_routes())
                .layer(axum::middleware::from_fn_with_state(app.served.clone(), cratarr_served::serve::access::admin)),
        )
        .fallback(cratarr_core::web::serve)
        .with_state(app)
}

/// An answer slower than this (ms, until its head: a stream's body is not counted) is written down.
const SLOW_MS: u128 = 1000;

/// Every answer carries its request's id (`X-Request-Id`) and how long it took to start (`X-Response-Time-Ms`), and the
/// request runs in a `request` span with its id and the app's connection id (`X-Cratarr-Connection`), so the events it
/// logs carry both (decision 0045). Outermost: the sign-in layer's refusals have them too. First a peer that is not a
/// proxy named loses its forwarding headers (serve::proxy); then the client is counted (serve::rate); an answer slower
/// than [SLOW_MS] is a warning in the log, with what was asked (its method and route, `route_of`) and its status.
pub async fn request_ids(mut req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    use tracing::Instrument;
    let peer = req.extensions().get::<axum::extract::ConnectInfo<std::net::SocketAddr>>().map(|c| c.0);
    // Whether a proxy forwarded it, as it came (the home address's proof answers only one that came straight, 0.19.3).
    let came = cratarr_core::serve::proxy::CameForwarded(cratarr_core::serve::proxy::forwarded(req.headers()));
    req.extensions_mut().insert(came);
    cratarr_core::serve::proxy::screen(req.headers_mut(), peer.map(|p| p.ip()));
    let (id, conn) = {
        let header = |name: &str| req.headers().get(name).and_then(|v| v.to_str().ok()).filter(|v| plain_id(v)).map(str::to_string);
        (header("x-request-id").unwrap_or_else(new_request_id), header("x-cratarr-connection"))
    };
    let client = cratarr_served::serve::signin::client(req.headers(), peer);
    cratarr_core::serve::rate::RATES.seen(&client, conn.as_deref(), req.uri().path());
    let asked = cratarr_core::serve::rate::kind_of(req.uri().path());
    let route = route_of(req.method(), req.extensions().get::<axum::extract::MatchedPath>().map(|m| m.as_str()), req.uri().path());
    let ids = req.extensions().get::<axum::extract::MatchedPath>().map(|m| ids_of(m.as_str(), req.uri().path())).unwrap_or_default();
    let quiet = quiet_404(&route, req.uri().path());
    let span = tracing::info_span!("request", request = %id, conn = tracing::field::Empty);
    if let Some(c) = &conn {
        span.record("conn", c.as_str());
    }
    let started = std::time::Instant::now();
    let seen = cratarr_core::memwatch::request(asked.as_str());
    // Where its time goes (S0, the owner 2026-11-27: all slowness out): its work on the async worker, its wait for a blocking
    // thread and its work there, its store waits; the rest went waiting on something else.
    let cost = std::sync::Arc::new(cratarr_core::run::cost::Cost::default());
    // The whole-library requests share one turn (SCENARIOS-S4 S4.6, S4.15), the others waiting in the order they came: named in
    // memory's line as they wait, their wait in their slow line.
    let asked = std::time::Instant::now();
    // S4.15: its share of the turn, as much as it needs of the budget, so small reads go side by side and never beside a build.
    // speed-10: then room for it in memory, as a build waits for its own (speed-9's gate: five overlapped on a 600 MB floor);
    // speed-11: beside the reads let in, and none found within its wait is a busy answer, never a read let go on (speed-10's gate).
    let whole = match cratarr_domain::pace::whole_need_mb(&route) {
        Some(need) => Some(cratarr_core::run::whole::read_turn(need).await),
        None => None,
    };
    let turn_wait_ms = asked.elapsed().as_millis() as u64;
    let res = match &whole {
        Some(Err(cratarr_core::run::whole::NotLetIn::Busy)) => {
            (StatusCode::SERVICE_UNAVAILABLE, [(header::RETRY_AFTER, HeaderValue::from_static("5"))], Json(cratarr_served::serve::error_body::ErrorBody::new("Cratarr is busy. Try again in a moment."))).into_response()
        }
        _ => cratarr_core::run::cost::measured(cost.clone(), next.run(req).instrument(span.clone())).await,
    };
    drop((seen, whole));
    let ms = started.elapsed().as_millis();
    if ms > SLOW_MS {
        let status = res.status().as_u16();
        let (async_ms, pool_wait_ms, pool_ms, store_wait_ms) = cost.ms();
        let permit_wait_ms = cost.permit_ms();
        span.in_scope(|| {
            tracing::warn!(target: "server", client, path = route.as_str(), status, ms = ms as u64, async_ms, pool_wait_ms, pool_ms, store_wait_ms, turn_wait_ms, permit_wait_ms, "slow response")
        });
    }
    let mut res = said(res, &route, &ids, quiet, &client, &span).await;
    if let Ok(v) = HeaderValue::from_str(&id) {
        res.headers_mut().insert("x-request-id", v);
    }
    res.headers_mut().insert("x-response-time-ms", HeaderValue::from(ms as u64));
    // On every answer, what comes from a file's tags or from another server too: a browser takes it for what it says it is.
    res.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    res
}

/// The most of an error answer's body read for its words (SCENARIOS-LOG LOG.1): a JSON error is a line or two.
const ERROR_BODY: u64 = 4 * 1024;

/// The routes whose 404 is a picture or bytes not there ("no cover", "no photo", a bare 404): the page shows a placeholder or draws
/// nothing, never words, so their line is DEBUG (LOG.1). Since LOG.4 (b) a bare status is logged too, so the byte routes that answer
/// one join: a track's waveform, band-wave, spectrum, beats and bands not worked out, and Spotify's picture. Any other status of
/// theirs is logged as any answer's.
const QUIET_404: [&str; 11] = [
    "GET /api/cover/{source}/{id}",
    "GET /api/albums/{source}/{album}/cover",
    "GET /api/covers/release-group/{rg}",
    "GET /api/artists/{id}/photo",
    "GET /api/discover/artist/photo",
    "GET /api/track/{source}/{id}/waveform",
    "GET /api/track/{source}/{id}/band-wave",
    "GET /api/track/{source}/{id}/spectrum",
    "GET /api/track/{source}/{id}/beats",
    "GET /api/track/{source}/{id}/bands",
    "GET /api/spotify/cover/{kind}/{id}",
];

/// Subsonic's picture methods (`/rest/{method}`, `.view` or not): their 404 is a picture not there, as [QUIET_404]'s. The route is one
/// for every method, so the path's method tells (LOG.4 (b)); any other method's 404 (a stream, a download: the client says playback
/// failed) keeps its line.
const QUIET_REST: [&str; 2] = ["getCoverArt", "getAvatar"];

/// Whether a 404 of this request is a picture or bytes not there, its line DEBUG: a [QUIET_404] route, or a [QUIET_REST] method.
fn quiet_404(route: &str, path: &str) -> bool {
    QUIET_404.contains(&route) || path.strip_prefix("/rest/").map(|m| m.strip_suffix(".view").unwrap_or(m)).is_some_and(|m| QUIET_REST.contains(&m))
}

/// What a bare status says in its line (LOG.4 (b)): it has no words of its own.
const NO_WORDS: &str = "no words";

/// What an error answer's body says (LOG.1, LOG.4 (b)): JSON, its `error`; plain text, the text; nothing at all, a bare status.
#[derive(Clone, Copy)]
enum Shown {
    Json,
    Text,
    Bare,
}

/// An error answer's one line (SCENARIOS-LOG LOG.1, LOG.4 (b)), in the request's span: an answer of 400 and up whose body (at most
/// [ERROR_BODY], whole already) is JSON carrying an `error`, plain text, or nothing at all (a bare status, "no words"). Logged with its
/// words (`reason`), the route's pattern (`path`, never the raw query), its status, who asked (`access::require`'s asker) and the
/// client, and what it was about (`ids`: the route's own path parameters, `ids_of`); any address's query in the words cut. 5xx at
/// ERROR, 4xx at WARN (0.19, observability), a `quiet` 404 (`quiet_404`) at DEBUG. An answer whose
/// line is written already (`diagnostics::Logged`) has no second.
/// The words a page shows never carry an address's query either (LOG.4 (a)): a JSON `error` that has one is cut to "?…" in the
/// answer itself, as in its line. Anything else of the body is handed on as the same bytes.
async fn said(res: Response, route: &str, ids: &str, quiet: bool, client: &str, span: &tracing::Span) -> Response {
    use axum::body::HttpBody;
    let status = res.status();
    if status.as_u16() < 400 {
        return res;
    }
    let shown = match res.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()) {
        Some(t) if t.starts_with("application/json") => Shown::Json,
        Some(t) if t.starts_with("text/plain") => Shown::Text,
        None if res.body().size_hint().exact() == Some(0) => Shown::Bare,
        _ => return res,
    };
    if !res.body().size_hint().upper().is_some_and(|u| u <= ERROR_BODY) {
        return res;
    }
    let logged = res.extensions().get::<cratarr_core::diagnostics::Logged>().is_some();
    let (mut parts, body) = res.into_parts();
    let Ok(mut bytes) = axum::body::to_bytes(body, ERROR_BODY as usize).await else { return Response::from_parts(parts, axum::body::Body::empty()) };
    let words = match shown {
        Shown::Json => {
            let mut v = serde_json::from_slice::<serde_json::Value>(&bytes).ok();
            let words = v.as_ref().and_then(|v| match v.get("error")? {
                serde_json::Value::String(s) => Some(s.clone()),
                serde_json::Value::Null => None,
                other => Some(other.to_string()),
            });
            let cut = match v.as_ref().and_then(|v| v.get("error")) {
                Some(serde_json::Value::String(s)) => Some(cratarr_core::diagnostics::no_query(s)).filter(|c| c != s),
                _ => None,
            };
            if let (Some(v), Some(cut)) = (v.as_mut(), cut)
                && let Some(error) = v.get_mut("error")
            {
                *error = cut.into();
                if let Ok(cut) = serde_json::to_vec(v) {
                    bytes = cut.into();
                    parts.headers.remove(header::CONTENT_LENGTH);
                }
            }
            words
        }
        Shown::Text => Some(String::from_utf8_lossy(&bytes).trim().to_string()).filter(|w| !w.is_empty()).or_else(|| Some(NO_WORDS.into())),
        Shown::Bare => Some(NO_WORDS.into()),
    };
    if let Some(words) = words.filter(|_| !logged) {
        let reason = cratarr_core::diagnostics::no_query(&words);
        let cause = parts.extensions.get::<Cause>().map(|c| cratarr_core::diagnostics::no_query(&c.0)).filter(|c| *c != reason);
        let who = parts.extensions.get::<cratarr_core::serve::who::Asker>().map_or(cratarr_core::serve::who::NOT_SIGNED_IN, |a| a.who.as_str());
        let (path, status, reason, cause) = (route, status.as_u16(), reason.as_str(), cause.as_deref());
        // What it was about (0.19, observability): the route's own ids, none for a route without.
        let ids = Some(ids).filter(|i| !i.is_empty());
        span.in_scope(|| {
            if status >= 500 {
                tracing::error!(target: "server", client, path, ids, status, who, reason, cause, "error answer");
            } else if status == 404 && quiet {
                tracing::debug!(target: "server", client, path, ids, status, who, reason, "error answer");
            } else {
                tracing::warn!(target: "server", client, path, ids, status, who, reason, cause, "error answer");
            }
        });
    }
    Response::from_parts(parts, axum::body::Body::from(bytes))
}

/// What a slow answer was asked for, for the log: its method and the route that took it (`GET
/// /api/stream/{source}/{id}/wind`), so a wind is not taken for a stream (0.10.2: the slow answers of 2026-10-30; the
/// path's first three parts said `/api/stream/cratarr`). Where no route took it (the web app's pages, the fallback),
/// the path's first three parts, as before. The runaway count (serve::rate) keeps its own key.
pub(crate) fn route_of(method: &axum::http::Method, matched: Option<&str>, path: &str) -> String {
    format!("{method} {}", matched.map_or_else(|| cratarr_core::serve::rate::kind_of(path), str::to_string))
}

/// Path parameters a log line never carries: a person's name or account (a user, a player named for its owner) and what opens
/// something (a token, a sign-in's code).
const NOT_LOGGED: [&str; 4] = ["name", "user", "token", "code"];

/// What an answer was about, for its log line (0.19, observability: every refusal names its record's or item's id): the route's
/// own path parameters, as `name=value` in the route's order, those [NOT_LOGGED] left out; nothing for a route with none.
pub(crate) fn ids_of(pattern: &str, path: &str) -> String {
    let (mut named, mut at) = (Vec::new(), path.split('/'));
    for part in pattern.split('/') {
        let Some(value) = at.next() else { break };
        let Some(name) = part.strip_prefix('{').and_then(|p| p.strip_suffix('}')) else { continue };
        // A `{*rest}` takes the rest of the path.
        let (name, value) = match name.strip_prefix('*') {
            Some(rest) => (rest, std::iter::once(value).chain(at.by_ref()).collect::<Vec<_>>().join("/")),
            None => (name, value.to_string()),
        };
        if !NOT_LOGGED.contains(&name) {
            named.push(format!("{name}={value}"));
        }
    }
    named.join(" ")
}

fn new_request_id() -> String {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).expect("the operating system's random source");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::ids_of;

    /// The route's own parameters, in its order; a person's name or a token never.
    #[test]
    fn a_line_names_the_ids_of_its_route() {
        assert_eq!(ids_of("/api/albums/{source}/{album}/covers", "/api/albums/cratarr/al-1/covers"), "source=cratarr album=al-1");
        assert_eq!(ids_of("/api/crates/{id}/not-artist/{key}", "/api/crates/c-3/not-artist/ar-9"), "id=c-3 key=ar-9");
        assert_eq!(ids_of("/api/users/{name}/sessions/{id}", "/api/users/alice/sessions/s-2"), "id=s-2");
        assert_eq!(ids_of("/api/export/{token}", "/api/export/abc123"), "");
        assert_eq!(ids_of("/api/settings/floor", "/api/settings/floor"), "");
        assert_eq!(ids_of("/api/files/{*path}", "/api/files/Music/A/b.flac"), "path=Music/A/b.flac");
    }
}
