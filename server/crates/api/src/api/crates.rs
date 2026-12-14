use cratarr_served::serve::error_body::refused;
use std::sync::Arc;
use axum::{Json, Router};
use axum::extract::{Path, Query, RawQuery, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use serde::{Deserialize, Serialize};
use serde_json::json;
use cratarr_app::app::App;
use cratarr_store::app::error::ToggleError;
use crate::ctx::Ctx;
use super::common::{Alike, ApiError, ArtistNamed, Follow, SIMILAR_LISTS, TasteQuery, flag, form_decode, keys_of, switches_of, without_of};

pub(crate) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/favorites/{source}", post(favorites))
        .route("/api/favorites/{source}/albums", get(favorite_albums))
        .route("/api/favorites/{source}/artists", get(favorite_artists))
        .route("/api/favorites/{source}/tracks", get(favorite_tracks))
        .route("/api/crates", get(crates).post(crate_create))
        .route("/api/crates/axes", get(crate_axes))
        .route("/api/crates/preview", post(crate_preview))
        .route("/api/crates/{id}", get(crate_get).put(crate_update).delete(crate_delete))
        .route("/api/crates/{id}/rows", get(crate_rows))
        .route("/api/crates/{id}/similar", get(similar_crates))
        .route("/api/crates/{id}/tempo", get(crate_tempo))
        .route("/api/like-curve", get(like_curve).post(like_curve_within))
        .route("/api/tempo", post(tempo_of).put(adjust_tempo))
        .route("/api/crates/{id}/playlist", post(crate_playlist))
        .route("/api/crates/{id}/favourites", put(crate_favourites))
        .route("/api/crates/{id}/favourite-albums", put(crate_favourite_albums))
        .route("/api/crates/{id}/left-out", get(crate_left_out).post(crate_leave_out).delete(crate_put_back))
        .route("/api/crates/{id}/fit", get(crate_fit).put(set_crate_fit))
        .route("/api/crates/{id}/not-artist", post(crate_not_artist))
        .route("/api/crates/{id}/not-artist/{key}", delete(crate_not_artist_back))
        .route("/api/excluded", get(excluded).post(exclude).delete(include_again))
        .route(
            "/api/crates/{id}/image",
            get(crate_image).put(crate_image_set).delete(crate_image_remove).layer(axum::extract::DefaultBodyLimit::max(32 << 20)),
        )
        .route("/api/insights", get(insights))
        .route("/api/home/digging", get(home_digging))
        .route("/api/home/artists", get(home_artists))
        .route("/api/crates/fits", get(crate_fits))
        .route("/api/home/heard", post(home_heard))
        .route("/api/home/weather", post(home_weather))
        .route("/api/home/moment", get(home_moment))
        .route("/api/home/new", get(home_new))
        .route("/api/home/back", get(home_back))
        .route("/api/home/week", get(home_week))
}

/// What `GET /api/favorites/{source}/tracks` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct FavoriteTracksAnswer {
    source: String,
    rows: Vec<cratarr_served::serve::playlists_row::PlaylistRow>,
}

/// Home's Favourite tracks: the favourite tracks of Cratarr's own library, as rows, at most `FAVOURITE_ROWS` (the
/// owner, 2026-10-24). Another server's are not offered (their ids are not Cratarr's lines).
async fn favorite_tracks(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(source): Path<String>) -> Result<Json<FavoriteTracksAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    const FAVOURITE_ROWS: usize = 100;
    if source != cratarr_base::source::cratarr::KIND.id {
        return Err(ToggleError::Refused("Only Cratarr's own library lists its favourite tracks here.".into()).into());
    }
    let mut ids = app.playing.favorite_tracks(&source, acting).await?;
    ids.truncate(FAVOURITE_ROWS);
    let rows = app.crates.song_rows(ids).await?;
    Ok(Json(FavoriteTracksAnswer { source, rows }))
}

/// The favourite albums of a connected server (their ids): the Library's Favourites only and the album panel's heart.
async fn favorite_albums(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(source): Path<String>) -> Result<Json<Vec<String>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.playing.favorite_albums(&source, acting).await?))
}

/// The favourite artists of a connected server, by name (0.9.15-1): the Library's Artists, Favourites only.
async fn favorite_artists(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(source): Path<String>) -> Result<Json<Vec<String>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.playing.favorite_artists(&source, acting).await?))
}

/// Which of these tracks (ids on that server) are favourites: the hearts on a list's rows (decision 0023).
#[derive(Deserialize)]
struct Ids {
    ids: Vec<String>,
}

async fn favorites(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Path(source): Path<String>,
    Json(b): Json<Ids>,
) -> Result<Json<std::collections::BTreeMap<String, bool>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.playing.favorites(&source, &b.ids, acting).await?))
}

/// The libraries a crate leaves out (decision 0024, amended 2026-10-23: a crate draws from every library switched on):
/// `without=<source>/<library>`, once for each, as the page's library switches keep them. None: every library.
/// The page's search queries for a crate's `explain` (each `q`, any of them; decision 0095, amended 2026-11-02).
fn search_of(query: Option<&str>) -> Vec<String> {
    let pairs = query.unwrap_or("").split('&').filter_map(|p| p.split_once('='));
    pairs.filter(|(k, _)| form_decode(k) == "q").map(|(_, v)| form_decode(v)).filter(|v| !v.trim().is_empty()).collect()
}

