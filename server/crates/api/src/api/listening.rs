use cratarr_served::serve::error_body::refused;
use cratarr_domain::ids::AccountId;
use std::sync::Arc;
use axum::{Json, Router};
use axum::extract::{Path, Query, RawQuery, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use serde::{Deserialize, Serialize};
use cratarr_app::app::App;
use cratarr_store::app::error::ToggleError;
use crate::ctx::Ctx;
use super::common::{ApiError, SwitchedOn, TasteQuery, started, switches_of, without_of};

pub(crate) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/plays", post(plays))
        .route("/api/history/listening", get(history_listening))
        // The account's own, a key's too (Home Assistant tells the weather with one): Home's tiles and
        // the taste profile, an artist's photo and story.
        .route("/api/history/profile", get(taste_profile))
        // Each account's own: its tasks, and its listening services (decision 0068: anyone's, not the administrators'
        // only). Last.fm's way back carries its sign-in's code and needs no sign-in (`serve::access::public`).
        .route("/api/tasks", get(own_tasks))
        .route("/api/tasks/{id}", delete(stop_task))
        .route("/api/scrobble", get(scrobble_targets))
        .route("/api/scrobbles", post(scrobbles_handed))
        .route("/api/scrobbles/now", post(scrobbles_now))
        // Each service's own path takes its switch and its Disconnect too (0.19.6, #1): the route that matches a path answers
        // every method asked there, so `{target}`'s never sees these two.
        .route("/api/scrobble/listenbrainz", post(scrobble_listenbrainz).put(listenbrainz_on).delete(listenbrainz_forget))
        .route("/api/scrobble/lastfm", post(scrobble_lastfm).put(lastfm_on).delete(lastfm_forget))
        .route("/api/scrobble/lastfm/callback/{code}", get(scrobble_lastfm_callback))
        .route("/api/scrobble/{target}", axum::routing::put(scrobble_on).delete(scrobble_forget))
        .route("/api/spotify", get(spotify_state).delete(spotify_disconnect))
        .route("/api/spotify/client", put(spotify_client))
        .route("/api/spotify/connect", post(spotify_connect))
        .route("/api/spotify/callback", get(spotify_callback))
        .route("/api/spotify/sync", post(spotify_sync))
        .route("/api/spotify/import", delete(spotify_forget_import))
        .route("/api/spotify/albums", get(spotify_albums))
        .route("/api/spotify/tracks", get(spotify_tracks))
        .route("/api/spotify/playlists", get(spotify_playlists))
        .route("/api/spotify/playlists/{id}", get(spotify_playlist))
        .route("/api/spotify/artists", get(spotify_artists))
        .route("/api/spotify/cover/{kind}/{id}", get(spotify_cover))
        // One's own listening imported into one's own account (0.9.7, the owner: a personal concern; the account is the
        // session's, never a parameter). Another server's users' import stays the administrators' (serve::routes).
        .route("/api/history/listenbrainz", get(listenbrainz_kept).post(import_listenbrainz).delete(undo_listenbrainz))
        .route("/api/history/listenbrainz/preview", post(preview_listenbrainz))
        .route("/api/history/lastfm", get(lastfm_kept).post(import_lastfm).delete(undo_lastfm))
        .route("/api/history/lastfm/preview", post(preview_lastfm))
        .route("/api/import/file", post(import_file).delete(undo_file).layer(axum::extract::DefaultBodyLimit::max(256 << 20)))
}

#[derive(Deserialize)]
struct ListenBrainzImport {
    /// The ListenBrainz user whose listens are the asking account's.
    user: String,
}

/// The asking account's listening history from ListenBrainz into its log (decision 0064, amended): how many listens
/// there were, matched to the library, and new to the log.
/// Whose history a ListenBrainz import goes into, and whose listens (decision 0067).
fn listenbrainz_who(ctx: &Ctx, b: &ListenBrainzImport) -> Result<(Arc<cratarr_served::serve::Serve>, AccountId, String), ApiError> {
    let serve = ctx.serve()?;
    let account = ctx.account().ok_or_else(|| ToggleError::Refused("Sign in first: the history is an account's own.".into()))?;
    let user = b.user.trim();
    if user.is_empty() {
        return Err(ToggleError::Refused("Say whose ListenBrainz listens.".into()).into());
    }
    Ok((serve, account, user.to_string()))
}

/// What `GET /api/tasks` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct TasksAnswer {
    tasks: Vec<cratarr_runner::Task>,
}

/// The asking account's tasks (`app::tasks`): running, or ended within the hour, with their results.
async fn own_tasks(ctx: Ctx) -> Result<Json<TasksAnswer>, ApiError> {
    ctx.serve()?;
    let account = ctx.account().ok_or_else(|| ToggleError::Refused("Sign in first: tasks are an account's own.".into()))?;
    Ok(Json(TasksAnswer { tasks: cratarr_runner::runner().of(account.as_str()) }))
}

/// One's own running task asked to stop (0.9.6: a cover picked ends its look); refused when it is not running. Work that
/// cannot stop part-way runs on.
async fn stop_task(ctx: Ctx, Path(id): Path<u64>) -> Result<StatusCode, ApiError> {
    ctx.serve()?;
    let account = ctx.account().ok_or_else(|| ToggleError::Refused("Sign in first: tasks are an account's own.".into()))?;
    if cratarr_runner::runner().stop(account.as_str(), id) { Ok(StatusCode::NO_CONTENT) } else { Err(ToggleError::Refused("That task is not running.".into()).into()) }
}

fn progress_of(h: Arc<cratarr_runner::Running>) -> impl Fn(&str, u64, Option<u64>) + Send + Sync {
    move |name, done, total| h.step(name, done, total)
}

/// Refused while the asking account keeps no play history (0.9.5, Tracking off): listening is not brought in either.
fn keeps_history(ctx: &Ctx) -> Result<(), ApiError> {
    match ctx.served.as_ref().and_then(|s| ctx.account().map(|me| s.userdata.tracking(&me))) {
        Some(false) => Err(ToggleError::Refused("Play history is off for this account (Settings › Tracking).".into()).into()),
        _ => Ok(()),
    }
}

