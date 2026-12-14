//! A change sent again gives its first answer (0.9.15, the page's offline changes: the owner, 2026-10-28, "the best PWA
//! offline support possible"). A page out of reach keeps its changes (a heart, a rating, a playlist's tracks) and sends
//! them when Cratarr answers again; one whose answer got lost on the way is sent once more. With an `Idempotency-Key`
//! header (as Stripe's and the IETF draft's), Cratarr makes each change once: the same key again, from the same account,
//! for the same method and path, gets the first answer back (`Idempotent-Replayed: true`) without doing it again.
//! Kept a day in memory, and since 0.12 (decision 0087: an outbox may send a change days later, across a restart) 30
//! days in the user data too, where the answer is small enough; a change still being made is known in memory only.

use cratarr_served::serve::error_body::refused;
use cratarr_domain::ids::AccountId;
use axum::body::{Body, HttpBody};
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use cratarr_store::userdata::UserData;
use cratarr_store::userdata::offline::KeptAnswer;

/// How long an answer is kept for a key sent again.
const KEEP: Duration = Duration::from_secs(24 * 3600);
/// The most keys kept at once; past it the oldest go.
const MOST: usize = 10_000;
/// An answer kept only up to this size (a change's answers are small); a bigger one is not kept, and the key with it.
const BIGGEST: u64 = 256 << 10;
/// An answer kept in the user data (30 days) only up to this size; a bigger one is kept in memory alone.
const BIGGEST_KEPT: usize = 64 << 10;

/// What a key gave: still being made, or its answer.
enum Kept {
    Making { at: Instant, asked: String },
    Done { at: Instant, asked: String, status: StatusCode, kind: Option<HeaderValue>, body: axum::body::Bytes },
}

impl Kept {
    fn at(&self) -> Instant {
        match self {
            Kept::Making { at, .. } | Kept::Done { at, .. } => *at,
        }
    }

    fn asked(&self) -> &str {
        match self {
            Kept::Making { asked, .. } | Kept::Done { asked, .. } => asked,
        }
    }
}

static KEYS: LazyLock<Mutex<HashMap<(String, String), Kept>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// What the keys hold now, their answers and what they were asked with (S4.18: memory's minute line says it).
fn kept_bytes() -> u64 {
    let keys = KEYS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    keys.iter()
        .map(|((who, key), k)| {
            let (asked, body) = match k {
                Kept::Making { asked, .. } => (asked.len(), 0),
                Kept::Done { asked, body, .. } => (asked.len(), body.len()),
            };
            (who.len() + key.len() + asked + body) as u64
        })
        .sum()
}

/// A key's "being made" mark, taken away however the making ends. A request dropped with its connection (a page
/// reloaded, an app killed, a proxy giving up) never reaches the lines after its handler, and the mark left would answer
/// every resend "still being made" for as long as a key is kept, with every later change of that page queued behind it.
/// Sent again, such a change is made again: nothing says how far the one cut off got.
struct Mark((String, String));

impl Drop for Mark {
    fn drop(&mut self) {
        if let Ok(mut keys) = KEYS.lock()
            && matches!(keys.get(&self.0), Some(Kept::Making { .. }))
        {
            keys.remove(&self.0);
        }
    }
}

/// A key as sent: up to 255 visible characters (a UUID, as the page makes them).
fn key_of(request: &Request) -> Option<String> {
    let v = request.headers().get("idempotency-key")?.to_str().ok()?.trim();
    ((1..=255).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_graphic())).then(|| v.to_string())
}

fn changes(method: &Method) -> bool {
    matches!(*method, Method::POST | Method::PUT | Method::PATCH | Method::DELETE)
}

/// A kept answer as the first time, saying it is one.
fn replayed(status: StatusCode, kind: Option<&HeaderValue>, body: axum::body::Bytes) -> Response {
    let mut r = Response::new(Body::from(body));
    *r.status_mut() = status;
    if let Some(kind) = kind {
        r.headers_mut().insert(header::CONTENT_TYPE, kind.clone());
    }
    r.headers_mut().insert("idempotent-replayed", HeaderValue::from_static("true"));
    r
}

fn sent_with_another() -> Response {
    refused(StatusCode::UNPROCESSABLE_ENTITY, "This key was sent with another change.")
}