/// The permanent crates and their sizes (decision 0024), from the libraries switched on (`without`); the Crates page's switches on
/// (`switch`: Hide built-in crates) leave out by the one engine (LK4).
async fn crates(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(f): Query<Follow>, RawQuery(q): RawQuery) -> Result<Json<Vec<cratarr_crates::app::crates::CrateView>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let on = switches_of(q.as_deref(), "crate")?;
    let mut list = app.crates.crates(f.source.as_deref(), &without_of(q.as_deref()), acting).await?;
    list.retain(|c| !cratarr_app::app::filter::crate_left_out(&on, c.permanent));
    Ok(Json(list))
}

/// A page of a crate's rows: `offset` and `limit` (at most 500, default 200; the page says the limit it kept); its
/// libraries switched off come as `without` (`without_of`), the filter on it (decision 0061) as `filter`, its
/// conditions as JSON.
#[derive(Deserialize)]
struct Page {
    source: Option<String>,
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
    /// The favourites toggle's setting the page shows (it may be on its way to the server); the saved one without.
    favourites: Option<cratarr_rules::crates::Favourites>,
    /// The favourite albums toggle's, likewise (decision 0024, amended 2026-10-19).
    favourite_albums: Option<cratarr_rules::crates::Favourites>,
    filter: Option<String>,
    /// The order the list shows (decision 0060: own, title, artist, albumArtist, album, year, track, length, tempo,
    /// plays, lastPlayed, added; decision 0094's bestMatch, what it opens on: `TrackOrderKey::opened`), `down` turned
    /// round; applied before the rows are paged.
    #[serde(default = "cratarr_rules::lists::TrackOrderKey::opened")]
    order: cratarr_rules::lists::TrackOrderKey,
    #[serde(default)]
    down: bool,
    /// `explain=1`: what keeps each track out too (decision 0095, amended 2026-11-02), asked when what shows is empty.
    #[serde(default, deserialize_with = "flag")]
    explain: bool,
    /// `records=crate|artist|title|year|added|tracks|length`: its records asked (0.18.5, `CrateLook::records`), paged by record.
    records: Option<cratarr_rules::crate_records::RecordOrder>,
}

impl Page {
    /// How the page looks at the crate: its toggles, the libraries switched off (the raw query's `without`) and the
    /// filter on it.
    fn look(&self, query: Option<&str>) -> Result<cratarr_crates::app::crates::CrateLook, ApiError> {
        let filter = match self.filter.as_deref().filter(|f| !f.trim().is_empty()) {
            Some(f) => serde_json::from_str(f).map_err(|e| ToggleError::Refused(format!("That filter cannot be read: {e}.")))?,
            None => Vec::new(),
        };
        Ok(cratarr_crates::app::crates::CrateLook {
            favourites: self.favourites,
            favourite_albums: self.favourite_albums,
            without: without_of(query),
            filter,
            order: self.order,
            down: self.down,
            records: self.records,
            explain: self.explain,
            search: search_of(query),
            // The crate's own rows are read from the crate where it is read by its id (CU19), never sent by a page.
            rows: Vec::new(),
        })
    }
}

async fn crate_rows(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<cratarr_domain::ids::CrateId>, Query(q): Query<Page>, RawQuery(raw): RawQuery) -> Result<Response, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let limit = q.limit.unwrap_or(200).clamp(1, 500);
    Ok(Json(app.crates.crate_rows(&id, q.source.as_deref(), q.offset, limit, &q.look(raw.as_deref())?, acting).await?).into_response())
}

/// A crate's tempo spread (decision 0041): its tracks' 5-BPM bands, counted on the server.
async fn crate_tempo(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Path(id): Path<cratarr_domain::ids::CrateId>,
    Query(q): Query<Page>,
    RawQuery(raw): RawQuery,
) -> Result<Json<cratarr_rules::crates::TempoBands>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.crates.crate_tempo(&id, q.source.as_deref(), &q.look(raw.as_deref())?, acting).await?))
}

#[derive(serde::Deserialize)]
struct LikeCurveQuery {
    /// The seeds, comma-separated: song ids, and (0.11, quick crates) albums' and artists' (`al-…`, `ar-…`).
    of: String,
    source: Option<String>,
    /// The libraries switched off (`source/library`, comma-separated), as a crate's tracks leave them out.
    without: Option<String>,
    /// The seeds themselves left out, as a `fresh` Sounds like leaves them (Sounds like your week).
    #[serde(default)]
    fresh: bool,
    /// An artist seed's own tracks kept, as a Sounds like's `own` (0.11, quick crates); left out by default.
    own: Option<bool>,
    /// The seeds' records left out, as the crate's own Sounds like's `records` (SL1 (b): a record's or a track's Sounds like);
    /// kept by default.
    #[serde(default)]
    records: bool,
    /// How much each seed counts, by `of`'s order, comma-separated (Sounds like your week); none, all alike.
    weights: Option<String>,
    /// How several seeds are read, `blend` or `either` (0.13, decision 0088); none, blended.
    mode: Option<cratarr_rules::crates::LikeMode>,
}

