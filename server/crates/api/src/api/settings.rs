use cratarr_domain::ids::AccountId;
use cratarr_core::run::Blocking;
use std::sync::Arc;
use axum::{Json, Router};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use serde::{Deserialize, Serialize};
use serde_json::json;
use cratarr_app::{app::App, app::StatusView};
use cratarr_base::{app::settings::SettingsView, app::settings::SourceView};
use cratarr_store::app::error::ToggleError;
use cratarr_base::app::commands::Answer;
use cratarr_crates::app::crates::out::Outed;
use crate::ctx::Ctx;
use cratarr_store::serve::listener::Listener;
use cratarr_store::settings::SourceConfig;
use super::common::{ApiError, ArtistNamed, SwitchedOn, form_decode, idempotency_key, may_keep, own_group, refused, with_log, words_refused};

pub(crate) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/health", get(health))
        // The home address's proof, and the key the app checks it with (0.19.3).
        .route("/api/health/proof", get(health_proof))
        .route("/api/home/key", get(home_key))
        .route("/api/groups/{group}/visuals", get(group_visuals).put(put_group_visuals))
        .route("/api/visuals/snapshots", get(visual_snapshots).post(add_visual_snapshot))
        .route("/api/visuals/snapshots/{id}", axum::routing::patch(rename_visual_snapshot).delete(delete_visual_snapshot))
        .route("/api/visuals/ratings", get(visual_ratings).post(add_visual_rating))
        .route("/api/visuals/limits", get(visual_limits))
        // What a page showed with no answer behind it, in the server's log (SCENARIOS-LOG LOG.2): nothing kept but the line.
        .route("/api/log/page", post(crate::page_errors::report))
        .route("/api/groups/{leader}/listen.wav", get(group_listen))
        .route("/api/groups/{leader}/listen.pcm", get(group_frames))
        .route("/api/export/preview", post(export_preview))
        .route("/api/export", get(export_download).post(export_prepare))
        .route("/api/export/{token}", get(export_token))
        .route("/api/me/excluded-artists", get(excluded_artists))
        // The person's preferences on the account (decision 0101 point 14).
        .route("/api/me/preferences", get(my_preferences))
        .route("/api/me/preferences/{key}", put(set_my_preference))
        // What's New (UC02): the running release's notes, and whether this account has seen them.
        .route("/api/whats-new", get(whats_new))
        .route("/api/whats-new/seen", post(whats_new_seen))
        .route("/api/me/taste/fits", post(taste_fits))
        .route("/api/me/excluded-artists/{key}", put(exclude_artist).delete(include_artist))
        // A label out everywhere (LBL.7, LBL.8): kept by its id, the account's own, on the one path.
        .route("/api/me/excluded-labels", get(excluded_labels))
        .route("/api/me/excluded-labels/{label}", put(exclude_label).delete(include_label))
        .route("/api/status", get(status))
        // What this install can do (0.11, decision 0085): behind the sign-in, as the open health check must not say.
        .route("/api/capabilities", get(capabilities))
        // For everyone: the version and when it started (About), the servers and their libraries (the filter): what
        // the server's settings showed every page, without the rest of them (decision 0051).
        .route("/api/about", get(about))
}

pub(crate) fn admin_routes() -> Router<Arc<App>> {
    let routes = Router::new()
            .route("/api/diagnostics", get(diagnostics_rows))
            .route("/api/diagnostics/download", get(diagnostics_download))
            .route("/api/diagnostics/levels", get(diagnostics_levels).put(set_diagnostics_levels))
            .route("/api/settings", get(get_settings).put(save_settings))
            // Types, years and Classical into the files (0.13, decision 0092): the switch and Health's Write; a run's
            // Undo.
            .route("/api/settings/file-facts", get(file_facts).put(file_facts_switch))
            // The Catalogue sheet (decision 0097's controls, 0.15): each kind's writing, sources and aliases; a word's
            // menu's Rename everywhere and Merge into…; a track's own words.
            .route("/api/words/catalogue", get(words_catalogue))
            .route("/api/words/catalogue/{kind}", put(words_catalogue_set))
            .route("/api/words/aliases/{kind}", put(words_aliases_set))
            .route("/api/words/{kind}/merge", post(words_merge))
            .route("/api/settings/preview", post(preview))
            .route("/api/settings/lidarr", post(preview_lidarr))
            .route("/api/settings/lidarr/options", get(lidarr_options))
            .route("/api/settings/lastfm", get(get_lastfm_key).put(put_lastfm_key))
            .route("/api/settings/discogs", get(get_discogs_keys).put(put_discogs_keys))
            .route("/api/settings/musicbrainz", get(musicbrainz_status).put(musicbrainz_switch))
            // Bandcamp's switch, and until when it is left alone after its bot check (O4).
            .route("/api/settings/bandcamp", get(bandcamp_status).put(bandcamp_switch))
            // "Pause background reading" (O5).
            .route("/api/settings/background", get(background_status).put(background_switch))
            .route("/api/server/restart", post(restart_server))
            .route("/api/settings/connections/state", get(connections_state))
            .route("/api/settings/sources", get(sources))
            .route("/api/settings/sources/{name}", put(source_switch))
            .route("/api/settings/slskd", get(get_slskd).put(put_slskd))
            .route("/api/settings/server-runtime", get(get_runtime).put(put_runtime))
            // The disk floor (AL03, 0084): below it users' new Wants wait.
            .route("/api/settings/floor", get(get_floor).put(put_floor))
            .route("/api/settings/acoustid", get(get_acoustid).put(put_acoustid))
            .route("/api/settings/naming", get(naming))
            .route("/api/health/report", get(health_report))
            // An issue's own read (HS01 RI.3): every subject of one finding, paged and searched, the report's cut never applying.
            .route("/api/health/issues/{key}", get(health_issue))
            // Health › Activity (RN): every job that runs, what it does now and how far; administrators' only (R8).
            .route("/api/activity", get(activity));
    // The end-to-end suite's read of every schedule (test builds only, as soulseek's `PACE`): "a round on" waited for, not guessed.
    #[cfg(any(test, feature = "test-utils"))]
    let routes = routes.route("/api/test/schedules", get(schedules_now));
    routes
}

/// Every live schedule the runner holds: its kind, period, whether it is paused, its next round and when it last looked (epoch s,
/// as the runner holds them). Test builds only (the owner, 2026-12-08); reads only, administrators' only.
#[cfg(any(test, feature = "test-utils"))]
async fn schedules_now() -> Json<Vec<serde_json::Value>> {
    let runner = cratarr_runner::runner();
    let rows = runner
        .schedules()
        .into_iter()
        .map(|s| {
            let now = runner.schedule_now(&s.kind);
            serde_json::json!({ "kind": s.kind, "period_secs": s.period_secs, "paused": s.paused, "next": now.map(|n| n.next), "last": now.and_then(|n| n.last) })
        })
        .collect();
    Json(rows)
}

/// The log, newest first, by player and area (`place`, `area`, `level`, `since`, `before`, `limit`).
/// The log's rows asked for (SCENARIOS-S3 T2).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct LogRows {
    pub rows: Vec<cratarr_core::diagnostics::Row>,
}

async fn diagnostics_rows(Query(q): Query<cratarr_core::diagnostics::Query>) -> Result<Json<LogRows>, ApiError> {
    if let Some(level) = &q.level
        && !LEVELS.contains(&level.as_str())
    {
        return Err(ToggleError::Refused(format!("No level is called {level}.")).into());
    }
    let rows = with_log(move |d| d.query(&q)).await?;
    Ok(Json(LogRows { rows }))
}

/// One file for a bug report (decision 0045 item 5): the log with client addresses masked, the players, and the settings
/// without secrets; a webhook's address keeps only its scheme and host (its path is its secret).
async fn diagnostics_download(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>) -> Result<Response, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let log = with_log(|d| d.download()).await?;
    let settings = app.settings.view(acting).await.map_err(ToggleError::from)?;
    let mut play_on = app.play_on.settings_view();
    for w in &mut play_on.webhooks {
        *w = w.find("://").and_then(|i| w[i + 3..].find('/').map(|j| format!("{}/…", &w[..i + 3 + j]))).unwrap_or_else(|| "…".into());
    }
    let made = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let body = json!({
        "cratarr": env!("CARGO_PKG_VERSION"),
        "made": made,
        "levels": cratarr_core::diagnostics::levels(),
        "players": app.play_on.list_for(None, acting),
        "play_on": play_on,
        "settings": settings,
        "log": log,
    });
    let name = format!("cratarr-diagnostics-{}.json", made / 1000);
    let headers = [(header::CONTENT_TYPE, HeaderValue::from_static("application/json")), (header::CONTENT_DISPOSITION, HeaderValue::from_str(&attachment(&name)).map_err(anyhow::Error::from).map_err(ToggleError::from)?)];
    Ok((headers, body.to_string()).into_response())
}

const LEVELS: [&str; 5] = ["error", "warn", "info", "debug", "trace"];

/// What is logged now, by area: the base, and what was added for a while (until when).
/// What is logged by area now (SCENARIOS-S3 T2): the areas, the levels, each area raised for a while, until when (ms since
/// the epoch; none: the base, for good).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct LogLevels {
    pub areas: &'static [&'static str],
    pub levels: &'static [&'static str],
    pub now: std::collections::BTreeMap<String, String>,
    pub until: Option<i64>,
}

fn levels_view() -> LogLevels {
    let now = cratarr_core::diagnostics::levels();
    let raised = now
        .as_ref()
        .map(|l| l.directives.split(',').filter_map(|d| d.split_once('=')).filter(|(a, _)| cratarr_core::diagnostics::AREAS.contains(a)).map(|(a, l)| (a.to_string(), l.to_string())).collect())
        .unwrap_or_default();
    LogLevels { areas: &cratarr_core::diagnostics::AREAS, levels: &LEVELS, now: raised, until: now.and_then(|l| l.until) }
}

async fn diagnostics_levels() -> Json<LogLevels> {
    Json(levels_view())
}

#[derive(Deserialize)]
struct LevelsBody {
    /// An area's level for a while (`{"playon": "debug"}`); none: back to the base now.
    #[serde(default)]
    areas: std::collections::BTreeMap<String, String>,
    /// For how long (hours; at most a week).
    #[serde(default = "an_hour")]
    hours: u64,
}

fn an_hour() -> u64 {
    1
}

/// More (or less) logged by area for a while, then the base again by itself, without a restart (decision 0045).
async fn set_diagnostics_levels(Json(b): Json<LevelsBody>) -> Result<Json<LogLevels>, ApiError> {
    let mut added = Vec::new();
    for (area, level) in &b.areas {
        if !cratarr_core::diagnostics::AREAS.contains(&area.as_str()) {
            return Err(ToggleError::Refused(format!("No area is called {area}.")).into());
        }
        if !LEVELS.contains(&level.as_str()) {
            return Err(ToggleError::Refused(format!("No level is called {level}.")).into());
        }
        added.push(format!("{area}={level}"));
    }
    let holds = std::time::Duration::from_secs(b.hours.clamp(1, 24 * 7) * 3600);
    cratarr_core::diagnostics::set_levels(&added.join(","), holds).map_err(ToggleError::from)?;
    Ok(Json(levels_view()))
}

