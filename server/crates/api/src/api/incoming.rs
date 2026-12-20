use cratarr_domain::ids::AccountId;
use std::sync::Arc;
use axum::{Json, Router};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use serde_json::json;
use cratarr_app::app::App;
use cratarr_store::app::error::ToggleError;
use crate::ctx::Ctx;
use super::common::{ApiError, Follow, NamedCopy, discoverer, own_album, refused, refused_as_said, want_read};

pub(crate) fn routes() -> Router<Arc<App>> {
    Router::new()
        // The conversion queue (G8): an administrator's every job, a user's their own.
        .route("/api/incoming/jobs", get(incoming_jobs))
        .route("/api/changes", get(changes))
        .route("/api/incoming", get(incoming))
        .route("/api/undo", post(undo))
        .route("/api/requests/want", post(want_album))
        .route("/api/bandcamp/find", get(bandcamp_find))
        .route("/api/requests", get(requests))
        .route("/api/requests/watching", get(requests_watching))
        .route("/api/requests/more", get(requests_more))
        .route("/api/requests/{id}", get(request_story))
        .route("/api/requests/{id}/cancel", post(requests_cancel))
        .route("/api/requests/{id}/ask-lidarr", post(requests_ask_lidarr))
        .route("/api/requests/{id}/accept", post(requests_accept))
}

pub(crate) fn admin_routes() -> Router<Arc<App>> {
    Router::new()
            .route("/api/incoming/delete/{source}/{album}", post(delete_incoming))
            // SE1b, Health's stuck changes: a stuck step tried again now, or its change dropped (its done steps undone where they can be).
            .route("/api/changes/{token}/retry", post(change_retry))
            .route("/api/changes/{token}/drop", post(change_drop))
            .route("/api/incoming/keep/{source}/{album}", get(keep_preview).post(keep_incoming))
            .route("/api/incoming/replace/{source}/{album}", get(replace_preview).post(replace_incoming))
            .route("/api/incoming/jobs/{id}/cancel", post(cancel_job))
            // Every change to the library's files (decision 0092): a kind's review sheet and its apply, the runs, a
            // run as written, its Undo.
            .route("/api/file-changes/plans/{kind}", get(file_change_plan))
            .route("/api/file-changes/plans/{kind}/apply", post(file_change_apply))
            .route("/api/file-changes/runs", get(file_change_runs))
            .route("/api/file-changes/runs/{id}", get(file_change_run))
            .route("/api/file-changes/runs/{id}/undo", post(file_change_undo))
            .route("/api/intake/waiting", get(intake_waiting))
            .route("/api/track-search", post(start_track_search))
            .route("/api/track-search/{id}", get(track_search))
            .route("/api/track-search/{id}/fetch", post(start_track_fetch))
            .route("/api/track-fetch/{id}", get(track_fetch).delete(drop_track_fetch))
            .route("/api/track-fetch/{id}/add", post(add_fetched_track))
            // Bulk intake of missing tracks (0.13): searched in turn, approved many at once.
            .route("/api/track-intake", get(track_intake).post(track_intake_add).delete(track_intake_clear))
            .route("/api/track-intake/approve", post(track_intake_approve))
            .route("/api/track-intake/{id}", axum::routing::delete(track_intake_drop))
            .route("/api/track-intake/{id}/now", post(track_intake_now))
            // Soulseek in Cratarr (0.15): Lidarr's Wanted searched, whole records fetched on a tick.
            .route("/api/soulseek", get(soulseek).delete(soulseek_clear))
            .route("/api/soulseek/approve", post(soulseek_approve))
            .route("/api/soulseek/{id}/now", post(soulseek_now))
            // An administrator's word on a refused track (SKR3.3, SKR3.7): take its kept copy, or let it go.
            .route("/api/soulseek/{id}/track", post(soulseek_track))
            .route("/api/soulseek/{id}", axum::routing::delete(soulseek_drop))
            .route("/api/track-files", get(track_files))
            .route("/api/track-files/fetch", post(start_file_fetch))
}

async fn incoming(State(app): State<Arc<App>>, Query(f): Query<Follow>) -> Json<cratarr_incoming::app::incoming::IncomingView> {
    Json(app.incoming.list(f.source.as_deref()).await)
}

async fn delete_incoming(ctx: Ctx, Path((source, album)): Path<(String, String)>, body: Option<Json<NamedCopy>>) -> Result<Json<cratarr_incoming::app::incoming::DeleteResult>, ApiError> {
    let b = body.map(|Json(b)| b).unwrap_or_default();
    crate::serve::views::record::decided(&ctx, &source, &album, cratarr_domain::record::Handler::DeleteArrival, b.from.as_deref(), None, &ctx.acting).await?;
    Ok(Json(ctx.app.incoming.delete(&source, &album, b.from.as_deref(), &ctx.acting).await?))
}

/// Which copy Replace brings in (`from`) and the main library whose copy it takes the place of (`to`; none: the one
/// matched); and what stands in for a missing release year (the page asks for it).
#[derive(Deserialize, Default)]
struct ReplaceWhat {
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    to: Option<String>,
    #[serde(default)]
    year: Option<String>,
}