async fn import_listenbrainz(ctx: Ctx, Json(b): Json<ListenBrainzImport>) -> super::common::StartedAnswer {
    keeps_history(&ctx)?;
    bring_listenbrainz(&ctx, b, false)
}

async fn preview_listenbrainz(ctx: Ctx, Json(b): Json<ListenBrainzImport>) -> super::common::StartedAnswer {
    bring_listenbrainz(&ctx, b, true)
}

/// The ListenBrainz user an account imports from, kept (an import choice, as Last.fm's): its next import, and
/// Discover without a scrobble connection (the owner, 2026-10-24).
fn listenbrainz_choice(account: &str) -> String {
    format!("listenbrainz:{account}")
}

/// What `GET /api/history/listenbrainz` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct ListenBrainzKeptAnswer {
    user: Option<String>,
}

/// The ListenBrainz user the asking account imported from last.
async fn listenbrainz_kept(ctx: Ctx) -> Result<Json<ListenBrainzKeptAnswer>, ApiError> {
    let serve = ctx.serve()?;
    let account = ctx.account().ok_or_else(|| ToggleError::Refused("Sign in first: the history is an account's own.".into()))?;
    let ud = serve.userdata.clone();
    let user = cratarr_core::run::spawn_blocking(move || ud.import_choice(&listenbrainz_choice(account.as_str()))).await.ok().and_then(Result::ok).flatten();
    Ok(Json(ListenBrainzKeptAnswer { user }))
}

fn bring_listenbrainz(ctx: &Ctx, b: ListenBrainzImport, preview: bool) -> super::common::StartedAnswer {
    let (serve, account, user) = listenbrainz_who(ctx, &b)?;
    // Kept for next time, and for Discover.
    if let Err(e) = serve.userdata.set_import_choice(&listenbrainz_choice(account.as_str()), &user) {
        tracing::warn!("import: the ListenBrainz user could not be kept: {e:#}");
    }
    started(cratarr_runner::spawn("import:listenbrainz", account.clone().as_str(), preview, move |h| async move {
        // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
        let by = cratarr_outside::app::outside::By::job(&serve.outside(), h.job());
        let progress = progress_of(h);
        if preview {
            cratarr_listening::app::listenbrainz::preview(&serve, &account, &user, &progress, by).await
        } else {
            cratarr_listening::app::listenbrainz::import(&serve, account.as_str(), &user, &progress, by).await
        }
    }))
}

/// The asking account and Cratarr's own library, for scrobbling (decision 0068).
fn scrobbler(ctx: &Ctx) -> Result<(Arc<cratarr_served::serve::Serve>, AccountId), ApiError> {
    let serve = ctx.serve()?;
    let account = ctx.account().ok_or_else(|| ToggleError::Refused("Sign in first: scrobbling is an account's own.".into()))?;
    Ok((serve, account))
}

fn scrobble_refused(e: impl std::fmt::Display) -> ApiError {
    ToggleError::Refused(e.to_string()).into()
}

/// What `GET /api/scrobble` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct ScrobblesAnswer {
    targets: Vec<cratarr_store::userdata::ScrobbleTarget>,
    way: cratarr_store::userdata::scrobbles::Way,
}

/// The asking account's listening services (Connections): whom it scrobbles to, never a secret, and from where
/// (decision 0091: `device` or `server`; switched to `device`, a service's `queued` is what is still to go before its
/// keys go).
async fn scrobble_targets(ctx: Ctx) -> Result<Json<ScrobblesAnswer>, ApiError> {
    let (serve, account) = scrobbler(&ctx)?;
    let (targets, way) = cratarr_core::run::spawn_blocking(move || anyhow::Ok((serve.userdata.scrobble_targets(&account)?, serve.userdata.scrobble_way(&account)?)))
        .await
        .map_err(scrobble_refused)?
        .map_err(|e| scrobble_refused(format!("{e:#}")))?;
    Ok(Json(ScrobblesAnswer { targets, way }))
}

/// A service connected on the server only while the account scrobbles through it, or has not chosen (decision 0091:
/// back from `device` means choosing `server` first).
fn scrobbles_through_server(serve: &cratarr_served::serve::Serve, account: &AccountId) -> Result<(), ApiError> {
    let (_, s) = serve.userdata.settings_of(&AccountId::from_raw(account.as_str()) /* I2: api next */).map_err(|e| scrobble_refused(format!("{e:#}")))?;
    if s.get("scrobble").and_then(serde_json::Value::as_str) == Some("device") {
        return Err(scrobble_refused("This account scrobbles from each device: choose through the server first."));
    }
    Ok(())
}

/// Plays handed to the server: only while the account scrobbles through it with tracking on.
fn hand_over_allowed(serve: &cratarr_served::serve::Serve, account: &AccountId) -> Result<(), ApiError> {
    if !serve.userdata.tracking(&AccountId::from_raw(account.as_str()) /* I2: api next */) {
        return Err(scrobble_refused("Tracking is off for this account: nothing is scrobbled."));
    }
    match serve.userdata.scrobble_way(&AccountId::from_raw(account.as_str()) /* I2: api next */).map_err(|e| scrobble_refused(format!("{e:#}")))? {
        cratarr_store::userdata::scrobbles::Way::Server => Ok(()),
        cratarr_store::userdata::scrobbles::Way::Device => Err(scrobble_refused("This account scrobbles from each device.")),
    }
}

#[derive(Deserialize)]
struct Handed {
    plays: Vec<cratarr_store::userdata::scrobbles::Named>,
}