/// Open to anyone: that Cratarr answers, and which install it is (the app checks its local address is the same
/// Cratarr as its public one before the page there may talk to it), and its page's build (`web`, decision 0085: an app
/// with its own copy of the page serves the newer). And whether the server is short of space (`short_of_space`, AL03, the owner's
/// Q6: cratarr-ha reads it, and Home Assistant tells the owner): a flag alone, never a size, a path or an account, and never a reason
/// to answer other than 200, or Docker's health check would mark Cratarr unhealthy.
async fn health(ctx: Ctx) -> Result<Json<cratarr_served::serve::Health>, ApiError> {
    // SCENARIOS-ST1.3: health reads no store: the instance id was read at the start, whether it is short of space as the last read
    // of the disks kept it (2026-11-26). Its count of playlists went (no client read it; HA's contract reads
    // `status` only).
    let instance = ctx.served.as_ref().map(|s| s.sessions.instance_id().to_string());
    let short = ctx.served.as_ref().is_some_and(|s| s.short_of_space());
    // Whether the crate facts are built yet (SCENARIOS-S3.1): a fresh server answers "being prepared" until they are.
    let facts = ctx.served.as_ref().is_some_and(|s| s.facts_built());
    Ok(Json(cratarr_served::serve::Health { status: "ok", instance, web: cratarr_core::web::page_build(), short_of_space: short, facts }))
}

#[derive(Deserialize)]
struct Challenge {
    challenge: String,
}

/// `GET /api/health/proof?challenge=` (0.19.3), open as the health check is: this install's proof of a fresh challenge
/// (`access::home_proof`), which the app asks of the home address before it trusts it with a session. On the home network
/// only (`access::proof_answered`): elsewhere, as if there were no such address.
async fn health_proof(
    ctx: Ctx,
    peer: Option<axum::Extension<axum::extract::ConnectInfo<std::net::SocketAddr>>>,
    came: Option<axum::Extension<cratarr_core::serve::proxy::CameForwarded>>,
    Query(q): Query<Challenge>,
) -> Response {
    let peer = peer.map(|axum::Extension(axum::extract::ConnectInfo(a))| a.ip());
    // Not read as it came (no request_ids around it): as forwarded.
    let forwarded = came.is_none_or(|axum::Extension(c)| c.0);
    let named = peer.is_some_and(cratarr_core::serve::proxy::named);
    if !cratarr_served::serve::access::proof_answered(peer, forwarded, named) {
        return refused(StatusCode::NOT_FOUND, "Not found.");
    }
    let Some(serve) = ctx.served.clone() else { return refused(StatusCode::NOT_FOUND, "No server here.") };
    match cratarr_core::run::spawn_blocking(move || cratarr_served::serve::access::home_proof(&serve, &q.challenge)).await {
        Ok(Some(proof)) => Json(json!({ "proof": proof })).into_response(),
        _ => refused(StatusCode::BAD_REQUEST, "Give a fresh challenge: 32 to 128 hex digits."),
    }
}

/// `GET /api/home/key` (0.19.3): the key the home address proves itself with (`access::home_key`), for a sign-in only (the app's
/// session, which asks it over https), never a key or no one.
async fn home_key(ctx: Ctx) -> Response {
    let Some(serve) = ctx.served.clone() else { return refused(StatusCode::NOT_FOUND, "No server here.") };
    if !matches!(ctx.who, Some(ref w) if w.scope == cratarr_core::serve::who::Scope::Full) {
        return refused(StatusCode::FORBIDDEN, "This takes a sign-in.");
    }
    match cratarr_core::run::spawn_blocking(move || cratarr_served::serve::access::home_key(&serve)).await {
        Ok(Ok(key)) => Json(json!({ "key": key })).into_response(),
        _ => refused(StatusCode::SERVICE_UNAVAILABLE, "The key cannot be read now."),
    }
}

/// The visuals shared by everything that shows one player's music (decision 0046, amended): a sync group's, by its
/// leader, or a player's on its own, by its name (its own page and any page driving it, as the owner's phone drives
/// the salon tablet). 404 until one of them has started them.
async fn group_visuals(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(group): Path<String>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    if !own_group(&app, &group, acting) {
        return refused(StatusCode::NOT_FOUND, "That group has no visuals yet.");
    }
    match app.visuals.get(&group) {
        Some(g) => Json(g).into_response(),
        None => refused(StatusCode::NOT_FOUND, "That group has no visuals yet."),
    }
}

/// `base` 0: start the group's visuals, refused (409) where it has them already; else the version the page last had
/// (the last change wins). `writer`: the page's own id, so it can tell its own changes when they come back.
#[derive(Deserialize)]
struct GroupVisualsBody {
    base: u64,
    settings: serde_json::Map<String, serde_json::Value>,
    writer: String,
}

/// What `PUT /api/groups/{group}/visuals` answers (SCENARIOS-S3 T2: generated for the page): the version the save made.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct VisualsSaved {
    version: u64,
}

async fn put_group_visuals(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(group): Path<String>, Json(b): Json<GroupVisualsBody>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    use cratarr_playing::app::visuals::Refused;
    if !own_group(&app, &group, acting) {
        return refused(StatusCode::NOT_FOUND, format!("No player or group is called {group}."));
    }
    match app.visuals.put(&group, b.base, b.settings, &b.writer) {
        Ok(version) => Json(VisualsSaved { version }).into_response(),
        Err(Refused::Exists) => refused(StatusCode::CONFLICT, "That group has its visuals already."),
        Err(Refused::TooLarge) => refused(StatusCode::PAYLOAD_TOO_LARGE, "Those settings are too large to share."),
    }
}

/// Whose snapshots Cratarr's own calls keep: the first administrator's (as its other calls act on).
fn snapshot_keeper(ctx: &Ctx) -> Result<(Arc<cratarr_served::serve::Serve>, AccountId), Response> {
    let Some(served) = ctx.served.clone() else { return Err(refused(StatusCode::NOT_FOUND, "Cratarr's own library is not served here.")) };
    let Some(me) = ctx.account() else { return Err(refused(StatusCode::CONFLICT, "There is no account yet: make one in Settings.")) };
    Ok((served, me))
}

fn failed(e: anyhow::Error) -> Response {
    tracing::error!("visual snapshots: {e:#}");
    refused(StatusCode::INTERNAL_SERVER_ERROR, "The snapshots could not be read or written.")
}

/// The visuals' snapshots (decision 0046, amended), the newest first.
async fn visual_snapshots(ctx: Ctx) -> Response {
    let (served, me) = match snapshot_keeper(&ctx) {
        Ok(k) => k,
        Err(r) => return r,
    };
    // The owner's snapshots are every account's library (the owner, 2026-10-22); each account's own beside them.
    match served.userdata.blocking({ let me = me.to_owned(); let owner = served.users.owner(); move |ud| ud.snapshots(&me, owner.as_deref()) }).await {
        Ok(all) => Json(all).into_response(),
        Err(e) => failed(e),
    }
}

/// The longest snapshot name kept.
const SNAPSHOT_NAME: usize = 200;

fn snapshot_name(name: &str) -> Result<String, Response> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > SNAPSHOT_NAME {
        return Err(refused(StatusCode::BAD_REQUEST, format!("A snapshot's name is 1 to {SNAPSHOT_NAME} characters.")));
    }
    Ok(name.to_string())
}

#[derive(Deserialize)]
struct NewSnapshot {
    name: String,
    /// Opaque here: whatever the page keeps (with its own version, `v`).
    settings: serde_json::Value,
    /// A small picture of it, a data URL (`snapshot_picture`).
    #[serde(default)]
    picture: Option<String>,
}

/// The largest picture a snapshot keeps (its data URL's length).
const SNAPSHOT_PICTURE: usize = 48 * 1024;

/// A snapshot's picture as sent: a JPEG or PNG data URL, small.
fn snapshot_picture(picture: Option<&str>) -> Result<Option<&str>, Response> {
    let Some(p) = picture else { return Ok(None) };
    if !(p.starts_with("data:image/jpeg;base64,") || p.starts_with("data:image/png;base64,")) {
        return Err(refused(StatusCode::BAD_REQUEST, "A snapshot's picture is a JPEG or PNG data URL."));
    }
    if p.len() > SNAPSHOT_PICTURE {
        return Err(refused(StatusCode::PAYLOAD_TOO_LARGE, "That picture is too large to keep."));
    }
    Ok(Some(p))
}

async fn add_visual_snapshot(ctx: Ctx, Json(b): Json<NewSnapshot>) -> Response {
    let (served, me) = match snapshot_keeper(&ctx) {
        Ok(k) => k,
        Err(r) => return r,
    };
    let name = match snapshot_name(&b.name) {
        Ok(n) => n,
        Err(r) => return r,
    };
    if b.settings.to_string().len() > cratarr_playing::app::visuals::MOST_BYTES {
        return refused(StatusCode::PAYLOAD_TOO_LARGE, "That snapshot is too large to keep.");
    }
    let picture = match snapshot_picture(b.picture.as_deref()) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match served.userdata.blocking({ let me = me.to_owned(); let name = name.to_owned(); let settings = b.settings.to_owned(); let picture = picture.map(str::to_owned); move |ud| ud.add_snapshot(&me, &name, &settings, picture.as_deref()) }).await {
        Ok(snapshot) => Json(snapshot).into_response(),
        Err(e) => failed(e),
    }
}

/// A snapshot renamed, given a picture, or saved over with the settings now (any of them).
#[derive(Deserialize)]
struct SnapshotChange {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    picture: Option<String>,
    /// Opaque here, as when it was saved.
    #[serde(default)]
    settings: Option<serde_json::Value>,
}

async fn rename_visual_snapshot(ctx: Ctx, Path(id): Path<String>, Json(b): Json<SnapshotChange>) -> Response {
    let (served, me) = match snapshot_keeper(&ctx) {
        Ok(k) => k,
        Err(r) => return r,
    };
    let name = match b.name.as_deref().map(snapshot_name).transpose() {
        Ok(n) => n,
        Err(r) => return r,
    };
    let picture = match snapshot_picture(b.picture.as_deref()) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if b.settings.as_ref().is_some_and(|s| s.to_string().len() > cratarr_playing::app::visuals::MOST_BYTES) {
        return refused(StatusCode::PAYLOAD_TOO_LARGE, "That snapshot is too large to keep.");
    }
    match served.userdata.blocking({ let me = me.to_owned(); let id = id.to_owned(); let name = name.clone(); let picture = picture.map(|p| p.to_owned()); let settings = b.settings.clone(); move |ud| ud.change_snapshot(&me, &id, name.as_deref(), picture.as_deref(), settings.as_ref()) }).await {
        Ok(Some(snapshot)) => Json(snapshot).into_response(),
        Ok(None) => refused(StatusCode::NOT_FOUND, "There is no such snapshot."),
        Err(e) => failed(e),
    }
}

/// The owner's pairwise ratings of the visuals' behaviours (the governor's calibration), the oldest first.
async fn visual_ratings(ctx: Ctx) -> Response {
    let (served, me) = match snapshot_keeper(&ctx) {
        Ok(k) => k,
        Err(r) => return r,
    };
    match served.userdata.blocking({ let me = me.to_owned(); move |ud| ud.ratings(&me) }).await {
        Ok(all) => Json(all).into_response(),
        Err(e) => failed(e),
    }
}