/// How alike the tracks that sound most like some seeds are, closest first (the Sounds like curve).
async fn like_curve(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(q): Query<LikeCurveQuery>) -> Result<Json<cratarr_crates::app::crates::LikeCurve>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let of: Vec<String> = q.of.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect();
    let without: Vec<String> = q.without.as_deref().unwrap_or("").split(',').filter(|s| !s.is_empty()).map(str::to_string).collect();
    let weights: Vec<f32> = q.weights.as_deref().unwrap_or("").split(',').filter_map(|s| s.trim().parse().ok()).collect();
    Ok(Json(app.crates.like_curve(&of, &weights, q.mode.unwrap_or_default(), q.source.as_deref(), &without, q.fresh, q.own, q.records, &[], acting).await?))
}

/// The Sounds like curve within a crate's other conditions (0.11, quick crates; the owner: "Filtered curve in 0.11"):
/// the same as the query's, its seeds as a list, and the crate's other conditions as the preview sends them, so the
/// curve counts only the tracks the crate can pick among. A Sounds like among them is passed over.
#[derive(Deserialize)]
struct LikeCurveWithin {
    of: Vec<String>,
    #[serde(default)]
    without: Vec<String>,
    #[serde(default)]
    fresh: bool,
    own: Option<bool>,
    /// As the query's (SL1 (b)).
    #[serde(default)]
    records: bool,
    #[serde(default)]
    weights: Vec<f32>,
    /// As the query's (0.13, decision 0088).
    #[serde(default)]
    mode: Option<cratarr_rules::crates::LikeMode>,
    #[serde(default)]
    conditions: Vec<cratarr_rules::crates::Condition>,
}

async fn like_curve_within(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(f): Query<Follow>, Json(b): Json<LikeCurveWithin>) -> Result<Json<cratarr_crates::app::crates::LikeCurve>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.crates.like_curve(&b.of, &b.weights, b.mode.unwrap_or_default(), f.source.as_deref(), &b.without, b.fresh, b.own, b.records, &b.conditions, acting).await?))
}

#[derive(serde::Deserialize)]
struct TempoBody {
    source: String,
    ids: Vec<String>,
}

/// What `POST /api/tempo` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): each track's tempo, those known.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct TempoOfAnswer {
    tracks: Vec<cratarr_base::app::tempo::TrackTempo>,
}

/// Tracks' tempo for Adjust BPM: each one's BPM now and Cratarr's measure.
async fn tempo_of(State(app): State<Arc<App>>, Json(b): Json<TempoBody>) -> Result<Json<TempoOfAnswer>, ApiError> {
    Ok(Json(TempoOfAnswer { tracks: app.playlists.tempo_of(&b.source, &b.ids).await? }))
}

/// Adjust BPM: halve, double or reset the tracks' tempo (administrators; written into the files).
async fn adjust_tempo(Json(_): Json<serde_json::Value>) -> Result<Json<serde_json::Value>, ApiError> {
    // Adjust BPM is quiet until 0.19 (SCENARIOS-DC1b TK7, GEN.58): writing into files is quiet in 0.18, so no plan and no run, by
    // any source; a 0.17 run's Undo still restores (the file changes' own Undo).
    Err(ToggleError::Refused(cratarr_incoming::app::incoming::QUIET.into()).into())
}

/// One's own crate as the builder sends it (decision 0024).
#[derive(Deserialize)]
struct CrateBody {
    name: String,
    conditions: Vec<cratarr_rules::crates::Condition>,
    /// The libraries it leaves out (`CrateDef.off`, CU19); none sent keeps a crate's as they were.
    #[serde(default)]
    off: Option<Vec<String>>,
}

async fn crate_create(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Json(b): Json<CrateBody>) -> Result<(StatusCode, Json<serde_json::Value>), ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let (id, undo) = app.crates.crate_save_with(None, &b.name, b.conditions, b.off, acting).await?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id, "undo": undo }))))
}

/// One's own crate edited (SCENARIOS-DC1b CT6, T-DC1b-19): the body says the rev its editor read (`rev`, the crate's answer's); a
/// crate changed since is refused (409, in a crate's words) and nothing is written; none said is refused too, so no save replaces
/// another's change unseen. `{ id, undo, rev }`, the rev it made.
#[derive(Deserialize)]
struct CrateEdit {
    #[serde(flatten)]
    body: CrateBody,
    #[serde(default)]
    rev: Option<i64>,
}

async fn crate_update(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<cratarr_domain::ids::CrateId>, Json(b): Json<CrateEdit>) -> Result<Json<cratarr_crates::app::crates::CrateSaved>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let read = b.rev.ok_or_else(|| ToggleError::BadSettings("Say the crate's rev its editor read.".into()))?;
    let b = b.body;
    let (id, undo, rev) = app.crates.crate_edit(&id, read, &b.name, b.conditions, b.off, acting).await?;
    Ok(Json(cratarr_crates::app::crates::CrateSaved { id, undo, rev }))
}

/// A crate as its view shows it, with the artists it leaves out by "Artist is not" (decision 0083: Not in this crate),
/// each with the key that takes them back, and the names of the library ids its conditions hold (0.13, decision 0088:
/// `{"<id>": {"name", "kind"}}`, kind `artist`, `album` or `track`; an id the library lacks left out).
#[derive(serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, rename = "CrateDef"))]
pub struct CrateGot {
    #[serde(flatten)]
    pub(crate) def: cratarr_rules::crates::CrateDef,
    pub(crate) not_artists: Vec<cratarr_crates::app::crates::NotArtist>,
    pub(crate) names: std::collections::BTreeMap<String, cratarr_rules::crates::Named>,
}

