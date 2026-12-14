//! Sign-in everywhere (decision 0043): Cratarr itself lets a request through only with a session from its sign-in page
//! (decision 0039), an API key (`Authorization: Bearer cratarr_…`, made in Settings → Authentication or on the server),
//! or a signed link (for players that cannot send a header: Kodi's playlist and the group's sound). Open to anyone: the
//! sign-in page and what it shows, the health check, the proxy's check, and the Subsonic API, which checks its own
//! logins. While the requirement is off (Settings' switch, with the password), or while Cratarr has no account yet (a
//! new install's first account is made on its page), everything passes.
//!
//! Switching the requirement and making a key need the account's password again (as Change password does): someone
//! at a page left open, or on the home network before the requirement is on, cannot turn it off or keep a key of their
//! own. Those tries go through the sign-in page's throttle.

use crate::serve::error_body::refused;
use cratarr_core::run::Blocking;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use tower::Layer as _;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get};
use sha2::{Digest, Sha256};

use cratarr_library::sessions::{Sessions, hex};
use super::signin::{COOKIE, path_of, session_of};
use cratarr_core::{
    serve::who::Acting, serve::who::asked_by, serve::who::Asker, serve::who::NOT_SIGNED_IN, serve::who::Scope, serve::who::Who,
};
use super::{Serve, now};

/// How long a signed link works.
pub const LINK_SECS: i64 = 24 * 3600;

/// A signed link's head, `/s/<expires>/<signature>`, ahead of the path it signs: in its path, not its query, as a player
/// that drops a link's query when it only looks at the file keeps it (2026-12-03: Kodi's file checks, 220,000 refusals of
/// the bedroom's Kodi in a week). What the query names stays in the query, unsigned, as before.
const SIGNED: &str = "/s/";

fn text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok()).map(str::trim).filter(|v| !v.is_empty())
}

/// What anyone may load: the sign-in page (and signing out), the web app's manifest, service worker and icons, the
/// health check, the proxy's check, the OpenSubsonic API, and Last.fm's and Spotify's ways back from a sign-in. Plain paths only: none that a server could read as
/// another one (`..`, encoded dots or slashes, doubled slashes). Also the guest portal (decision 0079), whose routes
/// answer only at home while it is on (`guest`), and the built page's fingerprinted code and styles (`/assets/`), the
/// open-source app's own, which the guest page loads without a session.
pub fn public(uri: &str) -> bool {
    let path = path_of(uri);
    let lower = path.to_ascii_lowercase();
    let plain = !path.contains("..") && !path.contains("//") && !path.contains('\\') && !["%2e", "%2f", "%5c"].iter().any(|e| lower.contains(e));
    plain
        && (matches!(path, "/signin" | "/signout" | "/manifest.webmanifest" | "/sw.js" | "/api/health" | "/api/health/proof" | "/api/auth/check")
            || path.starts_with("/icons/")
            // Last.fm's way back from a sign-in, found by its one-time code (`app::scrobble::pending`).
            || path.starts_with("/api/scrobble/lastfm/callback/")
            // Spotify's way back (decision 0073), found by its one-time `state` (`app::spotify::web::take_pending`).
            || path == "/api/spotify/callback"
            || path.starts_with("/rest/")
            || path == "/guest"
            || path.starts_with("/api/guest/")
            || path.starts_with("/assets/"))
}

/// A browser loading a page (not a script's request, nor a picture's): it can be sent to the sign-in page.
pub fn page_load(method: &str, headers: &HeaderMap) -> bool {
    if !matches!(method, "GET" | "HEAD") {
        return false;
    }
    match text(headers, "sec-fetch-mode") {
        Some(mode) => mode == "navigate",
        None => text(headers, "accept").is_some_and(|a| a.contains("text/html")),
    }
}

/// What a request refused for no one signed in answers, 401 (SCENARIOS-S3 T1: a named answer, from which its TypeScript is
/// generated): the refusal's words and where to sign in.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct SignInAsked {
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "String"))]
    pub error: &'static str,
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "String"))]
    pub signin: &'static str,
}

/// The answer to a request that may not pass: a page load goes to the sign-in page (and back to `uri` after),
/// anything else gets 401 with Cratarr's `Cookie` challenge (which no browser answers with a login box of its own).
pub fn refuse(method: &str, headers: &HeaderMap, uri: &str) -> Response {
    if page_load(method, headers) {
        let query = serde_urlencoded::to_string([("next", uri)]).unwrap_or_default();
        let mut r = StatusCode::SEE_OTHER.into_response();
        r.headers_mut().insert(header::LOCATION, HeaderValue::from_str(&format!("/signin?{query}")).unwrap_or(HeaderValue::from_static("/signin")));
        r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        return r;
    }
    let challenge = format!("Cookie realm=\"Cratarr\", form-action=\"/signin\", cookie-name=\"{COOKIE}\"");
    let mut r = (StatusCode::UNAUTHORIZED, axum::Json(SignInAsked { error: "Sign in to Cratarr.", signin: "/signin" })).into_response();
    r.headers_mut().insert(header::WWW_AUTHENTICATE, HeaderValue::from_str(&challenge).expect("ASCII"));
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// Why a request may not pass, for the diagnostics log (decision 0045): which way in it tried, never what it carried.
fn refused_why(headers: &HeaderMap, link: bool) -> &'static str {
    if key_of(headers).is_some() {
        "key not valid"
    } else if super::signin::token_of(headers).is_some() {
        "session not valid"
    } else if link {
        "link not valid"
    } else {
        "not signed in"
    }
}