/// Which copy Keep adds (`from`), where it puts it (0101 point 2): a main library's id, else the server's first main
/// library (`keep_to`); and the year when the album's tags lack it.
#[derive(Deserialize, Default)]
struct KeepInto {
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    to: Option<String>,
    #[serde(default)]
    year: Option<String>,
}

async fn keep_preview(
    State(app): State<Arc<App>>,
    Path((source, album)): Path<(String, String)>,
    Query(q): Query<KeepInto>,
) -> Result<Json<cratarr_incoming::app::incoming::KeepPreview>, ApiError> {
    Ok(Json(app.incoming.keep_preview(&source, &album, q.from.as_deref(), q.to.as_deref(), q.year.as_deref()).await?))
}

async fn keep_incoming(ctx: Ctx, Path((source, album)): Path<(String, String)>, body: Option<Json<KeepInto>>) -> Result<Json<cratarr_incoming::app::incoming::KeepResult>, ApiError> {
    let b = body.map(|Json(b)| b).unwrap_or_default();
    crate::serve::views::record::decided(&ctx, &source, &album, cratarr_domain::record::Handler::Keep, b.from.as_deref(), b.to.as_deref(), &ctx.acting).await?;
    Ok(Json(ctx.app.incoming.keep(&source, &album, b.from.as_deref(), b.to.as_deref(), b.year.as_deref(), &ctx.acting).await?))
}

async fn replace_preview(
    State(app): State<Arc<App>>,
    Path((source, album)): Path<(String, String)>,
    Query(q): Query<ReplaceWhat>,
) -> Result<Json<cratarr_incoming::app::ReplacePreview>, ApiError> {
    Ok(Json(app.replace_preview(&source, &album, q.from.as_deref(), q.to.as_deref(), q.year.as_deref()).await?))
}

/// Replace's ask (0.9.5): the copies as `ReplaceWhat` names them, the year where the tags lack it, and the cover: `keep`
/// the one in Music (the default, the owner's choice), or the `new` copy's.
#[derive(Deserialize, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct ReplaceBody {
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    from: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    to: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    year: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    cover: Option<String>,
    /// Replace and carry over (0.9.7): the album's MusicBrainz ids and numbers written into the new copy first.
    #[serde(default)]
    #[cfg_attr(test, ts(as = "Option<bool>", optional))]
    carry: bool,
    /// From someone's own music (RY01, OQ-G): what its sheet showed, its folder and counts, met again or refused.
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    folder: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    tracks: Option<usize>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    added: Option<usize>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    files: Option<usize>,
    /// Which own copy its sheet showed, by its folder (RF10).
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    from_dir: Option<String>,
}

async fn replace_incoming(ctx: Ctx, Path((source, album)): Path<(String, String)>, body: Option<Json<ReplaceBody>>) -> Result<Json<cratarr_incoming::app::incoming::KeepResult>, ApiError> {
    let b = body.map(|Json(b)| b).unwrap_or_default();
    crate::serve::views::record::decided(&ctx, &source, &album, cratarr_domain::record::Handler::Replace, b.from.as_deref(), b.to.as_deref(), &ctx.acting).await?;
    let app = ctx.app.clone();
    if !matches!(b.cover.as_deref(), None | Some("keep" | "new")) {
        return Err(ToggleError::Refused("cover is keep or new".into()).into());
    }
    let sheet = match (b.folder, b.tracks, b.added, b.files) {
        (Some(folder), Some(tracks), Some(added), Some(files)) => Some(cratarr_incoming::app::ReplaceSheet { folder, tracks, added, files }),
        _ => None,
    };
    let ask = cratarr_incoming::app::albums::ReplaceAsk { from: b.from.as_deref(), to: b.to.as_deref(), year: b.year.as_deref(), cover: b.cover.as_deref(), carry: b.carry, sheet, from_dir: b.from_dir.as_deref() };
    Ok(Json(app.replace_album(&source, &album, ask, &ctx.acting).await?))
}

/// Albums waiting for their hi-res files to be converted before Keep or Replace, and those just finished.
async fn incoming_jobs(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>) -> Json<Vec<cratarr_incoming::app::JobView>> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let account = app.served.as_ref().and_then(|s| s.account_for(acting));
    Json(cratarr_incoming::app::incoming::shown_jobs(app.incoming.jobs(), account.as_ref().map(AccountId::as_str), cratarr_served::serve::access::administering(app.served.as_deref(), acting)))
}

async fn cancel_job(State(app): State<Arc<App>>, Path(id): Path<u64>) -> Result<Json<()>, ApiError> {
    Ok(Json(app.incoming.cancel(id).await?))
}

/// One action's undo tokens (decision 0026): one, or one per playlist of an action on several; by token, its parts (a run's
/// or an album action's albums, a batch's items: SCENARIOS-GF §0).
#[derive(Deserialize)]
struct UndoRequest {
    tokens: Vec<String>,
    #[serde(default)]
    parts: std::collections::HashMap<String, Vec<String>>,
}

