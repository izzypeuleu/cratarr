use std::sync::Arc;
use axum::{Json, Router};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use serde::{Deserialize, Serialize};
use cratarr_app::app::App;
use cratarr_playing::app::playing::StateView;
use cratarr_store::app::error::ToggleError;
use crate::ctx::{ChangeAt, Ctx};
use cratarr_library::change_log::{ChangeKind, Op};
use super::common::{Alike, ApiError, Applied, Favorite, Follow, LastWins, Membership, SIMILAR_LISTS, applied, is_older, may_keep};

pub(crate) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/playlists/{id}/covers", get(playlist_covers))
        .route("/api/playlists/{id}/similar", get(similar_playlists))
        .route("/api/playlists/{id}/tracks", get(playlist_tracks))
        .route("/api/playlists/{id}/rows", get(playlist_rows))
        .route("/api/playlists/favorites", get(playlist_favorites))
        .route("/api/playlists/stats", get(playlist_stats))
        .route("/api/playlists/moved", get(playlists_moved))
        .route("/api/playlists/{id}/favorite", post(playlist_favorite))
        .route("/api/playlists/{id}/entries", put(edit_playlist))
        .route("/api/playlists/{id}/ops", post(playlist_ops))
        .route("/api/playlists/{id}/repeats", delete(remove_repeats))
        .route("/api/playlists/{id}/append", post(append_tracks))
        .route("/api/playlists/{id}/toggle", post(toggle))
        .route("/api/playlists/{id}/play", post(play_playlist))
        .route("/api/playlists", post(create_playlist))
        .route("/api/playlists/{id}", get(crate::serve::views::sheets::playlist).delete(delete_playlist))
        .route("/api/playlists/{id}/lines/{line}", get(crate::serve::views::sheets::line))
        .route("/api/playlists/{id}/rename", post(rename_playlist))
        .route("/api/playlists/{id}/shared", put(share_playlist))
        .route("/api/playlists/{id}/copy", post(copy_playlist))
        .route("/api/playlists/by-name", get(playlist_by_name))
        .route("/api/playlists/{id}/spoken", put(set_spoken))
        .route("/api/kept", post(kept_ask))
        .route("/api/batch/playlists/favorite", post(playlists_favorite))
        .route("/api/batch/playlists/delete", post(playlists_delete))
        .route("/api/batch/playlists/rows", post(playlists_rows))
}

pub(crate) fn admin_routes() -> Router<Arc<App>> {
    Router::new()
            .route("/api/playlists/{id}/link", put(link_playlist).delete(unlink_playlist))
            .route("/api/batch/playlists/link", post(playlists_link))
}

async fn toggle(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>, Query(f): Query<Membership>) -> Result<Json<StateView>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.playing.toggle(&id, f.source.as_deref(), f.member, acting).await?))
}

/// One kept item as `POST /api/kept` answers it (TK12): the item's answer with its entities, none where it was not answered.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct KeptItem {
    #[serde(flatten)]
    #[cfg_attr(test, ts(flatten))]
    answer: cratarr_app::app::kept::Answer,
    #[serde(flatten)]
    #[cfg_attr(test, ts(flatten))]
    sheets: crate::serve::views::sheets::KeptSheets,
}

/// What `POST /api/kept` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): each item asked.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct KeptAskAnswer {
    items: Vec<KeptItem>,
}

/// An album's view in the panel (decision 0023), and its tracks for the local player (decision 0022).
/// An album as the panel shows it. One that left Incoming is followed: where it is now, or what became of it.
/// Kept on this device (decision 0038): what the app's kept items hold now, with their versions.
async fn kept_ask(ctx: Ctx, Json(ask): Json<cratarr_app::app::kept::Ask>) -> Json<KeptAskAnswer> {
    // "Download" holds on the device's sync too (SCENARIOS-DC1b RI3): refused, each item answers the right's words and no tracks,
    // and the device keeps what it holds (T-DC1b-27).
    if let Err(ApiError(refused)) = may_keep(&ctx, &ctx.acting) {
        let words = refused.to_string();
        let items = ask.items.iter().map(|i| KeptItem { answer: cratarr_app::app::kept::Answer::refused(i.key(), words.clone()), sheets: Default::default() }).collect();
        return Json(KeptAskAnswer { items });
    }
    // TK12: each kept item's answer with its entities (`views::sheets::KeptSheets`), its `away` marks the device draws away.
    let items = ask.items.clone();
    let answers = cratarr_app::app::kept::ask(&ctx.app, ask, &ctx.acting).await;
    let mut out = Vec::with_capacity(answers.len());
    for (item, answer) in items.iter().zip(answers) {
        let sheets = crate::serve::views::sheets::kept_sheets(&ctx, item, &answer, &ctx.acting).await;
        out.push(KeptItem { answer, sheets });
    }
    Json(KeptAskAnswer { items: out })
}