/// A refusal in the diagnostics log: who asked for what (the path only, a signed link's without its head: never what it
/// carried), why (`link`: it came as a signed link), and whether Cratarr refused it itself or answered a proxy's check
/// (`by`). A page load sent to the sign-in page is not trouble; anything else refused is. The line is the answer's
/// (SCENARIOS-LOG LOG.1): the request layer writes no second.
pub fn note_refused(r: &mut Response, headers: &HeaderMap, peer: Option<std::net::SocketAddr>, path: &str, link: bool, by: &str) {
    let client = super::signin::client(headers, peer);
    let (status, reason) = (r.status().as_u16(), refused_why(headers, link));
    if r.status() == StatusCode::SEE_OTHER {
        tracing::info!(target: "signin", client, path, status, reason, by, "sent to sign in");
    } else {
        tracing::warn!(target: "signin", client, path, status, reason, by, "request refused");
    }
    r.extensions_mut().insert(cratarr_core::diagnostics::Logged);
}

/// The API key a request carries (`Authorization: Bearer …`).
pub fn key_of(headers: &HeaderMap) -> Option<&str> {
    let (scheme, key) = text(headers, "authorization")?.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| key.trim())
}

/// HMAC-SHA256 (RFC 2104).
fn hmac(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let (mut inner, mut outer) = (Sha256::new(), Sha256::new());
    inner.update(k.map(|b| b ^ 0x36));
    inner.update(message);
    outer.update(k.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    outer.finalize().into()
}

fn signature(secret: &[u8], path: &str, expires: i64) -> String {
    hex(&hmac(secret, format!("{path}\n{expires}").as_bytes()))
}

/// `url` signed for its path until `expires`: the [SIGNED] head put ahead of its path, its query as it was.
pub fn sign_with(secret: &[u8], url: &str, expires: i64) -> String {
    let Ok(mut u) = reqwest::Url::parse(url) else { return url.to_string() };
    let path = u.path().to_string();
    let sig = signature(secret, &path, expires);
    u.set_path(&format!("{SIGNED}{expires}/{sig}{path}"));
    u.to_string()
}

/// A path's signed link: when it expires, its signature and the path it signs. `None`: the path is no signed link's. Pure.
pub fn split_signed(path: &str) -> Option<(i64, &str, &str)> {
    let rest = path.strip_prefix(SIGNED)?;
    let (expires, rest) = rest.split_once('/')?;
    let (sig, rest) = rest.split_once('/')?;
    let expires = expires.parse::<i64>().ok()?;
    let plain = &path[path.len() - rest.len() - 1..];
    (sig.len() == 64 && sig.bytes().all(|b| b.is_ascii_hexdigit())).then_some((expires, sig, plain))
}

/// When an address's signed link expires; `None`: it is no signed link (or not of this form). Pure.
pub fn link_expiry(address: &str) -> Option<i64> {
    let u = reqwest::Url::parse(address).ok()?;
    split_signed(u.path()).map(|(expires, _, _)| expires)
}

/// An address without what signs it or what its query names: the file it is for, as two signings of it compare. Pure.
pub fn unsigned(address: &str) -> String {
    let Ok(mut u) = reqwest::Url::parse(address) else { return address.split('?').next().unwrap_or(address).to_string() };
    if let Some(plain) = split_signed(u.path()).map(|(_, _, p)| p.to_string()) {
        u.set_path(&plain);
    }
    u.set_query(None);
    u.to_string()
}

/// `url` signed by `serve`, the server it is a path of, for [LINK_SECS], for a player that cannot send a header (decision
/// 0043). Its secret unread (its store failing): as it is, said at warn; no player opens it (it fails closed).
pub fn signed(serve: &Serve, url: &str) -> String {
    match serve.sessions.link_secret() {
        Ok(secret) => sign_with(&secret, url, now() + LINK_SECS),
        // Unsigned, said at warn: it opens nothing a signature would have kept shut. Where signing in is required, `require`
        // refuses it (no session, no key, no signature); where it is off, anyone is let in with or without one. It fails closed.
        Err(e) => {
            tracing::warn!("access: no secret to sign links with: {e:#}");
            url.to_string()
        }
    }
}

/// Whether a path as it came is a signed link's that signs the rest of it, and has not expired.
fn link_ok(secret: &[u8], sent: &str, now: i64) -> bool {
    let Some((expires, sig, path)) = split_signed(sent) else { return false };
    let want = signature(secret, path, expires);
    expires >= now && sig.len() == want.len() && sig.bytes().zip(want.bytes()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

/// Whether an address's signed link holds under `secret` at `now`: its signature signs its path and it has not expired. An
/// address that is no signed link holds nothing. Pure.
pub fn link_holds(secret: &[u8], address: &str, now: i64) -> bool {
    reqwest::Url::parse(address).is_ok_and(|u| link_ok(secret, u.path(), now))
}

/// Whether a request may pass: open, or with a session, an API key or a signed link. `path` as it came (a signed link's
/// with its head).
pub fn admitted(serve: &Serve, method: &str, headers: &HeaderMap, path: &str) -> bool {
    if public(path) || session_of(serve, headers).is_some() {
        return true;
    }
    if let Some(key) = key_of(headers) {
        return key_account(serve, key).is_some();
    }
    matches!(method, "GET" | "HEAD") && split_signed(path).is_some() && serve.sessions.link_secret().is_ok_and(|s| link_ok(&s, path, now()))
}

/// The path a signed link came with, its head and all: kept by `unsign` for `require`, which lets it in by it.
#[derive(Clone)]
struct SignedPath(String);

/// A signed link's head off its path before the routes are matched (`signed_links`): the request goes on to its own route,
/// with the path it came with kept for `require`. One whose signature does not hold is refused there, as anything without
/// a way in ("link not valid").
async fn unsign(mut request: Request) -> Request {
    let Some((_, _, plain)) = split_signed(request.uri().path()) else { return request };
    let sent = request.uri().path().to_string();
    let with_query = match request.uri().query() {
        Some(q) => format!("{plain}?{q}"),
        None => plain.to_string(),
    };
    let mut parts = request.uri().clone().into_parts();
    parts.path_and_query = with_query.parse().ok();
    if let Ok(uri) = axum::http::Uri::from_parts(parts) {
        *request.uri_mut() = uri;
        request.extensions_mut().insert(SignedPath(sent));
    }
    request
}

/// `routes` taking signed links (decision 0043): their heads come off before the routes are matched, outside the router
/// (a router's own layers run once it has matched).
pub fn signed_links(routes: Router) -> Router {
    Router::new().fallback_service(axum::middleware::map_request(unsign).layer(routes))
}

/// The key this install's home address proves itself with (0.19.3, the owner 2026-12-10): the app learns it over https from a
/// sign-in (`/api/home/key`) and trusts the home address, plain http on whatever network it is on, only when that signs a fresh
/// challenge with it (`home_proof`), not by the install's id the open health check shows anyone. Derived from the link secret,
/// so kept with it and never shown but to a sign-in. Blocking: the secret is read, and the first time made, in sessions.sqlite.
pub fn home_key(serve: &Serve) -> anyhow::Result<String> {
    Ok(hex(&hmac(&serve.sessions.link_secret()?, b"cratarr home address")))
}

/// This install's answer to `challenge` (`/api/health/proof`, open): HMAC-SHA256 of the challenge under the home key's text, as
/// the app checks it. None for anything that is no fresh challenge (32 to 128 hex digits) or while the key cannot be read.
/// Blocking, as `home_key`.
pub fn home_proof(serve: &Serve, challenge: &str) -> Option<String> {
    let fresh = (32..=128).contains(&challenge.len()) && challenge.bytes().all(|b| b.is_ascii_hexdigit());
    if !fresh {
        return None;
    }
    let key = home_key(serve).ok()?;
    Some(hex(&hmac(key.as_bytes(), challenge.as_bytes())))
}

/// Whether the home address's proof answers a request (0.19.3): from a peer on a local address that came straight. Through a
/// proxy (`forwarded`, as the request came), from a proxy named (`named_proxy`), from the internet or no peer known, it does
/// not: open on the public address, a host at the home address on another network could relay the app's challenge there.
pub fn proof_answered(peer: Option<std::net::IpAddr>, forwarded: bool, named_proxy: bool) -> bool {
    !forwarded && !named_proxy && peer.is_some_and(cratarr_core::serve::proxy::local)
}

/// A key and the account it acts for (its owner; the owner of Cratarr for a key from before keys had one), while that account
/// may use Cratarr: a deactivated or deleted account's key is no way in, at Cratarr's own routes (`who_of`) or the proxy's check
/// (`admitted`). Blocking: the key's check reads, and now and then writes, sessions.sqlite.
fn key_account(serve: &Serve, key: &str) -> Option<(cratarr_library::sessions::ApiKey, super::users::User)> {
    let key = serve.sessions.check_key(key, now())?;
    let owner = key.owner.clone().or_else(|| serve.users.owner())?;
    let account = serve.users.get(&owner).filter(|u| u.active)?;
    Some((key, account))
}

/// Who a request admitted is for (decision 0051): its session's account, its key's (the owner for a key from before
/// keys had one), within the key's scope; a signed link's, none (it reads what it names). `None`: not admitted. With it, who
/// asked as the log names them (SCENARIOS-LOG): the account and its sign-in's device, or the key by its name; none for no one.
fn who_of(serve: &Serve, method: &str, headers: &HeaderMap, path: &str, home: bool) -> Option<(Option<Who>, Option<Asker>)> {
    if let Some(session) = session_of(serve, headers) {
        let asker = Asker { who: session.user.clone(), device: session.device };
        let u = serve.users.get(&session.user).filter(|u| u.active)?;
        return Some((Some(Who { user: u.name, admin: u.admin, scope: Scope::Full, home }), Some(asker)));
    }
    if let Some(key) = key_of(headers) {
        let (key, u) = key_account(serve, key)?;
        let asker = Asker { who: format!("key {}", key.name), device: key.name.clone() };
        let scope = if key.scope == "read" { Scope::Read } else { Scope::Control };
        return Some((Some(Who { user: u.name, admin: u.admin, scope, home }), Some(asker)));
    }
    if public(path) || admitted(serve, method, headers, path) {
        return Some((None, None));
    }
    None
}

/// Who a request is for, as the requirement decides: `Some(Some(who))` an account, `Some(None)` no one but let in (an
/// open route, a signed link, or anyone while signing in is off and there is no account), `None` refused. While signing
/// in is not required (decision 0051), one signed in or with a key is that account, anyone else the owner, as an
/// administrator (one user, as before accounts); a key still counts as used, so Settings shows before the switch that
/// a client sends its key. Blocking: a session's and a key's check read, and now and then write, sessions.sqlite. With it,
/// who asked (`who_of`'s): none for anyone not signed in, the owner's stand-in too.
fn identify(serve: &Serve, method: &str, headers: &HeaderMap, path: &str, home: bool) -> (Option<Option<Who>>, Option<Asker>) {
    if !serve.sign_in_required() {
        if let Some(key) = key_of(headers) {
            let _ = serve.sessions.check_key(key, now());
        }
        return match who_of(serve, method, headers, path, home) {
            Some((Some(who), asker)) => (Some(Some(who)), asker),
            _ => (Some(serve.users.owner().map(|user| Who { user, admin: true, scope: Scope::Full, home })), None),
        };
    }
    match who_of(serve, method, headers, path, home) {
        Some((who, asker)) => (Some(who), asker),
        None => (None, None),
    }
}

/// The requirement, around every route (`main`): a request without a way in is refused; one let in runs as whoever it
/// is for (`who`), from the home network or not (the client after the proxies' screen, `api::request_ids`). Who asked is
/// named around the request and on its answer, for the log (SCENARIOS-LOG): an account, "key <name>", or "not signed in".
pub async fn require(State(serve): State<Arc<Serve>>, mut request: Request, next: Next) -> Response {
    let (method, uri) = (request.method().as_str().to_string(), request.uri().clone());
    let peer = request.extensions().get::<axum::extract::ConnectInfo<std::net::SocketAddr>>().map(|c| c.0);
    if !from_here(&method, uri.path(), request.headers()) {
        return from_elsewhere(request.headers(), peer, uri.path());
    }
    let client = super::signin::client(request.headers(), peer);
    let home = cratarr_core::serve::proxy::at_home(&client);
    // Who it is for, decided on a thread of its own (0.10.2: the slow answers of 2026-10-30): its session's check holds
    // the sessions' lock and touches sessions.sqlite, which on one of the server's few async threads held up every
    // answer while the disk was slow.
    // The path as it came: a signed link's with its head (`unsign` took it off for the routes).
    let sent = request.extensions().get::<SignedPath>().map(|s| s.0.clone());
    let link = sent.is_some();
    let decided = {
        let (serve, method, headers, path) = (Arc::clone(&serve), method.clone(), request.headers().clone(), sent.unwrap_or_else(|| uri.path().to_string()));
        cratarr_core::run::spawn_blocking(move || identify(&serve, &method, &headers, &path, home)).await
    };
    let Ok((decided, asker)) = decided else { return StatusCode::INTERNAL_SERVER_ERROR.into_response() };
    let asker = asker.unwrap_or_else(|| Asker { who: NOT_SIGNED_IN.into(), device: client });
    let mut r = match decided {
        // A key that only reads changes nothing. The MCP server (0.13) is asked by POST, and only reads.
        Some(Some(who)) if who.scope == Scope::Read && !matches!(method.as_str(), "GET" | "HEAD") && !mcp(uri.path()) => {
            refused(StatusCode::FORBIDDEN, "This key only reads.")
        }
        Some(Some(who)) => {
            // Handed to what it reaches by the request (A2: the administrators' layers, a handler's `Ctx`), never the task.
            request.extensions_mut().insert(who);
            asked_by(asker.clone(), next.run(request)).await
        }
        Some(None) => asked_by(asker.clone(), next.run(request)).await,
        None => {
            let shown = uri.path_and_query().map_or("/", |p| p.as_str()).to_string();
            let mut r = refuse(&method, request.headers(), &shown);
            note_refused(&mut r, request.headers(), peer, uri.path(), link, "cratarr");
            r
        }
    };
    r.extensions_mut().insert(asker);
    r
}

/// Whether a request may change something by where it came from (0.19.3): a read always; a change (any other method) unless
/// a browser says another site's page sent it (its `Origin` not the address asked, `signin::same_origin`). The session's cookie
/// is `SameSite=Lax`, which a page on the same site (another port of the home address, a sibling name) still gets sent with
/// its form's POST, and with signing in off no cookie is needed. An app, Home Assistant, a script: no Origin, as before. What
/// carries its own sign-in, which no page of another site is sent by itself, as before too: a key, and the OpenSubsonic API
/// (a player's page elsewhere may post to it). Signing in and out answer it themselves, in their own words (`signin`).
fn from_here(method: &str, path: &str, headers: &HeaderMap) -> bool {
    matches!(method, "GET" | "HEAD" | "OPTIONS")
        || matches!(path, "/signin" | "/signout")
        || path.starts_with("/rest/")
        || key_of(headers).is_some()
        || super::signin::same_origin(headers)
}

/// A change refused for coming from another site's page (`from_here`), said in the diagnostics log as the refusals are.
fn from_elsewhere(headers: &HeaderMap, peer: Option<std::net::SocketAddr>, path: &str) -> Response {
    let client = super::signin::client(headers, peer);
    tracing::warn!(target: "signin", client, path, status = 403u16, reason = "another site's page", by = "cratarr", "request refused");
    let mut r = refused(StatusCode::FORBIDDEN, "A change from another site's page is not taken.");
    r.extensions_mut().insert(cratarr_core::diagnostics::Logged);
    r
}

/// The MCP server's path (`crate::mcp`): every tool there reads, so a reading key may POST to it.
fn mcp(path: &str) -> bool {
    path == "/mcp" || path.starts_with("/mcp/")
}

/// Whether the running request is an administrator's (decision 0051): signed in as one, not through a key (a key acts
/// for one of them, but changes nothing of the server's). No one: only while `served`, the server it came to, does not require
/// signing in (one user, an administrator); an open route or a signed link is no one's. No server (a path that holds none):
/// never, said at warn (it fails closed, and never takes another server's word).
pub fn administering(served: Option<&Serve>, acting: &Acting) -> bool {
    match acting {
        Acting::Account { admin, scope, .. } => *admin && *scope == Scope::Full,
        Acting::Cratarr => match served {
            Some(s) => !s.sign_in_required(),
            None => {
                tracing::warn!("access: no server to ask whether signing in is required: not an administrator");
                false
            }
        },
    }
}

/// Whether the running request came with a sign-in and not a key: an account's passwords take one (decision 0051: "never
/// a key or an app"), or a key could set itself a way in as that account. No one: only while `served` has signing in off (its
/// server handed in, G3: no locator).
pub fn signed_in(served: &Serve, acting: &Acting) -> bool {
    signed_in_as(acting, served.sign_in_required())
}

/// `signed_in` for `acting` (Cratarr's own: no account), with signing in required or not. Pure.
fn signed_in_as(acting: &Acting, sign_in_required: bool) -> bool {
    match acting {
        Acting::Account { scope, .. } => *scope == Scope::Full,
        Acting::Cratarr => !sign_in_required,
    }
}

/// Who acts in a request the access check let through: its account (`require` puts it in), else Cratarr's own (an open route).
fn acting_of(request: &Request) -> Acting {
    request.extensions().get::<Who>().map_or(Acting::Cratarr, Acting::of)
}

/// The administrators' routes, on the server the layer carries (`from_fn_with_state`; none: no one's, `administering`).
pub async fn admin(State(served): State<Option<Arc<Serve>>>, request: Request, next: Next) -> Response {
    if administering(served.as_deref(), &acting_of(&request)) {
        return next.run(request).await;
    }
    refused(StatusCode::FORBIDDEN, "This is for administrators.")
}

/// The administrators' routes that Home Assistant calls as well (decision 0030: its voice commands review Incoming and
/// tag albums). Its key acts for the owner, and `admin` holds every key back, so these let an administrator's key through
/// if it may control; a key that reads, and anyone who is no administrator, stay out. No one: as `administering`.
pub async fn admin_or_key(State(served): State<Option<Arc<Serve>>>, request: Request, next: Next) -> Response {
    let let_in = match acting_of(&request) {
        Acting::Account { admin, scope, .. } => admin && scope != Scope::Read,
        Acting::Cratarr => administering(served.as_deref(), &Acting::Cratarr),
    };
    if let_in {
        return next.run(request).await;
    }
    refused(StatusCode::FORBIDDEN, "This is for administrators.")
}

// --- Settings, Authentication: the requirement and the API keys ---

pub fn router(serve: Arc<Serve>) -> Router {
    Router::new()
        .route("/api/auth/required", get(required).put(set_required))
        .route("/api/auth/keys", get(keys).post(new_key))
        .route("/api/auth/keys/{id}", delete(revoke_key))
        .route("/api/connections/home-assistant", get(home_assistant).put(home_assistant_on))
        .layer(axum::middleware::from_fn_with_state(Some(serve.clone()), admin))
        .with_state(serve)
}

/// The account's password again (the account signed in here, else the owner): the sign-in's own check and throttle.
pub async fn reauthenticate(serve: &Serve, headers: &HeaderMap, password: &str) -> Result<String, Response> {
    let Some(name) = session_of(serve, headers).map(|s| s.user).or_else(|| serve.users.owner()) else {
        return Err(refused(StatusCode::CONFLICT, "Cratarr has no account yet."));
    };
    let keys = [format!("client {}", super::signin::client(headers, None)), format!("account {name}")];
    if let Some(wait) = serve.throttle.wait(&keys, now()) {
        let mut r = refused(StatusCode::TOO_MANY_REQUESTS, format!("Too many tries. Try again in {} min.", (wait + 59) / 60));
        r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from(wait));
        return Err(r);
    }
    if serve.password_of(&name, password).await {
        serve.throttle.succeeded(&keys);
        Ok(name)
    } else {
        serve.throttle.failed(&keys, now());
        tracing::warn!(target: "signin", user = %name, status = 403u16, "wrong password in Settings");
        // Its `signin:` line is the answer's (SCENARIOS-LOG LOG.1).
        let mut r = refused(StatusCode::FORBIDDEN, "Wrong password.");
        r.extensions_mut().insert(cratarr_core::diagnostics::Logged);
        Err(r)
    }
}

/// Whether every request needs a sign-in (decision 0043), as read and as just switched.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct SignInRequired {
    pub required: bool,
}

/// Every API key (an administrator's list), never a key itself.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct KeysAnswer {
    pub keys: Vec<cratarr_library::sessions::ApiKey>,
}