/// `a` and `b`: what was shown (their recipes, opaque here); `choice`: "a", "b", "same" or "neither".
#[derive(Deserialize)]
struct NewRating {
    a: serde_json::Value,
    b: serde_json::Value,
    choice: String,
    #[serde(default)]
    track: Option<String>,
    #[serde(default)]
    context: serde_json::Value,
}

/// The most a rating may hold, as JSON (bytes).
const RATING_BYTES: usize = 32 * 1024;

async fn add_visual_rating(ctx: Ctx, Json(b): Json<NewRating>) -> Response {
    let (served, me) = match snapshot_keeper(&ctx) {
        Ok(k) => k,
        Err(r) => return r,
    };
    if !["a", "b", "same", "neither"].contains(&b.choice.as_str()) {
        return refused(StatusCode::BAD_REQUEST, "A rating's choice is a, b, same or neither.");
    }
    if b.a.to_string().len() + b.b.to_string().len() + b.context.to_string().len() > RATING_BYTES {
        return refused(StatusCode::PAYLOAD_TOO_LARGE, "That rating is too large to keep.");
    }
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    let rating = cratarr_store::userdata::Rating { at, a: b.a, b: b.b, choice: b.choice, track: b.track, context: b.context };
    match served.userdata.blocking({ let me = me.to_owned(); let rating = rating.to_owned(); move |ud| ud.add_rating(&me, &rating) }).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => failed(e),
    }
}

/// What the visuals learned from the owner's thumbs (decision 0048), kept as it is since decision 0057 dropped the
/// learning (read only, for whenever it returns); 404 while nothing is.
async fn visual_limits(ctx: Ctx) -> Response {
    let (served, me) = match snapshot_keeper(&ctx) {
        Ok(k) => k,
        Err(r) => return r,
    };
    match served.userdata.blocking({ let me = me.to_owned(); move |ud| ud.learned(&me) }).await {
        Ok(Some(l)) => Json(l).into_response(),
        Ok(None) => refused(StatusCode::NOT_FOUND, "Nothing learned yet."),
        Err(e) => failed(e),
    }
}

async fn delete_visual_snapshot(ctx: Ctx, Path(id): Path<String>) -> Response {
    let (served, me) = match snapshot_keeper(&ctx) {
        Ok(k) => k,
        Err(r) => return r,
    };
    match served.userdata.blocking({ let me = me.to_owned(); let id = id.to_owned(); move |ud| ud.delete_snapshot(&me, &id) }).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => refused(StatusCode::NOT_FOUND, "There is no such snapshot."),
        Err(e) => failed(e),
    }
}

/// What to export (decision 0007): playlists by name, with their tracks or not, in one folder or the library's, as they
/// are or combined into one of this name.
#[derive(Deserialize, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export, rename = "ExportChoice"))]
pub(crate) struct ExportRequest {
    pub(crate) playlists: Vec<String>,
    #[serde(default)]
    pub(crate) tracks: bool,
    #[serde(default)]
    pub(crate) flat: bool,
    #[serde(default)]
    pub(crate) combine: Option<String>,
}

impl ExportRequest {
    /// From the download's address: `playlist` repeated, `tracks=1`, `flat=1`, `combine=…`.
    pub(crate) fn from_query(q: &str) -> Self {
        let mut r = ExportRequest::default();
        for pair in q.split('&').filter(|p| !p.is_empty()) {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let v = form_decode(v);
            match k {
                "playlist" => r.playlists.push(v),
                "tracks" => r.tracks = v == "1",
                "flat" => r.flat = v == "1",
                "combine" => r.combine = Some(v),
                _ => {}
            }
        }
        r
    }

    pub(crate) fn options(&self) -> Result<cratarr_base::export::Options, ApiError> {
        if self.playlists.is_empty() {
            return Err(ToggleError::Refused("Choose at least one playlist.".into()).into());
        }
        let arrange = if self.tracks && self.flat { cratarr_base::export::Arrange::Flat } else { cratarr_base::export::Arrange::Library };
        Ok(cratarr_base::export::Options { tracks: self.tracks, arrange, combine: combined(self.combine.as_deref())?, ..Default::default() })
    }
}

/// The combined playlist's name, trimmed; an empty one is no name.
fn combined(c: Option<&str>) -> Result<Option<String>, ApiError> {
    match c.map(str::trim) {
        Some("") => Err(ToggleError::BadName.into()),
        c => Ok(c.map(str::to_string)),
    }
}

/// An export (decision 0058, one step for every object): what (playlists by name, or a list of tracks by their
/// servers' ids with a name), its format and its layout. For playlists, with their tracks or only the playlist files,
/// and as they are or combined into one; for tracks, with a playlist file of them or not.
#[derive(Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export, rename = "ExportRequest"))]
struct Export {
    what: ExportWhat,
    #[serde(default)]
    format: ExportFormat,
    /// Opus's, kb/s: 96, 128, 160 (the default) or 256.
    #[serde(default)]
    bitrate: Option<u32>,
    #[serde(default)]
    layout: ExportLayout,
    #[serde(default = "yes")]
    tracks: bool,
    #[serde(default)]
    combine: Option<String>,
    #[serde(default)]
    m3u: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "lowercase")]
enum ExportWhat {
    Playlists { names: Vec<String> },
    Tracks { name: String, tracks: Vec<ExportTrack> },
    /// A crate's tracks as Sync keeps them (SCENARIOS-DC1b CT2): its own rows, then the switch (`without`), every one, the server's
    /// one list.
    Crate {
        id: String,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        source: Option<String>,
        #[serde(default)]
        without: Vec<String>,
    },
}

#[derive(Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
struct ExportTrack {
    source: String,
    id: String,
}

#[derive(Deserialize, Clone, Copy, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
enum ExportFormat {
    #[default]
    Original,
    FlacCd,
    Opus,
    #[serde(rename = "mp3-320")]
    Mp3Cbr320,
    #[serde(rename = "mp3-v0")]
    Mp3V0,
}

#[derive(Deserialize, Clone, Copy, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
enum ExportLayout {
    Flat,
    #[default]
    Folders,
}

impl Export {
    fn options(&self) -> Result<cratarr_base::export::Options, ApiError> {
        use cratarr_base::{export::Arrange, export::Format, export::Options, export::OPUS_RATES};
        let format = match self.format {
            ExportFormat::Original => Format::Original,
            ExportFormat::FlacCd => Format::FlacCd,
            ExportFormat::Opus => match self.bitrate.unwrap_or(160) {
                kbps if OPUS_RATES.contains(&kbps) => Format::Opus(kbps),
                _ => return Err(ToggleError::Refused("Choose 96, 128, 160 or 256 kbps.".into()).into()),
            },
            ExportFormat::Mp3Cbr320 => Format::Mp3Cbr320,
            ExportFormat::Mp3V0 => Format::Mp3V0,
        };
        let arrange = match self.layout {
            ExportLayout::Flat => Arrange::Flat,
            ExportLayout::Folders => Arrange::Folders,
        };
        Ok(match &self.what {
            ExportWhat::Playlists { names } => {
                if names.is_empty() {
                    return Err(ToggleError::Refused("Choose at least one playlist.".into()).into());
                }
                Options { tracks: self.tracks, arrange, combine: combined(self.combine.as_deref())?, format, lists: true }
            }
            ExportWhat::Tracks { tracks, .. } => {
                if tracks.is_empty() {
                    return Err(ToggleError::Refused("There are no tracks to export.".into()).into());
                }
                Options { tracks: true, arrange, combine: None, format, lists: self.m3u }
            }
            // A crate's tracks, as a list of tracks is (its emptiness said by the plan: "That crate is empty.").
            ExportWhat::Crate { .. } => Options { tracks: true, arrange, combine: None, format, lists: self.m3u },
        })
    }

    async fn plan(&self, app: &App, who: &Listener, acting: &cratarr_core::serve::who::Acting) -> Result<cratarr_base::export::Plan, ApiError> {
        Ok(match &self.what {
            ExportWhat::Playlists { names } => app.playlists.export_plan(names, who, acting).await?,
            ExportWhat::Tracks { name, tracks } => {
                let name = if name.trim().is_empty() { "Tracks" } else { name.trim() };
                app.playlists.export_tracks(name, tracks.iter().map(|t| (t.source.clone(), t.id.clone())).collect(), who).await?
            }
            ExportWhat::Crate { id, source, without } => {
                let name = app.crates.crate_def(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), acting).await?.name;
                let source = source.as_deref().unwrap_or(cratarr_base::source::cratarr::KIND.id);
                let (_, tracks) = cratarr_app::app::kept::crate_tracks(app, id, source, without, acting).await.map_err(ToggleError::Refused)?;
                app.playlists.export_tracks(&name, tracks.into_iter().map(|t| (t.source, t.id)).collect(), who).await?
            }
        })
    }
}

/// The preview's body: an export of decision 0058, or the Export tab's playlists (decision 0007).
#[derive(Deserialize)]
#[serde(untagged)]
enum PreviewOf {
    Export(Export),
    Playlists(ExportRequest),
}

/// The exports prepared for a download, by token.
static EXPORTS: std::sync::LazyLock<std::sync::Mutex<cratarr_base::export::Tokens<Export>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(cratarr_base::export::Tokens::new()));

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// What `POST /api/export` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct PrepareExportAnswer {
    token: String,
    name: String,
}

/// An export made ready for its download (decision 0058): checked, then kept for a few minutes under a token; the
/// download is `GET /api/export/{token}`, a plain link, so the browser shows its progress. The answer names the
/// download (`name`): the zip's, or the one file's own when the export is a single file (`export::download`; a lone
/// track's header is read for it, to know whether it converts).
async fn export_prepare(ctx: Ctx, Json(e): Json<Export>) -> Result<Json<PrepareExportAnswer>, ApiError> {
    may_keep(&ctx, &ctx.acting)?;
    let app = ctx.app.clone();
    let o = e.options()?;
    let plan = e.plan(&app, &ctx.listener(), &ctx.acting).await?;
    let name = cratarr_core::run::spawn_blocking(move || cratarr_base::export::download(&plan, &o, |t| cratarr_base::export::kind_of(&t.path)).name().to_string())
        .await
        .map_err(|e| ToggleError::Upstream(anyhow::anyhow!("{e}")))?;
    let token = cratarr_base::export::new_token();
    let answer = PrepareExportAnswer { token: token.clone(), name };
    EXPORTS.lock().unwrap_or_else(|p| p.into_inner()).put(token, unix_now(), e);
    Ok(Json(answer))
}

/// A prepared export's download; 404 once its token has expired.
async fn export_token(ctx: Ctx, Path(token): Path<String>) -> Result<Response, ApiError> {
    may_keep(&ctx, &ctx.acting)?;
    let app = ctx.app.clone();
    let Some(e) = EXPORTS.lock().unwrap_or_else(|p| p.into_inner()).get(&token, unix_now()) else {
        return Ok(refused(StatusCode::NOT_FOUND, "That export has expired. Start it again."));
    };
    let o = e.options()?;
    let plan = e.plan(&app, &ctx.listener(), &ctx.acting).await?;
    export_response(&app, plan, o).await
}