/// What `GET /api/playlists/{id}/rows` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct PlaylistRowsAnswer {
    source: String,
    rows: Vec<cratarr_served::serve::playlists_row::PlaylistRow>,
    without: Vec<String>,
}

/// A playlist's rows for its view (decision 0023): the server the ids are for, and each line with what is known of it. The lines
/// that show under the account's switch, and the switch they were drawn with (`without`, LC11): its editor's edit names it.
async fn playlist_rows(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>, Query(f): Query<Follow>) -> Result<Response, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let (source, rows, without) = app.playlists.rows(&id, f.source.as_deref(), acting).await?;
    Ok(Json(PlaylistRowsAnswer { source, rows, without }).into_response())
}

/// Every playlist's facts for the Playlists page's table (decision 0042), by id.
/// What 0.15 knew each playlist the asking account sees by (its name, `owner/name` another's, a name before a rename),
/// and its id since (decision 0101): for what a page kept of them.
async fn playlists_moved(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>) -> Result<Json<std::collections::HashMap<String, String>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.playlists.all_moved(acting)?))
}

async fn playlist_stats(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>) -> Result<Json<std::collections::BTreeMap<String, cratarr_playlists::app::playlists::PlaylistStats>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.playlists.playlist_stats(acting).await?))
}

/// Which playlists are favourites (by name), as Finamp's playlist hearts (decision 0023).
async fn playlist_favorites(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(f): Query<Follow>) -> Result<Json<std::collections::BTreeMap<String, bool>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.playlists.favorites(f.source.as_deref(), acting).await?))
}

/// What `POST /api/playlists/{id}/favorite` answers, in `Applied` (SCENARIOS-S3 T1: a named answer, from which its TypeScript
/// is generated): the playlist and its heart now.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct PlaylistFavoriteAnswer {
    playlist: String,
    favorite: bool,
}

/// A playlist's heart, the last change winning (decision 0087).
async fn playlist_favorite(
    ctx: Ctx,
    at: ChangeAt,
    Path(id): Path<String>,
    Query(f): Query<Favorite>,
) -> Result<Json<Applied<PlaylistFavoriteAnswer>>, ApiError> {
    let w = LastWins::of(&ctx, at, ChangeKind::Favourite, format!("playlist:{id}"));
    if is_older(&w) {
        let now = ctx.app.playlists.favorites(f.source.as_deref(), &ctx.acting).await?.get(&id).copied().unwrap_or(false);
        return Ok(applied(PlaylistFavoriteAnswer { playlist: id, favorite: now }, at, false));
    }
    ctx.app.playlists.set_favorite(&id, f.source.as_deref(), f.on, &ctx.acting).await?;
    if let Some(w) = &w {
        w.made(Op::of(f.on));
    }
    Ok(applied(PlaylistFavoriteAnswer { playlist: id, favorite: f.on }, at, true))
}

/// A playlist edited in its view (decision 0023): `entries` (its lines, reordered or some left out) replaces `expected`
/// (the lines as the view showed them); refused when the playlist changed since. `without`: the switch the view's rows were
/// drawn with, as they said it (LC11); none, every line showed.
#[derive(Deserialize)]
struct Edit {
    expected: Vec<String>,
    entries: Vec<String>,
    #[serde(default)]
    without: Vec<String>,
}

/// What `PUT /api/playlists/{id}/entries` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct EditPlaylistAnswer {
    playlist: String,
    entries: usize,
    undo: Option<String>,
}

async fn edit_playlist(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>, Json(e): Json<Edit>) -> Result<Json<EditPlaylistAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let undo = app.playlists.edit(&id, &e.expected, &e.entries, &e.without, acting).await?;
    Ok(Json(EditPlaylistAnswer { playlist: id, entries: e.entries.len(), undo }))
}