/// Connections' Home Assistant: its keys, the weather it last told (none yet), and whether it is switched on.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct HomeAssistantAnswer {
    pub keys: Vec<cratarr_library::sessions::ApiKey>,
    pub weather: Option<cratarr_store::app::moment::Weather>,
    pub on: bool,
}

/// A key just made: `key` is in this answer only, never again.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct NewKeyAnswer {
    pub key: String,
    pub id: String,
    pub name: String,
}

async fn required(State(serve): State<Arc<Serve>>) -> Response {
    axum::Json(SignInRequired { required: serve.sessions.required().unwrap_or(false) }).into_response()
}

#[derive(serde::Deserialize)]
struct SetRequired {
    on: bool,
    password: String,
}

async fn set_required(State(serve): State<Arc<Serve>>, headers: HeaderMap, axum::Json(s): axum::Json<SetRequired>) -> Response {
    if let Err(r) = reauthenticate(&serve, &headers, &s.password).await {
        return r;
    }
    match serve.sessions.blocking({ let on = s.on; move |ses| ses.set_required(on) }).await {
        Ok(()) => {
            tracing::info!(target: "signin", required = s.on, "sign-in requirement changed");
            axum::Json(SignInRequired { required: s.on }).into_response()
        }
        Err(e) => refused(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

async fn keys(State(serve): State<Arc<Serve>>) -> Response {
    match serve.sessions.blocking(move |ses| ses.keys()).await {
        Ok(keys) => axum::Json(KeysAnswer { keys }).into_response(),
        Err(e) => refused(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

/// Connections' Home Assistant (the owner, 2026-10-24: its key there, not in Authentication; no other client needs
/// one): its keys, a key made before keys had a purpose among them (their last use is when it last called), and the
/// weather it last told.
async fn home_assistant(State(serve): State<Arc<Serve>>) -> Response {
    match serve.sessions.blocking(move |ses| ses.keys()).await {
        Ok(keys) => {
            let keys: Vec<_> = keys.into_iter().filter(|k| k.purpose.as_deref().is_none_or(|p| p == HOME_ASSISTANT)).collect();
            let on = !serve.sessions.blocking(move |ses| Ok(ses.purpose_off(HOME_ASSISTANT))).await.unwrap_or(false);
            axum::Json(HomeAssistantAnswer { keys, weather: cratarr_store::app::moment::last_told(), on }).into_response()
        }
        Err(e) => refused(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(serde::Deserialize)]
struct SwitchedOn {
    on: bool,
}

/// Home Assistant switched on or off: off, its keys are kept but refused.
async fn home_assistant_on(State(serve): State<Arc<Serve>>, axum::Json(b): axum::Json<SwitchedOn>) -> Response {
    match serve.sessions.blocking({ let on = b.on; move |ses| ses.set_purpose_on(HOME_ASSISTANT, on) }).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => refused(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

/// The purpose of Home Assistant's keys.
pub const HOME_ASSISTANT: &str = "home_assistant";
/// The purpose of the MCP server's keys (0.13, decision 0090: Connections → MCP): they only read.
const MCP: &str = "mcp";

#[derive(serde::Deserialize)]
struct NewKey {
    name: String,
    password: String,
    /// The account it acts for (decision 0051); none: the one making it.
    #[serde(default)]
    owner: Option<String>,
    /// `read` or `control` (the default).
    #[serde(default)]
    scope: Option<String>,
    /// What uses it: `home_assistant`, `mcp` (always a reading key); none for any other.
    #[serde(default)]
    purpose: Option<String>,
}

/// A new API key: shown in this answer once, never again.
async fn new_key(State(serve): State<Arc<Serve>>, who: Option<axum::Extension<Who>>, headers: HeaderMap, axum::Json(k): axum::Json<NewKey>) -> Response {
    let name = k.name.trim();
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
        return refused(StatusCode::BAD_REQUEST, "Name the key.");
    }
    if let Err(r) = reauthenticate(&serve, &headers, &k.password).await {
        return r;
    }
    let owner = k.owner.filter(|o| !o.trim().is_empty()).or_else(|| who.map(|axum::Extension(w)| w.user));
    if let Some(o) = &owner {
        if serve.users.get(o).is_none_or(|u| !u.active) {
            return refused(StatusCode::BAD_REQUEST, "No such user.");
        }
    }
    let purpose = k.purpose.as_deref().filter(|p| [HOME_ASSISTANT, MCP].contains(p));
    // The MCP server's keys only read, whatever is asked (decision 0090).
    let scope = if purpose == Some(MCP) { "read" } else { k.scope.as_deref().unwrap_or("control") };
    match serve.sessions.blocking({ let name = name.to_owned(); let owner = owner.clone(); let scope = scope.to_owned(); let purpose = purpose.map(str::to_owned); let now = now(); move |ses| ses.new_key(&name, owner.as_deref(), &scope, purpose.as_deref(), now) }).await {
        Ok((key, made)) => {
            tracing::info!(target: "signin", name = %made.name, "API key made");
            let mut r = axum::Json(NewKeyAnswer { key, id: made.id, name: made.name }).into_response();
            r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            r
        }
        Err(e) => refused(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

async fn revoke_key(State(serve): State<Arc<Serve>>, Path(id): Path<String>) -> Response {
    match serve.sessions.blocking({ let id = id.to_owned(); move |ses| ses.revoke_key(&id) }).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => refused(StatusCode::NOT_FOUND, "No such key."),
        Err(e) => refused(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

/// `--new-api-key <name> --out <file>` (decision 0043): a key made on the server itself and written to an owner-only
/// file, never printed, for a client (Home Assistant) to be given without anyone seeing it.
pub fn mint(args: &[String]) -> anyhow::Result<()> {
    use anyhow::Context;
    let name = args.first().filter(|n| !n.starts_with("--")).context("usage: --new-api-key <name> --out <file>")?;
    let out = args.iter().position(|a| a == "--out").and_then(|i| args.get(i + 1)).context("usage: --new-api-key <name> --out <file>")?;
    let data = std::env::var("CRATARR_DATA_DIR").context("CRATARR_DATA_DIR is not set")?;
    mint_to_file(std::path::Path::new(&data), name, std::path::Path::new(out))?;
    println!("made the key {name:?} in {out}");
    Ok(())
}

fn mint_to_file(data_dir: &std::path::Path, name: &str, out: &std::path::Path) -> anyhow::Result<()> {
    use anyhow::Context;
    use std::io::Write;
    let sessions = Sessions::open(Some(&data_dir.join("sessions.sqlite")))?;
    let (key, _) = sessions.new_key(name, None, "control", (name == "Home Assistant").then_some(HOME_ASSISTANT), now())?;
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot make {}", dir.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(out).with_context(|| format!("cannot write {}", out.display()))?;
    f.write_all(key.as_bytes())?;
    Ok(())
}

/// Test helpers, for this module's tests and those moved up to the crates above (SPLIT-PLAN 3.2).
#[cfg(any(test, feature = "test-utils"))]
pub mod testing {
    use super::*;
    use cratarr_domain::list_values::Rules;

    pub fn served(required: bool) -> Arc<Serve> {
        let s = Serve::open(None, Rules::default(), &|_| None).unwrap();
        s.users.set("me", "pw").unwrap();
        s.sessions.set_required(required).unwrap();
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cratarr_domain::list_values::Rules;

    /// No account counts as signed in only while signing in is off, as `administering` reads it (decision 0051): work that lost its
    /// account (a task the request spawned) never passes for a sign-in while signing in is on.
    #[test]
    fn no_account_is_signed_in_only_while_signing_in_is_off() {
        let who = |scope| Who { user: "bob".into(), admin: false, scope, home: true };
        assert!(!signed_in_as(&Acting::Cratarr, true), "no account, signing in on");
        assert!(signed_in_as(&Acting::Cratarr, false), "no account, signing in off: the one user");
        assert!(signed_in_as(&Acting::of(&who(Scope::Full)), true), "a sign-in");
        assert!(!signed_in_as(&Acting::of(&who(Scope::Read)), true), "a reading key");
        assert!(!signed_in_as(&Acting::of(&who(Scope::Control)), false), "a key, signing in off");
    }

    #[test]
    fn hmac_is_rfc_4231s() {
        // RFC 4231, test case 2.
        assert_eq!(hex(&hmac(b"Jefe", b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        // Test case 6: a key longer than the block.
        assert_eq!(
            hex(&hmac(&[0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First")),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    /// A signed link's signature leads its path (2026-12-03: Kodi's file checks drop a link's query, 220,000 refusals in a
    /// week); what its query names stays in its query.
    #[test]
    fn a_signed_link_opens_its_own_path_until_it_expires() {
        let secret = b"secret".to_vec();
        let url = sign_with(&secret, "http://h:8081/api/file/cratarr/tr%201?from=x", 1_000);
        let u = reqwest::Url::parse(&url).unwrap();
        let sent = u.path();
        assert!(sent.starts_with("/s/1000/") && sent.ends_with("/api/file/cratarr/tr%201"), "{url}");
        assert_eq!(u.query(), Some("from=x"));
        assert!(link_ok(&secret, sent, 999));
        assert!(link_ok(&secret, sent, 1_000));
        assert!(!link_ok(&secret, sent, 1_001), "expired");
        assert!(!link_ok(&secret, &sent.replace("tr%201", "tr-2"), 999), "another track");
        assert!(!link_ok(b"other", sent, 999), "another secret");
        assert!(!link_ok(&secret, &sent.replace("/s/1000/", "/s/9999/"), 999), "a longer life is not signed");
        assert!(!link_ok(&secret, "/api/file/cratarr/tr%201", 999), "no signature");
        assert_eq!(link_expiry(&url), Some(1_000));
        assert_eq!(unsigned(&url), "http://h:8081/api/file/cratarr/tr%201", "the file it is for");
    }

    /// A signed link's head as `split_signed` reads it: the expiry, a 64-digit signature, the path signed; nothing else is one.
    #[test]
    fn a_signed_links_head_and_nothing_else() {
        let sig = "ab".repeat(32);
        let head = format!("/s/7/{sig}/api/file/cratarr/tr-1");
        assert_eq!(split_signed(&head), Some((7, sig.as_str(), "/api/file/cratarr/tr-1")));
        for not in [
            "/api/file/cratarr/tr-1".to_string(),
            "/s/".to_string(),
            format!("/s/x/{sig}/api/library"),
            format!("/s/7/{}/api/library", "ab".repeat(31)),
            format!("/s/7/{}/api/library", "zz".repeat(32)),
            format!("/s/7/{sig}"),
            format!("/x/s/7/{sig}/api/library"),
        ] {
            assert_eq!(split_signed(&not), None, "{not}");
        }
        assert_eq!(unsigned("http://h/api/file/cratarr/tr-1?from=x&exp=1&sig=a"), "http://h/api/file/cratarr/tr-1");
        assert_eq!(link_expiry("http://h/api/file/cratarr/tr-1?exp=1&sig=a"), None, "not this form");
        assert_eq!(unsigned("smb://films/x.mkv"), "smb://films/x.mkv");
    }

    /// G3 (two servers in one process): who administers is decided by the server the request came to. A has no account, so signing
    /// in is off (anyone administers, decision 0051); B requires it. On A, a request no one signed in to opens its administrators'
    /// route; on B, a link B signed for that route does not (a link is no one's). Red first: the check read whichever server the
    /// process named.
    #[tokio::test]
    async fn an_administrators_check_is_its_own_servers() {
        use axum::body::Body;
        use tower::ServiceExt;
        let (a, b) = (Serve::open(None, Rules::default(), &|_| None).unwrap(), testing::served(true));
        let ask = |s: &Arc<Serve>, uri: String| {
            let app = router(s.clone()).layer(axum::middleware::from_fn_with_state(s.clone(), require));
            async move { app.oneshot(axum::http::Request::builder().uri(uri).body(Body::empty()).unwrap()).await.unwrap().status() }
        };
        assert_eq!(ask(&a, "/api/auth/required".into()).await, StatusCode::OK, "A: no one, signing in off");
        let link = sign_with(&b.sessions.link_secret().unwrap(), "http://h/api/auth/required", now() + 60);
        assert_eq!(ask(&b, link["http://h".len()..].to_string()).await, StatusCode::FORBIDDEN, "B: a signed link is no one's");
    }

    /// The environment makes an account, and leaves its password to it: set at every start, one changed in Account came back.
    #[test]
    fn the_environments_password_makes_an_account_and_changes_none() {
        let dir = std::env::temp_dir().join(format!("cratarr-env-password-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let env = |key: &str| match key {
            "CRATARR_SUBSONIC_USER" => Some("ann".to_string()),
            "CRATARR_SUBSONIC_PASSWORD" => Some("from the environment".to_string()),
            _ => None,
        };
        let s = Serve::open(Some(&dir), Rules::default(), &env).unwrap();
        assert_eq!(s.users.get("ann").unwrap().password, "from the environment", "made");
        s.users.set("ann", "chosen").unwrap();
        drop(s);
        let s = Serve::open(Some(&dir), Rules::default(), &env).unwrap();
        assert_eq!(s.users.get("ann").unwrap().password, "chosen", "and left as it is");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_key_minted_on_the_server_goes_to_an_owner_only_file() {
        let dir = std::env::temp_dir().join(format!("cratarr-mint-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("keys").join("home-assistant");
        mint_to_file(&dir, "Home Assistant", &out).unwrap();
        let key = std::fs::read_to_string(&out).unwrap();
        assert!(key.starts_with(cratarr_library::sessions::KEY_PREFIX));
        let s = Sessions::open(Some(&dir.join("sessions.sqlite"))).unwrap();
        assert_eq!(s.check_key(&key, now()).unwrap().name, "Home Assistant");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&out).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(std::fs::metadata(out.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 0.19.3 (the owner, 2026-12-10): the home address proves it is this Cratarr by signing a fresh challenge with a key the
    /// app learned over https (`home_key`, given only to a sign-in), never by the install's id, which the open health check
    /// shows anyone: another network's host at the same private address could repeat that, and was sent the session.
    #[test]
    fn the_home_address_proves_it_is_this_cratarr() {
        let s = testing::served(true);
        let key = home_key(&s).unwrap();
        assert_eq!(key.len(), 64, "{key}");
        assert_eq!(home_key(&s).unwrap(), key, "one key, kept");
        let challenge = "0123456789abcdef0123456789abcdef";
        let proof = home_proof(&s, challenge).unwrap();
        assert_eq!(proof, hex(&hmac(key.as_bytes(), challenge.as_bytes())), "HMAC-SHA256 under the key's text");
        assert_ne!(home_proof(&s, "fedcba9876543210fedcba9876543210").unwrap(), proof, "a fresh challenge, a fresh proof");
        assert_ne!(home_proof(&testing::served(true), challenge).unwrap(), proof, "another install's is not this one's");
        for none in ["", "0123", "not hex, not hex, not hex, not hex", "a".repeat(129).as_str()] {
            assert!(home_proof(&s, none).is_none(), "{none:?}: no challenge");
        }
        // The proof is open (the app asks it before it trusts the address with a session); the key is not.
        assert!(public("/api/health/proof?challenge=0123456789abcdef0123456789abcdef"));
        assert!(!public("/api/home/key"));
        // The vector the app's own check is held to (ReachProofTest).
        assert_eq!(hex(&hmac(b"key", b"The quick brown fox jumps over the lazy dog")), "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8");
    }

    /// 0.19.3: the proof answers on the home network only. Open on every address, a host at the home address on another network
    /// could hand the app's challenge to the public address and return what it answers (a relay). What a relay cannot forge is
    /// the connection's peer: the proof answers a peer on a local address that came straight, never through a proxy (a
    /// forwarding header as it came, before `proxy::screen` takes any off; or a proxy named in CRATARR_PROXIES, headers or not).
    #[test]
    fn the_proof_answers_on_the_home_network_only() {
        let ip = |a: &str| Some(a.parse::<std::net::IpAddr>().unwrap());
        for home in ["172.16.4.2", "10.0.0.7", "127.0.0.1", "fd00::5", "::1"] {
            assert!(proof_answered(ip(home), false, false), "{home}, straight");
            assert!(!proof_answered(ip(home), true, false), "{home}, through a proxy");
            assert!(!proof_answered(ip(home), false, true), "{home}, a proxy named");
        }
        assert!(!proof_answered(ip("203.0.113.9"), false, false), "a peer out on the internet");
        assert!(!proof_answered(None, false, false), "no peer known");
        let with = |name: &'static str| {
            let mut h = HeaderMap::new();
            h.insert(name, HeaderValue::from_static("203.0.113.9"));
            h
        };
        for name in ["x-forwarded-for", "forwarded", "x-real-ip", "x-forwarded-host"] {
            assert!(cratarr_core::serve::proxy::forwarded(&with(name)), "{name}");
        }
        assert!(!cratarr_core::serve::proxy::forwarded(&HeaderMap::new()));
    }

    /// 0.19.3 (the repository audit, 2026-12-10): a key is its account's, so the key of an account removed (Settings' Remove,
    /// kept inactive), of a directory account that left the directory, or of one deleted lets no one in, at the proxy's check
    /// (`admitted`) as on Cratarr's own routes (`who_of`); the owner's still does.
    #[test]
    fn a_key_of_an_account_that_is_gone_lets_no_one_in() {
        let s = testing::served(true);
        assert!(s.users.create("bob", "pw-bob-long-enough", false).is_ok());
        assert!(s.users.from_directory("carol", false, None).is_ok());
        let now = now();
        let key = |name: &str, owner: &str| s.sessions.new_key(name, Some(owner), "control", None, now).unwrap().0;
        let (mine, bobs, carols, ghosts) = (key("mine", "me"), key("bob's", "bob"), key("carol's", "carol"), key("ghost's", "ghost"));
        assert!(key_lets_in(&s, &mine), "the owner's key");
        assert!(key_lets_in(&s, &bobs), "bob's, while bob may use Cratarr");
        assert!(key_lets_in(&s, &carols), "carol's, while carol is in the directory");
        assert!(matches!(s.users.set_active("bob", false, Some("me")), Ok(true)), "bob removed");
        assert!(key_shut_out(&s, &bobs), "bob's, removed");
        assert!(matches!(s.users.deactivate("carol"), Ok(true)), "carol left the directory");
        assert!(key_shut_out(&s, &carols), "carol's, deactivated");
        assert!(key_shut_out(&s, &ghosts), "a deleted account's");
    }

    /// A request with `key` as its Bearer.
    fn bearer(key: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(header::AUTHORIZATION, HeaderValue::from_str(&format!("Bearer {key}")).unwrap());
        h
    }

    /// `key` lets its holder in at the proxy's check (`admitted`) and acts on Cratarr's own routes (`who_of`).
    fn key_lets_in(s: &Serve, key: &str) -> bool {
        admitted(s, "GET", &bearer(key), "/api/library") && who_of(s, "GET", &bearer(key), "/api/library", true).is_some()
    }

    /// `key` lets no one in, at the proxy's check or on Cratarr's own routes.
    fn key_shut_out(s: &Serve, key: &str) -> bool {
        !admitted(s, "GET", &bearer(key), "/api/library") && who_of(s, "GET", &bearer(key), "/api/library", true).is_none()
    }
}

/// SCENARIOS-S3 T2 (family 4a): the sign-in and key answers, each as its type, are the `json!` they were, value for value.
#[cfg(test)]
mod answers_tests {
    use super::{HomeAssistantAnswer, KeysAnswer, NewKeyAnswer, SignInRequired};
    use cratarr_library::sessions::ApiKey;
    use cratarr_store::app::moment::Weather;
    use serde_json::{json, to_value};

    #[test]
    fn the_sign_in_and_key_answers_are_their_json_as_types() {
        assert_eq!(to_value(SignInRequired { required: true }).unwrap(), json!({ "required": true }));
        let key = ApiKey { id: "k1".into(), name: "Home Assistant".into(), created: 1, last_used: None, owner: Some("ann".into()), scope: "read".into(), purpose: Some("home_assistant".into()) };
        let keys = vec![key.clone()];
        assert_eq!(to_value(KeysAnswer { keys: keys.clone() }).unwrap(), json!({ "keys": keys }), "the keys");
        let weather = Weather { condition: Some("sunny".into()), temperature: Some(21.5), at: 1_760_000_000, ..Weather::default() };
        for weather in [Some(weather), None] {
            assert_eq!(
                to_value(HomeAssistantAnswer { keys: keys.clone(), weather: weather.clone(), on: true }).unwrap(),
                json!({ "keys": keys, "weather": weather, "on": true }),
                "Home Assistant's"
            );
        }
        assert_eq!(
            to_value(NewKeyAnswer { key: "cratarr_x".into(), id: "k2".into(), name: "MCP".into() }).unwrap(),
            json!({ "key": "cratarr_x", "id": "k2", "name": "MCP" }),
            "a key made"
        );
    }
}