/// An export's size before starting: its tracks, the missing ones left out, and with tracks its bytes (about, for a
/// format that converts: `estimate`).
async fn export_preview(ctx: Ctx, Json(body): Json<PreviewOf>) -> Result<Json<cratarr_base::export::Preview>, ApiError> {
    may_keep(&ctx, &ctx.acting)?;
    let (app, who) = (ctx.app.clone(), ctx.listener());
    let (plan, o) = match body {
        PreviewOf::Export(e) => {
            let o = e.options()?;
            (e.plan(&app, &who, &ctx.acting).await?, o)
        }
        PreviewOf::Playlists(r) => {
            let o = r.options()?;
            (app.playlists.export_plan(&r.playlists, &who, &ctx.acting).await?, o)
        }
    };
    Ok(Json(cratarr_base::export::preview(&plan, &o)))
}

/// The Export tab's download (decision 0007), its playlists and options in the address.
async fn export_download(ctx: Ctx, axum::extract::RawQuery(q): axum::extract::RawQuery) -> Result<Response, ApiError> {
    may_keep(&ctx, &ctx.acting)?;
    let app = ctx.app.clone();
    let r = ExportRequest::from_query(q.as_deref().unwrap_or(""));
    let o = r.options()?;
    let plan = app.playlists.export_plan(&r.playlists, &ctx.listener(), &ctx.acting).await?;
    export_response(&app, plan, o).await
}

/// The export itself, as a download (decision 0058: several files are a zip, one file is that file; `export::download`
/// decides): two files or more as one streamed `.zip`, its length told when every file goes as it is; one alone as
/// itself, under its own name and type: a playlist file or the report from memory, a track as it is or converted first
/// (made in the work folder, then sent with its length and removed). A lone track that cannot be converted is refused:
/// its name already says the format asked for, and a file alone has no report to say why it went as it was.
async fn export_response(app: &App, plan: cratarr_base::export::Plan, o: cratarr_base::export::Options) -> Result<Response, ApiError> {
    use cratarr_base::export::Download;
    let joined = |e: tokio::task::JoinError| ToggleError::Upstream(anyhow::anyhow!("{e}"));
    let (plan, o, download) = cratarr_core::run::spawn_blocking(move || {
        let d = cratarr_base::export::download(&plan, &o, |t| cratarr_base::export::kind_of(&t.path));
        (plan, o, d)
    })
    .await
    .map_err(joined)?;
    let work = app.playlists.export_work();
    Ok(match download {
        Download::Zip { name } => {
            let (len, rx) = cratarr_base::export::stream(plan, o, work, unix_now());
            (download_headers(&name, len), axum::body::Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(rx))).into_response()
        }
        Download::Text { name, body } => (download_headers(&name, Some(body.len() as u64)), body).into_response(),
        Download::Track { at, how, name } => {
            let (t, rt) = (plan.tracks[at].clone(), tokio::runtime::Handle::current());
            match cratarr_core::run::spawn_blocking(move || cratarr_base::export::send_track(&t, how, &work, &rt)).await.map_err(joined)? {
                Ok((len, rx)) => {
                    (download_headers(&name, Some(len)), axum::body::Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(rx))).into_response()
                }
                Err(e) => {
                    tracing::warn!("Export: {name}: {e:#}");
                    refused(StatusCode::INTERNAL_SERVER_ERROR, not_sent(how))
                }
            }
        }
    })
}

/// Why a lone track was not sent: it could not be converted to the format asked for, or (as it is) not read.
fn not_sent(how: cratarr_base::export::Treatment) -> &'static str {
    use cratarr_base::export::Treatment;
    match how {
        Treatment::AsIs => "That track's file could not be read.",
        Treatment::CdFlac => "That track could not be converted to CD quality.",
        Treatment::Opus(_) => "That track could not be converted to Opus.",
        Treatment::Mp3(_) => "That track could not be converted to MP3.",
    }
}

/// An export download's headers: its name (the zip's, or the one file's own), its type by that name's extension, and
/// its length when it is known.
fn download_headers(name: &str, len: Option<u64>) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if let Ok(v) = HeaderValue::from_str(&attachment(name)) {
        headers.insert(header::CONTENT_DISPOSITION, v);
    }
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(cratarr_base::export::content_type(name)));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some(len) = len {
        headers.insert(header::CONTENT_LENGTH, HeaderValue::from(len));
    }
    headers
}

/// `Content-Disposition` for a download: an ASCII name for old clients and the UTF-8 one (RFC 6266).
fn attachment(name: &str) -> String {
    let ascii: String = name.chars().map(|c| if c.is_ascii_graphic() && c != '"' && c != '\\' || c == ' ' { c } else { '_' }).collect();
    let utf8: String = name
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect();
    format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{utf8}")
}

#[derive(Deserialize)]
struct FitsAsked {
    ids: Vec<String>,
}

/// How well these tracks fit the account's taste (decision 0094: Best match on every list the page orders itself):
/// `{id: fit}` for those whose fit is known, the higher the better.
async fn taste_fits(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Json(b): Json<FitsAsked>) -> Result<Json<std::collections::HashMap<String, f64>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.crates.fits_of(&b.ids, acting).await?))
}

/// The labels the account put out everywhere (LBL.7), the newest first: `[{label, name, at}]`, each by its title now (its number where
/// a namesake shows), beside its artists.
async fn excluded_labels(ctx: Ctx) -> Result<Json<Vec<cratarr_app::app::core::labels::LabelOuted>>, ApiError> {
    let serve = ctx.serve()?;
    let account = ctx.account().filter(|a| !a.as_str().is_empty()).ok_or_else(|| ToggleError::Forbidden(cratarr_domain::label::said::OUT.into()))?;
    let list = cratarr_core::run::spawn_blocking(move || cratarr_app::app::core::labels::label_out_list(&serve, &account))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(list))
}

/// A label out everywhere (LBL.7), a command on the one path: every record tied to it, by any of its labels, left out of the account's
/// every automatic pick; by its id alone (`la-<n>`; a name or a Listed label's reference refused). `{ result: {label, name, at}, undo,
/// rev }`, no `undo` when it was out already.
async fn exclude_label(ctx: Ctx, headers: HeaderMap, Path(label): Path<String>) -> Result<Json<Answer<cratarr_app::app::core::labels::LabelOuted>>, ApiError> {
    let serve = ctx.serve()?;
    let out = cratarr_app::app::core::labels::LabelOut { serve: serve.clone(), label, out: true };
    Ok(Json(ctx.app.commands.run(&cratarr_base::app::requests_base::viewer(&serve, &ctx.acting), idempotency_key(&headers), &out).await?))
}

/// A label taken back off the account's everywhere list (LBL.8 (b)), a command on the one path with its own Undo. `{ result: {label},
/// undo, rev }`, no `undo` when it was not on it.
async fn include_label(ctx: Ctx, headers: HeaderMap, Path(label): Path<String>) -> Result<Json<Answer<cratarr_app::app::core::labels::LabelOuted>>, ApiError> {
    let serve = ctx.serve()?;
    let out = cratarr_app::app::core::labels::LabelOut { serve: serve.clone(), label, out: false };
    Ok(Json(ctx.app.commands.run(&cratarr_base::app::requests_base::viewer(&serve, &ctx.acting), idempotency_key(&headers), &out).await?))
}

/// The artists the account excluded everywhere (decision 0083), the newest first: `[{key, name, at}]`.
async fn excluded_artists(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>) -> Result<Json<Vec<cratarr_store::userdata::ExcludedArtist>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.crates.excluded_artist_list(acting).await?))
}

/// Exclude everywhere (decision 0083), a command on the one path (GF): the artist left out of every automatic pick of the
/// account's, by any credit. Kept by artist (NAMES.17): the path's key an artist's id (a page's or a chip's), else the artist the name
/// opens (the path's read as the name without one); a name no artist here has, by its key (`out::entry_of`). `{ result: {key, name,
/// at}, undo, rev }`, no `undo` when listed already.
async fn exclude_artist(ctx: Ctx, headers: HeaderMap, Path(key): Path<String>, Json(b): Json<ArtistNamed>) -> Result<Json<Answer<Outed>>, ApiError> {
    let name = b.name.filter(|n| !n.trim().is_empty()).unwrap_or_default();
    let serve = ctx.serve()?;
    let out = cratarr_crates::app::crates::out::Out::on(serve.clone(), &key, &name);
    Ok(Json(ctx.app.commands.run(&cratarr_base::app::requests_base::viewer(&serve, &ctx.acting), idempotency_key(&headers), &out).await?))
}

/// An artist taken back off the account's everywhere list, a command on the one path (GF): picked again. `{ result: {key},
/// undo, rev }`, no `undo` when they were not on it.
async fn include_artist(ctx: Ctx, headers: HeaderMap, Path(key): Path<String>) -> Result<Json<Answer<Outed>>, ApiError> {
    let serve = ctx.serve()?;
    let out = cratarr_crates::app::crates::out::Out::off(serve.clone(), &key);
    Ok(Json(ctx.app.commands.run(&cratarr_base::app::requests_base::viewer(&serve, &ctx.acting), idempotency_key(&headers), &out).await?))
}

#[derive(Deserialize)]
struct Listening {
    player: String,
}

/// A group's sound as one long WAV, for a player without Snapcast's player (a Kodi, decision 0037 amended).
async fn group_listen(ctx: Ctx, Path(leader): Path<String>, Query(q): Query<Listening>) -> Response {
    let app = ctx.app.clone();
    let Some(snap) = ctx.snapcast() else {
        return refused(StatusCode::NOT_FOUND, "Sync play is not served here.");
    };
    if !app.play_on.hears(&leader, &q.player, &ctx.acting) {
        return refused(StatusCode::NOT_FOUND, "No such group.");
    }
    let delay = u32::from(app.play_on.delay_of(&q.player));
    let body = axum::body::Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(snap.listen(&leader, &q.player, delay)));
    ([(header::CONTENT_TYPE, HeaderValue::from_static("audio/wav")), (header::CACHE_CONTROL, HeaderValue::from_static("no-store"))], body).into_response()
}