/// The one undo (decision 0026): every token an action returned, undone newest first. Playlist and crate changes
/// answer with their redo tokens, in the order they were made: undone newest first in turn, the redo does the action
/// again in its own order (an edit before the rename that followed it). Incoming's tokens (its event ids) answer with
/// the albums' titles, and are the administrators' to undo, as their changes are (decision 0051), and each account's own (X5).
///
/// The one path's tokens (`j…`, GF) go to its one Undo (`Commands::undo`), each judged by the one rule of who may undo: one token
/// refused answers its status in §0's one shape (`{error, why?}`); otherwise `{undone, refused, rev}`, with `redo` the undone ones'
/// Redo tokens. The kinds not on the path yet keep their own tokens here, as before, until GF's rest moves them.
async fn undo(ctx: Ctx, Json(req): Json<UndoRequest>) -> Result<Response, ApiError> {
    // Its answers' types (TYPED-CONTRACT-T1 rank 9): the page's one shape of each.
    use cratarr_base::app::commands::{UndoRefused, UndoReply};
    let app = ctx.app.clone();
    let (ours, theirs): (Vec<String>, Vec<String>) = req.tokens.iter().cloned().partition(|t| cratarr_base::app::commands::on_the_path(t));
    let mut path = None;
    if !ours.is_empty() {
        let serve = ctx.serve()?;
        let a = app.commands.undo(&cratarr_base::app::requests_base::viewer(&serve, &ctx.acting), &ours, &req.parts).await;
        if req.tokens.len() == 1
            && req.parts.is_empty()
            && let Some(r) = a.refused.first()
        {
            let status = StatusCode::from_u16(r.status).unwrap_or(StatusCode::CONFLICT);
            return Ok((status, Json(UndoRefused { error: r.error.clone(), why: r.why.clone() })).into_response());
        }
        path = Some(a);
    }
    // Playlists' and crates' (`c…`) and Discover's (`d…`, the signed-in account's own) are anyone's; Incoming's an administrator's,
    // or the account's own (X5: a user's Add to or Delete of their request, by the account the journal names).
    if !cratarr_served::serve::access::administering(ctx.served.as_deref(), &ctx.acting) {
        let me = (&ctx.acting).account().map(ToString::to_string);
        if theirs.iter().filter(|t| !t.starts_with('c') && !t.starts_with('d') && !t.starts_with('q')).any(|t| me.is_none() || app.incoming.done_by(t) != me) {
            return Err(ToggleError::Forbidden("That isn't yours to undo.".into()).into());
        }
    }
    let (mut redo, mut restored) = (Vec::new(), Vec::new());
    for token in theirs.iter().rev() {
        if token.starts_with('d') {
            let (serve, account) = discoverer(&ctx)?;
            let t = token.clone();
            redo.push(
                cratarr_core::run::spawn_blocking(move || cratarr_records::app::discover::undo(&serve, account.as_str(), &t))
                    .await
                    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
                    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?,
            );
        } else if token.starts_with('q') {
            // Accept as delivered's (K7, P39): its asker's own or one who answers requests', said by its rule.
            let (serve, account) = discoverer(&ctx)?;
            redo.push(cratarr_requests::app::requests::undo_accept(&app, &serve, &account, token, &ctx.acting).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?);
        } else if token.starts_with('c') {
            redo.extend(app.playlists.undo(token, &ctx.acting).await?);
        } else {
            restored.push(app.incoming.undo(token, &ctx.acting).await?);
        }
    }
    let Some(a) = path else { return Ok(Json(UndoReply { redo, restored, undone: None, refused: None, rev: None }).into_response()) };
    redo.extend(a.undone.iter().filter_map(|u| u.redo.clone()));
    Ok(Json(UndoReply { redo, restored, undone: Some(a.undone), refused: Some(a.refused), rev: Some(a.rev) }).into_response())
}

/// What changed since a device last looked (decision 0087): `?since=<rev>&kinds=playlist,favourite,rating,excluded`; `index`
/// among the kinds with `&index=<rev>`, where the library's log stands for a device at that rev.
#[derive(Deserialize)]
struct ChangesQuery {
    since: Option<i64>,
    kinds: Option<String>,
    index: Option<i64>,
}

async fn changes(ctx: Ctx, Query(q): Query<ChangesQuery>) -> Result<Json<cratarr_base::app::changes::Changes>, ApiError> {
    Ok(Json(cratarr_base::app::changes::read(&ctx.app, ctx.serve()?, q.since, q.kinds.as_deref(), q.index, &ctx.acting).await?))
}

#[derive(Deserialize)]
struct WantAlbum {
    /// The record wanted (C49b), a record not had a page shows: its id as the lists serve it (`al-<n>`, W1), any other refused.
    /// Else by its release group, its Bandcamp page, then its names below.
    #[serde(default)]
    record: Option<String>,
    #[serde(default)]
    release_group: Option<String>,
    #[serde(default)]
    artist: String,
    #[serde(default)]
    album: String,
    #[serde(default)]
    year: Option<i32>,
    #[serde(default)]
    cover: Option<String>,
    /// Its Bandcamp album page, where the card knows it (R22, N2): a record Bandcamp alone lists is judged by Bandcamp's list.
    #[serde(default)]
    page: Option<String>,
}