/// A playlist's edits made offline, as operations on its entries (decision 0087): merged on it as it is now; answers
/// the change log's rev and the playlist's entries with their tracks on `?source=`.
async fn playlist_ops(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Path(id): Path<String>,
    Query(f): Query<Follow>,
    Json(b): Json<cratarr_playlists::app::PlaylistOps>,
) -> Result<Json<cratarr_playlists::app::OpsAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.playlists.apply_ops(&id, f.source.as_deref(), b.ops, acting).await?))
}

/// Take a playlist's repeats out, the first copy of each track staying (decision 0025, amended 2026-10-16).
async fn remove_repeats(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>) -> Result<Json<PlaylistChanged>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let undo = app.playlists.remove_repeats(&id, acting).await?;
    Ok(Json(PlaylistChanged { playlist: id, undo }))
}

/// Tracks to add at a playlist's end, whether or not it holds them already (the user chose Add again).
#[derive(Deserialize)]
struct Append {
    source: String,
    ids: Vec<String>,
    /// Only those the playlist does not hold yet (0.9.4).
    #[serde(default)]
    only_new: bool,
}

/// What `POST /api/playlists/{id}/append` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct AppendTracksAnswer {
    playlist: String,
    added: usize,
    undo: Option<String>,
}

async fn append_tracks(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>, Json(a): Json<Append>) -> Result<Json<AppendTracksAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let (added, undo) = app.playlists.append_tracks(&id, &a.source, &a.ids, a.only_new, acting).await?;
    Ok(Json(AppendTracksAnswer { playlist: id, added, undo }))
}

/// What `GET /api/playlists/{id}/tracks` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct PlaylistTracksAnswer {
    source: String,
    ids: Vec<String>,
    unknown: usize,
}

/// A playlist's tracks for the local player: the server they are on and their ids in file order (decision 0022).
async fn playlist_tracks(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>, Query(f): Query<Follow>) -> Result<Response, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let (source, ids, unknown) = app.playlists.track_ids(&id, f.source.as_deref(), acting).await?;
    Ok(Json(PlaylistTracksAnswer { source, ids, unknown }).into_response())
}

#[derive(Deserialize)]
struct NameRequest {
    name: String,
}

#[derive(Deserialize)]
struct RenameRequest {
    to: String,
}

/// What a playlist changed under its name answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): the
/// playlist as it is named now, and the undo (the playlist journal's token). Made, renamed, or its repeats taken out.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct PlaylistChanged {
    playlist: String,
    undo: Option<String>,
}

async fn create_playlist(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Json(req): Json<NameRequest>) -> Result<(StatusCode, Json<PlaylistChanged>), ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let undo = app.playlists.create(&req.name, acting).await?;
    Ok((StatusCode::CREATED, Json(PlaylistChanged { playlist: app.playlists.id_of_name(&req.name, acting)?, undo })))
}

#[derive(Deserialize)]
struct SharedRequest {
    shared: bool,
}

/// One's own playlist shared with everyone, or no longer (decision 0051).
async fn share_playlist(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>, Json(req): Json<SharedRequest>) -> Result<StatusCode, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    app.playlists.set_shared(&id, req.shared, acting)?;
    Ok(StatusCode::NO_CONTENT)
}

/// What `POST /api/playlists/{id}/copy` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct CopyPlaylistAnswer {
    playlist: String,
    name: String,
    undo: Option<String>,
}

/// A copy of a playlist (another's shared one, or one's own) among one's own, under a free name.
async fn copy_playlist(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>) -> Result<(StatusCode, Json<CopyPlaylistAnswer>), ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let (copy, name, undo) = app.playlists.copy(&id, acting).await?;
    // The copy's own name (SCENARIOS-DC1b PK3): what the toast says, never an id.
    Ok((StatusCode::CREATED, Json(CopyPlaylistAnswer { playlist: copy, name, undo })))
}

async fn rename_playlist(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>, Json(req): Json<RenameRequest>) -> Result<Json<PlaylistChanged>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let undo = app.playlists.rename(&id, &req.to, acting).await?;
    // Its id, which the rename kept (decision 0101).
    Ok(Json(PlaylistChanged { playlist: app.playlists.id_of_name(&req.to, acting)?, undo }))
}

/// What `DELETE /api/playlists/{id}` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct DeletePlaylistAnswer {
    deleted: String,
    undo: Option<String>,
}