/// The layer, inside the access check (who asks is known there). A change without a key goes as always. `kept`: the
/// user data the answers are kept in for 30 days (decision 0087); none: in memory only.
pub async fn once(State(kept): State<Option<Arc<UserData>>>, request: Request, next: Next) -> Response {
    if !changes(request.method()) {
        return next.run(request).await;
    }
    let Some(key) = key_of(&request) else {
        return next.run(request).await;
    };
    static GAUGED: std::sync::Once = std::sync::Once::new();
    GAUGED.call_once(|| cratarr_core::memwatch::gauge("replay keys", kept_bytes));
    // Whose replay keys: the account the access check let through (A2: the request's, never the task's). None (an open route, a
    // signed link): no key is kept, each change made (A4: never another's answer under "").
    let Some(whose) = request.extensions().get::<cratarr_core::serve::who::Who>().map(|w| w.user.clone()) else {
        return next.run(request).await;
    };
    let asked = format!("{} {}", request.method(), request.uri().path_and_query().map_or("/", |p| p.as_str()));
    let id = (whose, key);
    let now = Instant::now();
    {
        let mut keys = KEYS.lock().unwrap();
        keys.retain(|_, k| now.duration_since(k.at()) < KEEP);
        if let Some(k) = keys.get(&id) {
            if k.asked() != asked {
                return sent_with_another();
            }
            return match k {
                Kept::Making { .. } => {
                    let mut r = refused(StatusCode::CONFLICT, "This change is still being made.");
                    r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from(1));
                    r
                }
                Kept::Done { status, kind, body, .. } => replayed(*status, kind.as_ref(), body.clone()),
            };
        }
        if keys.len() >= MOST {
            if let Some(oldest) = keys.iter().min_by_key(|(_, k)| k.at()).map(|(id, _)| id.clone()) {
                keys.remove(&oldest);
            }
        }
        // Being made from here: the same key at once waits for it, while the user data is asked below.
        keys.insert(id.clone(), Kept::Making { at: now, asked: asked.clone() });
    }
    let _mark = Mark(id.clone());
    // Made before the memory forgot it (a restart, a day since): its first answer, from the user data.
    if let Some(ud) = kept.clone() {
        let (user, key) = id.clone();
        if let Ok(Ok(Some(k))) = cratarr_core::run::spawn_blocking(move || ud.kept_answer(&AccountId::from_raw(user.clone()) /* I2: api next */, &key)).await {
            if k.asked != asked {
                return sent_with_another();
            }
            let status = StatusCode::from_u16(k.status).unwrap_or(StatusCode::OK);
            let kind = k.kind.as_deref().and_then(|v| HeaderValue::from_str(v).ok());
            let body = axum::body::Bytes::from(k.body);
            KEYS.lock().unwrap().insert(id, Kept::Done { at: now, asked, status, kind: kind.clone(), body: body.clone() });
            return replayed(status, kind.as_ref(), body);
        }
    }
    let response = next.run(request).await;
    // A server's failure is not kept: sent again, the change is tried again. Nor is an answer too big, or streamed.
    let size = response.body().size_hint();
    let keep = !response.status().is_server_error() && size.upper().is_some_and(|u| u <= BIGGEST);
    if !keep {
        return response;
    }
    let (parts, body) = response.into_parts();
    let Ok(body) = axum::body::to_bytes(body, BIGGEST as usize).await else {
        return refused(StatusCode::INTERNAL_SERVER_ERROR, "The answer could not be read.");
    };
    let kind = parts.headers.get(header::CONTENT_TYPE).cloned();
    // In memory before anything else is waited for: the change is made, and a connection gone from here on must not lose
    // that to the mark's going.
    KEYS.lock().unwrap().insert(id.clone(), Kept::Done { at: now, asked: asked.clone(), status: parts.status, kind: kind.clone(), body: body.clone() });
    if let Some(ud) = kept.filter(|_| body.len() <= BIGGEST_KEPT) {
        let (user, key) = id.clone();
        let a = KeptAnswer {
            asked: asked.clone(),
            status: parts.status.as_u16(),
            kind: kind.as_ref().and_then(|k| k.to_str().ok()).map(str::to_string),
            body: body.to_vec(),
        };
        match cratarr_core::run::spawn_blocking(move || ud.keep_answer(&AccountId::from_raw(user.clone()) /* I2: api next */, &key, &a)).await {
            Ok(Ok(())) => {}
            failed => tracing::warn!("a change's answer not kept past a restart: {failed:?}"),
        }
    }
    Response::from_parts(parts, Body::from(body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::post;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tower::ServiceExt;

    fn app(made: Arc<AtomicUsize>) -> axum::Router {
        axum::Router::new()
            .route(
                "/api/x",
                post(move || {
                    let made = made.clone();
                    async move { axum::Json(json!({ "made": made.fetch_add(1, Ordering::SeqCst) + 1 })) }
                }),
            )
            .route("/api/broken", post(|| async { StatusCode::BAD_GATEWAY }))
            .layer(axum::middleware::from_fn_with_state(None::<Arc<UserData>>, once))
    }

    fn app_keeping(made: Arc<AtomicUsize>, kept: Arc<UserData>) -> axum::Router {
        axum::Router::new()
            .route(
                "/api/x",
                post(move || {
                    let made = made.clone();
                    async move { axum::Json(json!({ "made": made.fetch_add(1, Ordering::SeqCst) + 1 })) }
                }),
            )
            .layer(axum::middleware::from_fn_with_state(Some(kept), once))
    }

    /// A change as an account asks it (the access check let it through as "me").
    fn ask(path: &str, key: Option<&str>) -> Request {
        let mut r = ask_as(None, path, key);
        r.extensions_mut().insert(cratarr_core::serve::who::Who { user: "me".into(), admin: true, scope: cratarr_core::serve::who::Scope::Full, home: true });
        r
    }

    /// A change with no account (an open route, a signed link): `_none` names it so.
    fn ask_as(_none: Option<()>, path: &str, key: Option<&str>) -> Request {
        let mut r = Request::builder().method("POST").uri(path);
        if let Some(k) = key {
            r = r.header("Idempotency-Key", k);
        }
        r.body(Body::empty()).unwrap()
    }

    /// A4: a change with no account keeps no answer under its key (none was kept under "": another such change sending the same
    /// key was answered with the first's); each is made.
    #[tokio::test]
    async fn a_change_with_no_account_keeps_no_answer_under_its_key() {
        let made = Arc::new(AtomicUsize::new(0));
        let first = app(made.clone()).oneshot(ask_as(None, "/api/x", Some("k-none-1"))).await.unwrap();
        assert_eq!(text(first).await, r#"{"made":1}"#);
        let again = app(made.clone()).oneshot(ask_as(None, "/api/x", Some("k-none-1"))).await.unwrap();
        assert!(again.headers().get("idempotent-replayed").is_none(), "never another's answer");
        assert_eq!(text(again).await, r#"{"made":2}"#);
    }

    async fn text(r: Response) -> String {
        String::from_utf8(axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap()
    }

    #[tokio::test]
    async fn a_change_sent_again_with_its_key_is_made_once_and_answered_as_the_first_time() {
        let made = Arc::new(AtomicUsize::new(0));
        let first = app(made.clone()).oneshot(ask("/api/x", Some("k-once-1"))).await.unwrap();
        assert_eq!(text(first).await, r#"{"made":1}"#);
        let again = app(made.clone()).oneshot(ask("/api/x", Some("k-once-1"))).await.unwrap();
        assert_eq!(again.headers().get("idempotent-replayed").unwrap(), "true");
        assert_eq!(again.headers().get(header::CONTENT_TYPE).unwrap(), "application/json");
        assert_eq!(text(again).await, r#"{"made":1}"#);
        assert_eq!(made.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn without_a_key_or_with_another_each_change_is_made() {
        let made = Arc::new(AtomicUsize::new(0));
        app(made.clone()).oneshot(ask("/api/x", None)).await.unwrap();
        app(made.clone()).oneshot(ask("/api/x", None)).await.unwrap();
        app(made.clone()).oneshot(ask("/api/x", Some("k-other-1"))).await.unwrap();
        app(made.clone()).oneshot(ask("/api/x", Some("k-other-2"))).await.unwrap();
        assert_eq!(made.load(Ordering::SeqCst), 4);
    }

    #[tokio::test]
    async fn a_key_sent_with_another_change_is_refused() {
        let made = Arc::new(AtomicUsize::new(0));
        app(made.clone()).oneshot(ask("/api/x", Some("k-moved-1"))).await.unwrap();
        let r = app(made.clone()).oneshot(ask("/api/x?y=1", Some("k-moved-1"))).await.unwrap();
        assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(made.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_servers_failure_is_tried_again() {
        let made = Arc::new(AtomicUsize::new(0));
        let r = app(made.clone()).oneshot(ask("/api/broken", Some("k-broken-1"))).await.unwrap();
        assert_eq!(r.status(), StatusCode::BAD_GATEWAY);
        assert!(!KEYS.lock().unwrap().contains_key(&(String::new(), "k-broken-1".to_string())));
    }

    /// An app whose change `/api/x` never ends the first time, as if its connection went while it was being made.
    fn cut_off_once(made: Arc<AtomicUsize>) -> axum::Router {
        axum::Router::new()
            .route(
                "/api/x",
                post(move || {
                    let made = made.clone();
                    async move {
                        if made.fetch_add(1, Ordering::SeqCst) == 0 {
                            std::future::pending::<()>().await;
                        }
                        axum::Json(json!({ "made": made.load(Ordering::SeqCst) }))
                    }
                }),
            )
            .layer(axum::middleware::from_fn_with_state(None::<Arc<UserData>>, once))
    }

    #[tokio::test]
    async fn a_change_cut_off_half_way_is_made_when_sent_again_and_stalls_nothing() {
        let made = Arc::new(AtomicUsize::new(0));
        let app = cut_off_once(made.clone());
        let first = cratarr_core::run::spawn(app.clone().oneshot(ask("/api/x", Some("k-cut-1"))));
        while made.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
        let meanwhile = app.clone().oneshot(ask("/api/x", Some("k-cut-1"))).await.unwrap();
        assert_eq!(meanwhile.status(), StatusCode::CONFLICT, "being made, the same key waits for it");
        assert!(meanwhile.headers().contains_key(header::RETRY_AFTER));
        // As hyper drops a request with its connection: nothing after the handler runs.
        first.abort();
        assert!(first.await.unwrap_err().is_cancelled());
        let again = app.clone().oneshot(ask("/api/x", Some("k-cut-1"))).await.unwrap();
        assert_eq!(again.status(), StatusCode::OK, "made now, where a day of 409s stalled every change behind it");
        assert_eq!(text(again).await, r#"{"made":2}"#);
        let replayed = app.oneshot(ask("/api/x", Some("k-cut-1"))).await.unwrap();
        assert_eq!(replayed.headers().get("idempotent-replayed").unwrap(), "true", "and once made, answered as ever");
    }

    #[tokio::test]
    async fn a_change_that_ended_keeps_its_answer_past_its_mark() {
        let made = Arc::new(AtomicUsize::new(0));
        app(made.clone()).oneshot(ask("/api/x", Some("k-mark-1"))).await.unwrap();
        assert!(matches!(KEYS.lock().unwrap().get(&("me".to_string(), "k-mark-1".to_string())), Some(Kept::Done { .. })));
    }

    #[tokio::test]
    async fn a_change_sent_again_after_a_restart_is_answered_from_the_user_data() {
        let made = Arc::new(AtomicUsize::new(0));
        let kept = Arc::new(UserData::open(None).unwrap());
        let first = app_keeping(made.clone(), kept.clone()).oneshot(ask("/api/x", Some("k-kept-1"))).await.unwrap();
        assert_eq!(text(first).await, r#"{"made":1}"#);
        // The memory forgets (a restart); the user data does not.
        KEYS.lock().unwrap().remove(&(String::new(), "k-kept-1".to_string()));
        let again = app_keeping(made.clone(), kept.clone()).oneshot(ask("/api/x", Some("k-kept-1"))).await.unwrap();
        assert_eq!(again.headers().get("idempotent-replayed").unwrap(), "true");
        assert_eq!(text(again).await, r#"{"made":1}"#);
        assert_eq!(made.load(Ordering::SeqCst), 1);
        KEYS.lock().unwrap().remove(&(String::new(), "k-kept-1".to_string()));
        let moved = app_keeping(made.clone(), kept).oneshot(ask("/api/x?y=1", Some("k-kept-1"))).await.unwrap();
        assert_eq!(moved.status(), StatusCode::UNPROCESSABLE_ENTITY, "kept with its change");
    }
}