/// Any album wanted (0.9.3: an artist's missing album), as Discover's Want: a request, handed to Lidarr where the
/// account may.
async fn want_album(ctx: Ctx, Json(b): Json<WantAlbum>) -> Result<Json<super::common::WantAlbumAnswer>, ApiError> {
    let app = ctx.app.clone();
    let (serve, account) = discoverer(&ctx)?;
    let r = match b.record.as_deref() {
        Some(id) => {
            let record = cratarr_library::ids::record_number(id).ok_or_else(|| ToggleError::Refused("That is not a record's id.".into()))?;
            cratarr_requests::app::requests::ask_record(&app, &serve, &account, record, &ctx.acting).await
        }
        None => {
            // Its page made plain (W1): an album's page on Bandcamp, else refused.
            let page = match b.page.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
                Some(p) => Some(cratarr_store::bandcamp_ids::album_page(p).ok_or_else(|| ToggleError::Refused("That is not an album's page on Bandcamp.".into()))?),
                None => None,
            };
            cratarr_requests::app::requests::ask_album(&app, &serve, &account, b.release_group, b.artist.trim(), b.album.trim(), b.year, b.cover, page, &ctx.acting).await
        }
    }
    .map_err(refused_as_said)?;
    let task = want_read(&serve, account.as_str(), r.record).await;
    // Where it stands with it (G11), as every view reads it; the record's read beside it, where one runs (LK.P3).
    Ok(Json(super::common::WantAlbumAnswer { request: cratarr_requests::app::requests::as_viewed(&app, &serve, &account, r, &ctx.acting).await, task }))
}

/// An album's Bandcamp page asked for (its artist's and its title's words the page sends besides are read by nothing: never a search).
#[derive(Deserialize)]
struct FindOnBandcamp {
    #[serde(default)]
    release_group: Option<String>,
}

/// What `GET /api/bandcamp/find` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct FindOnBandcampAnswer {
    page: Option<String>,
}

/// An album's page on Bandcamp by a link (0.9.3; ENT.15, ENT.16), or null.
async fn bandcamp_find(ctx: Ctx, Query(q): Query<FindOnBandcamp>) -> Result<Json<FindOnBandcampAnswer>, ApiError> {
    let serve = ctx.serve()?;
    // By a link alone (ENT.15, ENT.16, LK.D1 (f)): the page a record of the release group holds, never a search; nothing asked.
    let page = match q.release_group.as_deref().map(str::trim).filter(|g| !g.is_empty()) {
        Some(group) => {
            let (cat, group) = (serve.catalogue().clone(), group.to_string());
            cratarr_core::run::spawn_blocking(move || cratarr_records::app::discover::bandcamp_page_held(&cat, &group)).await.map_err(anyhow::Error::from).and_then(|r| r).map_err(ToggleError::from)?
        }
        None => None,
    };
    let page = cratarr_outside::bandcamp::shown_each(serve.catalogue(), vec![page]).await.pop().flatten();
    Ok(Json(FindOnBandcampAnswer { page }))
}

/// Which list reads on, from which request (issue #2: a cursor, the last one shown).
#[derive(Deserialize)]
struct MoreQuery {
    list: cratarr_requests::app::requests::Which,
    before: i64,
}

/// More of a Requests list (issue #2): the next requests older than the last one shown.
async fn requests_more(ctx: Ctx, Query(q): Query<MoreQuery>) -> Result<Json<Vec<cratarr_base::app::requests_base::View>>, ApiError> {
    let app = ctx.app.clone();
    let (serve, account) = discoverer(&ctx)?;
    Ok(Json(cratarr_requests::app::requests::more(&app, &serve, account.as_str(), q.list, q.before, &ctx.acting).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?))
}

/// The Requests page (decision 0070): the account's requests, everyone's waiting ones for those who answer them.
pub(crate) async fn requests(ctx: Ctx) -> Result<Json<cratarr_requests::app::requests::Listing>, ApiError> {
    let app = ctx.app.clone();
    let (serve, account) = discoverer(&ctx)?;
    Ok(Json(cratarr_requests::app::requests::list(&app, &serve, account.as_str(), &ctx.acting).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?))
}

/// What Lidarr is looking for and fetching now; `null` without Lidarr.
async fn requests_watching(ctx: Ctx) -> Result<Json<serde_json::Value>, ApiError> {
    let app = ctx.app.clone();
    discoverer(&ctx)?;
    // Lidarr's queue is an administrator's to read (W6): others read their requests' states.
    if !cratarr_served::serve::access::administering(ctx.served.as_deref(), &ctx.acting) {
        return Ok(Json(serde_json::Value::Null));
    }
    let w = cratarr_requests::app::requests::watching(&app).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(json!(w)))
}

/// What a request's story answers where there is none for the caller (RQ01.1): a request that does not exist, and another account's,
/// alike.
const NO_SUCH_REQUEST: &str = "There is no such request.";