/// `GET /api/crates/{id}?record=<al-n>` (SCENARIOS-DC1b CT1, CT7): the crate's definition as its editor reads it, grown into its
/// entity (`views::sheets::crate_entity`).
#[derive(Deserialize)]
struct CrateAsked {
    record: Option<String>,
}

async fn crate_get(ctx: Ctx, Path(id): Path<cratarr_domain::ids::CrateId>, Query(q): Query<CrateAsked>) -> Result<Json<crate::serve::views::sheets::CrateEntity<CrateGot>>, ApiError> {
    let app = ctx.app.clone();
    let mut def = app.crates.crate_def(&id, &ctx.acting).await?;
    // Home's crates are a list of lines (Value::Within), not conditions anyone sets: sent without them (those the
    // account added to them stay, decision 0083).
    if cratarr_rules::crates::home_crate(id.as_str()) {
        def.conditions.retain(|c| !matches!(c.value, cratarr_rules::crates::Value::Within { .. }));
    }
    let not_artists = app.crates.crate_not_artists(&id, &ctx.acting).await?;
    let names = app.crates.condition_names(&def.conditions).await?;
    let name = def.name.clone();
    Ok(Json(crate::serve::views::sheets::crate_entity(&ctx, id.as_str(), &name, CrateGot { def, not_artists, names }, q.record.as_deref(), &ctx.acting).await?))
}

/// Not in this crate (decision 0083, the owner 2026-10-30): "Artist is not `name`" added to the crate, once (one's own
/// crate's filter, as set by hand; a fixed crate's conditions the account added). The artists it leaves out so, and
/// the undo token (null when it left them out already).
/// The artists a crate leaves out by "Artist is not" after a change (decision 0083), and its undo (none when nothing changed).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct CrateArtists {
    #[serde(rename = "crate")]
    pub crate_id: String,
    pub not_artists: Vec<cratarr_crates::app::crates::NotArtist>,
    pub undo: Option<String>,
}

async fn crate_not_artist(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<cratarr_domain::ids::CrateId>, Json(b): Json<ArtistNamed>) -> Result<Json<CrateArtists>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let name = b.name.unwrap_or_default();
    let (not_artists, undo) = app.crates.crate_not_artist(&id, &name, acting).await?;
    Ok(Json(CrateArtists { crate_id: id.as_str().to_string(), not_artists, undo }))
}

/// An artist a crate leaves out taken back, by their key: what it still leaves out, and the undo token (null when it
/// named them nowhere).
async fn crate_not_artist_back(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path((id, key)): Path<(cratarr_domain::ids::CrateId, String)>) -> Result<Json<CrateArtists>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let (not_artists, undo) = app.crates.crate_not_artist_back(&id, &key, acting).await?;
    Ok(Json(CrateArtists { crate_id: id.as_str().to_string(), not_artists, undo }))
}

async fn crate_delete(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<cratarr_domain::ids::CrateId>) -> Result<Json<serde_json::Value>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let undo = app.crates.crate_delete(&id, acting).await?;
    Ok(Json(json!({ "deleted": id, "undo": undo })))
}

/// A crate's own picture (its card's), as JPEG.
async fn crate_image(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<cratarr_domain::ids::CrateId>, headers: HeaderMap) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let Some((bytes, modified)) = app.crates.crate_image(&id, acting).await else {
        return refused(StatusCode::NOT_FOUND, "no picture");
    };
    let etag = cratarr_media::covers::etag(modified, bytes.len() as u64);
    let tag = HeaderValue::from_str(&etag).unwrap_or(HeaderValue::from_static("\"\""));
    let cache = (header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()).is_some_and(|h| cratarr_media::covers::etag_matches(h, &etag)) {
        return (StatusCode::NOT_MODIFIED, [cache, (header::ETAG, tag)]).into_response();
    }
    ([cache, (header::ETAG, tag), (header::CONTENT_TYPE, HeaderValue::from_static("image/jpeg"))], bytes).into_response()
}

/// Sets a crate's own picture: the body is the picture (any Cratarr can read).
async fn crate_image_set(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<cratarr_domain::ids::CrateId>, body: axum::body::Bytes) -> Result<StatusCode, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    app.crates.set_crate_image(&id, body.to_vec(), acting).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The crate shows its albums' covers again.
async fn crate_image_remove(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<cratarr_domain::ids::CrateId>) -> Result<StatusCode, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    app.crates.remove_crate_image(&id, acting).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The axes the builder draws its controls from, with their domains in the crate's own rows being edited (`off`, repeated: SCENARIOS-DC1b
/// CU20.1), then the libraries switched on (`without`).
async fn crate_axes(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(f): Query<Follow>, RawQuery(q): RawQuery) -> Result<Json<Vec<cratarr_rules::crates::AxisView>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    // The editor's conditions (`filter`, as JSON): each axis counted over what the others hold (disjunctive facets).
    let conditions = match keys_of(q.as_deref(), "filter").first().filter(|f| !f.trim().is_empty()) {
        Some(f) => serde_json::from_str(f).map_err(|e| ToggleError::Refused(format!("That filter cannot be read: {e}.")))?,
        None => Vec::new(),
    };
    Ok(Json(app.crates.crate_axes(f.source.as_deref(), &without_of(q.as_deref()), &keys_of(q.as_deref(), "off"), &conditions, acting).await?))
}