async fn delete_playlist(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>) -> Result<Json<DeletePlaylistAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let undo = app.playlists.delete(&id, acting).await?;
    Ok(Json(DeletePlaylistAnswer { deleted: id, undo }))
}

#[derive(Deserialize)]
struct ByNameQuery {
    name: String,
    #[serde(default)]
    shuffle: bool,
    /// Default 50, at most 100.
    limit: Option<usize>,
    source: Option<String>,
}

/// The playlist meant by a spoken name, as its tracks' server ids (decision 0015). `playlist` is null when nothing
/// fits; that is an answer, not an error.
async fn playlist_by_name(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(q): Query<ByNameQuery>) -> Result<Json<cratarr_playlists::app::playlists::ByName>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(cratarr_playing::app::play::by_name(&app, &q.name, q.shuffle, q.limit.unwrap_or(50), q.source.as_deref(), acting).await?))
}

#[derive(Deserialize)]
struct Spoken {
    names: Vec<String>,
}

/// What a playlist's spoken names set answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): the undo
/// (the playlist journal's token).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct SpokenSetAnswer {
    undo: Option<String>,
}

/// The other names a playlist is spoken as, exactly these.
async fn set_spoken(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>, Json(b): Json<Spoken>) -> Result<Json<SpokenSetAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(SpokenSetAnswer { undo: app.playlists.set_spoken(&id, &b.names, acting).await? }))
}

#[derive(Deserialize)]
struct LinkQuery {
    target: String,
}

/// Link a playlist to a target, or change how it is kept (the state wanted: safe to repeat).
async fn link_playlist(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>, Query(q): Query<LinkQuery>) -> Result<Json<()>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.playlists.link(&id, &q.target, acting).await?))
}

/// Take a link off; its copy on the target is deleted.
async fn unlink_playlist(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>, Query(q): Query<LinkQuery>) -> Result<Json<()>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.playlists.unlink(&id, &q.target, acting).await?))
}

/// Several playlists at once (0.9.4, the owner: one call for what is done to many ticked playlists, not one each).
/// Under `/api/batch/`: a word under `/api/playlists/` would hide a playlist of that name.
#[derive(Deserialize)]
struct ManyPlaylists {
    ids: Vec<String>,
    #[serde(default)]
    on: bool,
    #[serde(default)]
    source: Option<String>,
    /// A link's target (`link`); `shared` where none.
    #[serde(default)]
    target: Option<String>,
}

/// Most playlists one call acts on.
const PLAYLISTS_MOST: usize = 5_000;

impl ManyPlaylists {
    fn checked(self) -> Result<Self, ApiError> {
        if self.ids.len() > PLAYLISTS_MOST {
            return Err(ToggleError::Refused(format!("At most {PLAYLISTS_MOST} playlists at once.")).into());
        }
        Ok(self)
    }
}

/// One playlist an action on several could not do, and why.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct BatchFailed {
    id: String,
    error: String,
}

fn refusal(id: &str, e: &ToggleError) -> BatchFailed {
    BatchFailed { id: id.to_string(), error: cratarr_store::app::error::plain(e.to_string()) }
}

/// Several playlists favourited or not: as asked, those done, those not and why.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct BatchFavorited {
    favorite: bool,
    done: Vec<String>,
    failed: Vec<BatchFailed>,
}

/// Several playlists deleted: those deleted, the undo tokens of them all, those not and why.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct BatchDeleted {
    deleted: Vec<String>,
    undo: Vec<String>,
    failed: Vec<BatchFailed>,
}

/// Several playlists linked to a target or the links taken off: the target, as asked, those done, those not and why.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct BatchLinked {
    target: String,
    on: bool,
    done: Vec<String>,
    failed: Vec<BatchFailed>,
}

/// Several playlists favourited, or not (`on`), each as its own heart (decision 0023): those done, those not and why.
async fn playlists_favorite(ctx: Ctx, Json(b): Json<ManyPlaylists>) -> Result<Json<BatchFavorited>, ApiError> {
    let b = b.checked()?;
    let (mut done, mut not) = (Vec::new(), Vec::new());
    for id in &b.ids {
        match ctx.app.playlists.set_favorite(id, b.source.as_deref(), b.on, &ctx.acting).await {
            Ok(()) => {
                // Made now (decision 0087).
                if let Some(w) = LastWins::of(&ctx, ChangeAt(None), ChangeKind::Favourite, format!("playlist:{id}")) {
                    w.made(Op::of(b.on));
                }
                done.push(id.clone())
            }
            Err(e) => not.push(refusal(id, &e)),
        }
    }
    Ok(Json(BatchFavorited { favorite: b.on, done, failed: not }))
}