/// A request's story (RQ01): its asker's and the administrators'; anyone else is answered as for a request that does not exist.
async fn request_story(ctx: Ctx, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let app = ctx.app.clone();
    let (serve, account) = discoverer(&ctx)?;
    let story = cratarr_requests::app::requests::story(&app, &serve, &account, id, &ctx.acting).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(match story {
        Some(s) => Json(s).into_response(),
        None => refused(StatusCode::NOT_FOUND, NO_SUCH_REQUEST),
    })
}

/// A request taken back.
async fn requests_cancel(ctx: Ctx, Path(id): Path<i64>) -> Result<StatusCode, ApiError> {
    let app = ctx.app.clone();
    let (serve, account) = discoverer(&ctx)?;
    cratarr_requests::app::requests::cancel(&app, &serve, &account, id, &ctx.acting).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(StatusCode::NO_CONTENT)
}

/// "Ask Lidarr again" (DW13'' (b)): a request Lidarr didn't take handed to Lidarr alone again; the request as the pages show it now.
async fn requests_ask_lidarr(ctx: Ctx, Path(id): Path<i64>) -> Result<Json<cratarr_base::app::requests_base::View>, ApiError> {
    let app = ctx.app.clone();
    let (serve, account) = discoverer(&ctx)?;
    cratarr_requests::app::requests::ask_lidarr_by_hand(&app, &serve, &account, id, &ctx.acting).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    use cratarr_core::run::Blocking as _;
    let r = serve.userdata.blocking(move |ud| ud.request(id)).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?.ok_or_else(|| ToggleError::Refused("That request is gone".into()))?;
    Ok(Json(cratarr_requests::app::requests::as_viewed(&app, &serve, &account, r, &ctx.acting).await))
}

/// What Accept as delivered answers (K7): its undo, the requests' own token (not a Change's, so a string).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct AcceptAnswer {
    undo: String,
}

/// Accept as delivered (K7, P37): a Want whose copy, placed for its record, arrived short, delivered by hand; its undo token.
async fn requests_accept(ctx: Ctx, Path(id): Path<i64>) -> Result<Json<AcceptAnswer>, ApiError> {
    let app = ctx.app.clone();
    let (serve, account) = discoverer(&ctx)?;
    let undo = cratarr_requests::app::requests::accept_short(&app, &serve, &account, id, &ctx.acting).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(AcceptAnswer { undo }))
}

#[derive(Deserialize)]
struct TrackRef {
    source: String,
    id: String,
}

#[derive(Deserialize)]
struct TrackSearch {
    album: TrackRef,
    recording: String,
    #[serde(default)]
    replace: Option<TrackRef>,
}

/// The album is Cratarr's own, and the track to replace on it.
fn own_track(b: &TrackSearch) -> Result<(), ApiError> {
    own_album(&b.album.source)?;
    if b.replace.as_ref().is_some_and(|r| r.source != b.album.source) {
        return Err(ToggleError::Refused("The track to replace is not on that album.".into()).into());
    }
    Ok(())
}

/// What `POST /api/track-search` answers: the search to follow (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct TrackSearchStarted {
    id: String,
}

/// One slskd search for one of the release's tracks (never bulk).
async fn start_track_search(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Json(b): Json<TrackSearch>) -> Result<Json<TrackSearchStarted>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    own_track(&b)?;
    let id = cratarr_requests::app::track_fetch::search(&app.soulseek, &b.album.id, &b.recording, b.replace.map(|r| r.id), acting).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(TrackSearchStarted { id }))
}

async fn track_search(State(app): State<Arc<App>>, Path(id): Path<String>) -> Result<Json<cratarr_requests::app::track_fetch::SearchView>, ApiError> {
    Ok(Json(cratarr_requests::app::track_fetch::search_view(&app.soulseek, &id).ok_or_else(|| ToggleError::Refused("That search is gone; search again.".into()))?))
}

#[derive(Deserialize)]
struct FetchOne {
    candidate: usize,
}

/// What a track fetch begun answers, a search's candidate (`POST /api/track-search/{id}/fetch`) or a file (`POST /api/track-files/fetch`): the fetch to follow (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct TrackFetchStarted {
    id: String,
}

/// One of a search's files fetched and checked.
async fn start_track_fetch(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>, Json(b): Json<FetchOne>) -> Result<Json<TrackFetchStarted>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let fetch = cratarr_requests::app::track_fetch::fetch(&app.soulseek, &id, b.candidate, acting, cratarr_outside::app::outside::By::listed_page(&app.outside())).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(TrackFetchStarted { id: fetch }))
}

async fn track_fetch(State(app): State<Arc<App>>, Path(id): Path<String>) -> Result<Json<cratarr_requests::app::track_fetch::FetchView>, ApiError> {
    Ok(Json(cratarr_requests::app::track_fetch::fetch_view(&app.soulseek, &id).ok_or_else(|| ToggleError::Refused("That download is gone.".into()))?))
}

async fn drop_track_fetch(State(app): State<Arc<App>>, Path(id): Path<String>) -> StatusCode {
    let sk = app.soulseek.clone();
    cratarr_core::run::spawn_blocking(move || cratarr_requests::app::track_fetch::drop_fetch(&sk, &id)).await.ok();
    StatusCode::NO_CONTENT
}