/// The builder's live preview: an unsaved crate's size and first rows, from the libraries not in `without`.
#[derive(Deserialize)]
struct Preview {
    conditions: Vec<cratarr_rules::crates::Condition>,
    #[serde(default)]
    without: Vec<String>,
    /// The crate's own rows being edited (`CrateDef.off`, SCENARIOS-DC1b CU20.1): the libraries it leaves out before the switch.
    #[serde(default)]
    off: Vec<String>,
    /// Its first records' covers asked too (the search crate card, 0.13): how many, at most `CRATE_COVERS`.
    #[serde(default)]
    covers: usize,
    /// Its profile asked too (0.17: a crate being made, its profile's pill opened).
    #[serde(default)]
    profile: bool,
}

/// The preview's answer: the page, and the names of the library ids its conditions hold (0.13, decision 0088), as the
/// crate view has them (`CrateGot`).
#[derive(serde::Serialize)]
struct Previewed {
    #[serde(flatten)]
    page: cratarr_crates::app::crates::CratePage,
    names: std::collections::BTreeMap<String, cratarr_rules::crates::Named>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    covers: Vec<cratarr_playing::app::home::WeekCover>,
    #[serde(skip_serializing_if = "Option::is_none")]
    profile: Option<cratarr_rules::crates::Profile>,
}

async fn crate_preview(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(q): Query<Page>, RawQuery(raw): RawQuery, Json(p): Json<Preview>) -> Result<Response, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let look = cratarr_crates::app::crates::CrateLook { without: p.without, order: q.order, down: q.down, explain: q.explain, search: search_of(raw.as_deref()), rows: p.off, ..Default::default() };
    let page = app.crates.crate_page(&p.conditions, q.source.as_deref(), q.offset, limit, &look, acting).await?;
    let names = app.crates.condition_names(&p.conditions).await?;
    let n = p.covers.min(cratarr_playing::app::home::CRATE_COVERS);
    let covers = if n > 0 { app.crate_covers(&p.conditions, q.source.as_deref(), &look, n, acting).await? } else { Vec::new() };
    let profile = if p.profile { Some(app.crates.crate_profile(&p.conditions, q.source.as_deref(), &look.without, &look.rows, acting).await?) } else { None };
    Ok(Json(Previewed { page, names, covers, profile }).into_response())
}

/// Make playlist: the crate's tracks now, as the panel shows them (its favourites toggle), from the libraries not in
/// `without`.
#[derive(Deserialize)]
struct CratePlaylistRequest {
    name: String,
    #[serde(default)]
    without: Vec<String>,
}

#[derive(Deserialize)]
struct CrateFavouritesRequest {
    favourites: cratarr_rules::crates::Favourites,
}

/// What `PUT /api/crates/{id}/favourites` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated):
/// the crate, its toggle now, and the Undo where one was made (null otherwise).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct CrateFavouritesAnswer {
    #[serde(rename = "crate")]
    #[cfg_attr(test, ts(rename = "crate"))]
    crate_id: String,
    favourites: cratarr_rules::crates::Favourites,
    undo: Option<String>,
}

/// A crate's favourites toggle (decision 0024, amended): `all`, `only` or `none`, kept for every device.
async fn crate_favourites(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Path(id): Path<cratarr_domain::ids::CrateId>,
    Json(req): Json<CrateFavouritesRequest>,
) -> Result<Json<CrateFavouritesAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    // An own crate's: its Favourite condition, saved with the crate's Undo (one truth, the owner 2026-11-02).
    let undo = app.crates.set_crate_favourites(&id, req.favourites, acting).await?;
    Ok(Json(CrateFavouritesAnswer { crate_id: id.as_str().to_string(), favourites: req.favourites, undo }))
}

/// Tracks of a crate, by their ids on a server (its default when not said), and albums of Cratarr's own library by id.
#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, rename = "Excluding"))]
struct LeftOutRequest {
    #[cfg_attr(test, ts(optional))]
    source: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(as = "Option<Vec<String>>", optional))]
    ids: Vec<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(as = "Option<Vec<String>>", optional))]
    albums: Vec<String>,
}

/// A crate's exclusions as its editor lists them: the tracks left out, as rows of the server followed, and the albums.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct CrateLeftOut {
    source: String,
    rows: Vec<cratarr_served::serve::playlists_row::PlaylistRow>,
    albums: Vec<cratarr_crates::app::crates::LeftOutAlbum>,
}

/// Takes tracks or whole albums out of a crate by hand (decision 0024, amended 2026-10-19): they stay out over its
/// conditions and toggles, an album's tracks now and later.
/// Every ranked crate whose fit holds anything, the account's (Settings' Musical taste).
async fn crate_fits(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>) -> Result<Json<Vec<cratarr_crates::app::crates::FitSummary>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.crates.crate_fits(acting).await?))
}

/// A ranked crate's fit (its Not for sheet): the traits learned from what was turned down for it, its rules.
async fn crate_fit(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<cratarr_domain::ids::CrateId>) -> Result<Json<cratarr_crates::app::crates::FitView>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.crates.crate_fit(&id, acting).await?))
}

/// What `PUT /api/crates/{id}/fit` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): nothing more than that it was kept.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct SetCrateFitAnswer {}

async fn set_crate_fit(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<cratarr_domain::ids::CrateId>, Json(fit): Json<cratarr_rules::crates::Fit>) -> Result<Json<SetCrateFitAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    app.crates.set_crate_fit(&id, fit, acting).await?;
    Ok(Json(SetCrateFitAnswer {}))
}