/// A group's sound as stamped records, for a page in a browser to play each at its moment (decision 0037, amended
/// 2026-10-23; `Snapcast::frames`).
async fn group_frames(ctx: Ctx, Path(leader): Path<String>, Query(q): Query<Listening>) -> Response {
    let app = ctx.app.clone();
    let Some(snap) = ctx.snapcast() else {
        return refused(StatusCode::NOT_FOUND, "Sync play is not served here.");
    };
    if !app.play_on.hears(&leader, &q.player, &ctx.acting) {
        return refused(StatusCode::NOT_FOUND, "No such group.");
    }
    let delay = u32::from(app.play_on.delay_of(&q.player));
    let body = axum::body::Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(snap.frames(&leader, &q.player, delay)));
    ([(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream")), (header::CACHE_CONTROL, HeaderValue::from_static("no-store"))], body).into_response()
}

/// Every domain's findings (decision 0063): the Health page's, and Home's System status's most critical and most recent.
async fn health_report(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>) -> Json<cratarr_health::app::health::Report> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Json(app.health_report(acting).await)
}

/// `GET /api/health/issues/{key}?offset&limit&q` (HS01 RI.3, T-HS01-6): the finding `key`'s subjects from `offset`, at most `limit`
/// (100 by default, 500 at most), those whose title or line holds `q`. A key the report holds no finding of now is a 404.
#[derive(Debug, Deserialize)]
struct IssueQuery {
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
    q: Option<String>,
}

async fn health_issue(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(key): Path<String>, Query(q): Query<IssueQuery>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    match app.health_issue(&key, q.offset, limit, q.q.as_deref(), acting).await {
        Some(page) => Json(page).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

pub(crate) async fn status(State(app): State<Arc<App>>) -> Json<StatusView> {
    Json(app.status().await)
}

/// What this install can do (0.11, decision 0085), asked once a page load: the code's features and what is set up and
/// switched on, names only (`app::capabilities`).
async fn capabilities(ctx: Ctx) -> Result<Json<cratarr_app::app::capabilities::Capabilities>, ApiError> {
    Ok(Json(cratarr_app::app::capabilities::read(&ctx.app, ctx.served.clone()).await.map_err(ToggleError::from)?))
}

#[derive(Deserialize)]
struct NamingQuery {
    template: Option<String>,
}

/// A naming template measured against Music: the one typed (`?template=`), else the one in use.
async fn naming(State(app): State<Arc<App>>, Query(q): Query<NamingQuery>) -> Result<Json<cratarr_base::app::settings::NamingView>, ApiError> {
    Ok(Json(app.settings.naming(q.template.as_deref()).await?))
}

/// About Cratarr, for everyone: its version, when this run started (epoch s), its licence (SPDX) and where its source is.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct AboutAnswer {
    pub version: &'static str,
    pub started: i64,
    pub licence: &'static str,
    pub source: &'static str,
}

/// The version and when this run started, for everyone (About).
async fn about(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>) -> Result<Json<AboutAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let v = app.settings.view(acting).await.map_err(ToggleError::from)?;
    // Its licence and where its source is (the AGPL offers the source to whoever uses it over the network, 0029).
    Ok(Json(AboutAnswer { version: v.version, started: v.started, licence: env!("CARGO_PKG_LICENSE"), source: env!("CARGO_PKG_REPOSITORY") }))
}

async fn get_settings(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>) -> Result<Json<SettingsView>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.settings.view(acting).await.map_err(ToggleError::from)?))
}

#[derive(Deserialize)]
struct SaveBody {
    sources: Vec<SourceConfig>,
    /// Omitted: keep the saved ones.
    #[serde(default)]
    tag_rules: Option<cratarr_domain::list_values::Rules>,
    /// Omitted: keep the saved one; a blank address removes it.
    #[serde(default)]
    lidarr: Option<cratarr_store::settings::LidarrConfig>,
    /// Omitted: keep the saved number.
    #[serde(default)]
    trash_days: Option<u32>,
    /// Omitted: keep the saved template; blank: the one the library follows.
    #[serde(default)]
    naming: Option<String>,
}

async fn save_settings(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Json(b): Json<SaveBody>) -> Result<Json<SettingsView>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.settings.save(b.sources, b.tag_rules, b.lidarr, b.trash_days, b.naming, acting).await?))
}

/// What `GET /api/activity` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): every job.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct ActivityAnswer {
    jobs: Vec<cratarr_runner::jobs::Row>,
}

/// Health › Activity (RN item 6, R8: administrators', as Health is): every job that runs or waits, from the runner alone, each with
/// what it does now, how far, what it waits for and whose; its patches follow on the live channel (`activity`), none by a poll.
async fn activity() -> Result<Json<ActivityAnswer>, ApiError> {
    let jobs = cratarr_core::run::spawn_blocking(|| cratarr_runner::runner().rows()).await.map_err(|e| ToggleError::Upstream(anyhow::anyhow!("{e}")))?;
    Ok(Json(ActivityAnswer { jobs }))
}

/// The asking account and Cratarr's own library, for Discover (decision 0069).
/// The signed-in account's library and name, for its preferences. With sign-in off and no account at all, the install's
/// one user, kept as "" (the page's own key there), so the page needs no case of its own.
fn preferrer(ctx: &Ctx) -> Result<(Arc<cratarr_served::serve::Serve>, AccountId), ApiError> {
    let serve = ctx.serve()?;
    let account = match ctx.account() {
        Some(a) => a,
        None if !serve.sign_in_required() => AccountId::from_raw("") /* I2: '' = the first administrator */,
        None => return Err(ToggleError::Refused("Sign in first: preferences are an account's own.".into()).into()),
    };
    Ok((serve, account))
}

/// The person's preferences on their account (decision 0101 point 14): `{values: {<key>: {value, changed}}}`, the keys
/// it holds.
async fn my_preferences(ctx: Ctx) -> Result<Json<cratarr_store::userdata::preferences::PreferencesView>, ApiError> {
    let (serve, account) = preferrer(&ctx)?;
    let values = cratarr_core::run::spawn_blocking(move || serve.userdata.preferences(&account))
        .await
        .map_err(|e| ToggleError::from(anyhow::anyhow!("{e}")))?
        .map_err(ToggleError::from)?;
    Ok(Json(cratarr_store::userdata::preferences::PreferencesView { values }))
}

/// A preference as a device changed it: its whole value and when (epoch ms, the device's clock).
#[derive(Deserialize)]
struct PreferenceBody {
    value: serde_json::Value,
    changed: i64,
}

/// A preference changed on a device: kept when that change is later than the kept one (the latest wins, the whole
/// value). Answers what is kept afterwards, `{value, changed}`; an unknown key or a value of the wrong shape: 400.
async fn set_my_preference(ctx: Ctx, Path(key): Path<String>, Json(b): Json<PreferenceBody>) -> Result<Json<cratarr_store::userdata::preferences::Preference>, ApiError> {
    if let Some(why) = cratarr_store::userdata::preferences::refusal(&key, &b.value) {
        return Err(ToggleError::BadSettings(why).into());
    }
    let (serve, account) = preferrer(&ctx)?;
    // The libraries switched off, each checked (CU17, LI9): an unknown one the PUT adds refuses it whole.
    if key == cratarr_store::userdata::preferences::HIDDEN_LIBRARIES {
        let sent: Vec<String> = b.value.as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
        let library = ctx.app.library.clone();
        let kept = cratarr_core::run::spawn_blocking(move || library.set_hidden_libraries(account.as_str(), &sent, b.changed))
            .await
            .map_err(|e| ToggleError::from(anyhow::anyhow!("{e}")))??;
        return Ok(Json(kept));
    }
    let kept = cratarr_core::run::spawn_blocking(move || serve.userdata.set_preference(&account, &key, &b.value, b.changed))
        .await
        .map_err(|e| ToggleError::from(anyhow::anyhow!("{e}")))?
        .map_err(ToggleError::from)?;
    Ok(Json(kept))
}

/// The running release's What's New page, bundled (RELEASING.md step 1): its minor's. A test holds it to the running version's minor,
/// so a release of a new minor bundles its own page.
const WHATS_NEW: &str = include_str!("../../../../../docs/whats-new-0.19.md");

/// What's New (UC02, UC-Q2 (a), UC-Q3 (a)): the running release's notes, unread until this account has marked this version seen.
async fn whats_new(ctx: Ctx) -> Result<Json<cratarr_domain::whats_new::WhatsNew>, ApiError> {
    let (serve, account) = preferrer(&ctx)?;
    let kept = cratarr_core::run::spawn_blocking(move || serve.userdata.preferences(&account))
        .await
        .map_err(|e| ToggleError::from(anyhow::anyhow!("{e}")))?
        .map_err(ToggleError::from)?;
    let seen = kept.get(cratarr_store::userdata::preferences::WHATS_NEW_SEEN).and_then(|p| p.value.as_str().map(str::to_string));
    Ok(Json(cratarr_domain::whats_new::answer(env!("CARGO_PKG_VERSION"), WHATS_NEW, seen.as_deref())))
}

/// The version an account marks seen when it opens What's New: the newest shown.
#[derive(Deserialize)]
struct WhatsNewSeen {
    version: String,
}

/// What `POST /api/whats-new/seen` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct WhatsNewSeenAnswer {
    seen: String,
}

/// What's New opened (UC03): `version` kept as what this account last saw, the latest change winning as any preference's.
async fn whats_new_seen(ctx: Ctx, Json(b): Json<WhatsNewSeen>) -> Result<Json<WhatsNewSeenAnswer>, ApiError> {
    let version = b.version.trim().to_string();
    if version.is_empty() || version.len() > 64 {
        return Err(ToggleError::BadSettings("A version is what was seen".into()).into());
    }
    let (serve, account) = preferrer(&ctx)?;
    let value = json!(version);
    // Changed now: set_preference takes a change dated ahead of its clock as now.
    cratarr_core::run::spawn_blocking(move || serve.userdata.set_preference(&account, cratarr_store::userdata::preferences::WHATS_NEW_SEEN, &value, i64::MAX))
        .await
        .map_err(|e| ToggleError::from(anyhow::anyhow!("{e}")))?
        .map_err(ToggleError::from)?;
    Ok(Json(WhatsNewSeenAnswer { seen: version }))
}

#[derive(Deserialize)]
struct PreviewBody {
    source: SourceConfig,
}

#[derive(Deserialize)]
struct LastfmKey {
    /// A new key (empty: taken away); absent: kept.
    #[serde(default)]
    key: Option<String>,
    /// Switched on or off (0.9.6), the key kept.
    #[serde(default)]
    enabled: Option<bool>,
}

/// What `GET /api/settings/lastfm` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct LastfmServerKeyAnswer {
    set: bool,
    saved: bool,
    enabled: bool,
}

/// The server's own Last.fm key (Discover's artists like each account's own most played, decision 0069 amended):
/// whether one is in use, and whether it was saved here (else `LASTFM_API_KEY` gives it). The key is never sent.
async fn get_lastfm_key(ctx: Ctx) -> Result<Json<LastfmServerKeyAnswer>, ApiError> {
    let serve = ctx.serve()?;
    let ud = serve.userdata.clone();
    let (saved, used) = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<(bool, bool)> {
        let saved = ud.import_choice(cratarr_records::app::discover::SERVER_LASTFM)?.is_some_and(|k| !k.trim().is_empty());
        Ok((saved, cratarr_records::app::discover::server_lastfm_key(&ud)?.is_some()))
    })
    .await
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(LastfmServerKeyAnswer { set: used, saved, enabled: cratarr_store::app::switches::is_on(cratarr_store::app::switches::LASTFM) }))
}