#[derive(Deserialize)]
struct FilesAsked {
    #[serde(default)]
    q: Option<String>,
}

/// The FLAC and MP3 files in Cratarr's slskd folder to take a track from (0.9.19); with `q`, best match first.
async fn track_files(State(app): State<Arc<App>>, Query(a): Query<FilesAsked>) -> Result<Json<Vec<cratarr_requests::app::track_fetch::TrackFile>>, ApiError> {
    Ok(Json(cratarr_requests::app::track_fetch::files(&app.soulseek, a.q).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?))
}

#[derive(Deserialize)]
struct FileFetch {
    /// Relative to Cratarr's slskd folder, as listed.
    path: String,
    #[serde(flatten)]
    track: TrackSearch,
}

/// One file already on the server taken as a fetch is: copied (the original stays) and checked, then Add or drop.
async fn start_file_fetch(State(app): State<Arc<App>>, Json(b): Json<FileFetch>) -> Result<Json<TrackFetchStarted>, ApiError> {
    own_track(&b.track)?;
    let t = b.track;
    let fetch = cratarr_requests::app::track_fetch::fetch_file(&app.soulseek, &t.album.id, &t.recording, t.replace.map(|r| r.id), &b.path, cratarr_outside::app::outside::By::listed_page(&app.outside())).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(TrackFetchStarted { id: fetch }))
}

/// A checked track into its album; Undo takes it out again (and puts back the one it replaced).
async fn add_fetched_track(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>) -> Result<Json<cratarr_base::app::file_runs_base::Status>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    // A run on the one path (0.14): the copy chosen is the yes, Undo the run's.
    Ok(Json(cratarr_requests::app::track_fetch::add(&app, &id, acting).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?))
}

/// The bulk intake's queue (0.13, decision 0080 amended): each missing track, its state, its candidates (best first) and
/// the one preselected; `running` while it searches or fetches.
async fn track_intake(State(app): State<Arc<App>>) -> Json<cratarr_incoming::app::track_intake::View> {
    Json(cratarr_incoming::app::track_intake::view(&app.bulk_queue))
}

#[derive(Deserialize)]
struct IntakeAlbums {
    albums: Vec<String>,
}

/// These albums' missing tracks queued, searched in turn (paced); the queue.
async fn track_intake_add(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Json(b): Json<IntakeAlbums>) -> Result<Json<cratarr_incoming::app::track_intake::View>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    if b.albums.is_empty() || b.albums.iter().any(|a| a.trim().is_empty()) {
        return Err(ToggleError::BadSettings("Name the albums.".into()).into());
    }
    let view = cratarr_incoming::app::track_intake::add_albums(&app, &b.albums, acting).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(view))
}

#[derive(Deserialize)]
struct IntakePick {
    id: String,
    #[serde(default)]
    candidate: Option<usize>,
}

#[derive(Deserialize)]
struct IntakeApprove {
    items: Vec<IntakePick>,
}

/// Found items approved (a candidate given, else the one preselected): fetched, gated and added in turn; the queue.
async fn track_intake_approve(State(app): State<Arc<App>>, Json(b): Json<IntakeApprove>) -> Json<cratarr_incoming::app::track_intake::View> {
    let picked: Vec<(String, Option<usize>)> = b.items.into_iter().map(|p| (p.id, p.candidate)).collect();
    Json(cratarr_incoming::app::track_intake::approve(&app, &picked))
}

/// A track searched now, whatever its wait (0.15: one not found is searched again later on its own).
async fn track_intake_now(State(app): State<Arc<App>>, Path(id): Path<String>) -> Json<cratarr_incoming::app::track_intake::View> {
    Json(cratarr_incoming::app::track_intake::search_now(&app, &id))
}

/// One item dropped, its staged file with it.
async fn track_intake_drop(State(app): State<Arc<App>>, Path(id): Path<String>) -> StatusCode {
    cratarr_incoming::app::track_intake::drop_item(&app.bulk_queue, &id);
    StatusCode::NO_CONTENT
}

/// Soulseek in Cratarr (0.15): every record of Lidarr's Wanted with its state, its folders (best first), the users that
/// failed it and the folders set aside; and the library its records go into.
async fn soulseek(State(app): State<Arc<App>>) -> Json<cratarr_requests::app::soulseek::View> {
    Json(cratarr_requests::app::soulseek::view(&app))
}

#[derive(Deserialize)]
struct SoulseekApprove {
    items: Vec<cratarr_requests::app::soulseek::Pick>,
}

/// Found records approved (a folder given, else the best): fetched, gated and placed in turn. A tick from a request's story names its
/// source too: one no longer at its place is refused (409, "That source is gone; look again"), nothing ticked (RQ01.8 (b)).
async fn soulseek_approve(State(app): State<Arc<App>>, Json(b): Json<SoulseekApprove>) -> Result<Json<cratarr_requests::app::soulseek::View>, ApiError> {
    Ok(Json(cratarr_requests::app::soulseek::approve(&app, &b.items).map_err(|e| ToggleError::Refused(format!("{e:#}")))?))
}