/// A device's plays of other servers' tracks, for the server to send (decision 0091): queued for each connected
/// service as the server's own are, never written to the history; each once by its id.
async fn scrobbles_handed(ctx: Ctx, Json(b): Json<Handed>) -> Result<Json<cratarr_store::userdata::scrobbles::Handed>, ApiError> {
    let (serve, account) = scrobbler(&ctx)?;
    if b.plays.len() > cratarr_store::userdata::scrobbles::MOST {
        return Err(scrobble_refused(format!("At most {} plays at a time.", cratarr_store::userdata::scrobbles::MOST)));
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let handed = cratarr_core::run::spawn_blocking(move || {
        hand_over_allowed(&serve, &account)?;
        serve.userdata.hand_over(&account, &b.plays, now).map_err(|e| scrobble_refused(format!("{e:#}")))
    })
    .await
    .map_err(scrobble_refused)??;
    if handed.queued > 0 {
        cratarr_listening::app::scrobble::wake();
    }
    Ok(Json(handed))
}

/// "Now playing" of another server's track (decision 0091): sent best effort, the latest winning, never queued.
async fn scrobbles_now(ctx: Ctx, Json(b): Json<cratarr_store::userdata::scrobbles::Named>) -> Result<StatusCode, ApiError> {
    let (serve, account) = scrobbler(&ctx)?;
    if b.artist.trim().is_empty() || b.title.trim().is_empty() {
        return Err(scrobble_refused("Now playing needs the artist and the title."));
    }
    let (s, a) = (serve.clone(), account.clone());
    cratarr_core::run::spawn_blocking(move || hand_over_allowed(&s, &a)).await.map_err(scrobble_refused)??;
    let by = cratarr_outside::app::outside::By::listed_page(&serve.outside());
    cratarr_listening::app::scrobble::now_playing_named(serve, account.clone(), b, by);
    Ok(StatusCode::ACCEPTED)
}

#[derive(Deserialize)]
struct ListenBrainzToken {
    token: String,
}

/// What `POST /api/scrobble/listenbrainz` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct ScrobbleListenBrainzAnswer {
    name: String,
}

/// ListenBrainz connected with the user token from its settings page, checked first.
async fn scrobble_listenbrainz(ctx: Ctx, Json(b): Json<ListenBrainzToken>) -> Result<Json<ScrobbleListenBrainzAnswer>, ApiError> {
    let (serve, account) = scrobbler(&ctx)?;
    scrobbles_through_server(&serve, &account)?;
    let token = b.token.trim().to_string();
    let name = cratarr_listening::app::scrobble::listenbrainz_user(&token, cratarr_outside::app::outside::By::listed_page(&ctx.app.outside())).await.map_err(|e| scrobble_refused(format!("{e:#}")))?;
    let secret = serde_json::to_string(&cratarr_listening::app::scrobble::Secret { token: Some(token), ..Default::default() }).map_err(scrobble_refused)?;
    let n = name.clone();
    cratarr_core::run::spawn_blocking(move || serve.userdata.set_scrobble_target(&account, cratarr_listening::app::scrobble::LISTENBRAINZ, &n, &secret))
        .await
        .map_err(scrobble_refused)?
        .map_err(|e| scrobble_refused(format!("{e:#}")))?;
    Ok(Json(ScrobbleListenBrainzAnswer { name }))
}

#[derive(Deserialize)]
struct LastFmKeys {
    api_key: String,
    api_secret: String,
    /// Where Last.fm's sign-in comes back to (this address's `/api/scrobble/lastfm/callback`), its code added.
    callback: String,
    /// Begun in the Android app: the way back ends in the app.
    #[serde(default)]
    app: bool,
}

/// What `POST /api/scrobble/lastfm` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct ScrobbleLastFmAnswer {
    url: String,
}

/// Last.fm: the API key and its shared secret kept (not sending yet), and where to send the browser to sign in.
async fn scrobble_lastfm(ctx: Ctx, Json(b): Json<LastFmKeys>) -> Result<Json<ScrobbleLastFmAnswer>, ApiError> {
    let (serve, account) = scrobbler(&ctx)?;
    scrobbles_through_server(&serve, &account)?;
    let (key, secret) = (b.api_key.trim().to_string(), b.api_secret.trim().to_string());
    if key.is_empty() || secret.is_empty() {
        return Err(scrobble_refused("Last.fm needs the API key and its shared secret, from last.fm/api/account/create."));
    }
    let code = cratarr_listening::app::scrobble::pending(cratarr_listening::app::scrobble::Pending { account: account.to_string(), app: b.app });
    let callback = format!("{}/{code}", b.callback.trim_end_matches('/'));
    let url = cratarr_listening::app::scrobble::lastfm_sign_in(&key, &callback).map_err(|e| scrobble_refused(format!("{e:#}")))?;
    let kept = serde_json::to_string(&cratarr_listening::app::scrobble::Secret { api_key: Some(key), api_secret: Some(secret), ..Default::default() }).map_err(scrobble_refused)?;
    cratarr_core::run::spawn_blocking(move || -> anyhow::Result<()> {
        serve.userdata.set_scrobble_target(&account, cratarr_listening::app::scrobble::LASTFM, "", &kept)?;
        serve.userdata.scrobble_broken(&account, cratarr_listening::app::scrobble::LASTFM, "Not signed in at Last.fm yet")
    })
    .await
    .map_err(scrobble_refused)?
    .map_err(|e| scrobble_refused(format!("{e:#}")))?;
    Ok(Json(ScrobbleLastFmAnswer { url }))
}

#[derive(Deserialize)]
struct LastFmBack {
    token: String,
}