/// Several playlists deleted, each as its own delete: those deleted, the undo tokens of them all (for `/api/undo` at
/// once: one Undo for the lot), those not and why.
async fn playlists_delete(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Json(b): Json<ManyPlaylists>) -> Result<Json<BatchDeleted>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    // "Change playlists" for the whole batch first: refused, none of it is written (SCENARIOS-DC1b RI2).
    app.playlists.may_change_playlists(acting)?;
    let b = b.checked()?;
    let (mut deleted, mut undo, mut not) = (Vec::new(), Vec::new(), Vec::new());
    for id in &b.ids {
        match app.playlists.delete(id, acting).await {
            Ok(token) => {
                deleted.push(id.clone());
                undo.extend(token);
            }
            Err(e) => not.push(refusal(id, &e)),
        }
    }
    Ok(Json(BatchDeleted { deleted, undo, failed: not }))
}

/// Several playlists linked to a target (`on`), or the links taken off, each as its own (the Sync tab's Shared: target
/// `shared`): those done, those not and why.
async fn playlists_link(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Json(b): Json<ManyPlaylists>) -> Result<Json<BatchLinked>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let b = b.checked()?;
    let target = b.target.clone().unwrap_or_else(|| "shared".to_string());
    let (mut done, mut not) = (Vec::new(), Vec::new());
    for id in &b.ids {
        let r = if b.on { app.playlists.link(id, &target, acting).await } else { app.playlists.unlink(id, &target, acting).await };
        match r {
            Ok(()) => done.push(id.clone()),
            Err(e) => not.push(refusal(id, &e)),
        }
    }
    Ok(Json(BatchLinked { target, on: b.on, done, failed: not }))
}

/// Several playlists' rows for their views (the Repair tab), each as `/api/playlists/{id}/rows` answers: in the order
/// asked, one that cannot be read with why.
async fn playlists_rows(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Json(b): Json<ManyPlaylists>) -> Result<Json<ManyRows>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let b = b.checked()?;
    let mut out = Vec::with_capacity(b.ids.len());
    for id in &b.ids {
        out.push(match app.playlists.rows(id, b.source.as_deref(), acting).await {
            Ok((source, rows, without)) => RowsOf::Read(RowsRead { id: id.clone(), rows: PlaylistRowsAnswer { source, rows, without } }),
            Err(e) => RowsOf::Failed(refusal(id, &e)),
        });
    }
    Ok(Json(ManyRows { playlists: out }))
}

/// What `POST /api/batch/playlists/rows` answers (SCENARIOS-S3 T2: generated for the page): each playlist asked, in order.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct ManyRows {
    playlists: Vec<RowsOf>,
}

/// One playlist of several: its rows as `/api/playlists/{id}/rows` answers them, with its id, or why it could not be read.
#[derive(Debug, Serialize)]
#[serde(untagged)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
enum RowsOf {
    Read(RowsRead),
    Failed(BatchFailed),
}

/// A playlist read among several: its id beside its rows.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct RowsRead {
    id: String,
    #[serde(flatten)]
    #[cfg_attr(test, ts(flatten))]
    rows: PlaylistRowsAnswer,
}

#[derive(Deserialize)]
struct PlayBody {
    mode: cratarr_rules::How,
}

/// Playlists like a playlist, among those the account sees: `[{id, alike}]`, the closest first.
async fn similar_playlists(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>) -> Result<Json<Vec<Alike>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let found = cratarr_playing::app::similar::similar_playlists(&app.playlists, &id, SIMILAR_LISTS, acting).await?;
    Ok(Json(Alike::all(found)))
}

async fn playlist_covers(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Path(id): Path<String>,
    Query(f): Query<Follow>,
) -> Result<Json<Vec<cratarr_crates::app::crates::CoverRef>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.playing.playlist_covers(&id, f.source.as_deref(), acting).await?))
}

async fn play_playlist(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Path(id): Path<String>,
    Query(f): Query<Follow>,
    Json(b): Json<PlayBody>,
) -> Result<Json<cratarr_playlists::app::playlists::PlayResult>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(cratarr_playing::app::play::play_playlist(&app, &id, b.mode, f.source.as_deref(), acting).await?))
}