/// What `POST` and `DELETE /api/crates/{id}/left-out` answer (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): how many changed, and the Undo
/// where one was made (null otherwise).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct LeftOutAnswer {
    left_out: usize,
    undo: Option<String>,
}

async fn crate_leave_out(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<cratarr_domain::ids::CrateId>, Json(req): Json<LeftOutRequest>) -> Result<Json<LeftOutAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let (n, undo) = app.crates.crate_leave_out(&id, req.source.as_deref(), &req.ids, &req.albums, true, acting).await?;
    Ok(Json(LeftOutAnswer { left_out: n, undo }))
}

/// Puts tracks or albums left out of a crate back.
async fn crate_put_back(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<cratarr_domain::ids::CrateId>, Json(req): Json<LeftOutRequest>) -> Result<Json<LeftOutAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let (n, undo) = app.crates.crate_leave_out(&id, req.source.as_deref(), &req.ids, &req.albums, false, acting).await?;
    Ok(Json(LeftOutAnswer { left_out: n, undo }))
}

/// A crate's tracks left out by hand, as rows, and its albums left out, for its editor.
async fn crate_left_out(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<cratarr_domain::ids::CrateId>, Query(f): Query<Follow>) -> Result<Json<CrateLeftOut>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let (source, rows, albums) = app.crates.crate_left_out(&id, f.source.as_deref(), acting).await?;
    Ok(Json(CrateLeftOut { source, rows, albums }))
}

/// Tracks, by their ids on a server (its default when not said).
#[derive(Deserialize)]
struct ExcludeRequest {
    source: Option<String>,
    ids: Vec<String>,
}

/// What `POST` and `DELETE /api/excluded` answer (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): how many changed, and the Undo where one
/// was made (null otherwise).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct ExcludedChangeAnswer {
    excluded: usize,
    undo: Option<String>,
}

/// Excludes tracks from every automatic pick (decision 0024, amended 2026-10-19: global exclusions).
async fn exclude(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Json(req): Json<ExcludeRequest>) -> Result<Json<ExcludedChangeAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let (n, undo) = app.crates.exclude(req.source.as_deref(), &req.ids, true, acting).await?;
    Ok(Json(ExcludedChangeAnswer { excluded: n, undo }))
}

/// Puts excluded tracks back.
async fn include_again(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Json(req): Json<ExcludeRequest>) -> Result<Json<ExcludedChangeAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let (n, undo) = app.crates.exclude(req.source.as_deref(), &req.ids, false, acting).await?;
    Ok(Json(ExcludedChangeAnswer { excluded: n, undo }))
}

/// What `GET /api/excluded` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct ExcludedAnswer {
    source: String,
    excluded: usize,
    rows: Vec<cratarr_served::serve::playlists_row::PlaylistRow>,
}

/// The tracks excluded everywhere: how many, and as rows, for the Library's list.
async fn excluded(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(f): Query<Follow>) -> Result<Json<ExcludedAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let (source, n, rows) = app.crates.excluded_rows(f.source.as_deref(), acting).await?;
    Ok(Json(ExcludedAnswer { source, excluded: n, rows }))
}

#[derive(Deserialize)]
struct CrateFavouriteAlbumsRequest {
    favourite_albums: cratarr_rules::crates::Favourites,
}

/// What `PUT /api/crates/{id}/favourite-albums` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): the crate, its toggle now, and
/// the Undo where one was made (null otherwise).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct CrateFavouriteAlbumsAnswer {
    #[serde(rename = "crate")]
    #[cfg_attr(test, ts(rename = "crate"))]
    crate_id: String,
    favourite_albums: cratarr_rules::crates::Favourites,
    undo: Option<String>,
}

/// A crate's favourite albums toggle (decision 0024, amended 2026-10-19): `all`, `only` or `none`, kept for every
/// device, as the favourites toggle is.
async fn crate_favourite_albums(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Path(id): Path<cratarr_domain::ids::CrateId>,
    Json(req): Json<CrateFavouriteAlbumsRequest>,
) -> Result<Json<CrateFavouriteAlbumsAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let undo = app.crates.set_crate_favourite_albums(&id, req.favourite_albums, acting).await?;
    Ok(Json(CrateFavouriteAlbumsAnswer { crate_id: id.as_str().to_string(), favourite_albums: req.favourite_albums, undo }))
}

/// What `POST /api/crates/{id}/playlist` answers, 201 (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): the playlist made, how many tracks
/// it took, and the Undo where one was made (null otherwise).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct CratePlaylistAnswer {
    playlist: String,
    added: usize,
    undo: Option<String>,
}

async fn crate_playlist(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Path(id): Path<cratarr_domain::ids::CrateId>,
    Query(f): Query<Follow>,
    Json(req): Json<CratePlaylistRequest>,
) -> Result<(StatusCode, Json<CratePlaylistAnswer>), ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let (added, undo) = app.crates.crate_to_playlist(&id, f.source.as_deref(), &req.name, &req.without, acting).await?;
    Ok((StatusCode::CREATED, Json(CratePlaylistAnswer { playlist: app.playlists.id_of_name(&req.name, acting)?, added, undo })))
}

/// What `POST /api/home/weather` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): nothing more than that it was told.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct HomeWeatherAnswer {}