/// Last.fm's sign-in coming back: its token traded for a session key, and the browser back to Connections.
async fn scrobble_lastfm_callback(ctx: Ctx, Path(code): Path<String>, Query(q): Query<LastFmBack>) -> Response {
    let pending = cratarr_listening::app::scrobble::take_pending(&code);
    let app = pending.as_ref().is_some_and(|p| p.app);
    let back = move |why: Option<String>| {
        let why = why.map(|w| format!("?scrobble={}", urlencoding_lite(&w))).unwrap_or_default();
        if app {
            // The Android app's own link: a page that opens it (and a link to tap, where the browser asks first).
            let to = format!("cratarr://connected/lastfm{why}");
            let page = format!(
                "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><meta http-equiv=refresh content=\"0;url={to}\"><title>Cratarr</title><p style=\"font:16px system-ui;margin:2em\"><a href=\"{to}\">Back to Cratarr</a>"
            );
            return ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], page).into_response();
        }
        let to = listening_service_return("lastfm", &why.replacen('?', "&", 1));
        axum::response::Redirect::to(&to).into_response()
    };
    let Some(pending) = pending else { return back(Some("That sign-in has expired; sign in again".into())) };
    let Some(serve) = ctx.served.clone() else { return back(Some("Cratarr's own library is not open".into())) };
    let account = pending.account;
    let (ud, a) = (serve.userdata.clone(), account.clone());
    let kept = cratarr_core::run::spawn_blocking(move || ud.scrobble_secret_any(&AccountId::from_raw(a.clone()) /* I2: api next */, cratarr_listening::app::scrobble::LASTFM)).await.ok().and_then(Result::ok).flatten();
    let Some(mut secret) = kept.and_then(|k| serde_json::from_str::<cratarr_listening::app::scrobble::Secret>(&k).ok()) else {
        return back(Some("Give Last.fm's API key first".into()));
    };
    let (Some(key), Some(sec)) = (secret.api_key.clone(), secret.api_secret.clone()) else { return back(Some("Give Last.fm's API key first".into())) };
    match cratarr_listening::app::scrobble::lastfm_session(&key, &sec, q.token.trim(), cratarr_outside::app::outside::By::listed_page(&ctx.app.outside())).await {
        Ok((session, name)) => {
            secret.session = Some(session);
            let Ok(kept) = serde_json::to_string(&secret) else { return back(Some("Could not keep the sign-in".into())) };
            let ok = cratarr_core::run::spawn_blocking(move || serve.userdata.set_scrobble_target(&AccountId::from_raw(account.clone()) /* I2: api next */, cratarr_listening::app::scrobble::LASTFM, &name, &kept)).await;
            back(match ok {
                Ok(Ok(())) => None,
                _ => Some("Could not keep the sign-in".into()),
            })
        }
        Err(e) => back(Some(format!("{e:#}"))),
    }
}

// ---- Spotify (decision 0073) ----

/// The signed-in account, for Spotify: its lists are its own.
fn spotify_account(ctx: &Ctx) -> Result<AccountId, ApiError> {
    ctx.serve()?;
    Ok(ctx.account().ok_or_else(|| ToggleError::Refused("Sign in first: Spotify is an account's own.".into()))?)
}

/// Blocking Spotify work for the account, its failure one short line.
async fn spotify_blocking<T: Send + 'static>(
    ctx: &Ctx,
    work: impl FnOnce(Arc<cratarr_requests::app::spotify::Spotify>, String) -> anyhow::Result<T> + Send + 'static,
) -> Result<T, ApiError> {
    let account = spotify_account(ctx)?;
    let sp = spotify_of(ctx)?;
    cratarr_core::run::spawn_blocking(move || work(sp, account.to_string()))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")).into())
}

/// This Cratarr's Spotify (its App's, G3 (d)); none without a data folder, refused as the store's absence was.
fn spotify_of(ctx: &Ctx) -> Result<Arc<cratarr_requests::app::spotify::Spotify>, ApiError> {
    ctx.app.spotify.get().cloned().ok_or_else(|| ToggleError::Refused("Spotify needs Cratarr's data folder".into()).into())
}

/// The account's Spotify: its app, the live connection, the export, which lists show and how many.
async fn spotify_state(ctx: Ctx) -> Result<Json<cratarr_requests::app::spotify::State>, ApiError> {
    Ok(Json(spotify_blocking(&ctx, |sp, a| cratarr_requests::app::spotify::state(&sp, &a)).await?))
}

#[derive(Deserialize)]
struct SpotifyClient {
    #[serde(default)]
    client_id: String,
}

/// The account's own Spotify app (its Client ID); empty removes it, and a new one disconnects.
async fn spotify_client(ctx: Ctx, Json(b): Json<SpotifyClient>) -> Result<Json<cratarr_requests::app::spotify::State>, ApiError> {
    Ok(Json(spotify_blocking(&ctx, move |sp, a| cratarr_requests::app::spotify::set_client(&sp, &a, &b.client_id).and_then(|()| cratarr_requests::app::spotify::state(&sp, &a))).await?))
}

#[derive(Deserialize)]
struct SpotifyConnect {
    /// Where Spotify comes back to: the page's own address's `/api/spotify/callback`, as listed on the app.
    callback: String,
    /// Begun in the Android app: the way back ends in the app.
    #[serde(default)]
    app: bool,
}

/// What `POST /api/spotify/connect` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct ConnectSpotifyAnswer {
    url: String,
}

/// Where to send the browser to sign in to Spotify with the account's own app.
async fn spotify_connect(ctx: Ctx, Json(b): Json<SpotifyConnect>) -> Result<Json<ConnectSpotifyAnswer>, ApiError> {
    let url = spotify_blocking(&ctx, move |sp, a| cratarr_requests::app::spotify::connect(&sp, &a, &b.callback, b.app)).await?;
    Ok(Json(ConnectSpotifyAnswer { url }))
}

#[derive(Deserialize)]
struct SpotifyBack {
    state: String,
    code: Option<String>,
    error: Option<String>,
}

/// Spotify's way back from a sign-in: kept for the account that began it, then the browser back to its Spotify page
/// (the app's by its own link), with what went wrong.
async fn spotify_callback(ctx: Ctx, Query(q): Query<SpotifyBack>) -> Response {
    let (app, why) = match spotify_of(&ctx) {
        Ok(sp) => cratarr_requests::app::spotify::come_back(&sp, &q.state, q.code.as_deref(), q.error.as_deref(), cratarr_outside::app::outside::By::listed_page(&ctx.app.outside())).await,
        Err(_) => (false, Some("Spotify needs Cratarr's data folder".to_string())),
    };
    let why = why.map(|w| format!("spotify_error={}", urlencoding_lite(&w)));
    if app {
        let to = format!("cratarr://connected/spotify{}", why.map(|w| format!("?{w}")).unwrap_or_default());
        let page = format!(
            "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><meta http-equiv=refresh content=\"0;url={to}\"><title>Cratarr</title><p style=\"font:16px system-ui;margin:2em\"><a href=\"{to}\">Back to Cratarr</a>"
        );
        return ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], page).into_response();
    }
    let to = spotify_return(&why.map(|w| format!("&{w}")).unwrap_or_default());
    axum::response::Redirect::to(&to).into_response()
}