/// The server's own Last.fm key saved; an empty one takes it away.
async fn put_lastfm_key(ctx: Ctx, Json(b): Json<LastfmKey>) -> Result<Json<LastfmServerKeyAnswer>, ApiError> {
    let key = b.key.map(|k| k.trim().to_string());
    if key.as_deref().is_some_and(|k| !k.is_empty() && !cratarr_records::app::discover::lastfm_key_ok(k)) {
        return Err(ToggleError::Refused("A Last.fm API key is 32 letters and digits.".into()).into());
    }
    let serve = ctx.serve()?;
    let ud = serve.userdata.clone();
    cratarr_core::run::spawn_blocking(move || -> anyhow::Result<()> {
        if let Some(key) = key {
            ud.set_import_choice(cratarr_records::app::discover::SERVER_LASTFM, &key)?;
        }
        if let Some(on) = b.enabled {
            cratarr_store::app::switches::set_on(cratarr_store::app::switches::LASTFM, on)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    get_lastfm_key(ctx).await
}

/// Whether the server's Discogs key and secret are saved (never them), the limit a minute Discogs said last, and whether it is
/// switched on.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct DiscogsSetting {
    set: bool,
    per_minute: Option<u32>,
    enabled: bool,
}

/// Whether the server's Discogs key and secret are saved (never them), and the limit a minute Discogs said last.
async fn get_discogs_keys(ctx: Ctx) -> Result<Json<DiscogsSetting>, ApiError> {
    let serve = ctx.serve()?;
    let ud = serve.userdata.clone();
    let set = cratarr_core::run::spawn_blocking(move || cratarr_records::app::discogs::credentials(&ud))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .is_some();
    Ok(Json(DiscogsSetting { set, per_minute: cratarr_records::app::discogs::per_minute(), enabled: cratarr_store::app::switches::is_on(cratarr_store::app::switches::DISCOGS) }))
}

#[derive(Deserialize)]
struct DiscogsKeys {
    /// New ones (both empty: taken away); absent: kept.
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    secret: Option<String>,
    /// Switched on or off (0.9.6), the key and secret kept.
    #[serde(default)]
    enabled: Option<bool>,
}

/// The server's Discogs key and secret saved (0.9.5, the owner registers the app); both blank takes them away.
async fn put_discogs_keys(ctx: Ctx, Json(b): Json<DiscogsKeys>) -> Result<Json<DiscogsSetting>, ApiError> {
    let keys = match (b.key, b.secret) {
        (None, None) => None,
        (key, secret) => Some((key.unwrap_or_default().trim().to_string(), secret.unwrap_or_default().trim().to_string())),
    };
    if let Some((key, secret)) = &keys
        && !(key.is_empty() && secret.is_empty())
        && !(cratarr_records::app::discogs::valid(key) && cratarr_records::app::discogs::valid(secret))
    {
        return Err(ToggleError::Refused("A Discogs key and secret are both letters and digits.".into()).into());
    }
    let serve = ctx.serve()?;
    let ud = serve.userdata.clone();
    let enabled = b.enabled;
    cratarr_core::run::spawn_blocking(move || -> anyhow::Result<()> {
        if let Some((key, secret)) = keys {
            ud.set_import_choice(cratarr_records::app::discogs::KEY, &key)?;
            ud.set_import_choice(cratarr_records::app::discogs::SECRET, &secret)?;
        }
        if let Some(on) = enabled {
            cratarr_store::app::switches::set_on(cratarr_store::app::switches::DISCOGS, on)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    get_discogs_keys(ctx).await
}

// ---- Server settings that were the environment's only (0.9.8)

/// The proxies believed, the analysis pass, Beat this! and sync play's host, with what the environment set.
async fn get_runtime(ctx: Ctx) -> Result<Json<cratarr_app::app::runtime::View>, ApiError> {
    let serve = ctx.serve()?;
    let ud = serve.userdata.clone();
    Ok(Json(
        cratarr_core::run::spawn_blocking(move || cratarr_app::app::runtime::view(&ud))
            .await
            .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
            .map_err(|e| ToggleError::Refused(format!("{e:#}")))?,
    ))
}

/// Saved and in force at once (sync play's host for the players asking from now on).
async fn put_runtime(ctx: Ctx, Json(c): Json<cratarr_app::app::runtime::Change>) -> Result<Json<cratarr_app::app::runtime::View>, ApiError> {
    let app = ctx.app.clone();
    let serve = ctx.serve()?;
    let ud = serve.userdata.clone();
    let host_changed = c.snapcast_host.is_some();
    let r = cratarr_core::run::spawn_blocking(move || cratarr_app::app::runtime::save(&ud, &c))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(ToggleError::Refused)?;
    if host_changed {
        app.play_on.set_sync_host(r.snapcast_host.clone());
        app.play_on.set_lan_base(cratarr_app::app::runtime::lan_base(&r));
    }
    get_runtime(ctx).await
}

// ---- The disk floor (AL03)

/// The disk floor (AL03, 0084), as just read against the disks users' music lands on: the floor in GB, the lowest free space there in
/// bytes (none where it cannot be read), and whether the server is short of space.
async fn get_floor(ctx: Ctx) -> Result<Json<serde_json::Value>, ApiError> {
    let serve = ctx.serve()?;
    let space = cratarr_core::run::spawn_blocking(move || cratarr_requests::app::room::space_on(&serve, &cratarr_requests::app::room::TheDisks)).await.map_err(|e| ToggleError::Refused(format!("{e}")))?;
    let mut said = json!({ "gb": space.floor as f64 / cratarr_requests::app::room::GB as f64, "free": space.free, "short": space.short, "default": space.default });
    if space.default {
        said["why"] = json!(cratarr_requests::app::room::DEFAULT_WHY);
    }
    Ok(Json(said))
}

/// The disk floor set by an administrator: GB with decimals, kept in bytes (1 GB = 10^9), and read against the disks at once. Anything
/// but a number from 0 is refused with 400 (AL04.4, `room::gb_given`), the old floor kept.
async fn put_floor(ctx: Ctx, Json(b): Json<serde_json::Value>) -> Result<Json<serde_json::Value>, ApiError> {
    let Some(gb) = cratarr_requests::app::room::gb_given(&b) else { return Err(ToggleError::BadSettings("Give the floor in GB, from 0.".into()).into()) };
    let serve = ctx.serve()?;
    let bytes = (gb * cratarr_requests::app::room::GB as f64).round() as u64;
    cratarr_core::run::spawn_blocking(move || cratarr_requests::app::room::set_floor(&serve.userdata, bytes))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    get_floor(ctx).await
}

/// slskd as set (never its key), switched on or not, and whether it answers: its version, or why not.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct SlskdSetting {
    url: String,
    set: bool,
    folder: String,
    enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    error: Option<String>,
}

/// slskd as set (never its key) and whether it answers: its version, or why not.
async fn get_slskd(ctx: Ctx) -> Result<Json<SlskdSetting>, ApiError> {
    let serve = ctx.serve()?;
    let ud = serve.userdata.clone();
    let (url, key, folder) = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<_> {
        use cratarr_requests::{app::track_fetch::SLSKD_FOLDER, app::track_fetch::SLSKD_KEY, app::track_fetch::SLSKD_URL};
        Ok((ud.import_choice(SLSKD_URL)?.unwrap_or_default(), ud.import_choice(SLSKD_KEY)?.unwrap_or_default(), ud.import_choice(SLSKD_FOLDER)?.unwrap_or_default()))
    })
    .await
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    let enabled = cratarr_store::app::switches::is_on(cratarr_store::app::switches::SLSKD);
    let mut out = SlskdSetting { set: !key.is_empty(), url, folder, enabled, version: None, error: None };
    if enabled && !out.url.is_empty() && !key.is_empty() {
        match cratarr_fetchers::slskd::Slskd::new(&out.url, &key) {
            Ok(s) => match s.version().await {
                Ok(v) => out.version = Some(v),
                Err(e) => out.error = Some(format!("{e:#}")),
            },
            Err(e) => out.error = Some(format!("{e:#}")),
        }
        if !out.folder.is_empty() && !std::path::Path::new(&out.folder).is_dir() {
            out.error = Some(format!("{} is not a folder Cratarr can see", out.folder));
        }
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
struct SlskdChoices {
    #[serde(default)]
    url: Option<String>,
    /// A new key (empty: taken away); absent: kept.
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    folder: Option<String>,
    #[serde(default)]
    enabled: Option<bool>,
}

/// slskd's address, key and completed-downloads folder saved; switched on or off.
async fn put_slskd(ctx: Ctx, Json(b): Json<SlskdChoices>) -> Result<Json<SlskdSetting>, ApiError> {
    if let Some(url) = &b.url
        && !url.trim().is_empty()
        && !(url.trim().starts_with("http://") || url.trim().starts_with("https://"))
    {
        return Err(ToggleError::Refused("slskd's address starts with http:// or https://.".into()).into());
    }
    let serve = ctx.serve()?;
    let ud = serve.userdata.clone();
    let on = b.enabled;
    cratarr_core::run::spawn_blocking(move || -> anyhow::Result<()> {
        use cratarr_requests::{app::track_fetch::SLSKD_FOLDER, app::track_fetch::SLSKD_KEY, app::track_fetch::SLSKD_URL};
        for (k, v) in [(SLSKD_URL, b.url), (SLSKD_KEY, b.key), (SLSKD_FOLDER, b.folder)] {
            if let Some(v) = v {
                ud.set_import_choice(k, v.trim())?;
            }
        }
        if let Some(on) = b.enabled {
            cratarr_store::app::switches::set_on(cratarr_store::app::switches::SLSKD, on)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    // Switched on: Soulseek's records waiting because it was off are taken up now (TN.12).
    if on == Some(true) {
        cratarr_requests::app::soulseek::switched_on(&ctx.app.soulseek);
    }
    get_slskd(ctx).await
}

/// Whether the server's AcoustID key is saved (never it).
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct AcoustidSetting {
    set: bool,
}

/// Whether the server's AcoustID key is saved (never it).
async fn get_acoustid(ctx: Ctx) -> Result<Json<AcoustidSetting>, ApiError> {
    let serve = ctx.serve()?;
    let ud = serve.userdata.clone();
    let set = cratarr_core::run::spawn_blocking(move || cratarr_records::app::references_door::acoustid_key(&ud))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .is_some();
    Ok(Json(AcoustidSetting { set }))
}

#[derive(Deserialize)]
struct AcoustidKey {
    /// A new key (empty: taken away).
    key: String,
}

/// The server's AcoustID application key saved (the owner registers the application).
async fn put_acoustid(ctx: Ctx, Json(b): Json<AcoustidKey>) -> Result<Json<AcoustidSetting>, ApiError> {
    let key = b.key.trim().to_string();
    if !key.is_empty() && (!(4..=64).contains(&key.len()) || !key.chars().all(|c| c.is_ascii_alphanumeric())) {
        return Err(ToggleError::Refused("An AcoustID key is letters and digits.".into()).into());
    }
    let serve = ctx.serve()?;
    let ud = serve.userdata.clone();
    cratarr_core::run::spawn_blocking(move || ud.set_import_choice(cratarr_records::app::references_door::ACOUSTID_KEY, &key))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    get_acoustid(ctx).await
}

/// How MusicBrainz stands (0.9.6, Settings › Connections): when last reached, the last failure, the background pass.
async fn musicbrainz_status(State(app): State<Arc<App>>) -> Result<Json<cratarr_outside::app::musicbrainz::Status>, ApiError> {
    musicbrainz_status_of(&app).await
}

/// [`musicbrainz_status`] of `app`'s server: the route's answer, and its switch's.
async fn musicbrainz_status_of(app: &App) -> Result<Json<cratarr_outside::app::musicbrainz::Status>, ApiError> {
    let served = app.served.as_deref().map(|s| s as &dyn cratarr_store::serve::view::ServeView);
    Ok(Json(cratarr_outside::app::musicbrainz::status(served, cratarr_runner::runner().schedule_now(cratarr_records::app::originals::KIND), &app.outside()).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?))
}

/// Every outside connection Settings › Connections names, as it stands since the server started (0.9.6): when it last answered, its
/// last failure, and its state in Health's own word (HS01 HL.1's One state, T-HS01-10: `state` "not answering", "failing" or
/// "paused", none while it is fine), read from Health's own rows (`health::connection_states`), every service Health may name.
async fn connections_state(State(app): State<Arc<App>>) -> Result<Json<serde_json::Value>, ApiError> {
    connections_state_of(app.outside()).await
}

/// [`connections_state`], its turns' holds `outside`'s.
async fn connections_state_of(outside: Arc<cratarr_outside::app::outside::Outside>) -> Result<Json<serde_json::Value>, ApiError> {
    let now = cratarr_store::app::moment::now_secs();
    let states = cratarr_core::run::spawn_blocking(move || cratarr_health::app::health::connection_states(&outside, now)).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    let all: Vec<serde_json::Value> = states
        .into_iter()
        .map(|(name, state)| {
            let s = cratarr_store::app::reach::state(name);
            json!({
                "name": name,
                "label": cratarr_store::app::reach::label(name),
                "last_ok": Some(s.last_ok).filter(|t| *t > 0),
                "last_error": s.last_error.map(|(at, message)| json!({ "at": at, "message": message })),
                "state": state,
            })
        })
        .collect();
    Ok(Json(json!({ "connections": all })))
}

/// A restart asked from Settings (0.9.6): Cratarr stops as `docker stop` stops it, and Docker's restart policy brings it
/// back.
pub static RESTART: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Cratarr restarted from Settings (0.9.6, the owner: no command line needed): answered at once, then stopped as
/// `docker stop` stops it (`main`'s graceful stop); Docker's restart policy (unless-stopped) brings it back.
/// A restart asked: answered before it stops.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct RestartAnswer {
    pub restarting: bool,
}

async fn restart_server() -> (StatusCode, Json<RestartAnswer>) {
    tracing::info!(target: "server", "restart asked from Settings");
    cratarr_core::run::spawn(async {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        RESTART.notify_one();
    });
    (StatusCode::ACCEPTED, Json(RestartAnswer { restarting: true }))
}

#[derive(Deserialize)]
struct Switched {
    enabled: bool,
}

/// Every source the server asks, once each in the gate's order (EQ1, SRC-2, SRC-3): its name, its label, whether it is on (none:
/// no switch, Spotify's, a person's own connection alone), and its pace now (between two questions, and how many open at once), as
/// `app`'s turns hold it.
async fn sources(State(app): State<Arc<App>>) -> Json<SourcesAnswer> {
    sources_of(&app.outside())
}

/// [`sources`], their pace as `outside`'s turns hold it.
fn sources_of(outside: &cratarr_outside::app::outside::Outside) -> Json<SourcesAnswer> {
    use cratarr_outside::app::outside::SERVICES;
    let sources = SERVICES
        .iter()
        .filter(|p| !p.source.is_account())
        .map(|p| SourceSetting {
            name: p.source.name().to_string(),
            label: cratarr_store::app::reach::label(p.source.name()).to_string(),
            on: p.switch.map(cratarr_store::app::switches::is_on),
            apart_ms: Some(outside.turn(p.source).apart_now().as_millis() as u64),
            at_once: Some(outside.turn(p.source).policy().at_once),
        })
        .collect();
    Json(SourcesAnswer { sources })
}

/// What `GET /api/settings/sources` and a source's switch answer (SCENARIOS-S3 T2: generated for the page): every source.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct SourcesAnswer {
    sources: Vec<SourceSetting>,
}

/// One source as Discovery and metadata shows it (EQ1): switched on or off, none where it has no switch; between two of its
/// questions now (ms) and how many open at once, none where it has no turn.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct SourceSetting {
    name: String,
    label: String,
    on: Option<bool>,
    apart_ms: Option<u64>,
    at_once: Option<usize>,
}

/// A source switched on or off (EQ1, SRC-3): the one way, whichever source; one with no switch refused. Bandcamp's bot check's
/// hold lifted as it is switched on again (V8), on `outside`'s turn, the App's.
async fn switch_source(outside: &Arc<cratarr_outside::app::outside::Outside>, name: &str, on: bool) -> Result<(), ApiError> {
    let outside = outside.clone();
    let switch = cratarr_outside::app::outside::switch_of(name).ok_or_else(|| ToggleError::Refused(format!("{name} has no switch")))?;
    cratarr_core::run::spawn_blocking(move || -> anyhow::Result<()> {
        cratarr_store::app::switches::set_on(switch, on)?;
        if switch == cratarr_store::app::switches::BANDCAMP {
            // Its hold lifted where its turn keeps it: the journal's row (RN's R4).
            cratarr_outside::bandcamp::switched(&outside, None, on);
        }
        Ok(())
    })
    .await
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(())
}

/// A source switched on or off from its page (EQ1): every source as it is now.
async fn source_switch(State(app): State<Arc<App>>, axum::extract::Path(name): axum::extract::Path<String>, Json(b): Json<Switched>) -> Result<Json<SourcesAnswer>, ApiError> {
    switch_source(&app.outside(), &name, b.enabled).await?;
    Ok(sources_of(&app.outside()))
}

/// MusicBrainz switched on or off (0.9.6): off, Cratarr asks it nothing (the background pass waits; Find more music
/// and Renumber say so).
async fn musicbrainz_switch(State(app): State<Arc<App>>, Json(b): Json<Switched>) -> Result<Json<cratarr_outside::app::musicbrainz::Status>, ApiError> {
    switch_source(&app.outside(), cratarr_store::app::switches::MUSICBRAINZ, b.enabled).await?;
    musicbrainz_status_of(&app).await
}

/// What `GET /api/settings/bandcamp` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct BandcampSetting {
    enabled: bool,
    held_until: Option<i64>,
}

/// Bandcamp's switch (O4: off, Cratarr asks it nothing), and until when it is left alone after its bot check (epoch s), where it is.
async fn bandcamp_status(State(app): State<Arc<App>>) -> Json<BandcampSetting> {
    Json(BandcampSetting { enabled: cratarr_store::app::switches::is_on(cratarr_store::app::switches::BANDCAMP), held_until: cratarr_outside::bandcamp::held_until(&app.outside(), cratarr_store::app::moment::now_secs()) })
}

/// What `GET /api/settings/background` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct BackgroundSetting {
    enabled: bool,
}

/// Whether Cratarr reads outside services in the background (O5): off is "Pause background reading".
async fn background_status() -> Json<BackgroundSetting> {
    Json(BackgroundSetting { enabled: !cratarr_store::app::switches::background_paused() })
}

/// The background reading paused or let go on (O5).
async fn background_switch(Json(b): Json<Switched>) -> Result<Json<BackgroundSetting>, ApiError> {
    cratarr_core::run::spawn_blocking(move || cratarr_store::app::switches::set_on(cratarr_store::app::switches::BACKGROUND, b.enabled))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(background_status().await)
}

/// Bandcamp switched on or off (O4); switched on again, its bot check's hold lifted (V8).
async fn bandcamp_switch(State(app): State<Arc<App>>, Json(b): Json<Switched>) -> Result<Json<BandcampSetting>, ApiError> {
    switch_source(&app.outside(), cratarr_store::app::switches::BANDCAMP, b.enabled).await?;
    Ok(bandcamp_status(State(app)).await)
}

/// Writing types, years and Classical into the files: whether it is on, how many records' files differ, its last run.
async fn file_facts(State(app): State<Arc<App>>) -> Result<Json<cratarr_incoming::app::file_facts::View>, ApiError> {
    file_facts_of(&app).await
}

/// [`file_facts`] of `app`'s server: the route's answer, and its switch's.
async fn file_facts_of(app: &App) -> Result<Json<cratarr_incoming::app::file_facts::View>, ApiError> {
    Ok(Json(cratarr_incoming::app::file_facts::view(app.served.clone()).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?))
}

/// The Catalogue sheet: every kind of word, whether it is written to the files, its sources on or off, its aliases.
async fn words_catalogue(ctx: Ctx) -> Result<Json<cratarr_base::app::words::catalogue::Catalogue>, ApiError> {
    let s = ctx.serve()?;
    let out = cratarr_core::run::spawn_blocking(move || cratarr_base::app::words::catalogue::view(&s)).await.map_err(|e| words_refused(e.into()))?.map_err(words_refused)?;
    Ok(Json(out))
}

#[derive(Deserialize)]
struct KindSet {
    write: Option<bool>,
    sources: Option<std::collections::HashMap<String, bool>>,
}

/// A kind's writing and sources set: the kind as it is now (type and year are one switch). The store is built again.
async fn words_catalogue_set(ctx: Ctx, Path(kind): Path<String>, Json(b): Json<KindSet>) -> Result<Json<cratarr_base::app::words::catalogue::KindRow>, ApiError> {
    let s = ctx.serve()?;
    let out = cratarr_core::run::spawn_blocking(move || cratarr_base::app::words::catalogue::set_kind(&s, &kind, b.write, b.sources.as_ref())).await.map_err(|e| words_refused(e.into()))?.map_err(words_refused)?;
    ctx.app.collection.tell_changed();
    cratarr_base::app::words::tell_changed();
    Ok(Json(out))
}

#[derive(Deserialize)]
struct AliasSet {
    word: String,
    aliases: Vec<String>,
}

/// A word's spellings in its kind's alias list (none: its entry goes): the kind's list.
async fn words_aliases_set(ctx: Ctx, Path(kind): Path<String>, Json(b): Json<AliasSet>) -> Result<Json<Vec<cratarr_base::app::words::catalogue::AliasRow>>, ApiError> {
    let s = ctx.serve()?;
    let out = cratarr_base::app::words::catalogue::set_alias(&ctx.app, &s, &kind, &b.word, &b.aliases, &ctx.acting).await.map_err(words_refused)?;
    ctx.app.collection.tell_changed();
    cratarr_base::app::words::tell_changed();
    Ok(Json(out))
}

#[derive(Deserialize)]
struct MergeWords {
    from: String,
    into: String,
}

/// A word merged into another, or renamed everywhere (into a new spelling): the kind's alias list.
async fn words_merge(ctx: Ctx, Path(kind): Path<String>, Json(b): Json<MergeWords>) -> Result<Json<Vec<cratarr_base::app::words::catalogue::AliasRow>>, ApiError> {
    let s = ctx.serve()?;
    let out = cratarr_base::app::words::catalogue::merge(&ctx.app, &s, &kind, &b.from, &b.into, &ctx.acting).await.map_err(words_refused)?;
    ctx.app.collection.tell_changed();
    cratarr_base::app::words::tell_changed();
    Ok(Json(out))
}

/// Switched on or off: it only decides what Health offers (decision 0092: nothing is written by itself).
async fn file_facts_switch(State(app): State<Arc<App>>, Json(b): Json<SwitchedOn>) -> Result<Json<cratarr_incoming::app::file_facts::View>, ApiError> {
    let served = app.served.clone().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
    cratarr_core::run::spawn_blocking(move || cratarr_base::app::file_facts_base::set_on(&served, b.on))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    file_facts_of(&app).await
}

/// Lidarr's quality and metadata profiles and root folders (its page's choices for Want), of the saved Lidarr.
async fn lidarr_options(State(app): State<Arc<App>>) -> Result<Json<cratarr_fetchers::lidarr::Options>, ApiError> {
    let l = cratarr_records::app::discover::lidarr(&app).ok_or_else(|| ToggleError::Refused("Lidarr is not connected, or is switched off.".into()))?;
    Ok(Json(l.options().await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?))
}

async fn preview_lidarr(
    State(app): State<Arc<App>>,
    Json(b): Json<cratarr_store::settings::LidarrConfig>,
) -> Result<Json<Option<cratarr_base::app::incoming_base::LidarrView>>, ApiError> {
    Ok(Json(app.settings.preview_lidarr(b).await?))
}

async fn preview(State(app): State<Arc<App>>, Json(b): Json<PreviewBody>) -> Result<Json<SourceView>, ApiError> {
    Ok(Json(app.settings.preview(b.source).await?))
}

#[cfg(test)]
mod tests {
    use super::{PreviewOf, attachment};

    /// EQ1 (the owner 2026-12-04: every source a row, a page and a switch): Settings' sources are every source the server asks, once
    /// each in the gate's order, the account halves not again: its name, its label, its switch (none for Spotify and Deezer, a
    /// person's own play alone) and its pace now (between two questions, and how many open at once).
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn settings_lists_every_source_with_its_switch_and_pace() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::WIKIMEDIA, false);
        // As the wire carries it.
        let said = serde_json::to_value(super::sources_of(&cratarr_outside::app::outside::Outside::for_tests()).0).unwrap();
        cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::WIKIMEDIA, was);
        let rows = said["sources"].as_array().expect("its sources");
        let names: Vec<&str> = rows.iter().filter_map(|r| r["name"].as_str()).collect();
        assert_eq!(
            names,
            ["musicbrainz", "discogs", "acoustid", "bandcamp", "lastfm", "listenbrainz", "wikimedia", "coverartarchive", "theaudiodb", "spotify", "deezer"]
        );
        let row = |name: &str| rows.iter().find(|r| r["name"] == name).unwrap().clone();
        assert_eq!(row("wikimedia")["on"], serde_json::json!(false), "switched off");
        assert_eq!(row("musicbrainz")["on"], serde_json::json!(true));
        assert!(row("spotify")["on"].is_null(), "no switch");
        assert_eq!(row("theaudiodb")["label"], "TheAudioDB");
        assert_eq!((row("theaudiodb")["apart_ms"].as_u64(), row("theaudiodb")["at_once"].as_u64()), (Some(2000), Some(1)));
        assert!(row("musicbrainz")["apart_ms"].as_u64() >= Some(1100), "its pace now: never under its policy's");
        assert_eq!(row("musicbrainz")["at_once"].as_u64(), Some(1));
        assert!(super::switch_source(&cratarr_outside::app::outside::Outside::for_tests(), "spotify", false).await.is_err(), "no switch to turn");
        assert!(super::switch_source(&cratarr_outside::app::outside::Outside::for_tests(), "anything", false).await.is_err());
    }

    /// HS01 HL.1's One state (T-HS01-10, red first): Settings › Connections names every service Health may hold a row for, AcoustID,
    /// Spotify and slskd too, each in Health's own state word from its first failure ("not answering", later "failing"), read from
    /// Health's own rows; none where Health holds none. Never Settings and Health saying two states for one service.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn settings_connections_say_healths_state_for_every_service() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        cratarr_store::app::reach::failed("acoustid", "AcoustID did not answer in time".into());
        cratarr_store::app::reach::failed("spotify", "Spotify could not be reached".into());
        let Ok(axum::Json(said)) = super::connections_state_of(cratarr_outside::app::outside::Outside::for_tests()).await else { panic!("answered") };
        let health = cratarr_health::app::health::check_connections(&cratarr_outside::app::outside::Outside::for_tests(), cratarr_store::app::moment::now_secs());
        for name in ["acoustid", "spotify"] {
            cratarr_store::app::reach::answered_for_tests(name);
        }
        let listed: Vec<(String, Option<String>)> = said["connections"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| (c["name"].as_str().unwrap_or_default().to_string(), c["state"].as_str().map(str::to_string)))
            .collect();
        let names: Vec<&str> = listed.iter().map(|(n, _)| n.as_str()).collect();
        for name in ["musicbrainz", "discogs", "lastfm", "listenbrainz", "coverartarchive", "bandcamp", "theaudiodb", "wikimedia", "acoustid", "spotify", "slskd"] {
            assert!(names.contains(&name), "{name}: listed: {names:?}");
        }
        for (name, state) in &listed {
            let row = health.iter().find(|f| f.key == format!("connections:{name}") || (name == "bandcamp" && f.key == "connections:bandcamp-check")).and_then(|f| f.state.clone());
            assert_eq!(state, &row, "{name}: Health's state word");
        }
        let state = |name: &str| listed.iter().find(|(n, _)| n == name).and_then(|(_, s)| s.clone());
        assert_eq!((state("acoustid"), state("spotify")), (Some("not answering".to_string()), Some("not answering".to_string())), "from the first failure");
    }

    #[test]
    fn an_export_names_what_its_format_and_its_layout() {
        use cratarr_base::{export::Arrange, export::Format};
        let parse = |s: &str| match serde_json::from_str::<PreviewOf>(s).unwrap() {
            PreviewOf::Export(e) => e.options(),
            PreviewOf::Playlists(_) => panic!("read as the Export tab's"),
        };
        let o = parse(r#"{"what":{"kind":"tracks","name":"Alb","tracks":[{"source":"cratarr","id":"tr-1"}]},"format":"opus","bitrate":128,"layout":"flat","m3u":true}"#).ok().unwrap();
        assert!(o.tracks && o.lists && o.combine.is_none());
        assert_eq!((o.format, o.arrange), (Format::Opus(128), Arrange::Flat));
        let o = parse(r#"{"what":{"kind":"playlists","names":["A","B"]},"format":"flac-cd","tracks":false,"combine":"A + B"}"#).ok().unwrap();
        assert!(!o.tracks && o.lists);
        assert_eq!((o.format, o.arrange, o.combine.as_deref()), (Format::FlacCd, Arrange::Folders, Some("A + B")));
        let o = parse(r#"{"what":{"kind":"tracks","name":"Q","tracks":[{"source":"s","id":"1"}]}}"#).ok().unwrap();
        assert_eq!((o.format, o.lists), (Format::Original, false), "as they are, no playlist file unless asked");
        assert!(parse(r#"{"what":{"kind":"tracks","name":"Q","tracks":[{"source":"s","id":"1"}]},"format":"opus","bitrate":64}"#).is_err(), "a bit rate not offered");
        assert!(parse(r#"{"what":{"kind":"tracks","name":"Q","tracks":[]}}"#).is_err(), "no tracks");
        assert!(matches!(serde_json::from_str::<PreviewOf>(r#"{"playlists":["A"],"tracks":true}"#).unwrap(), PreviewOf::Playlists(_)), "the Export tab's body still");
        let o = parse(r#"{"what":{"kind":"tracks","name":"Q","tracks":[{"source":"s","id":"1"}]},"format":"mp3-320","bitrate":64}"#).ok().unwrap();
        assert_eq!(o.format, Format::Mp3Cbr320, "an MP3 takes no bit rate: any is let be");
        let o = parse(r#"{"what":{"kind":"tracks","name":"Q","tracks":[{"source":"s","id":"1"}]},"format":"mp3-v0"}"#).ok().unwrap();
        assert_eq!(o.format, Format::Mp3V0);
        assert!(serde_json::from_str::<PreviewOf>(r#"{"what":{"kind":"tracks","name":"Q","tracks":[]},"format":"mp3"}"#).is_err(), "no such format");
    }

    #[test]
    fn an_export_download_is_named_and_typed_by_its_one_file_or_its_zip() {
        use axum::http::header::{CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE};
        let value = |h: &axum::http::HeaderMap, k: axum::http::HeaderName| h.get(k).map(|v| v.to_str().unwrap().to_string());
        let h = super::download_headers("01 So What.mp3", Some(7));
        assert_eq!(value(&h, CONTENT_TYPE).as_deref(), Some("audio/mpeg"));
        assert_eq!(value(&h, CONTENT_LENGTH).as_deref(), Some("7"));
        assert_eq!(value(&h, CONTENT_DISPOSITION), Some(attachment("01 So What.mp3")), "the file's own name");
        let h = super::download_headers("Kind of Blue.zip", None);
        assert_eq!(value(&h, CONTENT_TYPE).as_deref(), Some("application/zip"));
        assert_eq!(value(&h, CONTENT_LENGTH), None, "a converted file's size is known only once it is made");
        assert_eq!(value(&super::download_headers("Chill.m3u", Some(3)), CONTENT_TYPE).as_deref(), Some("audio/x-mpegurl"));
        assert_eq!(super::not_sent(cratarr_base::export::Treatment::Mp3(cratarr_base::export::Mp3Kind::V0)), "That track could not be converted to MP3.");
        let old = r#"{"what":{"kind":"playlists","names":["A"]},"package":"files"}"#;
        assert!(serde_json::from_str::<super::Export>(old).is_ok(), "an older page's packaging is let be: one file or a zip all the same");
    }

    /// UC-Q2 (a): the bundled What's New page is the running release's minor's, and it reads into parts.
    #[test]
    fn the_bundled_whats_new_is_the_running_minors() {
        let minor = cratarr_domain::whats_new::minor(env!("CARGO_PKG_VERSION")).expect("a version");
        assert_eq!(super::WHATS_NEW.lines().next(), Some(format!("# What's new in {minor}").as_str()), "bundle docs/whats-new-{minor}.md");
        assert!(!cratarr_domain::whats_new::parts(super::WHATS_NEW).is_empty(), "its parts");
    }

    #[test]
    fn a_download_name_is_given_twice_ascii_and_utf8() {
        assert_eq!(attachment("Café \"x\".zip"), "attachment; filename=\"Caf_ _x_.zip\"; filename*=UTF-8''Caf%C3%A9%20%22x%22.zip");
    }
}

/// SCENARIOS-S3 T2 (family 4a): About and a restart, each as its type, are the `json!` they were.
#[cfg(test)]
mod answers_tests {
    use serde_json::{json, to_value};

    #[test]
    fn about_and_a_restart_are_their_json_as_types() {
        let about = super::AboutAnswer { version: "0.19.0", started: 1_760_000_000, licence: "AGPL-3.0-or-later", source: "https://example.org/cratarr" };
        assert_eq!(
            to_value(&about).unwrap(),
            json!({ "version": "0.19.0", "started": 1_760_000_000, "licence": "AGPL-3.0-or-later", "source": "https://example.org/cratarr" }),
            "About"
        );
        assert_eq!(to_value(super::RestartAnswer { restarting: true }).unwrap(), json!({ "restarting": true }), "a restart");
    }

    /// Family 4b: the log's levels, as their type, are the `json!` they were.
    #[test]
    fn the_log_levels_are_their_json_as_a_type() {
        let levels = super::LogLevels {
            areas: &cratarr_core::diagnostics::AREAS,
            levels: &super::LEVELS,
            now: [("playon".to_string(), "debug".to_string())].into(),
            until: Some(1_760_000_000_000),
        };
        assert_eq!(
            to_value(&levels).unwrap(),
            json!({ "areas": cratarr_core::diagnostics::AREAS, "levels": super::LEVELS, "now": { "playon": "debug" }, "until": 1_760_000_000_000_i64 })
        );
    }
}