/// A record searched now, whatever its wait.
async fn soulseek_now(State(app): State<Arc<App>>, Path(id): Path<String>) -> Json<cratarr_requests::app::soulseek::View> {
    Json(cratarr_requests::app::soulseek::search_now(&app, &id))
}

#[derive(Deserialize)]
struct SoulseekTrackWord {
    disc: u32,
    position: u32,
    word: cratarr_requests::app::soulseek::TrackWord,
}

/// An administrator's word on one refused track (SKR3.3, SKR3.7): its kept copy taken for it, who and when kept and logged; or let go,
/// the track looked for again. Administrators' alone (this router's layer); a track with no copy waiting is refused (409).
async fn soulseek_track(ctx: Ctx, Path(id): Path<String>, Json(b): Json<SoulseekTrackWord>) -> Result<Json<cratarr_requests::app::soulseek::View>, ApiError> {
    let by = ctx.who.as_ref().map(|w| w.user.clone()).ok_or_else(|| ToggleError::Refused("Not signed in".into()))?;
    Ok(Json(cratarr_requests::app::soulseek::track_word(&ctx.app, &id, (b.disc, b.position), b.word, &by).map_err(|e| ToggleError::Refused(format!("{e:#}")))?))
}

/// A record taken off the list (not while fetched).
async fn soulseek_drop(State(app): State<Arc<App>>, Path(id): Path<String>) -> Json<cratarr_requests::app::soulseek::View> {
    Json(cratarr_requests::app::soulseek::drop_item(&app, &id).await)
}

/// The placed records cleared.
async fn soulseek_clear(State(app): State<Arc<App>>) -> Json<cratarr_requests::app::soulseek::View> {
    Json(cratarr_requests::app::soulseek::clear_placed(&app))
}

/// The finished items cleared.
async fn track_intake_clear(State(app): State<Arc<App>>) -> StatusCode {
    cratarr_incoming::app::track_intake::clear_finished(&app.bulk_queue);
    StatusCode::NO_CONTENT
}

/// Every record waiting in an Incoming library (0.14, the owner: Health's "Records waiting for you"), each opening its
/// card (`intake_card`).
async fn intake_waiting(State(app): State<Arc<App>>) -> Json<Vec<cratarr_requests::app::intake_card::Waiting>> {
    Json(cratarr_requests::app::intake_card::waiting(&app).await)
}

#[derive(Deserialize)]
struct PlanOf {
    /// Album ids, comma-separated: only these records.
    albums: Option<String>,
    /// `intake:<album>`: the library of the copy it is about (a library's id holds `/`, so not in the kind).
    from: Option<String>,
}

/// The copy an intake's plan is about.
#[derive(Deserialize)]
struct PlanOfCopy {
    from: Option<String>,
}

#[derive(Deserialize)]
struct Ticked {
    #[serde(default)]
    albums: Option<Vec<String>>,
    /// Each ticked record's stamp from the sheet: a record no longer as it showed is set aside.
    #[serde(default)]
    stamps: Option<std::collections::HashMap<String, String>>,
    /// A fix plan's choices: the fields ticked of each record, a genre's words chosen.
    #[serde(default, flatten)]
    chosen: cratarr_incoming::app::fix_plans::Chosen,
}

#[derive(Deserialize)]
struct RunsSince {
    since: Option<i64>,
}

fn file_change_refused(e: anyhow::Error) -> ApiError {
    ToggleError::Refused(format!("{e:#}")).into()
}

/// A kind's review sheet (`types`; Health's fixes and Renumber as they move onto the path): per record its fields old
/// → new and where the new comes from.
async fn file_change_plan(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(kind): Path<String>, Query(q): Query<PlanOf>) -> Result<Json<cratarr_base::app::file_runs_base::PlanView>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let albums = q.albums.map(|a| a.split(',').filter(|x| !x.is_empty()).map(str::to_string).collect());
    match kind.as_str() {
        cratarr_incoming::app::file_facts::KIND => Ok(Json(cratarr_incoming::app::file_facts::plan(app.served.clone(), albums).await.map_err(file_change_refused)?)),
        // A kind of word the Catalogue sheet writes (`fix:words:<kind>`, 0.15): before Health's other fixes.
        k if cratarr_base::app::file_words::owns(k) => Ok(Json(cratarr_base::app::file_words::plan(app.served.clone(), k, albums).await.map_err(file_change_refused)?)),
        // Health's fixes (`fix:<finding>`) and an arrival's (`intake:<album>`): decision 0092's writers' map.
        k if cratarr_incoming::app::fix_plans::owns(k) => Ok(Json(cratarr_incoming::app::fix_plans::plan(&app, k, q.from.as_deref(), acting, cratarr_outside::app::outside::By::listed_page(&app.outside())).await.map_err(file_change_refused)?)),
        k if k.starts_with("renumber:") => {
            let account = (acting).account().map(ToString::to_string).ok_or_else(|| ToggleError::Refused("No one is signed in.".into()))?;
            Ok(Json(cratarr_incoming::app::renumber::plan(app.served.clone(), &account, &k["renumber:".len()..]).await.map_err(file_change_refused)?))
        }
        _ => Err(ToggleError::Refused(format!("No such change: {kind}")).into()),
    }
}