/// Where a listening service's sign-in comes back to on the page, `rest` its `&scrobble=…` (the one table of the
/// page's addresses, shared/addresses.json `links.listening_service`; checked against it in the tests).
pub(crate) fn listening_service_return(service: &str, rest: &str) -> String {
    format!("/#/settings?view=settings%3Atracking%2F{service}{rest}")
}

/// Where Spotify's sign-in comes back to, `rest` its `&spotify_error=…` (shared/addresses.json `links.spotify_account`).
pub(crate) fn spotify_return(rest: &str) -> String {
    format!("/#/settings?view=settings%3Aaccount%2Fspotify{rest}")
}

/// Disconnects the account's Spotify (the export's lists stay).
async fn spotify_disconnect(ctx: Ctx) -> Result<Json<cratarr_requests::app::spotify::State>, ApiError> {
    Ok(Json(spotify_blocking(&ctx, |sp, a| cratarr_requests::app::spotify::disconnect(&sp, &a).and_then(|()| cratarr_requests::app::spotify::state(&sp, &a))).await?))
}

/// A Spotify read begun: the account's state, and the read's task where one began.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct SpotifySynced {
    #[serde(flatten)]
    state: cratarr_requests::app::spotify::State,
    task: Option<cratarr_runner::Task>,
}

/// Reads the account's live lists again now, as its own job (LK.E1, OQ-LK-2 (a): the settings send it when they open connected and
/// never read, and its Sync does); answers at once with the settings' state and the job's `task` (one running already: that one).
async fn spotify_sync(ctx: Ctx) -> Result<Json<SpotifySynced>, ApiError> {
    let account = spotify_account(&ctx)?;
    let task = cratarr_requests::app::spotify::sync(&spotify_of(&ctx)?, account.as_str());
    // The read marks itself running at once; a moment for it to.
    tokio::task::yield_now().await;
    let state = spotify_blocking(&ctx, |sp, a| cratarr_requests::app::spotify::state(&sp, &a)).await?;
    Ok(Json(SpotifySynced { state, task }))
}

/// Forgets the lists the account's Spotify export brought (its listens stay).
async fn spotify_forget_import(ctx: Ctx) -> Result<Json<cratarr_requests::app::spotify::State>, ApiError> {
    Ok(Json(spotify_blocking(&ctx, |sp, a| cratarr_requests::app::spotify::forget_export(&sp, &a).and_then(|_| cratarr_requests::app::spotify::state(&sp, &a))).await?))
}

#[derive(Deserialize, Default)]
struct SpotifyFilter {
    status: Option<String>,
    q: Option<String>,
}

/// What `GET /api/spotify/albums` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct SpotifyAlbumsAnswer {
    albums: Vec<cratarr_requests::app::spotify::marks::AlbumView>,
}

/// Spotify's albums, of `?status=`, its Filter sheet's switches on (`switch`: the one engine's leave-outs, LK4) and `?q=`.
async fn spotify_albums(ctx: Ctx, Query(f): Query<SpotifyFilter>, RawQuery(q): RawQuery) -> Result<Json<SpotifyAlbumsAnswer>, ApiError> {
    let on = switches_of(q.as_deref(), "spotify")?;
    let albums = spotify_blocking(&ctx, move |sp, a| cratarr_requests::app::spotify::albums(&sp, &a, f.status.as_deref(), &on, f.q.as_deref())).await?;
    Ok(Json(SpotifyAlbumsAnswer { albums }))
}

/// What `GET /api/spotify/tracks` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct SpotifyTracksAnswer {
    tracks: Vec<cratarr_requests::app::spotify::marks::TrackView>,
}

/// Spotify's tracks, as its albums (`spotify_albums`).
async fn spotify_tracks(ctx: Ctx, Query(f): Query<SpotifyFilter>, RawQuery(q): RawQuery) -> Result<Json<SpotifyTracksAnswer>, ApiError> {
    let on = switches_of(q.as_deref(), "spotify")?;
    let tracks = spotify_blocking(&ctx, move |sp, a| cratarr_requests::app::spotify::tracks(&sp, &a, f.status.as_deref(), &on, f.q.as_deref())).await?;
    Ok(Json(SpotifyTracksAnswer { tracks }))
}

/// What `GET /api/spotify/playlists` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct SpotifyPlaylistsAnswer {
    playlists: Vec<cratarr_requests::app::spotify::marks::PlaylistView>,
}

async fn spotify_playlists(ctx: Ctx) -> Result<Json<SpotifyPlaylistsAnswer>, ApiError> {
    let playlists = spotify_blocking(&ctx, |sp, a| cratarr_requests::app::spotify::playlists(&sp, &a)).await?;
    Ok(Json(SpotifyPlaylistsAnswer { playlists }))
}

async fn spotify_playlist(ctx: Ctx, Path(id): Path<String>) -> Result<Response, ApiError> {
    match spotify_blocking(&ctx, move |sp, a| cratarr_requests::app::spotify::playlist(&sp, &a, &id)).await? {
        Some(p) => Ok(Json(p).into_response()),
        None => Ok(refused(StatusCode::NOT_FOUND, "That playlist is not in your Spotify lists.")),
    }
}

/// What `GET /api/spotify/artists` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct SpotifyArtistsAnswer {
    artists: Vec<cratarr_requests::app::spotify::marks::ArtistView>,
}