/// The weather as Home Assistant tells it (the cratarr-ha integration, on each change): Home's moment.
async fn home_weather(ctx: Ctx, Json(w): Json<cratarr_store::app::moment::Weather>) -> Result<Json<HomeWeatherAnswer>, ApiError> {
    ctx.serve()?;
    ctx.account().ok_or_else(|| ToggleError::Refused("Sign in to tell the weather.".into()))?;
    cratarr_store::app::moment::tell(w, cratarr_store::app::moment::now_secs());
    Ok(Json(HomeWeatherAnswer {}))
}

#[derive(Deserialize)]
struct MomentQuery {
    source: Option<String>,
    without: Option<String>,
    /// The page's clock: seconds east of UTC.
    tz: Option<i64>,
}

/// Home's moment: its name and a few albums near it, of the libraries switched on; its radio plays `like:now`.
async fn home_moment(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(q): Query<MomentQuery>) -> Result<Json<cratarr_crates::app::crates::MomentView>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let without: Vec<String> = q.without.as_deref().unwrap_or("").split(',').filter(|s| !s.is_empty()).map(str::to_string).collect();
    Ok(Json(app.crates.moment(q.source.as_deref(), &without, q.tz, acting).await?))
}

#[derive(Deserialize)]
struct HeardAlbums {
    ids: Vec<String>,
}

/// What `GET /api/home/new` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct HomeNewAnswer {
    albums: Vec<cratarr_playing::app::home::NewAlbum>,
}

/// Home's New for you (`app::home`).
async fn home_new(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>) -> Result<Json<HomeNewAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(HomeNewAnswer { albums: app.home_new(acting).await? }))
}

#[derive(Deserialize)]
struct HomeBack {
    /// The asking page's player: its queues left.
    player: Option<String>,
}

/// What `GET /api/home/back` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct HomeBackAnswer {
    items: Vec<cratarr_playing::app::home::Back>,
}

/// Home's Jump back in (`app::home`).
async fn home_back(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(q): Query<HomeBack>) -> Result<Json<HomeBackAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(HomeBackAnswer { items: app.home_back(q.player.as_deref(), acting).await? }))
}

/// What `GET /api/home/week` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): the week, none where there is nothing to show.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct HomeWeekAnswer {
    week: Option<cratarr_playing::app::home::Week>,
}

/// Home's Sounds like your week (`app::home`), of the libraries switched on.
async fn home_week(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(q): Query<TasteQuery>) -> Result<Json<HomeWeekAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let without: Vec<String> = q.without.as_deref().unwrap_or("").split(',').filter(|s| !s.is_empty()).map(str::to_string).collect();
    Ok(Json(HomeWeekAnswer { week: app.home_week(q.source.as_deref(), without, acting).await? }))
}

/// What `POST /api/home/heard` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): the albums asked that were heard.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct HomeHeardAnswer {
    heard: Vec<String>,
}

/// Of these albums, those the asking account heard 5% or more of (Home's New for you leaves them out).
async fn home_heard(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Json(b): Json<HeardAlbums>) -> Result<Json<HomeHeardAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(HomeHeardAnswer { heard: app.crates.heard_albums(b.ids, acting).await? }))
}

/// Home's Blast from the past (favourite tracks unplayed longest) and Grave digging (the albums most like the taste,
/// unplayed longest), of the libraries switched on.
async fn home_digging(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(q): Query<TasteQuery>) -> Result<Json<cratarr_crates::app::crates::Digging>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let without: Vec<String> = q.without.as_deref().unwrap_or("").split(',').filter(|s| !s.is_empty()).map(str::to_string).collect();
    Ok(Json(app.crates.digging(q.source.as_deref(), &without, acting).await?))
}

/// How many artists Home's Artists to explore shows: the open one and the others.
const EXPLORE: usize = 7;

/// Home's Artists to explore (the owner, 2026-10-23): artists of the libraries switched on with two albums or more, in a
/// new random order each time, only those TheAudioDB has a biography of (the owner, 2026-10-24); the first with a photo
/// open, each with its four biggest albums.
/// An artist Home offers to explore: their biggest albums here, their biography as read, and their one picture (PIC.2).
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct ExploredArtist {
    id: String,
    name: String,
    albums: Vec<String>,
    bio: Option<String>,
    photo: bool,
    picture: cratarr_domain::artist::Picture,
}

/// Home's artists to explore, and whom their biographies are from.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct HomeArtists {
    artists: Vec<ExploredArtist>,
    #[cfg_attr(test, ts(type = "string"))]
    credit: &'static str,
}

/// Whom Home's biographies are from.
const BIOS_FROM: &str = "TheAudioDB";