/// The ticked records of a kind's sheet written (an administrator's yes): the run's first status.
async fn file_change_apply(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(kind): Path<String>, Query(q): Query<PlanOfCopy>, Json(b): Json<Ticked>) -> Result<Json<cratarr_base::app::file_runs_base::Status>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let albums = b.albums.unwrap_or_default();
    match kind.as_str() {
        cratarr_incoming::app::file_facts::KIND => Ok(Json(cratarr_incoming::app::file_facts::apply(&app, albums, b.stamps, acting).await.map_err(file_change_refused)?)),
        k if cratarr_base::app::file_words::owns(k) => Ok(Json(cratarr_base::app::file_words::apply(&app, k, albums, b.stamps, acting).await.map_err(file_change_refused)?)),
        k if cratarr_incoming::app::fix_plans::owns(k) => Ok(Json(cratarr_incoming::app::fix_plans::apply(&app, k, q.from.as_deref(), albums, b.stamps, b.chosen, acting, cratarr_outside::app::outside::By::listed_page(&app.outside())).await.map_err(file_change_refused)?)),
        k if k.starts_with("renumber:") => {
            let account = (acting).account().map(ToString::to_string).ok_or_else(|| ToggleError::Refused("No one is signed in.".into()))?;
            Ok(Json(cratarr_incoming::app::renumber::apply_plan(&app, &account, &k["renumber:".len()..], b.stamps, acting).await.map_err(file_change_refused)?))
        }
        _ => Err(ToggleError::Refused(format!("No such change: {kind}")).into()),
    }
}

/// Every run since `since` (epoch seconds; default the last 30 days): waiting or writing first, then kept, newest first.
async fn file_change_runs(State(app): State<Arc<App>>, Query(q): Query<RunsSince>) -> Result<Json<Vec<cratarr_base::app::file_runs_base::Status>>, ApiError> {
    let since = q.since.unwrap_or_else(|| cratarr_store::app::moment::now_secs() - 30 * 86_400);
    Ok(Json(cratarr_incoming::app::file_runs::runs(&app, since).map_err(file_change_refused)?))
}

/// What `GET /api/file-changes/runs/{id}` answers: the run, and its sheet's kind, title and records (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct FileRunAnswer {
    run: cratarr_base::app::file_runs_base::Status,
    kind: String,
    title: String,
    records: Vec<cratarr_base::app::file_runs_base::RecordView>,
}

/// A kept run, its records as written.
async fn file_change_run(State(app): State<Arc<App>>, Path(id): Path<String>) -> Result<Json<FileRunAnswer>, ApiError> {
    let (status, sheet) = cratarr_incoming::app::file_runs::run(&app, &id).await.map_err(file_change_refused)?;
    Ok(Json(FileRunAnswer { run: status, kind: sheet.kind, title: sheet.title, records: sheet.records }))
}

/// A run's Undo, or its records `albums`': each file put back where it still holds what the run wrote.
async fn file_change_undo(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>, body: axum::body::Bytes) -> Result<Json<cratarr_base::app::file_runs_base::Status>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    // `{albums}` or nothing: the whole run.
    let albums = serde_json::from_slice::<Ticked>(&body).ok().and_then(|b| b.albums);
    Ok(Json(cratarr_incoming::app::file_runs::undo(&app, &id, albums, acting).await.map_err(file_change_refused)?))
}

/// SE1b, Health's stuck changes (administrators'): its stuck step tried again now; failing again, its cause (409).
async fn change_retry(ctx: Ctx, Path(token): Path<String>) -> Result<Response, ApiError> {
    take_hand(ctx, &token, cratarr_domain::steps::Hand::Retry).await
}

/// SE1b: a stuck change dropped (administrators'): its steps not run never will be, its done ones undone where they can be.
async fn change_drop(ctx: Ctx, Path(token): Path<String>) -> Result<Response, ApiError> {
    take_hand(ctx, &token, cratarr_domain::steps::Hand::Drop).await
}

/// `Commands::take`, answered: refused in its status and words, failed again in its cause, else `{}`.
async fn take_hand(ctx: Ctx, token: &str, hand: cratarr_domain::steps::Hand) -> Result<Response, ApiError> {
    use cratarr_base::app::commands::NotTaken;
    let serve = ctx.serve()?;
    match ctx.app.commands.take(&cratarr_base::app::requests_base::viewer(&serve, &ctx.acting), token, hand).await {
        Ok(()) => Ok(Json(json!({})).into_response()),
        Err(NotTaken::Refused(r)) => Ok(refused(StatusCode::from_u16(r.status()).unwrap_or(StatusCode::CONFLICT), r.words())),
        Err(NotTaken::FailedAgain(cause)) => Ok(refused(StatusCode::CONFLICT, cause)),
        Err(NotTaken::Error(e)) => Err(e.into()),
    }
}