/// Spotify's artists, of `?status=` and its Filter sheet's switches on (`switch`).
async fn spotify_artists(ctx: Ctx, Query(f): Query<SpotifyFilter>, RawQuery(q): RawQuery) -> Result<Json<SpotifyArtistsAnswer>, ApiError> {
    let on = switches_of(q.as_deref(), "spotify")?;
    let artists = spotify_blocking(&ctx, move |sp, a| cratarr_requests::app::spotify::artists(&sp, &a, f.status.as_deref(), &on)).await?;
    Ok(Json(SpotifyArtistsAnswer { artists }))
}

/// An item's picture: Spotify's (or Cover Art Archive's) relayed, or Cratarr's own cover of the album it matched.
async fn spotify_cover(ctx: Ctx, Path((kind, id)): Path<(String, String)>) -> Result<Response, ApiError> {
    use cratarr_requests::app::spotify::Picture;
    let picture = spotify_blocking(&ctx, move |sp, a| cratarr_requests::app::spotify::picture(&sp, &a, &kind, &id)).await?;
    let url = match picture {
        None => return Ok(StatusCode::NOT_FOUND.into_response()),
        Some(Picture::Own(source, album)) => {
            let to = format!("/api/cover/{}/{}", urlencoding_lite(&source), urlencoding_lite(&album));
            return Ok(axum::response::Redirect::to(&to).into_response());
        }
        Some(Picture::Remote(url)) if cratarr_requests::app::spotify::relayable(&url) => url,
        Some(Picture::Remote(_)) => return Ok(StatusCode::NOT_FOUND.into_response()),
    };
    // A picture through the outside sources' gate (OS1), for the person whose page shows it: a listed page's (OS2,
    // `tests/outside_gate.rs`), relayed as it is asked.
    let Ok(r) = cratarr_outside::app::outside::picture(cratarr_outside::app::outside::Image::Cover, cratarr_outside::app::outside::By::listed_page(&ctx.app.outside()), |c| c.get(&url)).await else { return Ok(StatusCode::BAD_GATEWAY.into_response()) };
    if !r.status().is_success() {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    let kind = r.headers().get(header::CONTENT_TYPE).cloned().unwrap_or(HeaderValue::from_static("image/jpeg"));
    // An image, read in pieces and cut at the covers' cap (O1, Y11): a longer one is refused, never held whole.
    let Ok(bytes) = cratarr_store::app::reach::read_image(r, cratarr_records::app::cover_cache::MOST_BYTES).await else { return Ok(StatusCode::BAD_GATEWAY.into_response()) };
    Ok(([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=86400"))], bytes).into_response())
}

/// A short text safe in a page address.
pub(crate) fn urlencoding_lite(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// A listening service switched on or off, its sign-in kept.
async fn scrobble_on(ctx: Ctx, Path(target): Path<String>, Json(b): Json<SwitchedOn>) -> Result<StatusCode, ApiError> {
    switched(&ctx, target, b.on).await
}

/// ListenBrainz switched, at its own path (0.19.6, #1).
async fn listenbrainz_on(ctx: Ctx, Json(b): Json<SwitchedOn>) -> Result<StatusCode, ApiError> {
    switched(&ctx, cratarr_listening::app::scrobble::LISTENBRAINZ.to_string(), b.on).await
}

/// Last.fm switched, at its own path (0.19.6, #1).
async fn lastfm_on(ctx: Ctx, Json(b): Json<SwitchedOn>) -> Result<StatusCode, ApiError> {
    switched(&ctx, cratarr_listening::app::scrobble::LASTFM.to_string(), b.on).await
}

/// `target` switched on or off for the account signed in: 404 where it has no such service.
async fn switched(ctx: &Ctx, target: String, on: bool) -> Result<StatusCode, ApiError> {
    let (serve, account) = scrobbler(ctx)?;
    let found = cratarr_core::run::spawn_blocking(move || serve.userdata.set_scrobble_on(&account, &target, on))
        .await
        .map_err(scrobble_refused)?
        .map_err(|e| scrobble_refused(format!("{e:#}")))?;
    Ok(if found { StatusCode::NO_CONTENT } else { StatusCode::NOT_FOUND })
}

/// A listening service disconnected, with what waited for it.
async fn scrobble_forget(ctx: Ctx, Path(target): Path<String>) -> Result<StatusCode, ApiError> {
    forgotten(&ctx, target).await
}

/// ListenBrainz disconnected, at its own path (0.19.6, #1).
async fn listenbrainz_forget(ctx: Ctx) -> Result<StatusCode, ApiError> {
    forgotten(&ctx, cratarr_listening::app::scrobble::LISTENBRAINZ.to_string()).await
}

/// Last.fm disconnected, at its own path (0.19.6, #1).
async fn lastfm_forget(ctx: Ctx) -> Result<StatusCode, ApiError> {
    forgotten(&ctx, cratarr_listening::app::scrobble::LASTFM.to_string()).await
}

/// `target` disconnected for the account signed in, with what waited for it.
async fn forgotten(ctx: &Ctx, target: String) -> Result<StatusCode, ApiError> {
    let (serve, account) = scrobbler(ctx)?;
    cratarr_core::run::spawn_blocking(move || serve.userdata.forget_scrobble_target(&account, &target)).await.map_err(scrobble_refused)?.map_err(|e| scrobble_refused(format!("{e:#}")))?;
    Ok(StatusCode::NO_CONTENT)
}

/// A Last.fm import as asked: whose scrobbles, and the API key made at Last.fm (else the one kept last time).
#[derive(Deserialize)]
struct LastFmImport {
    user: String,
    #[serde(default)]
    key: Option<String>,
    /// What comes in (0.9.2): the scrobbles, the loves, and whether un-loved tracks stop being favourites (not unless
    /// asked).
    #[serde(default)]
    what: cratarr_listening::app::lastfm::Choice,
}

/// What a Last.fm import keeps for next time, per Cratarr account: the Last.fm user and the API key (decision 0067).
#[derive(serde::Serialize, Deserialize)]
struct LastFmKept {
    user: String,
    key: String,
}

fn lastfm_choice(account: &str) -> String {
    format!("lastfm:{account}")
}

/// Whose import, whose scrobbles and how Cratarr asks: with the account's own Last.fm sign-in (Connections) where it
/// has one, which also reads a private history; else with the key given (kept for next time), else the one kept.
async fn lastfm_who(ctx: &Ctx, b: LastFmImport) -> Result<(Arc<cratarr_served::serve::Serve>, String, String, cratarr_listening::app::lastfm::Auth), ApiError> {
    let serve = ctx.serve()?;
    let account = ctx.account().ok_or_else(|| ToggleError::Refused("Sign in first: the history is an account's own.".into()))?;
    let user = b.user.trim().to_string();
    if user.is_empty() {
        return Err(ToggleError::Refused("Say whose Last.fm scrobbles.".into()).into());
    }
    let (ud, choice) = (serve.userdata.clone(), lastfm_choice(account.as_str()));
    let given = b.key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
    let key = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<Option<String>> {
        let kept = ud.import_choice(&choice)?.and_then(|c| serde_json::from_str::<LastFmKept>(&c).ok()).map(|k| k.key);
        let key = given.or(kept);
        if let Some(k) = &key {
            ud.set_import_choice(&choice, &serde_json::to_string(&LastFmKept { user: user.clone(), key: k.clone() })?)?;
        }
        Ok(key)
    })
    .await
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    let (ud, a) = (serve.userdata.clone(), account.clone());
    let signed = cratarr_core::run::spawn_blocking(move || ud.scrobble_secret(&a, cratarr_listening::app::scrobble::LASTFM))
        .await
        .ok()
        .and_then(Result::ok)
        .flatten()
        .and_then(|s| serde_json::from_str::<cratarr_listening::app::scrobble::Secret>(&s).ok())
        .and_then(|s| Some((s.api_key?, s.session?, s.api_secret?)));
    let auth = match (signed, key) {
        (Some((key, session, secret)), _) => cratarr_listening::app::lastfm::Auth { key, signed: Some((session, secret)), source: cratarr_outside::app::outside::Source::LastFmAccount },
        (None, Some(key)) => cratarr_listening::app::lastfm::Auth { key, signed: None, source: cratarr_outside::app::outside::Source::LastFmAccount },
        (None, None) => {
            return Err(ToggleError::Refused("Last.fm needs an API key: make one at last.fm/api/account/create, or connect Last.fm under Tracking.".into()).into());
        }
    };
    Ok((serve, account.to_string(), b.user.trim().to_string(), auth))
}

/// What `GET /api/history/lastfm` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct LastFmAnswer {
    user: Option<String>,
    key: bool,
}

/// The Last.fm user an account imported last, and whether a key is kept (never the key).
async fn lastfm_kept(ctx: Ctx) -> Result<Json<LastFmAnswer>, ApiError> {
    let serve = ctx.serve()?;
    let account = ctx.account().ok_or_else(|| ToggleError::Refused("Sign in first: the history is an account's own.".into()))?;
    let ud = serve.userdata.clone();
    let kept = cratarr_core::run::spawn_blocking(move || ud.import_choice(&lastfm_choice(account.as_str())))
        .await
        .ok()
        .and_then(Result::ok)
        .flatten()
        .and_then(|c| serde_json::from_str::<LastFmKept>(&c).ok());
    Ok(Json(LastFmAnswer { user: kept.as_ref().map(|k| k.user.clone()), key: kept.is_some() }))
}

async fn import_lastfm(ctx: Ctx, Json(b): Json<LastFmImport>) -> super::common::StartedAnswer {
    bring_lastfm(&ctx, b, false).await
}

async fn preview_lastfm(ctx: Ctx, Json(b): Json<LastFmImport>) -> super::common::StartedAnswer {
    bring_lastfm(&ctx, b, true).await
}

async fn bring_lastfm(ctx: &Ctx, b: LastFmImport, preview: bool) -> super::common::StartedAnswer {
    let what = b.what;
    if !what.scrobbles && !what.loves {
        return Err(ToggleError::Refused("Choose the scrobbles, the loved tracks, or both.".into()).into());
    }
    // The scrobbles are listening; the loved tracks are favourites, and come in either way.
    if what.scrobbles && !preview {
        keeps_history(ctx)?;
    }
    let (serve, account, user, auth) = lastfm_who(ctx, b).await?;
    started(cratarr_runner::spawn("import:lastfm", &account.clone(), preview, move |h| async move {
        // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
        let by = cratarr_outside::app::outside::By::job(&serve.outside(), h.job());
        cratarr_listening::app::lastfm::bring(&serve, &account, &user, &auth, what, preview, &progress_of(h), by).await
    }))
}

/// Everything imported from Last.fm out of the account again: its scrobbles, the stars its loved tracks set.
async fn undo_lastfm(ctx: Ctx, Json(b): Json<LastFmImport>) -> Result<Json<cratarr_listening::app::lastfm::Undone>, ApiError> {
    let serve = ctx.serve()?;
    let account = ctx.account().ok_or_else(|| ToggleError::Refused("Sign in first: the history is an account's own.".into()))?;
    let user = b.user.trim().to_string();
    let undone = cratarr_core::run::spawn_blocking(move || cratarr_listening::app::lastfm::undo(&serve, account.as_str(), &user))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(undone))
}

#[derive(Deserialize)]
struct FileImport {
    /// The file's name, which says what kind it is.
    name: String,
    #[serde(default)]
    preview: bool,
}

/// A file into the asking account (decision 0067, step 4): its listens into the history, or a playlist of it; the file
/// is the body, kept nowhere.
async fn import_file(ctx: Ctx, Query(q): Query<FileImport>, body: axum::body::Bytes) -> super::common::StartedAnswer {
    let app = ctx.app.clone();
    let serve = ctx.serve()?;
    let account = ctx.account().ok_or_else(|| ToggleError::Refused("Sign in first: an import is an account's own.".into()))?;
    started(cratarr_runner::spawn("import:file", account.clone().as_str(), q.preview, move |h| async move {
        cratarr_app::app::import_files::import(&app, &serve, &account, &q.name, &body, q.preview, &progress_of(h), &ctx.acting).await
    }))
}

#[derive(Deserialize)]
struct FileUndo {
    /// The listens imported from such files.
    from: cratarr_app::app::import_files::ImportedFrom,
}

/// What `DELETE /api/import/file` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct UndoFileImportAnswer {
    removed: usize,
}

/// The listens imported from files of one kind out of the account's history again.
async fn undo_file(ctx: Ctx, Query(q): Query<FileUndo>) -> Result<Json<UndoFileImportAnswer>, ApiError> {
    let serve = ctx.serve()?;
    let account = ctx.account().ok_or_else(|| ToggleError::Refused("Sign in first: an import is an account's own.".into()))?;
    let context = cratarr_app::app::import_files::context(q.from);
    let removed = cratarr_core::run::spawn_blocking(move || serve.userdata.forget_heard(&account, &context))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(UndoFileImportAnswer { removed }))
}