async fn home_artists(ctx: Ctx, Query(q): Query<TasteQuery>) -> Result<Json<HomeArtists>, ApiError> {
    let app = ctx.app.clone();
    let served = ctx.serve()?;
    let without: Vec<String> = q.without.as_deref().unwrap_or("").split(',').filter(|s| !s.is_empty()).map(str::to_string).collect();
    let on = app.insights.folders_on(q.source.as_deref(), &without);
    let lib = served.library.clone();
    let rows = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<_> {
        // Home shows no album without a cover (the owner, 2026-10-24).
        let coverless = lib.coverless()?;
        Ok(lib.artist_albums()?.into_iter().filter(|r| !coverless.contains(&r.3)).collect::<Vec<_>>())
    })
    .await
    .map_err(anyhow::Error::from)
    .and_then(|r| r)
    .map_err(ToggleError::from)?;
    // Per artist, their albums in the libraries switched on, the biggest first.
    let mut by: std::collections::BTreeMap<String, (String, Option<String>, Vec<(i64, String)>)> = Default::default();
    for (artist, name, mbid, album, folders, tracks) in rows {
        if cratarr_rules::crates::various(&name) || on.as_ref().is_some_and(|on| !folders.iter().any(|f| on.contains(f))) {
            continue;
        }
        by.entry(artist).or_insert_with(|| (name, mbid, Vec::new())).2.push((tracks, album));
    }
    let mut pool: Vec<(String, String, Option<String>, Vec<String>)> = by
        .into_iter()
        .filter(|(_, (_, _, albums))| albums.len() >= 2)
        .map(|(id, (name, mbid, mut albums))| {
            albums.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            (id, name, mbid, albums.into_iter().take(4).map(|(_, a)| a).collect())
        })
        .collect();
    // A new order each time (a plain shuffle from the clock: nothing here needs to be unguessable).
    let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
    for i in (1..pool.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        pool.swap(i, (seed % (i as u64 + 1)) as usize);
    }
    // Only artists with a biography (the owner, 2026-10-24), in the shuffled order, as read: Home reads none (SCENARIOS-LOOKUPS
    // LK.D3: a GET reads only what is stored; the builder, an artist's open and Discover's look read them).
    let Some(store) = app.artists.clone() else { return Ok(Json(HomeArtists { artists: Vec::new(), credit: BIOS_FROM })) };
    let mut chosen: Vec<((String, String, Option<String>, Vec<String>), cratarr_records::app::artists::Info)> = Vec::new();
    for item in pool {
        if chosen.len() >= EXPLORE {
            break;
        }
        // By the artist's id (PIC.3): one key, the artist page's too.
        if let Some(info) = store.info(&item.0).filter(|i| i.bio.is_some()) {
            chosen.push((item, info));
        }
    }
    // The open one: the first with a photo, else the first.
    if let Some(i) = chosen.iter().position(|(_, info)| !info.picture.stand_in) {
        chosen.swap(0, i);
    }
    let artists = chosen
        .into_iter()
        .map(|((id, name, _, albums), info)| ExploredArtist { id, name, albums, bio: info.bio, photo: !info.picture.stand_in, picture: info.picture })
        .collect();
    Ok(Json(HomeArtists { artists, credit: BIOS_FROM }))
}

/// Crates like a crate, among the account's own: `[{id, alike}]`, the closest first.
async fn similar_crates(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<cratarr_domain::ids::CrateId>) -> Result<Json<Vec<Alike>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let found = cratarr_playing::app::similar::crates_like(&app.crates, id.as_str(), SIMILAR_LISTS, acting).await?;
    Ok(Json(Alike::all(found)))
}

#[derive(Deserialize)]
struct InsightsQuery {
    source: Option<String>,
    period: Option<cratarr_base::app::history::Period>,
}

/// Insights (decision 0065): Collection's figures from the libraries switched on (`without`), of the server followed,
/// of the albums that came in the period (all when none is given).
async fn insights(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(f): Query<InsightsQuery>, RawQuery(q): RawQuery) -> Result<Json<cratarr_store::insights::Insights>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let period = f.period.unwrap_or(cratarr_base::app::history::Period::All);
    Ok(Json(app.insights.get(f.source.as_deref(), &without_of(q.as_deref()), period, acting).await.map(|r| (*r).clone()).map_err(ToggleError::from)?))
}

/// SCENARIOS-S3 T2 (family 5): the crate definition's types. The axes' answer is a list of the rules crate's `AxisView`, no struct of
/// this crate's to carry `ts(export)`: it is written here as the others are when the tests run. The editor's crate, as its type, is
/// the definition with its names and the artists it leaves out, flat.
#[cfg(test)]
mod answers_tests {
    use serde_json::{json, to_value};

    #[test]
    fn the_axis_type_is_written() {
        use ts_rs::TS;
        cratarr_rules::crates::AxisView::export_all(&ts_rs::Config::from_env()).unwrap();
    }

    /// Family 5b: the artists a crate leaves out, after a change, as their type.
    #[test]
    fn the_artists_a_crate_leaves_out_are_their_json_as_a_type() {
        let a = super::CrateArtists { crate_id: "c1".into(), not_artists: Vec::new(), undo: None };
        assert_eq!(to_value(&a).unwrap(), json!({ "crate": "c1", "not_artists": [], "undo": null }));
    }

    #[test]
    fn the_editors_crate_is_its_json_as_a_type() {
        use cratarr_rules::crates::{Condition, CrateDef, NameKind, Named, Value};
        let def = CrateDef { id: "c1".into(), name: "Dub".into(), conditions: vec![Condition::new("genre", false, Value::AnyOf { values: vec!["Dub".into()] })], off: Vec::new() };
        let names = [("ar-1".to_string(), Named { name: "Air".into(), kind: NameKind::Artist })].into();
        let got = super::CrateGot { def, not_artists: Vec::new(), names };
        assert_eq!(
            to_value(&got).unwrap(),
            json!({ "id": "c1", "name": "Dub", "conditions": [{ "axis": "genre", "not": false, "value": { "kind": "any_of", "values": ["Dub"] } }], "not_artists": [], "names": { "ar-1": { "name": "Air", "kind": "artist" } } })
        );
    }
}