/// What `DELETE /api/history/listenbrainz` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct UndoListenBrainzAnswer {
    removed: usize,
    unstarred: usize,
}

/// Every listen imported from ListenBrainz out of the account's history again.
async fn undo_listenbrainz(ctx: Ctx) -> Result<Json<UndoListenBrainzAnswer>, ApiError> {
    let serve = ctx.serve()?;
    let account = ctx.account().ok_or_else(|| ToggleError::Refused("Sign in first: the history is an account's own.".into()))?;
    // SCENARIOS-LF LF.8: and the stars its loves set, for the user imported from last.
    let (removed, unstarred) = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<(usize, usize)> {
        let removed = cratarr_listening::app::listenbrainz::undo(&serve, account.as_str())?;
        let user = serve.userdata.import_choice(&listenbrainz_choice(account.as_str()))?;
        let unstarred = match user {
            Some(u) => cratarr_listening::app::listenbrainz::undo_loves(&serve, account.as_str(), &u)?,
            None => 0,
        };
        Ok((removed, unstarred))
    })
    .await
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(UndoListenBrainzAnswer { removed, unstarred }))
}

async fn taste_profile(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(q): Query<TasteQuery>) -> Result<Json<cratarr_base::app::taste::TasteView>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let without: Vec<String> = q.without.as_deref().unwrap_or("").split(',').filter(|s| !s.is_empty()).map(str::to_string).collect();
    Ok(Json(app.crates.taste(q.source.as_deref(), &without, q.period.unwrap_or(cratarr_base::app::history::Period::All), acting).await?))
}

#[derive(Deserialize)]
struct PlayEvents {
    events: Vec<cratarr_listening::app::plays::PlayEvent>,
}

/// Plays a player tells, late too (decision 0033, step 4): each counted once; the answer names those it may forget.
#[derive(Deserialize)]
struct ListeningQuery {
    period: Option<cratarr_base::app::history::Period>,
    /// The page's time zone: seconds east of UTC (its days begin at its midnight).
    #[serde(default)]
    tz: i64,
    /// The server followed, for the libraries switched on (`without` in the raw query).
    source: Option<String>,
}

/// Insights' Listening (decision 0065): the asking account's listening over a week, a month or a year, of the tracks in
/// the libraries switched on (`without`, Insights' switches).
async fn history_listening(ctx: Ctx, Query(q): Query<ListeningQuery>, RawQuery(raw): RawQuery) -> Result<Json<cratarr_base::app::history::Listening>, ApiError> {
    use cratarr_base::{app::history, app::history::Period, app::history::SongFacts};
    let app = ctx.app.clone();
    let served = ctx.serve()?;
    let user = ctx.account().or_else(|| served.users.owner().map(AccountId::from_raw) /* I2: api next */).ok_or_else(|| ToggleError::Refused("Nobody is signed in.".into()))?;
    let period = q.period.unwrap_or(Period::Week);
    let tz = q.tz.clamp(-14 * 3600, 14 * 3600);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    // Back far enough for its taste over time (further than the period), whatever the time zone.
    let since = period.reaches_back(now);
    let on = app.insights.folders_on(q.source.as_deref(), &without_of(raw.as_deref()));
    let listening = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<history::Listening> {
        let (mut rows, log_from) = history::heard(&served.userdata, user.as_str(), since)?;
        if let Some(on) = on {
            let mut ids: Vec<String> = rows.iter().map(|r| r.song.clone()).collect();
            ids.sort();
            ids.dedup();
            let folders = served.library.song_folders(&ids)?;
            rows.retain(|r| folders.get(&r.song).is_some_and(|found| found.iter().any(|f| on.contains(f))));
        }
        let mut ids: Vec<String> = rows.iter().map(|r| r.song.clone()).collect();
        ids.sort();
        ids.dedup();
        let facts = served
            .library
            .songs_by_id(&ids)?
            .into_iter()
            .map(|s| (s.id.clone(), SongFacts { title: s.title, artist: s.artist, album: s.album, album_id: s.album_id, genre: s.genre }))
            .collect();
        Ok(history::listening(&rows, &facts, period, now, tz, log_from))
    })
    .await
    .map_err(anyhow::Error::from)
    .and_then(|r| r)
    .map_err(ToggleError::from)?;
    Ok(Json(listening))
}

async fn plays(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Json(p): Json<PlayEvents>) -> Json<cratarr_listening::app::plays::PlaysAnswer> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let playing = &app.playing;
    let done = app.plays.take_with(p.events, |e| async move { playing.hear(&e, acting).await.map_err(|e| e.to_string()) }).await;
    // Home's Jump back in shows the plays now, not when its keep runs out (0.12.3: Home's Jump back in asked dozens of
    // times a minute, 2026-10-31).
    if !done.is_empty() {
        app.home_back_heard(acting);
    }
    Json(cratarr_listening::app::plays::PlaysAnswer { done })
}
