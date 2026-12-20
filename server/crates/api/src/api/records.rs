use cratarr_domain::ids::FolderKey;
use cratarr_served::serve::error_body::refused;
use cratarr_domain::ids::AccountId;
use cratarr_domain::ids::ArtistId;
use cratarr_core::run::Blocking;
use std::sync::Arc;
use axum::{Json, Router};
use axum::extract::{Path, Query, RawQuery, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use serde::{Deserialize, Serialize};
use cratarr_app::app::App;
use cratarr_store::app::error::ToggleError;
use cratarr_playing::app::playing::TrackStateView;
use cratarr_base::app::commands::Answer;
use crate::ctx::{ChangeAt, Ctx};
use cratarr_store::serve::listener::Listener;
use cratarr_library::change_log::{ChangeKind, Op, item_id};
use cratarr_app::app::core::credit_hand::ByHand;
use super::common::{Alike, ApiError, Applied, Change, Favorite, Follow, Kept, LastWins, Membership, NamedCopy, SIMILAR_LISTS, applied, artist_pictures, bandcamp_failed, discoverer, idempotency_key, is_older, kept_search_answer, own_album, refused_as_said, replay_gain_of, request_marks, search_page, served_song, started, switches_of, want_read, without_of, words_refused};

pub(crate) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/cover/{source}/{id}", get(cover))
        .route("/api/track/{source}/{id}/gain", get(track_gain))
        .route("/api/track/{source}/{id}", get(track_info))
        .route("/api/track/{source}/{id}/playlists", get(track_state))
        .route("/api/track/{source}/{id}/details", get(track_details))
        .route("/api/track/{source}/{id}/waveform", get(track_waveform))
        .route("/api/track/{source}/{id}/band-wave", get(track_band_wave))
        .route("/api/track/{source}/{id}/spectrum", get(track_spectrum))
        .route("/api/track/{source}/{id}/beats", get(track_beats))
        .route("/api/track/{source}/{id}/bands", get(track_bands))
        .route("/api/track/{source}/{id}/playlists/{playlist}", post(track_toggle))
        .route("/api/track/{source}/{id}/favorite", post(track_favorite))
        .route("/api/track/{source}/{id}/played", post(track_played))
        .route("/api/album-uses/{source}", get(album_uses))
        .route("/api/artists/{source}", get(artist_view))
        .route("/api/artists/{source}/favorite", get(artist_is_favorite).post(artist_favorite))
        .route("/api/albums/{source}/{album}", get(album_view))
        .route("/api/albums/tracks", post(albums_tracks))
        .route("/api/albums/{source}/{album}/cover", get(album_cover))
        .route("/api/covers/release-group/{rg}", get(release_group_cover))
        .route("/api/covers/stamps", get(cover_stamps))
        .route("/api/albums/{source}/{album}/similar", get(similar_albums))
        .route("/api/albums/{source}/{album}/play", post(play_album))
        .route("/api/albums/{source}/{album}/open", post(open_album))
        .route("/api/albums/{source}/{album}/credit", post(pick_credit))
        .route("/api/albums/{source}/{album}/favorite", post(album_favorite))
        .route("/api/albums/{source}/{album}/rating", get(album_rating).post(set_album_rating))
        .route("/api/albums", get(albums))
        // Asked of everyone: who may is the record's own (0101 point 2).
        .route("/api/albums/{source}/{album}/move", get(move_preview).post(move_album))
        .route("/api/albums/{source}/{album}/delete", post(delete_album))
        // A record's facts set by hand (0.13): one record or a selection. The administrators', and a record only in one person's
        // own music theirs (`may_change`).
        .route("/api/albums/overrides", put(set_overrides))
        // Classical (0.10): its composers, a composer's records, a track's other versions; everyone's.
        .route("/api/classical/composers", get(classical_composers))
        .route("/api/classical/composers/{key}", get(classical_composer))
        .route("/api/tracks/{source}/{id}/versions", get(track_versions))
        .route("/api/tracks/{source}/{id}", get(crate::serve::views::sheets::track))
        // Works and movements (0.12, decision 0086): a composer's works, a work with its recordings; everyone's.
        .route("/api/classical/composers/{key}/works", get(composer_works))
        .route("/api/works/{mbid}", get(work_view))
        .route("/api/artists/{id}/photo", get(artist_photo))
        .route("/api/artists/{id}/name", put(rename_artist).delete(reset_artist_name))
        .route("/api/artists/{id}/join", post(join_artist))
        .route("/api/artists/apart", post(keep_artists_apart))
        .route("/api/artists/{id}/split", post(split_artist))
        .route("/api/artists/{id}/change", post(change_artist))
        .route("/api/artists/{id}/offer", get(artist_offer))
        .route("/api/artists/{id}/picker", get(artist_picker))
        .route("/api/records/{id}/artists", delete(reset_record_artists))
        .route("/api/artists/lookup", get(artist_lookup))
        .route("/api/artists/about", get(artist_about))
        .route("/api/artists/bandcamp-found", get(bandcamp_found))
        .route("/api/artists/related", get(artist_related))
        // REL.9 (SCENARIOS-LOOKUPS LK.D7 row 24): an artist's Discogs facts as stored, every account's.
        .route("/api/artists/discogs", get(artist_discogs))
        .route("/api/artists/picks", get(artist_picks))
        .route("/api/tracks/describe", post(describe_tracks))
        // Discover (decision 0069): each account's own.
        .route("/api/discover", get(discover))
        .route("/api/discover/refresh", post(discover_refresh))
        .route("/api/discover/open", post(discover_open))
        .route("/api/discover/around", get(discover_around))
        .route("/api/discover/around/next", post(discover_around_next))
        .route("/api/discover/want", post(discover_want))
        .route("/api/artists/missing", get(artist_missing))
        // A label's page (C56), and a list's row opened: its record, made at open (Q33); a label About shows, opened (F9).
        .route("/api/labels/lookup", get(label_lookup))
        .route("/api/labels/{id}", get(label_page))
        // A label's heart (LBL.6): kept by its id, the account's own.
        .route("/api/labels/{id}/favorite", post(label_favorite))
        // Two labels joined by hand (MATCH.8 (e)): an administrator's, on the one path.
        .route("/api/labels/{id}/join", post(join_label))
        .route("/api/records/open", post(open_record))
        .route("/api/records/several", post(crate::serve::views::record::several))
        // A record as one object (DC1a): its entity for the viewer asking, from the place asked (SCENARIOS-DC1 RV1).
        .route("/api/records/{id}", get(crate::serve::views::record::record))
        // An album's Discogs facts as kept, for every account (CRED.11 (i), CRED.16; the owner's rule: no GET asks a source).
        .route("/api/albums/{source}/{album}/discogs", get(album_discogs))
        .route("/api/labels/open", post(open_label))
        .route("/api/artists/open", post(open_artist))
        .route("/api/discover/missing", get(discover_missing))
        .route("/api/musicbrainz/search", get(musicbrainz_search))
        .route("/api/discover/excluded", get(discover_excluded).delete(discover_take_back))
        .route("/api/discover/no", post(discover_no))
        .route("/api/discover/hide", post(discover_hide))
        .route("/api/discover/artist", get(discover_artist))
        .route("/api/discover/artist/photo", get(discover_artist_photo))
        // A card's thirty seconds (the owner, 2026-12-20: heard before it is asked for). A POST, as LK.0 asks: it reaches a
        // source for the person waiting on it, so it is no lookup a GET may answer.
        .route("/api/discover/preview", post(discover_preview))
        .route("/api/discover/artist/{name}/not", post(discover_artist_not))
        .route("/api/discover/artist/albums", get(discover_artist_albums).post(discover_artist_albums_read))
}

pub(crate) fn admin_routes() -> Router<Arc<App>> {
    Router::new()
            .route("/api/albums/{source}/{album}/delete-own", post(delete_own_album))
            .route("/api/albums/duplicates", get(album_duplicates))
            .route("/api/track/{source}/{id}/words", put(track_words_set))
            .route(
                "/api/albums/{source}/{album}/covers",
                get(album_covers).post(set_album_cover).put(upload_album_cover).delete(reset_album_cover).layer(axum::extract::DefaultBodyLimit::max(13 << 20)),
            )
            .route("/api/albums/{source}/{album}/covers/look", post(look_album_covers))
            .route("/api/albums/{source}/{album}/renumber/look", post(look_renumber))
            .route("/api/albums/{source}/{album}/references", get(album_references).put(choose_references))
            .route("/api/albums/{source}/{album}/card", get(intake_card))
            // The "Which release" row's Confirm of a guess (F53.7 (b), (d)): the one write.
            .route("/api/albums/{source}/{album}/card/confirm", post(confirm_card_guess))
            // A record's own Health problems (0.14): its page's and its menu's.
            .route("/api/albums/{source}/{album}/health", get(album_health))
            .route("/api/albums/{source}/{album}/release", get(album_release).post(open_album_release))
            // A record marked classical or not (0.10), library-wide.
            .route("/api/albums/{source}/{album}/classical", put(mark_classical))
}

/// A cover that could not be read now for a reason of Cratarr's own (M4: the catalogue, a task): 503, asked again after a few
/// seconds; never 404's "no cover", which a page keeps for the record.
pub(crate) fn cover_unread(what: &str, why: &str) -> Response {
    tracing::warn!(target: "library", cover = %what, reason = %why, "a cover not read now");
    let mut r = (StatusCode::SERVICE_UNAVAILABLE, [(header::RETRY_AFTER, HeaderValue::from_static("5"))], Json(cratarr_served::serve::error_body::ErrorBody::new("cover not read now"))).into_response();
    // Its line above is the answer's (SCENARIOS-LOG LOG.1).
    r.extensions_mut().insert(cratarr_core::diagnostics::Logged);
    r
}

/// One way a cover's address answers (0.19.1, the owner, 2026-12-08): its record's cover at a list's size, its record's whole, or
/// the picture in the track's own file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CoverStep {
    RecordSized(u32),
    Record,
    OwnFile,
}

/// What `GET /api/cover/cratarr/{id}` answers by, in order, the first with a picture: `record`, the id is a record's; `size`, a list's
/// size asked; `chosen`, the track's record has a cover chosen in Cratarr's store (COU.11: then never the file's own).
pub(crate) fn cover_steps(record: bool, size: Option<u32>, chosen: bool) -> Vec<CoverStep> {
    use CoverStep::*;
    match size {
        Some(s) => vec![RecordSized(s)],
        None if record || chosen => vec![Record],
        None => vec![OwnFile, Record],
    }
}

/// How long a browser keeps a cover: a stamped address (`?v=`, the cover's stamp) for good, else an hour.
pub(crate) fn cover_keep(v: Option<&str>) -> &'static str {
    if v.is_some_and(|v| !v.is_empty()) { "private, max-age=31536000, immutable" } else { "private, max-age=3600" }
}

async fn cover(ctx: Ctx, Path((source, id)): Path<(String, String)>, Query(q): Query<CoverStamp>, headers: HeaderMap) -> Response {
    use cratarr_media::covers::Outcome;
    let app = ctx.app.clone();
    if source == cratarr_store::bandcamp_ids::SOURCE {
        return bandcamp_cover(ctx.served.clone(), &id).await;
    }
    let inm = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok());
    // Kept as a record's cover is (0.19.1): an hour, or for good where its address carries the cover's stamp.
    let keep = (header::CACHE_CONTROL, HeaderValue::from_static(cover_keep(q.v.as_deref())));
    let tag = |etag: &str| HeaderValue::from_str(etag).unwrap_or(HeaderValue::from_static("\"\""));
    let own_file = |outcome: Outcome| match outcome {
        Outcome::NotFound => None,
        Outcome::Unread => Some(cover_unread(&id, "the catalogue not read")),
        Outcome::NotModified { etag } => Some((StatusCode::NOT_MODIFIED, [keep.clone(), (header::ETAG, tag(&etag))]).into_response()),
        Outcome::Image { content_type, etag, bytes } => Some(
            ([keep.clone(), (header::ETAG, tag(&etag)), (header::CONTENT_TYPE, HeaderValue::from_static(content_type))], bytes).into_response(),
        ),
    };
    let ours = source == cratarr_base::source::cratarr::KIND.id && (id.starts_with(cratarr_rules::ids::ALBUM) || id.starts_with(cratarr_rules::ids::SONG));
    let Some(served) = ctx.served.clone().filter(|_| ours) else {
        return own_file(app.playing.cover(&source, &id, inm).await).unwrap_or_else(|| refused(StatusCode::NOT_FOUND, "no cover"));
    };
    // One rule for the track address (0.19.1, the owner, 2026-12-08; COU.11, FA14, finding 86): a track's cover, whole or at a
    // list's size, is its record's where its file has none; a record's id is its resolved cover, at its size where one is asked;
    // a record whose cover is chosen in Cratarr's store shows that, never a file's own picture.
    let (s, asked) = (served.clone(), id.clone());
    let record = id.starts_with(cratarr_rules::ids::ALBUM);
    let found = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<Option<(String, bool)>> {
        if record {
            return Ok(Some((asked, false)));
        }
        let Some(album) = s.album_of_song_read(&asked)? else { return Ok(None) };
        let chosen = s.has_chosen_cover(&album)?;
        Ok(Some((album, chosen)))
    })
    .await;
    let (album, chosen) = match found {
        Ok(Ok(Some(found))) => found,
        // A track of no record: its own file's picture, whole; a list's size of it has none.
        Ok(Ok(None)) if q.size.is_none() => {
            return own_file(app.playing.cover(&source, &id, inm).await).unwrap_or_else(|| refused(StatusCode::NOT_FOUND, "no cover"));
        }
        Ok(Ok(None)) => return refused(StatusCode::NOT_FOUND, "no cover"),
        Ok(Err(e)) => return cover_unread(&id, &format!("{e:#}")),
        Err(e) => return cover_unread(&id, &e.to_string()),
    };
    for step in cover_steps(record, q.size, chosen) {
        match step {
            CoverStep::RecordSized(size) => {
                // Its print is the library's word, so a 304 reads nothing.
                let etag = format!("\"{}-{size}\"", served.cover_stamps().get(&album).map_or("", String::as_str));
                if inm.is_some_and(|h| cratarr_media::covers::etag_matches(h, &etag)) {
                    return (StatusCode::NOT_MODIFIED, [keep.clone(), (header::ETAG, tag(&etag))]).into_response();
                }
                match cratarr_playing::app::device_covers::for_list(&served, &album, size).await {
                    Ok(Some((ct, bytes))) => {
                        let ct = HeaderValue::from_static(cratarr_media::serve::art::picture_type(Some(&ct), &bytes));
                        return ([keep.clone(), (header::ETAG, tag(&etag)), (header::CONTENT_TYPE, ct)], bytes).into_response();
                    }
                    Ok(None) => {}
                    Err(e) => return cover_unread(&album, &format!("{e:#}")),
                }
            }
            CoverStep::OwnFile => {
                if let Some(r) = own_file(app.playing.cover(&source, &id, inm).await) {
                    return r;
                }
            }
            CoverStep::Record => {
                return match served.cover(&album, None, &headers).await {
                    Ok(mut r) => {
                        if r.status().is_success() || r.status() == StatusCode::NOT_MODIFIED {
                            r.headers_mut().insert(keep.0.clone(), keep.1.clone());
                        }
                        r
                    }
                    Err(e) => cover_unread(&album, &format!("{e:#}")),
                };
            }
        }
    }
    refused(StatusCode::NOT_FOUND, "no cover")
}

/// A track's ReplayGain (decision 0035): its track and album gains (dB) and peaks (linear), from its analysis, else
/// its file's tags, as Cratarr's library serves it; `{}` where none is known. The players level by it.
async fn track_gain(ctx: Ctx, Path((source, id)): Path<(String, String)>) -> Response {
    let gain = replay_gain_of(&ctx.app, &ctx.listener(), &source, &id).await;
    // Short-lived: an analysis comes, and the gain with it.
    let cache = (header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=600"));
    ([cache], Json(cratarr_store::serve::api::GainView::of(gain.as_ref()))).into_response()
}

/// What `GET /api/track/{source}/{id}` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct TrackInfoAnswer {
    id: String,
    name: String,
    artist: Option<String>,
    album: Option<String>,
    album_id: Option<String>,
}

/// A track's title, artist and album, for the local player's queue (decision 0022).
async fn track_info(State(app): State<Arc<App>>, Path((source, id)): Path<(String, String)>) -> Response {
    let Some((_, src)) = app.library.connected_sources().into_iter().find(|(s, _)| *s == source) else {
        return refused(StatusCode::NOT_FOUND, "That server is not connected.");
    };
    match src.track(&id).await {
        Ok(t) => Json(TrackInfoAnswer { id: t.id, name: t.title, artist: t.artist, album: t.album, album_id: t.album_id })
            .into_response(),
        Err(e) => refused(StatusCode::NOT_FOUND, format!("{e:#}")),
    }
}

/// Classical's index (0.10), off the request's thread.
async fn classical_index(served: Arc<cratarr_served::serve::Serve>) -> Result<Arc<cratarr_records::app::classical::Index>, ToggleError> {
    cratarr_core::run::spawn_blocking(move || cratarr_records::app::classical::index(&served))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))
}

/// The composers of the library's classical records (0.10): `[{key, name, sort_name, records, photo?}]`, every
/// spelling of one composer one.
/// The libraries switched off come as `without`: each composer's records of those switched on, those with none left
/// out (the owner, 2026-11-02: every number of the libraries switched on).
async fn classical_composers(ctx: Ctx, RawQuery(raw): RawQuery) -> Result<Json<Vec<cratarr_records::app::classical::Composer>>, ApiError> {
    let served = ctx.serve()?;
    let ix = classical_index(served.clone()).await?;
    let off: std::collections::HashSet<i64> = ctx.app.library.folders_off(&without_of(raw.as_deref())).into_iter().collect();
    let mut composers: Vec<cratarr_records::app::classical::Composer> = if off.is_empty() {
        ix.composers.clone()
    } else {
        let folders = cratarr_core::run::spawn_blocking(move || served.library.album_folders()).await.map_err(|e| ToggleError::Upstream(anyhow::anyhow!("{e}")))?.map_err(ToggleError::from)?;
        let on = |album: &String| folders.get(album).is_none_or(|held| cratarr_rules::crates::on_for(held, &off));
        ix.composers
            .iter()
            .filter_map(|c| {
                let records = c.albums.iter().filter(|a| on(a)).count();
                (records > 0).then(|| cratarr_records::app::classical::Composer { records, ..c.clone() })
            })
            .collect()
    };
    // PIC.2: a composer who is an album artist here shows that artist's one picture, its address the field's (none: the stand-in).
    let pictures = artist_pictures(&ctx.app, composers.iter().filter_map(|c| c.artist.clone()).collect()).await;
    for c in &mut composers {
        c.picture = c.artist.as_ref().and_then(|id| pictures.get(id).cloned());
        c.photo = c.picture.as_ref().and_then(|p| p.url.clone());
    }
    Ok(Json(composers))
}

/// What `GET /api/classical/composers/{key}` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct ClassicalComposerAnswer {
    key: String,
    name: String,
    records: Vec<String>,
}

/// A composer's classical records (0.10): `{key, name, records: [album id]}`, by their key or one given out before
/// that leads to them; 404 for none.
async fn classical_composer(ctx: Ctx, Path(key): Path<String>) -> Response {
    let found = match ctx.serve() {
        Ok(s) => classical_index(s).await,
        Err(e) => Err(e),
    };
    match found {
        Ok(ix) => match ix.composer(&key) {
            Some(c) => Json(ClassicalComposerAnswer { key: c.key.clone(), name: c.name.clone(), records: c.albums.clone() }).into_response(),
            None => refused(StatusCode::NOT_FOUND, "No such composer."),
        },
        Err(e) => ApiError::from(e).into_response(),
    }
}

/// A composer's works (0.12, decision 0086): `[{work, title, key?, catalogue?, parts, recordings}]`, their top-level
/// works (a work with no parent, or none known yet), the most recorded first, then by title; by their key or one given
/// out before that leads to them; 404 for none.
async fn composer_works(ctx: Ctx, Path(key): Path<String>) -> Response {
    let found = match ctx.serve() {
        Ok(s) => classical_index(s).await,
        Err(e) => Err(e),
    };
    match found {
        Ok(ix) => match ix.composer_works(&key) {
            Some(w) => Json(w).into_response(),
            None => refused(StatusCode::NOT_FOUND, "No such composer."),
        },
        Err(e) => ApiError::from(e).into_response(),
    }
}

/// A work (0.12, decision 0086): `{title, composers, parent?, parts, recordings}`, each recording's tracks in the
/// work's order (play them with `POST /api/play`, `kind: tracks`); 404 for a work the library holds no track of.
async fn work_view(ctx: Ctx, Path(mbid): Path<String>) -> Response {
    let found = match ctx.serve() {
        Ok(s) => classical_index(s).await,
        Err(e) => Err(e),
    };
    match found {
        Ok(ix) => match ix.work(&mbid) {
            Some(w) => Json(w).into_response(),
            None => refused(StatusCode::NOT_FOUND, "No such work in the library."),
        },
        Err(e) => ApiError::from(e).into_response(),
    }
}

/// A mark asked: a word, so one not in the set answers the refusal it always has, not a body the server could not read.
#[derive(Deserialize)]
struct MarkAsked {
    #[serde(default)]
    mark: Option<String>,
}

/// What `PUT /api/albums/{source}/{album}/classical` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is
/// generated): whether the record is classical now, and its mark by hand, `null` where it has none.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct MarkClassicalAnswer {
    classical: bool,
    classical_mark: Option<cratarr_domain::record::ClassicalMark>,
}

/// A record marked classical or not by hand (0.10; `null`: as Cratarr finds it), library-wide, outlasting every pass:
/// `{classical, classical_mark}`. The pages showing albums are told.
async fn mark_classical(ctx: Ctx, Path((source, album)): Path<(String, String)>, Json(b): Json<MarkAsked>) -> Result<Json<MarkClassicalAnswer>, ApiError> {
    use cratarr_domain::record::ClassicalMark as Mark;
    if source != cratarr_base::source::cratarr::KIND.id {
        return Err(ToggleError::Refused("Only Cratarr's own library's records are marked.".into()).into());
    }
    let mark = match b.mark.as_deref() {
        None => None,
        Some(m) => Some(Mark::of(m).ok_or_else(|| ToggleError::BadSettings("A mark is classical or not.".into()))?),
    };
    let s = ctx.serve()?;
    let (classical, kept) = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<(bool, Option<Mark>)> {
        anyhow::ensure!(s.library.has_album(&album)?, "That record is not in the library.");
        s.userdata.set_classical_mark(&album, mark, cratarr_store::app::moment::now_secs())?;
        let ix = cratarr_records::app::classical::index(&s)?;
        let r = ix.records.get(&album);
        Ok((r.is_some_and(|r| r.classical), r.and_then(|r| r.mark)))
    })
    .await
    .map_err(|e| ToggleError::Refused(format!("{e}")))?
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    ctx.app.collection.tell_changed();
    Ok(Json(MarkClassicalAnswer { classical, classical_mark: kept }))
}

/// What `PUT /api/albums/overrides` sets, as `set` (SCENARIOS-S3 T1; decision 0089): each fact by its name, absent to leave
/// it as it is, null to put it back to what Cratarr finds, a value to set it. Read through the store's `check`, fact by
/// fact in name order, so a refusal keeps its words and its 400.
#[derive(Debug, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct OverrideSet {
    #[cfg_attr(test, ts(as = "Option<cratarr_domain::record::RecordType>", optional = nullable, rename = "type"))]
    kind: Change<cratarr_domain::record::RecordType>,
    #[cfg_attr(test, ts(as = "Option<String>", optional = nullable))]
    title: Change<String>,
    #[cfg_attr(test, ts(as = "Option<Vec<String>>", optional = nullable))]
    secondary: Change<Vec<String>>,
    #[cfg_attr(test, ts(as = "Option<u32>", optional = nullable))]
    year: Change<u32>,
    #[cfg_attr(test, ts(as = "Option<Vec<String>>", optional = nullable))]
    genres: Change<Vec<String>>,
    #[cfg_attr(test, ts(as = "Option<bool>", optional = nullable))]
    classical: Change<bool>,
    #[cfg_attr(test, ts(as = "Option<Vec<String>>", optional = nullable))]
    styles: Change<Vec<String>>,
    #[cfg_attr(test, ts(as = "Option<Vec<String>>", optional = nullable))]
    moods: Change<Vec<String>>,
    #[cfg_attr(test, ts(as = "Option<Vec<String>>", optional = nullable))]
    tags: Change<Vec<String>>,
}

impl OverrideSet {
    /// The facts asked, each checked in its words (`userdata::overrides::check`).
    fn read(set: &serde_json::Map<String, serde_json::Value>) -> Result<OverrideSet, String> {
        let mut o = OverrideSet::default();
        for (field, value) in set {
            let kept = cratarr_store::userdata::overrides::check(field, value)?;
            let bad = |e: serde_json::Error| format!("{field}: {e}");
            match field.as_str() {
                "type" => o.kind = Change::of_kept(kept).map_err(bad)?,
                "title" => o.title = Change::of_kept(kept).map_err(bad)?,
                "secondary" => o.secondary = Change::of_kept(kept).map_err(bad)?,
                "year" => o.year = Change::of_kept(kept).map_err(bad)?,
                "genres" => o.genres = Change::of_kept(kept).map_err(bad)?,
                "classical" => o.classical = Change::of_kept(kept).map_err(bad)?,
                "styles" => o.styles = Change::of_kept(kept).map_err(bad)?,
                "moods" => o.moods = Change::of_kept(kept).map_err(bad)?,
                "tags" => o.tags = Change::of_kept(kept).map_err(bad)?,
                _ => return Err(format!("{field} cannot be set.")),
            }
        }
        Ok(o)
    }

    /// The facts as the store keeps them, by name, in name order; one left as it is is not among them.
    fn facts(&self) -> serde_json::Result<Vec<(String, Option<serde_json::Value>)>> {
        let all = [
            self.classical.fact("classical")?,
            self.genres.fact("genres")?,
            self.moods.fact("moods")?,
            self.secondary.fact("secondary")?,
            self.styles.fact("styles")?,
            self.tags.fact("tags")?,
            self.title.fact("title")?,
            self.kind.fact("type")?,
            self.year.fact("year")?,
        ];
        Ok(all.into_iter().flatten().collect())
    }
}

/// What `PUT /api/albums/overrides` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): each
/// record's facts set by hand now, as the store keeps them.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct SetOverridesAnswer {
    albums: std::collections::BTreeMap<String, cratarr_store::userdata::overrides::Overrides>,
}

/// Whether someone not an administrator, `mine` being their own music's folder, may change what `album` says: only where it lies in
/// people's own music alone and their copy speaks for it (the owner, 2026-11-07: "If it's owned by administrator, then only
/// administrator can edit"). A copy of one's own of a record in a main library gives no say. Blocking.
#[derive(Deserialize)]
struct SetOverrides {
    albums: Vec<String>,
    set: serde_json::Map<String, serde_json::Value>,
}

/// Records' facts set by hand (0.13, the owner; decision 0089): `{albums: [ids], set: {field: value
/// or null}}`, Cratarr's own library's albums. A field given is set (null: reset to what Cratarr finds), one left out
/// is left as it is; the fields are `type`, `secondary`, `year`, `genres` and `classical` (`userdata::overrides`). Kept
/// by each record, for every account; the library is built again with them before the answer, and the
/// pages are told. `{albums: {id: {field: value}}}`: each record's facts set now. All of them or none: `may_change` for each.
async fn set_overrides(ctx: Ctx, Json(b): Json<SetOverrides>) -> Result<Json<SetOverridesAnswer>, ApiError> {
    if b.albums.is_empty() || b.set.is_empty() {
        return Err(ToggleError::BadSettings("Name the records and what to set.".into()).into());
    }
    let facts = OverrideSet::read(&b.set).map_err(ToggleError::BadSettings)?.facts().map_err(|e| ToggleError::Refused(format!("{e}")))?;
    let s = ctx.serve()?;
    let albums = b.albums;
    let b_words = facts.iter().any(|(f, _)| matches!(f.as_str(), "genres" | "styles" | "moods" | "tags"));
    // Each record's Edit as `decide()` has it (CN5; SCENARIOS-DC1b CT7, T-DC1b-5): the one rule the crate sheet's Remove from this
    // record reads; all of them or none, refused in the record's words before anything is written.
    for album in &albums {
        crate::serve::views::record::decided(&ctx, cratarr_base::source::cratarr::KIND.id, album, cratarr_domain::record::Handler::Edit, None, None, &ctx.acting).await?;
    }
    let set = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<std::collections::BTreeMap<String, cratarr_store::userdata::overrides::Overrides>> {
        for album in &albums {
            anyhow::ensure!(s.library.has_album(album)?, "That record is not in the library.");
        }
        // A word typed into the genre or the style row edits its own row as each record shows it (GEN.25).
        let routing = facts.iter().any(|(f, v)| matches!(f.as_str(), "genres" | "styles") && v.is_some());
        let stored = if routing { Some(cratarr_base::app::words::stored(&s)?) } else { None };
        for album in &albums {
            let facts = match &stored {
                Some(st) => cratarr_base::app::words::record_by_hand(st, album, &facts),
                None => facts.clone(),
            };
            s.userdata.set_overrides(std::slice::from_ref(album), &facts, cratarr_store::app::moment::now_secs())?;
        }
        s.refresh(cratarr_core::run::job::ByHand::hand_edit().into())?;
        let mut out = std::collections::BTreeMap::new();
        for album in &albums {
            out.insert(album.clone(), s.userdata.overrides_of(album)?);
        }
        Ok(out)
    })
    .await
    .map_err(|e| ToggleError::Refused(format!("{e}")))?
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    ctx.app.collection.refresh().await;
    ctx.app.collection.tell_changed();
    // A record's words set by hand (0.15): the pages read them again.
    if b_words {
        cratarr_base::app::words::tell_changed();
    }
    Ok(Json(SetOverridesAnswer { albums: set }))
}

/// A track's Other versions (0.10): its MusicBrainz work, the work's composers, and the library's other tracks of it,
/// with their performers; 404 where the track has no work linked.
async fn track_versions(ctx: Ctx, Path((source, id)): Path<(String, String)>) -> Response {
    let none = || refused(StatusCode::NOT_FOUND, "This track has no work linked.");
    if source != cratarr_base::source::cratarr::KIND.id {
        return none();
    }
    let Ok(served) = ctx.serve() else { return none() };
    match classical_index(served.clone()).await {
        Ok(ix) => match ix.versions(Some(&*served), &id, &source) {
            Some(v) => Json(v).into_response(),
            None => none(),
        },
        Err(e) => ApiError::from(e).into_response(),
    }
}

/// The Library page's one list (decision 0034): every album of the used libraries, with its library and facts.
async fn albums(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(f): Query<Follow>) -> Json<cratarr_incoming::app::albums::AlbumsView> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Json(app.albums(f.source.as_deref(), acting).await.as_sent())
}

/// A track's file as it is (the track menu's Details): where it lies, its audio, size and dates, and every tag, in the
/// file's order (a tag Cratarr knows by its Picard name, any other by its own key).
/// A track's waveform (decision 0035): its analysis' 512 bins, each its RMS (0..=255 of the track's loudest bin), as
/// bytes; the seekbar draws it. 404 until the track is analysed (or while its file changed since, or when the decode
/// stopped early). It is the file that plays for whoever asks, and that can change under this address (a pick, a library
/// switched off): an ETag of when the analysis was made and of the file, asked again each time.
async fn track_waveform(ctx: Ctx, Path((source, id)): Path<(String, String)>, headers: HeaderMap) -> Response {
    let (cat, who) = (ctx.app.library.catalogue(), ctx.listener());
    let found = cratarr_core::run::spawn_blocking(move || waveform_for(&cat, &who, &source, &id, headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()))).await.ok().flatten();
    let Some((etag, bins)) = found else { return StatusCode::NOT_FOUND.into_response() };
    let mut res = match bins {
        None => StatusCode::NOT_MODIFIED.into_response(),
        Some(b) => ([(header::CONTENT_TYPE, "application/octet-stream")], b).into_response(),
    };
    let h = res.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-cache"));
    if let Ok(v) = HeaderValue::from_str(&etag) {
        h.insert(header::ETAG, v);
    }
    res
}

/// What names a file in an ETag.
fn file_stamp(folder: FolderKey, rel: &str) -> String {
    format!("{:x}-{:08x}", folder.number(), cratarr_served::serve::opus_copy_crc::crc32(rel.as_bytes()))
}

/// A track's waveform as `who` hears it: its ETag, and its bins unless that is what was `asked` with. None without an
/// analysis of the file that plays for them. Blocking.
pub(crate) fn waveform_for(cat: &cratarr_store::catalogue::Catalogue, who: &Listener, source: &str, id: &str, asked: Option<&str>) -> Option<(String, Option<Vec<u8>>)> {
    let (folder, rel) = who.place(cat, source, id).map(|(f, r)| (FolderKey::of_row(f), r))?;
    let analysis = cat.analysis_of(folder, &rel)?;
    // None from a decode that stopped early: a few seconds' waveform stretched over the whole track (2026-10-16).
    if analysis.complete == Some(false) {
        return None;
    }
    let (at, version) = cat.analysis_stamp(folder, &rel)?;
    let etag = format!("\"{version}-{at}-{}\"", file_stamp(folder, &rel));
    if asked == Some(etag.as_str()) {
        return Some((etag, None));
    }
    Some((etag, Some(analysis.waveform)))
}

/// A track's waveform in three bands (`analysis::band_wave`, the full-screen player's): a format byte (1), then 512
/// bins of the low band (below 150 Hz), 512 of the mid and 512 of the high (above 2.5 kHz), each its RMS as 0..=255 of
/// the loudest bin of any band. Worked out the first time it is asked for (a second or two), kept after. 404 for a
/// track Cratarr does not keep the file of; 503 when it cannot be worked out now. An ETag of its bytes.
async fn track_band_wave(ctx: Ctx, Path((source, id)): Path<(String, String)>, headers: HeaderMap) -> Response {
    let (cat, who) = (ctx.app.library.catalogue(), ctx.listener());
    let c = cat.clone();
    let Some((folder, rel)) = cratarr_core::run::spawn_blocking(move || who.place(&c, &source, &id)).await.ok().flatten() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(wave) = cratarr_incoming::app::analysis_pass::band_wave(cat, FolderKey::of_row(folder), rel).await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    kept_bytes(wave.0, 'b', &headers)
}

/// A track's spectrum (`analysis::spectrum`, the full-screen player's bands): 32 bands 20 times a second, as kept. Worked
/// out the first time it is asked for (a few seconds) and kept after. 404 for a track Cratarr does not keep the file
/// of; 503 when it cannot be worked out now. An ETag of its bytes.
async fn track_spectrum(ctx: Ctx, Path((source, id)): Path<(String, String)>, headers: HeaderMap) -> Response {
    let (cat, who) = (ctx.app.library.catalogue(), ctx.listener());
    let c = cat.clone();
    let Some((folder, rel)) = cratarr_core::run::spawn_blocking(move || who.place(&c, &source, &id)).await.ok().flatten() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(spectrum) = cratarr_incoming::app::analysis_pass::spectrum(cat, FolderKey::of_row(folder), rel).await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    kept_bytes(spectrum.0, 's', &headers)
}

/// Bytes kept for a track (its bands, its spectrum), with an ETag of them (`tag` before the crc) and asked again each
/// time (no-cache).
fn kept_bytes(bytes: Vec<u8>, tag: char, headers: &HeaderMap) -> Response {
    let etag = format!("\"{tag}{:08x}\"", cratarr_served::serve::opus_copy_crc::crc32(&bytes));
    let mut res = if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(etag.as_str()) {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        ([(header::CONTENT_TYPE, "application/octet-stream")], bytes).into_response()
    };
    let h = res.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-cache"));
    if let Ok(v) = HeaderValue::from_str(&etag) {
        h.insert(header::ETAG, v);
    }
    res
}

/// A track's beats (decision 0046): five bytes a beat, its time in milliseconds from the start (u32, little-endian), then
/// its strength (0..=255); none for a track without a tempo. Worked out when first asked for, where its analysis has
/// none yet (about a second; `app::analysis_pass::beats`). 404 for a track Cratarr does not keep the file of; 503 when
/// they cannot be worked out now. It changes with a new analysis, once when Beat this!'s beats replace the analysis' own
/// (decision 0049, amended), and with the file that plays for whoever asks: an ETag of when the analysis was made, whose
/// beats they are and of the file, asked again each time.
async fn track_beats(ctx: Ctx, Path((source, id)): Path<(String, String)>, Query(k): Query<Kept>, headers: HeaderMap) -> Response {
    for_visuals(ctx, source, id, headers, false, k.stored).await
}

/// A track's signals for the visuals (decision 0046, amended), as `analysis::signals::Signals` keeps them (format 3):
/// a format byte (3) and the number of sections, then each section: its id, kind (0 series, 1 hits, 2 marks, 3 the
/// band table), rate in tenths of Hz (0: a value a beat of `/beats`), channels, count (u32) and scale (10 bytes,
/// numbers little-endian), and its bytes (series: `count` frames of a byte a channel; hits: for each channel its
/// number (u32), then each one's time (ms, u32) and strength; marks: `count` times (ms, u32) with a byte each; the band
/// table: each band's low and high edge, Hz, u16, 0 open). The sections:
/// - 0 the bands (sub, bass, low-mid, mid, presence, air);
/// - 1 the loudness as heard, 10 a second (EBU R128 momentary, thirds of a dB from -70 LUFS: the file's own, before
///   any levelling);
/// - each band: 2 level (20 a second), 3 flux (20), 4 hits, 5 percussive and 6 harmonic level (10), 7 percussive hits,
///   8 crest (5), 9 width (5), 18 swell (10);
/// - the whole track: 10 spectral centroid (10), 11 chroma (5 × 12), 12 harmonic change (10) and 13 its peaks, 14
///   novelty (a value a beat, or 2 a second without beats) and 15 section boundaries, 16 each beat's place in its bar
///   (with how sure, in its scale byte; none without enough beats), 17 swell and 19 build-up (10).
///
/// A page skips the sections it does not know. Empty where the decode did not cover the whole file. Worked out and kept
/// as `track_beats`, in the same decode; served under its old name, `bands`.
async fn track_bands(ctx: Ctx, Path((source, id)): Path<(String, String)>, Query(k): Query<Kept>, headers: HeaderMap) -> Response {
    for_visuals(ctx, source, id, headers, true, k.stored).await
}

/// A track's beats, or its bands: as kept or worked out now (`app::analysis_pass::visual`).
async fn for_visuals(ctx: Ctx, source: String, id: String, headers: HeaderMap, bands: bool, stored: bool) -> Response {
    let (cat, who) = (ctx.app.library.catalogue(), ctx.listener());
    let c = cat.clone();
    let file = cratarr_core::run::spawn_blocking(move || who.place(&c, &source, &id)).await.ok().flatten();
    let Some((folder, rel)) = file.map(|(f, r)| (FolderKey::of_row(f), r)) else { return StatusCode::NOT_FOUND.into_response() };
    let named = file_stamp(folder, &rel);
    // Only what is kept: none is a 404, not a decode.
    if stored {
        let (c, r) = (cat.clone(), rel.clone());
        let kept = cratarr_core::run::spawn_blocking(move || cratarr_incoming::app::analysis_pass::kept(&c, folder, &r)).await.unwrap_or((None, None));
        let kept = if bands { kept.1.map(|s| s.0) } else { kept.0.map(|b| b.0) };
        if kept.is_none() {
            return StatusCode::NOT_FOUND.into_response();
        }
    }
    // Not now: the file did not decode, or its turn or decode took too long; the page may ask again later.
    let got = if bands {
        cratarr_incoming::app::analysis_pass::signals(cat.clone(), folder, rel.clone()).await.map(|b| b.0)
    } else {
        cratarr_incoming::app::analysis_pass::beats(cat.clone(), folder, rel.clone()).await.map(|b| b.0)
    };
    let Some(bytes) = got else { return StatusCode::SERVICE_UNAVAILABLE.into_response() };
    let (stamp, final_beats) =
        cratarr_core::run::spawn_blocking(move || (cat.analysis_stamp(folder, &rel), cat.beats_are_beat_this(folder, &rel))).await.unwrap_or_default();
    // The bands' form in theirs: a copy kept from another form never answers for this one; nor one from before Beat
    // this!'s beats (decision 0049, amended).
    let kind = if bands { format!("s{}", cratarr_media::analysis::signals::FORMAT) } else { "b".to_string() };
    let by = if final_beats { "-bt" } else { "" };
    let etag = stamp.map(|(at, version)| format!("\"{kind}-{version}-{at}{by}-{named}\""));
    if etag.is_some() && headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == etag.as_deref() {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    let mut res = ([(header::CONTENT_TYPE, "application/octet-stream")], bytes).into_response();
    let h = res.headers_mut();
    if let Some(v) = etag.and_then(|e| HeaderValue::from_str(&e).ok()) {
        // The analysis' own beats may yet give way to Beat this!'s, and another copy may come to play: asked again each
        // time (a 304 while they stay).
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-cache"));
        h.insert(header::ETAG, v);
    }
    res
}

/// A track's file as it is (the track sheet's Info, `GET /api/track/{source}/{id}/details`): where it lies (`path` within `folder`), its
/// audio, its size, when it was changed and came in (epoch s), its genres as the panel matches them, every tag in the file's order,
/// the asking account's plays; AudioMuse's facts beside, flattened (the page's own `Felt`). The page's type (PK10): generated.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct TrackFile {
    pub path: String,
    pub folder: Option<String>,
    pub format: Option<String>,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    pub duration_ms: Option<u64>,
    /// Its tempo (decision 0035): the BPM tag, else the analysis'; none without a beat.
    pub bpm: Option<u32>,
    /// Its disc as its record's places count it (the record's list place, else the disc tag, else the folder), and its record's
    /// disc count from the same places (0.19.1: one rule for the disc headings, the album's `discs` and a track's "Disc 2 of 3").
    /// None where the library has no place for it.
    pub disc: Option<u32>,
    pub discs: Option<u32>,
    pub size: Option<u64>,
    pub modified: Option<u64>,
    pub added: Option<i64>,
    pub genres: Vec<String>,
    pub tags: Vec<FileTag>,
    pub play_count: Option<u32>,
    pub last_played: Option<i64>,
    /// AudioMuse's facts (energy, key, style, mood, danceability), the page's `Felt`.
    #[serde(flatten)]
    #[cfg_attr(test, ts(skip))]
    pub felt: serde_json::Map<String, serde_json::Value>,
}

/// One of a file's tags: its name (Picard's where known, else the raw key) and its value.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct FileTag {
    pub name: String,
    pub value: String,
}

async fn track_details(ctx: Ctx, Path((source, id)): Path<(String, String)>, Query(q): Query<NamedCopy>) -> Response {
    let app = ctx.app.clone();
    if source == cratarr_store::bandcamp_ids::SOURCE {
        return bandcamp_details(&ctx, &id).await;
    }
    // Its tempo as the library serves it (the BPM tag, else the analysis'), of the file shown below. That file is the copy that
    // streams: the one a queue's Play from names, as the stream takes it (the owner, testing 0.16.0: the main copy was shown).
    let mut who = ctx.listener();
    who.from = q.from.as_deref().and_then(|l| ctx.served.as_ref()?.folder_of_library(l));
    let song = served_song(&app, &who, &source, &id).await;
    let bpm = song.as_ref().and_then(|s| s.bpm);
    // Its disc and its record's disc count as the record's places give them (0.19.1), not its file's disc tags.
    let (disc, discs) = (song.as_ref().and_then(|s| s.disc_number), song.as_ref().and_then(|s| s.disc_count));
    // Its genres as every door shows them: the words store's, through the library (FINDINGS-SF, Q-SF-c).
    let genres: Vec<String> = song.map(|s| s.genres.into_iter().map(|g| g.name).collect()).unwrap_or_default();
    let cat = app.library.catalogue();
    // Whose plays these are: the listener's (read here, as the blocking work below has no request of its own).
    let listener = ctx.served.clone().and_then(|s| ctx.account().map(|u| (s, u)));
    let read = cratarr_core::run::spawn_blocking(move || -> Option<TrackFile> {
        let track = cat.track_of_source(&source, &id)?;
        let (folder, rel) = who.place(&cat, &source, &id)?;
        let root = cat.folders().get(FolderKey::of_row(folder))?.clone();
        let path = root.join(&rel);
        let meta = std::fs::metadata(&path).ok();
        let modified = meta.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs());
        let (file, _) = cratarr_catalogue::tags::read(&path).ok()?;
        let tags: Vec<FileTag> = file.items.iter().map(|(raw, name, value)| FileTag { name: name.unwrap_or(raw).to_string(), value: value.clone() }).collect();
        // The listener's plays of it, and AudioMuse's facts (decision 0054): energy, key, style, mood, danceability.
        let song = track.served();
        let plays = listener
            .as_ref()
            .and_then(|(s, u)| s.userdata.get(&u, cratarr_store::userdata::Kind::Song, std::slice::from_ref(&song)).ok())
            .and_then(|mut m| m.remove(&song));
        // Its moods: those it stands out on against the library's (the crates' facts, kept).
        let stand_out = cratarr_store::app::audiomuse::stand_out(cat.crate_facts_for_request().ok().into_iter().flat_map(|f| f.iter().filter_map(|x| x.clap_moods).collect::<Vec<_>>()));
        let mut muse = cratarr_store::app::audiomuse::details(cat.audiomuse_of(track).as_ref(), &stand_out);
        let felt = muse.as_object_mut().map(std::mem::take).unwrap_or_default();
        Some(TrackFile {
            folder: root.file_name().map(|n| n.to_string_lossy().into_owned()),
            format: file.format,
            bitrate_kbps: file.bitrate_kbps,
            sample_rate_hz: file.sample_rate_hz,
            bit_depth: file.bit_depth,
            channels: file.channels,
            duration_ms: file.duration_ms,
            bpm,
            disc,
            discs,
            size: meta.map(|m| m.len()),
            modified,
            added: cat.born_of(track),
            genres,
            path: rel,
            tags,
            play_count: plays.as_ref().map(|a| a.play_count),
            last_played: plays.as_ref().and_then(|a| a.play_date),
            felt,
        })
    });
    match read.await.ok().flatten() {
        Some(details) => Json(details).into_response(),
        None => refused(StatusCode::NOT_FOUND, "That track's file cannot be read."),
    }
}

/// A Bandcamp preview's details (decision 0071): no file of Cratarr's, so what its album's page says of it, the stream
/// as Bandcamp serves it (MP3, 128 kb/s), its page in place of a path (the owner, 2026-10-25: Info failed on it). A record's own
/// page read so keeps its tags (GEN.60).
async fn bandcamp_details(ctx: &Ctx, id: &str) -> Response {
    let found = match cratarr_store::bandcamp_ids::read_id(id) {
        Some((url, n)) => cratarr_outside::bandcamp::Bandcamp::get().album(&url, cratarr_outside::app::outside::By::listed_page(&ctx.app.outside())).await.ok().map(|a| (a, n)),
        None => None,
    };
    let Some((a, n)) = found else {
        return refused(StatusCode::NOT_FOUND, "That track's page on Bandcamp cannot be read.");
    };
    cratarr_base::app::words::keep_bandcamp_read(ctx.served.clone(), &a.url, &a.tags).await;
    let t = a.tracks.iter().find(|t| t.n == n);
    let tag = |name: &str, value: String| FileTag { name: name.into(), value };
    let mut tags = vec![
        tag("Title", t.map(|t| t.title.clone()).unwrap_or_default()),
        tag("Artist", t.and_then(|t| t.artist.clone()).unwrap_or_else(|| a.artist.clone())),
        tag("Album", a.title.clone()),
    ];
    if n > 0 {
        tags.push(tag("Track", n.to_string()));
    }
    Json(TrackFile {
        path: t.and_then(|t| t.page.clone()).unwrap_or_else(|| a.url.clone()),
        folder: None,
        format: Some("MP3".into()),
        bitrate_kbps: u32::try_from(cratarr_outside::bandcamp::BYTES_PER_SEC * 8 / 1000).ok(),
        sample_rate_hz: None,
        bit_depth: None,
        channels: None,
        duration_ms: t.and_then(|t| t.duration_secs).map(|s| (s * 1000.0).round() as u64),
        bpm: None,
        disc: None,
        discs: None,
        size: None,
        modified: None,
        added: None,
        genres: Vec::new(),
        tags,
        play_count: None,
        last_played: None,
        felt: serde_json::Map::new(),
    })
    .into_response()
}

#[derive(Deserialize)]
struct AlbumRef {
    source: String,
    id: String,
}

#[derive(Deserialize)]
struct AlbumsTracks {
    albums: Vec<AlbumRef>,
}

/// Most albums one call reads.
const ALBUMS_TRACKS_MOST: usize = 20_000;

/// What `POST /api/albums/tracks` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): every
/// track of the albums asked, in their order.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct AlbumsTracksAnswer {
    tracks: Vec<cratarr_playing::app::playing::AlbumsTrack>,
}

/// Several albums' tracks in one call (0.9.4, the owner: Select › All's menu on 2,884 albums said "cannot reach"):
/// the albums in the order given, each one's in play order; Cratarr's own library read in one go, a few queries.
async fn albums_tracks(State(app): State<Arc<App>>, Json(b): Json<AlbumsTracks>) -> Result<Json<AlbumsTracksAnswer>, ApiError> {
    if b.albums.len() > ALBUMS_TRACKS_MOST {
        return Err(ToggleError::Refused(format!("At most {ALBUMS_TRACKS_MOST} albums at once.")).into());
    }
    let albums: Vec<(String, String)> = b.albums.into_iter().map(|a| (a.source, a.id)).collect();
    Ok(Json(AlbumsTracksAnswer { tracks: app.playing.tracks_of_albums(&albums).await }))
}

async fn album_view(ctx: Ctx, Path((source, album)): Path<(String, String)>) -> Result<Json<cratarr_playing::app::playing::AlbumView>, ApiError> {
    use cratarr_incoming::app::incoming::AlbumFate;
    let app = ctx.app.clone();
    if source == cratarr_store::bandcamp_ids::SOURCE {
        return Ok(Json(bandcamp_album_view(&ctx, &album, &ctx.acting).await?));
    }
    let failed = match app.playing.album_view(&source, &album, &ctx.acting).await {
        Ok(v) if !v.rows.is_empty() => return Ok(Json(v)),
        Ok(v) => Ok(v),
        Err(e) => Err(e),
    };
    // A record not had (C54): its own page from the catalogue, with the asking account's request of it; one merged into a record
    // the library holds answers that one's view.
    if source == cratarr_base::source::cratarr::KIND.id
        && failed.is_err()
        && let Some((mut v, not_had)) = app.playing.record_view(&album, &ctx.acting).await?
    {
        if not_had
            && let (Some(serve), Some(account), Some(record)) = (ctx.served.clone(), ctx.account(), cratarr_library::ids::record_number(&v.id))
        {
            v.more.request = cratarr_requests::app::requests::request_of_record(&app, &serve, account.as_str(), record, &ctx.acting).await.unwrap_or_else(|e| {
                tracing::debug!("the request of {album}: {e:#}");
                None
            });
        }
        return Ok(Json(v));
    }
    // A link from before 0.16 opens its record, which the answer's id says. A record nothing plays of now is no answer: that
    // album's fate is what its old id finds.
    if source == cratarr_base::source::cratarr::KIND.id
        && let Some(record) = moved_to(&app, &album).await
        && let Ok(v) = app.playing.album_view(&source, &record, &ctx.acting).await
        && !v.rows.is_empty()
    {
        return Ok(Json(v));
    }
    match app.incoming.album_fate(&source, &album).await {
        Some(AlbumFate::Moved(now)) if now != album => Ok(Json(app.playing.album_view(&source, &now, &ctx.acting).await?)),
        Some(AlbumFate::NotYet(title)) => Err(ToggleError::Refused(format!("{title} is in Music now. The server has not added it yet.")).into()),
        Some(AlbumFate::Deleted(title)) => Err(ToggleError::Refused(format!("{title} was deleted.")).into()),
        _ => Ok(Json(failed?)),
    }
}

/// What an id from before 0.16 is now (`Catalogue::named_now`).
async fn moved_to(app: &Arc<App>, old: &str) -> Option<String> {
    let (catalogue, old) = (app.library.catalogue(), old.to_string());
    cratarr_core::run::spawn_blocking(move || catalogue.named_now(&old)).await.ok().flatten()
}

/// A Bandcamp album in the panel (decision 0071, the owner 2026-10-25: "I don't see why not"): its tracks as its page
/// gives them, each played through the relay as a preview's; the ones Bandcamp does not stream shown, not playable.
async fn bandcamp_album_view(ctx: &Ctx, album: &str, acting: &cratarr_core::serve::who::Acting) -> Result<cratarr_playing::app::playing::AlbumView, ToggleError> {
    let (url, _) = cratarr_store::bandcamp_ids::read_id(album).ok_or_else(|| ToggleError::Refused("That is not an album on Bandcamp.".into()))?;
    let a = cratarr_outside::bandcamp::Bandcamp::get().album(&url, cratarr_outside::app::outside::By::listed_page(&ctx.app.outside())).await.map_err(|e| ToggleError::Refused(bandcamp_failed(ctx.served.as_deref(), &e, acting)))?;
    // A record's own page, read: its tags kept as its Bandcamp words (GEN.60); any other page keeps nothing.
    cratarr_base::app::words::keep_bandcamp_read(ctx.served.clone(), &a.url, &a.tags).await;
    // What Discover knows of it, where it suggested it (the owner, 2026-10-25: "as much as our own panel").
    let known = match ctx.served.clone().and_then(|s| ctx.account().map(|a| (s, a))) {
        Some((s, account)) => {
            let page = a.url.clone();
            cratarr_core::run::spawn_blocking(move || cratarr_records::app::discover::suggestion_on_bandcamp(&s, account.as_str(), &page)).await.ok().and_then(Result::ok).flatten()
        }
        None => None,
    };
    let year = a
        .released
        .as_deref()
        .and_then(|d| d.get(..4)?.parse::<u32>().ok())
        .or_else(|| known.as_ref().and_then(|k| k.year).and_then(|y| u32::try_from(y).ok()))
        .filter(|y| *y > 0);
    let genres = known.as_ref().map(|k| k.genres.clone()).unwrap_or_default();
    let tags: Vec<String> = a.tags.iter().filter(|t| !genres.iter().any(|g| g.eq_ignore_ascii_case(t))).cloned().collect();
    let mut links = vec![cratarr_records::app::discover::Link { name: "Bandcamp".into(), url: a.url.clone() }];
    links.extend(known.as_ref().map(|k| k.links.clone()).unwrap_or_default().into_iter().filter(|l| l.name != "Bandcamp"));
    // What a Want of it sends (W1): the record that holds its page, else the release group Discover found its page by.
    let (record, release_group) = match ctx.served.clone() {
        Some(s) => {
            let page = a.url.clone();
            cratarr_core::run::spawn_blocking(move || {
                let record = s.catalogue().record_named_by(None, Some(&page)).ok().flatten();
                let group = if record.is_none() { s.userdata.bandcamp_found_group(&page).ok().flatten() } else { None };
                (record.map(cratarr_library::ids::record), group)
            })
            .await
            .unwrap_or_default()
        }
        None => (None, None),
    };
    // Where the viewer's request of it stands (G3), as a record not had's page says: by its record, else its group's.
    let request = match (ctx.served.clone(), ctx.account()) {
        (Some(serve), Some(account)) => {
            let by = record.as_deref().and_then(cratarr_library::ids::record_number);
            cratarr_requests::app::requests::request_of(&ctx.app, &serve, account.as_str(), by, release_group.as_deref(), acting).await.unwrap_or_else(|e| {
                tracing::debug!("the request of {}: {e:#}", a.url);
                None
            })
        }
        _ => None,
    };
    // Its label as About shows it (F9): a chip opening the one label of its name, where exactly one has it.
    let labels = match (ctx.served.clone(), a.label.clone()) {
        (Some(s), Some(name)) => cratarr_core::run::spawn_blocking(move || cratarr_records::app::labels::of_text(s.catalogue(), &name)).await.ok().and_then(Result::ok).unwrap_or_default(),
        _ => Vec::new(),
    };
    // BCA.5: who its credit is on MusicBrainz, as kept, else whether it is asked (the view's open begins it, BCA.6).
    let bandcamp_credit = cratarr_records::app::bandcamp_credit::credit_of(ctx.served.clone(), &a.url, &a.artist).await;
    let more = cratarr_playing::app::playing::AlbumMore {
        bandcamp_credit,
        released: a.released.clone(),
        label: a.label.clone(),
        labels,
        about: a.about.clone(),
        credits: a.credits.clone(),
        tags,
        links,
        listeners: known.as_ref().and_then(|k| k.listeners),
        words: None,
        record,
        release_group,
        request,
        ..cratarr_playing::app::playing::AlbumMore::default()
    };
    let rows = a
        .tracks
        .iter()
        .map(|t| {
            let id = cratarr_outside::bandcamp::track_id(&a.url, t.n);
            cratarr_served::serve::playlists_row::PlaylistRow {
                picture: None,
                artists: Vec::new(),
                entry: id.clone(),
                file: t.title.clone(),
                id: t.plays().then_some(id),
                name: Some(t.title.clone()),
                artist: Some(t.artist.clone().unwrap_or_else(|| a.artist.clone())),
                album: Some(a.title.clone()),
                duration_secs: t.duration_secs,
                track: Some(t.n),
                album_id: Some(album.to_string()),
                missing: !t.plays(),
                ..Default::default()
            }
        })
        .collect();
    Ok(cratarr_playing::app::playing::AlbumView {
        source: cratarr_store::bandcamp_ids::SOURCE.into(),
        id: album.to_string(),
        title: a.title,
        artist: Some(a.artist),
        year,
        genres,
        format: Some("MP3".into()),
        bitrate_kbps: Some((cratarr_outside::bandcamp::BYTES_PER_SEC * 8 / 1000) as u32),
        rows,
        added: None,
        played: None,
        plays: None,
        files_state: None,
        more,
    })
}

/// A track's playlists and favourite, for the local player's track (decision 0022).
async fn track_state(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path((source, id)): Path<(String, String)>) -> Result<Json<TrackStateView>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.playing.track_state(&source, &id, acting).await?))
}

async fn track_toggle(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Path((source, id, playlist)): Path<(String, String, String)>,
    Query(f): Query<Membership>,
) -> Result<Json<TrackStateView>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.playing.track_toggle(&source, &id, &playlist, f.member, acting).await?))
}

/// A track's heart, the last change winning (decision 0087): an older one answers the state as it stands.
async fn track_favorite(
    ctx: Ctx,
    at: ChangeAt,
    Path((source, id)): Path<(String, String)>,
    Query(f): Query<Favorite>,
) -> Result<Json<Applied<TrackStateView>>, ApiError> {
    let w = LastWins::of(&ctx, at, ChangeKind::Favourite, item_id("track", &source, &id));
    if is_older(&w) {
        let now: TrackStateView = ctx.app.playing.track_state(&source, &id, &ctx.acting).await?;
        return Ok(applied(now, at, false));
    }
    let view = ctx.app.playing.track_favorite(&source, &id, f.on, &ctx.acting).await?;
    if let Some(w) = &w {
        w.made(Op::of(f.on));
    }
    Ok(applied(view, at, true))
}

/// An artist asked for by name, or Cratarr's own by their id for life (`id=ar-<n>`, C55), which goes first.
#[derive(Deserialize)]
struct ArtistName {
    #[serde(default)]
    name: String,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    on: bool,
}

/// An artist for the panel (decided 2026-10-16): by name, as the albums credit them (`?name=`), or Cratarr's own by their id
/// (`?id=ar-<n>`, C55), who need have no album here. The libraries switched off come as `without` (`without_of`): their albums
/// and tracks left out.
async fn artist_view(ctx: Ctx, Path(source): Path<String>, Query(q): Query<ArtistName>, RawQuery(raw): RawQuery) -> Response {
    // ENT.1: an artist here by its id is the one entity (`entity_id`, the one place the `ar-<n>` form is told from a source's name).
    if let Some(artist) = entity_id(&source) {
        return artist_entity(&ctx, artist, &ctx.acting, &without_of(raw.as_deref())).await;
    }
    match ctx.app.playing.artist_view(&source, &q.name, q.id.as_deref(), &without_of(raw.as_deref()), &ctx.acting).await {
        Ok(view) => Json(view).into_response(),
        Err(e) => ApiError::from(e).into_response(),
    }
}

/// Whether `/api/artists/{source}` names an artist here by its id (`ar-<n>`, ENT.1) rather than a source: the one place it is told.
/// No source is named so (`sources_never_take_an_artists_id`).
fn entity_id(segment: &str) -> Option<ArtistId> {
    ArtistId::of_served(segment)
}

/// `GET /api/artists/ar-<n>?from=<place>&without=…`: the artist's one answer for the viewer asking (ENT.1), the libraries switched off
/// (`without`, as the lists' requests carry it) left out of its counts (0.18.12); 404 for an id never given. A GET reads what is kept
/// and asks no source.
async fn artist_entity(ctx: &Ctx, artist: ArtistId, acting: &cratarr_core::serve::who::Acting, without: &[String]) -> Response {
    let Ok(serve) = ctx.serve() else { return refused(StatusCode::CONFLICT, "Cratarr's own library is not open.") };
    let viewer = cratarr_base::app::requests_base::viewer(&serve, acting);
    let libraries: std::collections::HashMap<i64, String> = crate::serve::views::record::libraries(&ctx.app, &serve, &viewer.account).into_iter().map(|l| (l.folder.number(), l.name)).collect();
    let picture = artist_picture(&ctx.app, &serve, artist).await;
    let off = ctx.app.library.folders_off(without);
    let s = serve.clone();
    match cratarr_core::run::spawn_blocking(move || cratarr_app::app::core::artists::artist_entity(&s, artist, &viewer, &libraries, picture, &off)).await {
        Ok(Ok(Some(entity))) => Json(entity).into_response(),
        Ok(Ok(None)) => refused(StatusCode::NOT_FOUND, cratarr_domain::artist::said::GONE),
        Ok(Err(e)) => {
            tracing::warn!(target: "server", artist = artist.number(), reason = %format!("{e:#}"), "an artist's view was not read");
            refused(StatusCode::BAD_GATEWAY, "The artist could not be read.")
        }
        Err(e) => {
            tracing::warn!(target: "server", artist = artist.number(), reason = %e, "an artist's view was not read");
            refused(StatusCode::BAD_GATEWAY, "The artist could not be read.")
        }
    }
}

/// An artist's one picture (PIC.1's field, ENT.1, ENT.12, PIC.2): what the artist store keeps by its id, through `picture_of`; the
/// stand-in where none shows, or with no store. Read from what is kept: nothing is asked.
pub(crate) async fn artist_picture(app: &App, _served: &Arc<cratarr_served::serve::Serve>, artist: ArtistId) -> cratarr_domain::artist::Picture {
    let id = cratarr_library::ids::artist(artist.number());
    artist_pictures(app, vec![id.clone()]).await.remove(&id).unwrap_or_else(cratarr_domain::artist::Picture::stand_in)
}

/// What `GET /api/labels/lookup` answers (SCENARIOS-S3 T1: one answer, tagged by `held`, from which its TypeScript is generated):
/// the one label a word names, the several it could be, or none.
#[derive(Debug, Serialize)]
#[serde(tag = "held", rename_all = "lowercase")]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
enum LabelLookupAnswer {
    One { label: String },
    Several { labels: Vec<String> },
    None,
}

/// `GET /api/labels/lookup?name=` (UPG.10; PAGE9-REPORT's "What waits": the page opens `crate:label:<word>` as one label's): the
/// labels holding the word's bare key, as `label::word_held` answers: `{ held: "one", label }`, `{ held: "several", labels }` (none
/// chosen), or `{ held: "none" }`. Any account; from what is stored; it makes nothing and asks no source.
async fn label_lookup(ctx: Ctx, Query(q): Query<AboutQuery>) -> Response {
    use cratarr_domain::label::{WordHeld, said, word_held};
    let name = q.name.trim().to_string();
    if name.is_empty() || name.chars().count() > cratarr_domain::artist::NAME_MOST {
        return refused(StatusCode::BAD_REQUEST, said::NAME_LENGTH);
    }
    let cat = ctx.app.library.catalogue();
    let held = match cratarr_core::run::spawn_blocking(move || cat.labels_of_word(&name)).await {
        Ok(Ok(ids)) => word_held(&ids),
        Ok(Err(e)) => return ApiError::from(ToggleError::Upstream(e)).into_response(),
        Err(e) => return ApiError::from(ToggleError::Upstream(anyhow::anyhow!("{e}"))).into_response(),
    };
    let la = cratarr_library::ids::label;
    Json(match held {
        WordHeld::One(l) => LabelLookupAnswer::One { label: la(l) },
        WordHeld::Several(ls) => LabelLookupAnswer::Several { labels: ls.into_iter().map(la).collect() },
        WordHeld::None => LabelLookupAnswer::None,
    })
    .into_response()
}

/// What `GET /api/artists/lookup` answers (SCENARIOS-S3 T1: one answer, told apart by `known`, from which its TypeScript is
/// generated): the artist a name is (200), or no artist here has it (404).
#[derive(Debug, Serialize)]
#[serde(untagged)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
enum ArtistLookupAnswer {
    Known {
        #[cfg_attr(test, ts(type = "true"))]
        known: super::common::TrueTag,
        artist: String,
    },
    Unknown(super::common::ArtistUnknown),
}

/// `GET /api/artists/lookup?name=`: a bare name's lookup (ENT.2, T-NAMES-6): the artist whose shown name it is (among namesakes C55's
/// first), else 404, no artist here has it. It makes nothing and asks no source.
async fn artist_lookup(ctx: Ctx, Query(q): Query<AboutQuery>) -> Response {
    use cratarr_domain::artist::{NAME_MOST, said};
    let name = q.name.trim().to_string();
    if name.is_empty() || name.chars().count() > NAME_MOST {
        return refused(StatusCode::BAD_REQUEST, said::NAME_LENGTH);
    }
    let cat = ctx.app.library.catalogue();
    match cratarr_core::run::spawn_blocking(move || cat.artist_of(&name)).await {
        Ok(Ok(Some(artist))) => Json(ArtistLookupAnswer::Known { known: super::common::TrueTag, artist: cratarr_library::ids::artist(artist) }).into_response(),
        Ok(Ok(None)) => (StatusCode::NOT_FOUND, Json(ArtistLookupAnswer::Unknown(super::common::ArtistUnknown::said()))).into_response(),
        _ => refused(StatusCode::BAD_GATEWAY, "The artists could not be read."),
    }
}

/// A rename's body: the name.
#[derive(Deserialize)]
struct ArtistRenamed {
    #[serde(default)]
    name: String,
}

/// `PUT /api/artists/{id}/name { name }` (NAMES.6, NAMES.7): the artist's name set by hand, a command on the one path, an
/// administrator's: `{ result: { artist, name }, undo, rev }`.
async fn rename_artist(ctx: Ctx, headers: HeaderMap, Path(id): Path<String>, Json(b): Json<ArtistRenamed>) -> Result<Json<cratarr_base::app::commands::Answer<cratarr_app::app::core::artists::Renamed>>, ApiError> {
    named_by_hand(&ctx, &headers, &id, Some(b.name), &ctx.acting).await
}

/// `DELETE /api/artists/{id}/name` (NAMES.6): the hand's name let go, the rule speaking again; a command on the one path with its Undo.
async fn reset_artist_name(ctx: Ctx, headers: HeaderMap, Path(id): Path<String>) -> Result<Json<cratarr_base::app::commands::Answer<cratarr_app::app::core::artists::Renamed>>, ApiError> {
    named_by_hand(&ctx, &headers, &id, None, &ctx.acting).await
}

async fn named_by_hand(ctx: &Ctx, headers: &HeaderMap, id: &str, name: Option<String>, acting: &cratarr_core::serve::who::Acting) -> Result<Json<cratarr_base::app::commands::Answer<cratarr_app::app::core::artists::Renamed>>, ApiError> {
    let serve = ctx.serve()?;
    let artist = cratarr_library::ids::artist_number(id).ok_or_else(|| ToggleError::NotFound(cratarr_domain::artist::said::UNKNOWN.into()))?;
    let rename = cratarr_app::app::core::artists::Rename { serve: serve.clone(), artist: ArtistId::from_raw(artist), name };
    Ok(Json(ctx.app.commands.run(&cratarr_base::app::requests_base::viewer(&serve, acting), idempotency_key(headers), &rename).await?))
}

/// A join's body: the artist it goes into (`ar-<n>`).
#[derive(Deserialize)]
struct JoinInto {
    into: String,
}

/// `POST /api/artists/{id}/join { into }` (MATCH.8): the artist joined into another by hand, a command on the one path, an
/// administrator's, with its Undo: `{ result: { artist, into }, undo, rev }`. Asks no source.
async fn join_artist(ctx: Ctx, headers: HeaderMap, Path(id): Path<String>, Json(b): Json<JoinInto>) -> Result<Json<cratarr_base::app::commands::Answer<cratarr_app::app::core::artists::Joined>>, ApiError> {
    let serve = ctx.serve()?;
    let unknown = || ToggleError::NotFound(cratarr_domain::artist::said::UNKNOWN.into());
    let from = cratarr_library::ids::artist_number(&id).ok_or_else(unknown)?;
    let into = cratarr_library::ids::artist_number(b.into.trim()).ok_or_else(unknown)?;
    let join = cratarr_app::app::core::artists::Join { serve: serve.clone(), from, into };
    Ok(Json(ctx.app.commands.run(&cratarr_base::app::requests_base::viewer(&serve, &ctx.acting), idempotency_key(&headers), &join).await?))
}

/// Keep apart's body: the artists (`ar-<n>`), two or more.
#[derive(Deserialize)]
struct ApartArtists {
    artists: Vec<String>,
}

/// `POST /api/artists/apart { artists }` (class 1 of the 0.19.1 artist audit, the owner 2026-12-08): artists whose names fold
/// alike kept apart by hand, listed no more as perhaps one; a command on the one path, an administrator's, with its Undo:
/// `{ result: { artists }, undo, rev }`. Asks no source.
async fn keep_artists_apart(ctx: Ctx, headers: HeaderMap, Json(b): Json<ApartArtists>) -> Result<Json<cratarr_base::app::commands::Answer<cratarr_app::app::core::artists::KeptApart>>, ApiError> {
    let serve = ctx.serve()?;
    let unknown = || ToggleError::NotFound(cratarr_domain::artist::said::UNKNOWN.into());
    let artists = b.artists.iter().map(|a| cratarr_library::ids::artist_number(a.trim()).map(ArtistId::from_raw).ok_or_else(unknown)).collect::<Result<Vec<_>, _>>()?;
    let apart = cratarr_app::app::core::artists::KeepApart { serve: serve.clone(), artists };
    Ok(Json(ctx.app.commands.run(&cratarr_base::app::requests_base::viewer(&serve, &ctx.acting), idempotency_key(&headers), &apart).await?))
}

/// `POST /api/labels/{id}/join { into }` (MATCH.8 (e)): the label joined into another by hand, a command on the one path, an
/// administrator's, with its Undo: `{ result: { label, into }, undo, rev }`. Asks no source.
async fn join_label(ctx: Ctx, headers: HeaderMap, Path(id): Path<String>, Json(b): Json<JoinInto>) -> Result<Json<cratarr_base::app::commands::Answer<cratarr_app::app::core::labels::LabelJoined>>, ApiError> {
    let serve = ctx.serve()?;
    let gone = || ToggleError::NotFound(cratarr_domain::label::said::GONE.into());
    let from = cratarr_library::ids::label_number(&id).ok_or_else(gone)?;
    let into = cratarr_library::ids::label_number(b.into.trim()).ok_or_else(gone)?;
    let join = cratarr_app::app::core::labels::LabelJoin { serve: serve.clone(), from, into };
    Ok(Json(ctx.app.commands.run(&cratarr_base::app::requests_base::viewer(&serve, &ctx.acting), idempotency_key(&headers), &join).await?))
}

// A hand credit's body (MATCH.11, MATCH.12): typed beside its command, where the page's generated type is written from.

/// A hand credit run on the one path for `how` (MATCH.11, MATCH.12): `{ result: { records, artists, offer }, undo, rev }`.
async fn by_hand(ctx: &Ctx, headers: &HeaderMap, how: cratarr_app::app::core::credit_hand::How, artist: ArtistId, b: ByHand, acting: &cratarr_core::serve::who::Acting) -> Result<Json<cratarr_base::app::commands::Answer<cratarr_app::app::core::credit_hand::Credited>>, ApiError> {
    use cratarr_app::{app::core::credit_hand::CreditByHand, app::core::credit_hand::How, app::core::credit_hand::Part};
    let serve = ctx.serve()?;
    let not_credited = || ToggleError::NotFound(cratarr_domain::artist::said::NOT_CREDITED.into());
    let record = cratarr_library::ids::record_number(b.record.trim()).ok_or_else(not_credited)?;
    let also = b.also.iter().map(|r| cratarr_library::ids::record_number(r.trim()).ok_or_else(not_credited)).collect::<Result<Vec<i64>, _>>()?;
    let parts = match how {
        How::Change => vec![Part { name: b.name.unwrap_or_default(), artist: b.into }],
        _ => b.parts,
    };
    let command = CreditByHand { serve: serve.clone(), how, artist: artist, record, parts, also };
    Ok(Json(ctx.app.commands.run(&cratarr_base::app::requests_base::viewer(&serve, acting), idempotency_key(headers), &command).await?))
}

/// `POST /api/artists/{id}/split { record, parts, also }` (MATCH.11): a joint credit split by hand into its artists on the record and
/// those ticked with it, an administrator's command on the one path with its Undo. Asks no source.
async fn split_artist(ctx: Ctx, headers: HeaderMap, Path(id): Path<String>, Json(b): Json<ByHand>) -> Result<Json<cratarr_base::app::commands::Answer<cratarr_app::app::core::credit_hand::Credited>>, ApiError> {
    let artist = cratarr_library::ids::artist_number(&id).ok_or_else(|| ToggleError::NotFound(cratarr_domain::artist::said::UNKNOWN.into()))?;
    by_hand(&ctx, &headers, cratarr_app::app::core::credit_hand::How::Split, ArtistId::from_raw(artist), b, &ctx.acting).await
}

/// `POST /api/artists/{id}/change { record, into | name, also }` (MATCH.12): a record's artist changed by hand to another (by its id,
/// or a name no artist here has: a new artist), an administrator's command on the one path with its Undo; its answer offers the
/// other records credited the same way, each its own Change when ticked. Asks no source.
async fn change_artist(ctx: Ctx, headers: HeaderMap, Path(id): Path<String>, Json(b): Json<ByHand>) -> Result<Json<cratarr_base::app::commands::Answer<cratarr_app::app::core::credit_hand::Credited>>, ApiError> {
    let artist = cratarr_library::ids::artist_number(&id).ok_or_else(|| ToggleError::NotFound(cratarr_domain::artist::said::UNKNOWN.into()))?;
    by_hand(&ctx, &headers, cratarr_app::app::core::credit_hand::How::Change, ArtistId::from_raw(artist), b, &ctx.acting).await
}

/// `DELETE /api/records/{id}/artists` (MATCH.11 (d), MATCH.12): a record's hand credit let go (Reset), its files' credit again for
/// that record alone; a command on the one path with its Undo.
async fn reset_record_artists(ctx: Ctx, headers: HeaderMap, Path(id): Path<String>) -> Result<Json<cratarr_base::app::commands::Answer<cratarr_app::app::core::credit_hand::Credited>>, ApiError> {
    let b = ByHand { record: id, parts: Vec::new(), into: None, name: None, also: Vec::new() };
    by_hand(&ctx, &headers, cratarr_app::app::core::credit_hand::How::Reset, ArtistId::from_raw(0), b, &ctx.acting).await
}

/// A record named by a query (`?record=al-<n>`).
#[derive(Deserialize)]
struct OfRecord {
    #[serde(default)]
    record: String,
}

/// `GET /api/artists/{id}/offer?record=` (MATCH.11's "offer the rest", MATCH.12's offer): the other records whose files credit the
/// artist the same way as this one (the same spelling, no id), as stored: `{ records: [al-<n>] }`. Never a search; asks no source.
async fn artist_offer(ctx: Ctx, Path(id): Path<String>, Query(q): Query<OfRecord>) -> Result<Json<cratarr_app::app::core::credit_hand::CreditOffer>, ApiError> {
    let unknown = || ToggleError::NotFound(cratarr_domain::artist::said::UNKNOWN.into());
    let artist = cratarr_library::ids::artist_number(&id).ok_or_else(unknown)?;
    let record = cratarr_library::ids::record_number(q.record.trim()).ok_or_else(|| ToggleError::NotFound(cratarr_domain::artist::said::NOT_CREDITED.into()))?;
    let cat = ctx.app.library.catalogue();
    let offer = cratarr_core::run::spawn_blocking(move || cat.offer_of(ArtistId::from_raw(artist), record)).await.map_err(|e| ToggleError::Upstream(anyhow::anyhow!("{e}")))?.map_err(ToggleError::from)?;
    Ok(Json(cratarr_app::app::core::credit_hand::CreditOffer { records: offer.into_iter().map(cratarr_library::ids::record).collect() }))
}

/// A picker's query (`?q=`).
#[derive(Deserialize)]
struct PickerQuery {
    #[serde(default)]
    q: String,
}

/// `GET /api/artists/{id}/picker?q=` (MATCH.12, the owner 15:25): the suggestions for changing a record's artist, from what is stored,
/// in order: the artists related to it (DC3b's, none yet), the alike names (an alias's holder by its own id), then the rest by `q`:
/// `{ artists: [{ id, name, why }] }`. Asks no source.
async fn artist_picker(ctx: Ctx, Path(id): Path<String>, Query(q): Query<PickerQuery>) -> Result<Json<cratarr_app::app::core::credit_hand::ArtistPicks>, ApiError> {
    use cratarr_app::{
        app::core::credit_hand::ArtistPick, app::core::credit_hand::ArtistPicks, app::core::credit_hand::PickId,
        app::core::credit_hand::PickRecord,
    };
    let artist = cratarr_library::ids::artist_number(&id).ok_or_else(|| ToggleError::NotFound(cratarr_domain::artist::said::UNKNOWN.into()))?;
    let cat = ctx.app.library.catalogue();
    // Each pick with its context (MATCH.11's namesakes): its records, how many, the ids it holds.
    let picks = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<Vec<ArtistPick>> {
        let mut out = Vec::new();
        for (a, name, why) in cat.picker_of(ArtistId::from_raw(artist), &q.q, 50)? {
            let (records, ids) = cat.pick_context(ArtistId::from_raw(a))?;
            out.push(ArtistPick {
                id: cratarr_library::ids::artist(a),
                name,
                why,
                count: records.len(),
                records: records.into_iter().map(|(r, title)| PickRecord { id: cratarr_library::ids::record(r), title }).collect(),
                ids: ids.into_iter().map(|(source, id)| PickId { source, id }).collect(),
            });
        }
        Ok(out)
    })
    .await
    .map_err(|e| ToggleError::Upstream(anyhow::anyhow!("{e}")))?
    .map_err(ToggleError::Upstream)?;
    Ok(Json(ArtistPicks { artists: picks }))
}

/// What `GET /api/artists/{source}/favorite` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct ArtistFavoriteAnswer {
    favorite: Option<bool>,
}

/// Whether an artist is a favourite (`?name=`, or `?id=`): the heart on an album's artist chip; null where the server keeps none.
async fn artist_is_favorite(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Path(source): Path<String>,
    Query(q): Query<ArtistName>,
) -> Result<Json<ArtistFavoriteAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(ArtistFavoriteAnswer { favorite: app.playing.artist_is_favorite(&source, &q.name, q.id.as_deref(), acting).await? }))
}

/// The artist panel's heart (`?name=&on=`, or `?id=&on=`), the last change winning (decision 0087).
async fn artist_favorite(
    ctx: Ctx,
    at: ChangeAt,
    Path(source): Path<String>,
    Query(q): Query<ArtistName>,
) -> Result<Json<Applied<ArtistFavoriteAnswer>>, ApiError> {
    // Stamped by the artist's id (UPG.5): Cratarr's own by a bare name is the artist the name is (T-NAMES-6), never the name.
    let id = match (q.id.as_deref(), source == cratarr_base::source::cratarr::KIND.id) {
        (Some(id), _) => Some(id.to_string()),
        (None, true) => {
            let (cat, name) = (ctx.app.library.catalogue().clone(), q.name.trim().to_string());
            cratarr_core::run::spawn_blocking(move || cat.artist_of(&name)).await.ok().and_then(Result::ok).flatten().map(cratarr_library::ids::artist)
        }
        (None, false) => None,
    };
    let w = LastWins::of(&ctx, at, ChangeKind::Favourite, item_id("artist", &source, id.as_deref().unwrap_or(q.name.trim())));
    if is_older(&w) {
        return Ok(applied(ArtistFavoriteAnswer { favorite: ctx.app.playing.artist_is_favorite(&source, &q.name, q.id.as_deref(), &ctx.acting).await? }, at, false));
    }
    let favorite = ctx.app.playing.artist_favorite(&source, &q.name, q.id.as_deref(), q.on, &ctx.acting).await?;
    if let Some(w) = &w {
        w.made(Op::of(q.on));
    }
    Ok(applied(ArtistFavoriteAnswer { favorite: Some(favorite) }, at, true))
}

/// Every album the owner played or rated on a server, by id: plays, last played, rating (the Library's orders and
/// filters, decided 2026-10-16).
async fn album_uses(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Path(source): Path<String>,
) -> Result<Json<std::collections::BTreeMap<String, cratarr_store::source::AlbumUse>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.playing.album_uses(&source, acting).await?))
}

/// What `POST /api/albums/{source}/{album}/favorite` answers, in `Applied` (SCENARIOS-S3 T1: a named answer, from which its
/// TypeScript is generated): the album's heart now.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct AlbumFavoriteAnswer {
    favorite: bool,
}

/// The album panel's heart: an album a favourite or not, the last change winning (decision 0087).
async fn album_favorite(
    ctx: Ctx,
    at: ChangeAt,
    Path((source, album)): Path<(String, String)>,
    Query(f): Query<Favorite>,
) -> Result<Json<Applied<AlbumFavoriteAnswer>>, ApiError> {
    let w = LastWins::of(&ctx, at, ChangeKind::Favourite, item_id("album", &source, &album));
    if is_older(&w) {
        let now = ctx.app.playing.favorite_albums(&source, &ctx.acting).await?.contains(&album);
        return Ok(applied(AlbumFavoriteAnswer { favorite: now }, at, false));
    }
    let favorite = ctx.app.playing.album_favorite(&source, &album, f.on, &ctx.acting).await?;
    if let Some(w) = &w {
        w.made(Op::of(f.on));
    }
    Ok(applied(AlbumFavoriteAnswer { favorite }, at, true))
}

/// What `GET /api/albums/{source}/{album}/rating` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct AlbumRatingAnswer {
    rating: Option<u8>,
}

/// An album's rating, 0 to 5 (`null`: the server keeps none): the album menu's stars.
async fn album_rating(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path((source, album)): Path<(String, String)>) -> Result<Json<AlbumRatingAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(AlbumRatingAnswer { rating: app.playing.album_rating(&source, &album, acting).await? }))
}

#[derive(Deserialize)]
struct Stars {
    stars: u8,
}

/// Rates an album, 0 (none) to 5, the last change winning (decision 0087).
async fn set_album_rating(
    ctx: Ctx,
    at: ChangeAt,
    Path((source, album)): Path<(String, String)>,
    Query(q): Query<Stars>,
) -> Result<Json<Applied<AlbumRatingAnswer>>, ApiError> {
    let w = LastWins::of(&ctx, at, ChangeKind::Rating, item_id("album", &source, &album));
    if is_older(&w) {
        return Ok(applied(AlbumRatingAnswer { rating: ctx.app.playing.album_rating(&source, &album, &ctx.acting).await? }, at, false));
    }
    let rating = ctx.app.playing.set_album_rating(&source, &album, q.stars, &ctx.acting).await?;
    if let Some(w) = &w {
        w.made(Op::of(rating > 0));
    }
    Ok(applied(AlbumRatingAnswer { rating: Some(rating) }, at, true))
}

/// Play an album of a connected server on its player; answers with the player's label.
async fn play_album(State(app): State<Arc<App>>, Path((source, album)): Path<(String, String)>) -> Result<Json<super::common::PlayerCommandAnswer>, ApiError> {
    Ok(Json(super::common::PlayerCommandAnswer { player: app.playing.play_album(&source, &album).await? }))
}

/// Which copy moves (`from`), where it goes (decision 0034): a library's id, and the year when the album's tags lack it. A tap
/// carries what its sheet showed (RF10): the folder where it goes, how many files, and the copy's own folder; a copy needs them.
#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct MoveTo {
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    from: Option<String>,
    to: String,
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    year: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    folder: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    files: Option<usize>,
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    from_dir: Option<String>,
}

async fn delete_album(ctx: Ctx, Path((source, album)): Path<(String, String)>, body: Option<Json<NamedCopy>>) -> Result<Json<cratarr_incoming::app::incoming::DeleteResult>, ApiError> {
    let b = body.map(|Json(b)| b).unwrap_or_default();
    crate::serve::views::record::decided(&ctx, &source, &album, cratarr_domain::record::Handler::Delete, b.from.as_deref(), None, &ctx.acting).await?;
    Ok(Json(ctx.app.delete_album(&source, &album, b.from.as_deref(), &ctx.acting).await?))
}

/// An album of someone's own music deleted from the Users panel (the administrators' only way, the owner, 2026-11-04).
async fn delete_own_album(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path((source, album)): Path<(String, String)>, body: Option<Json<NamedCopy>>) -> Result<Json<cratarr_incoming::app::incoming::DeleteResult>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let b = body.map(|Json(b)| b).unwrap_or_default();
    Ok(Json(app.delete_own_album(&source, &album, b.from.as_deref(), acting).await?))
}

async fn move_preview(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path((source, album)): Path<(String, String)>, Query(q): Query<MoveTo>) -> Result<Json<cratarr_incoming::app::incoming::KeepPreview>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.move_preview(&source, &album, q.from.as_deref(), &q.to, q.year.as_deref(), acting).await?))
}

async fn move_album(ctx: Ctx, Path((source, album)): Path<(String, String)>, Json(b): Json<MoveTo>) -> Result<Json<cratarr_incoming::app::incoming::KeepResult>, ApiError> {
    crate::serve::views::record::decided(&ctx, &source, &album, cratarr_domain::record::Handler::Move, b.from.as_deref(), Some(&b.to), &ctx.acting).await?;
    let app = ctx.app.clone();
    let sheet = match (b.folder, b.files, b.from_dir) {
        (Some(folder), Some(files), Some(from_dir)) => Some(cratarr_incoming::app::incoming::CopySheet { folder, files, from_dir }),
        _ => None,
    };
    Ok(Json(app.move_album(&source, &album, b.from.as_deref(), &b.to, b.year.as_deref(), sheet, &ctx.acting).await?))
}

#[derive(Deserialize)]
struct CoverStamp {
    #[serde(default)]
    v: Option<String>,
    /// The picture of its copy in this library, where it matters which: Replace shows two copies of one record side by side.
    #[serde(default)]
    from: Option<String>,
    /// At most this many pixels on its longer side, for a list or a grid (finding 86); none, the whole picture.
    #[serde(default)]
    size: Option<u32>,
}

/// An album's cover. Asked by its stamp (`?v=`, 0.9.7): kept for good, a changed cover having another address; else
/// for an hour (another server's album, a device's picture).
async fn album_cover(ctx: Ctx, Path((source, album)): Path<(String, String)>, Query(q): Query<CoverStamp>) -> Response {
    let own = source == cratarr_base::source::cratarr::KIND.id;
    // M4: an internal failure (the catalogue, a task) is 503, asked again; never "no cover".
    let found = match (q.from.as_deref(), q.size, ctx.served.as_ref()) {
        (Some(library), _, Some(served)) if own => match served.copy_cover_bytes(&album, library).await {
            Ok(found) => found,
            Err(e) => return cover_unread(&album, &format!("{library}: {e:#}")),
        },
        (None, Some(size), Some(served)) if own => match cratarr_playing::app::device_covers::for_list(served, &album, size).await {
            Ok(found) => found,
            Err(e) => return cover_unread(&album, &format!("{e:#}")),
        },
        _ => ctx.app.playing.album_cover(&source, &album).await,
    };
    // A record not had (C54): from the cover cache, by the address its page shows.
    let found = match found {
        None if own => match cratarr_records::app::cover_cache::of_record(ctx.app.library.catalogue(), &album, ctx.app.library.data_dir().map(std::path::Path::new), ctx.served.clone(), cratarr_outside::app::outside::By::listed_page(&ctx.app.outside())).await {
            Ok(found) => found.map(|(bytes, mime)| (mime.to_string(), bytes)),
            Err(e) => return cover_unread(&album, &format!("{e:#}")),
        },
        found => found,
    };
    // COU.12 (a): a record you have whose files hold no picture: the first of its sources to answer, kept in Cratarr's store as it
    // answered, the library built so every surface shows the one picture.
    let found = match found {
        None if own => match cratarr_records::app::cover_cache::first_answer(ctx.app.library.catalogue(), &album, ctx.served.clone(), cratarr_outside::app::outside::By::listed_page(&ctx.app.outside())).await {
            Ok(Some((bytes, mime))) => {
                if let Some(served) = ctx.served.clone() {
                    // Background work (H2), never awaited: the cover answers now. A job's build, so it waits for the whole-library turn.
                    cratarr_core::run::job::background_blocking(move |job| {
                        let _ = served.refresh(job.into());
                    });
                }
                Some((mime.to_string(), bytes))
            }
            Ok(None) => None,
            Err(e) => return cover_unread(&album, &format!("{e:#}")),
        },
        found => found,
    };
    match found {
        Some((content_type, bytes)) => {
            // Another server's album comes with what that server says.
            let ct = HeaderValue::from_static(cratarr_media::serve::art::picture_type(Some(&content_type), &bytes));
            let keep = cover_keep(q.v.as_deref());
            ([(header::CONTENT_TYPE, ct), (header::CACHE_CONTROL, HeaderValue::from_static(keep))], bytes).into_response()
        }
        None => refused(StatusCode::NOT_FOUND, "no cover"),
    }
}

/// What `GET /api/covers/stamps` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): each
/// album's cover stamp by `<source>/<album>`.
#[derive(Debug, Default, Serialize)]
#[serde(transparent)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct CoverStamps(std::collections::BTreeMap<String, String>);

/// Every album's cover stamp in Cratarr's own library (0.9.7), as `{"<source>/<album>": "<stamp>"}`: the page puts it
/// on each cover's address; the live channel's `cover` tells it of changes.
async fn cover_stamps(ctx: Ctx) -> Json<CoverStamps> {
    let app = ctx.app.clone();
    let Some(serve) = ctx.served.clone() else { return Json(CoverStamps::default()) };
    let stamps = cratarr_core::run::spawn_blocking(move || serve.cover_stamps()).await.unwrap_or_default();
    let mut out = std::collections::BTreeMap::new();
    for source in app.library.own_sources() {
        for (album, v) in stamps.iter() {
            out.insert(format!("{source}/{album}"), v.clone());
        }
    }
    Json(CoverStamps(out))
}

/// What `GET /api/albums/duplicates` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct AlbumDuplicatesAnswer {
    groups: Vec<cratarr_store::albums::AlbumGroup>,
}

async fn album_duplicates(State(app): State<Arc<App>>) -> Result<Json<AlbumDuplicatesAnswer>, ApiError> {
    Ok(Json(AlbumDuplicatesAnswer { groups: app.playlists.album_duplicates().await.map_err(ToggleError::from)? }))
}

#[derive(Deserialize)]
struct DescribeBody {
    tracks: Vec<cratarr_base::app::describe::Asked>,
}

/// What these tracks are (0.9.6, decision 0033 amended: a queue holds identities, Cratarr describes them), in the order
/// asked, with the signed-in account's favourites; for the browser's player and the app's notification.
async fn describe_tracks(ctx: Ctx, Json(b): Json<DescribeBody>) -> Result<Json<cratarr_base::app::describe::DescribeAnswer>, ApiError> {
    if b.tracks.len() > cratarr_base::app::describe::MOST {
        return Err(ToggleError::Refused(format!("At most {} tracks at once.", cratarr_base::app::describe::MOST)).into());
    }
    let account = ctx.account();
    let tracks = cratarr_base::app::describe::describe(ctx.serve().ok(), b.tracks, account.as_ref().map(ToString::to_string), cratarr_outside::app::outside::By::listed_page(&ctx.app.outside())).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(cratarr_base::app::describe::DescribeAnswer { tracks }))
}

/// Discover (decision 0069): the account's suggestions as last found, which of its services it asks, and whether Want
/// can fetch through Lidarr: what is kept, asking nothing and beginning nothing (SCENARIOS-LOOKUPS LK.D5: its open looks again).
/// The switches of its Filter sheet on (`switch`) leave cards out by the one engine (LK4), as the page left them out alone before.
async fn discover(ctx: Ctx, RawQuery(q): RawQuery) -> Result<Json<DiscoverView>, ApiError> {
    let on = switches_of(q.as_deref(), "discover")?;
    let (serve, account) = discoverer(&ctx)?;
    Ok(Json(discover_kept(&ctx, &serve, &account, &on, &ctx.acting).await?))
}

/// `POST /api/discover/open` (LK.D5), sent by Discover's page as it opens: the look begun when the last is over a day old and none
/// runs (`lookups::look_due`, today's GET condition moved; every account looks: the library's discographies need no service, 0069
/// amended), Around's group made where none is, else its next looked up ahead (the account's own jobs). What is kept, at once, with
/// the look's task where one began; its switches on (`switch`) as the GET's.
async fn discover_open(ctx: Ctx, RawQuery(q): RawQuery) -> Result<Json<DiscoverOpened>, ApiError> {
    let on = switches_of(q.as_deref(), "discover")?;
    let app = ctx.app.clone();
    let (serve, account) = discoverer(&ctx)?;
    let (s, a) = (serve.clone(), account.clone());
    let (last, who) = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<_> { Ok((s.userdata.discover_found(&a)?.map(|(at, _)| at), cratarr_records::app::discover::who(&s, a.as_str())?)) })
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    let running = cratarr_runner::runner().of(account.as_str()).iter().any(|t| t.kind == cratarr_records::app::discover::KIND && t.finished.is_none());
    let task = if cratarr_domain::lookups::look_due(last, running, cratarr_store::app::moment::now_secs(), cratarr_records::app::discover::FRESH_SECS) {
        cratarr_records::app::discover::start(&app, serve.clone(), account.as_str(), who).inspect_err(|e| tracing::info!("discover: no look begun: {e}")).ok()
    } else {
        None
    };
    if let Err(e) = cratarr_playing::app::around::open(&app, &serve, account.as_str()).await {
        tracing::info!("discover: around artists not begun: {e:#}");
    }
    let view = discover_kept(&ctx, &serve, &account, &on, &ctx.acting).await?;
    Ok(Json(DiscoverOpened { view, task }))
}

/// Discover's page (decision 0069): the suggestions as last found (none before the first look), each card marked (`mark_cards`),
/// which services it asks, whether Want can fetch through Lidarr, each card's request by its key with its album's state (decision
/// 0070), whether the account may ask for albums, and the cards (their keys) by one of the account's favourite artists.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub(crate) struct DiscoverView {
    found: Option<cratarr_records::app::discover::Found>,
    #[cfg_attr(test, ts(inline))]
    services: DiscoverServices,
    lidarr: bool,
    requests: std::collections::BTreeMap<String, cratarr_base::app::requests_base::View>,
    may_request: bool,
    favourite_artists: Vec<String>,
}

/// Which services Discover asks for the account (`discover::who`).
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
struct DiscoverServices {
    listenbrainz: bool,
    lastfm: bool,
}

/// Discover's open (LK.D5): its page, and the look's task where one began.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub(crate) struct DiscoverOpened {
    #[serde(flatten)]
    view: DiscoverView,
    task: Option<cratarr_runner::Task>,
}

/// Discover's answer as kept for `account` (`discover`, `discover_open`), its cards the switches `on` leave out left out.
async fn discover_kept(ctx: &Ctx, serve: &Arc<cratarr_served::serve::Serve>, account: &AccountId, on: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<DiscoverView, ApiError> {
    let app = ctx.app.clone();
    let (serve, account) = (serve.clone(), account.to_string());
    let (s, a) = (serve.clone(), account.clone());
    let (found, who) = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<_> { Ok((cratarr_records::app::discover::kept(&s, &a)?, cratarr_records::app::discover::who(&s, &a)?)) })
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    let services = DiscoverServices { listenbrainz: who.listenbrainz.is_some(), lastfm: who.lastfm.is_some() };
    // Each card's request, if it was asked for, with its album's state (decision 0070).
    let keys: Vec<cratarr_domain::ids::AlbumKey> = found.as_ref().map(|f| f.albums.iter().map(|s| s.key.clone()).collect()).unwrap_or_default();
    let asked: std::collections::BTreeMap<String, cratarr_base::app::requests_base::View> = cratarr_requests::app::requests::of_suggestions(&app, &serve, &AccountId::from_raw(account.clone()) /* I2: api next */, &keys, acting)
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .into_iter()
        .map(|(key, v)| (key.as_str().to_string(), v))
        .collect();
    let may = cratarr_base::app::requests_base::rights(&serve, acting);
    // The cards by one of the account's favourite artists (its starred artists, by name as the library keys them), for
    // the filter's "Leave out favourite artists" (the owner, 2026-10-24).
    let starred: std::collections::HashSet<String> =
        serve.userdata.blocking({ let account = account.to_owned(); move |ud| ud.starred(&AccountId::from_raw(account) /* I2: api next */, cratarr_store::userdata::Kind::Artist) }).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?.into_iter().collect();
    let known = serve.artist_ids().map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    let is_starred = |name: &str| known.get(&cratarr_domain::identity::artist_key(name)).is_some_and(|id| starred.contains(&cratarr_library::ids::artist(*id)));
    let favourite_artists: Vec<String> = found
        .as_ref()
        .map(|f| f.albums.iter().filter(|s| is_starred(&s.artist)).map(|s| s.key.as_str().to_string()).collect())
        .unwrap_or_default();
    let mut found = found;
    if let Some(f) = found.as_mut() {
        mark_cards(&app, &serve, &mut f.albums).await;
        if !on.is_empty() {
            let favourite: std::collections::HashSet<&str> = favourite_artists.iter().map(String::as_str).collect();
            // Asked for already: a request waiting or approved (the page's `askedFor`).
            let asked_for = |key: &str| asked.get(key).is_some_and(|v| v.request.status == "pending" || v.request.status == "approved");
            f.albums.retain(|c| !cratarr_records::app::discover::left_out(c, on, favourite.contains(c.key.as_str()), asked_for(c.key.as_str())));
        }
    }
    Ok(DiscoverView {
        found,
        services,
        lidarr: cratarr_records::app::discover::lidarr(&app).is_some(),
        requests: asked,
        may_request: may.request,
        favourite_artists,
    })
}

/// Discover looked up again now: 202 with its task.
async fn discover_refresh(ctx: Ctx) -> super::common::StartedAnswer {
    let app = ctx.app.clone();
    let (serve, account) = discoverer(&ctx)?;
    let (s, a) = (serve.clone(), account.clone());
    let who = cratarr_core::run::spawn_blocking(move || cratarr_records::app::discover::who(&s, a.as_str()))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    started(cratarr_records::app::discover::start(&app, serve, account.as_str(), who))
}

/// Each card's mark (0.9.5): any account's open request for its album, wanted or coming.
async fn mark_cards(app: &App, serve: &cratarr_served::serve::Serve, cards: &mut [cratarr_records::app::discover::Suggestion]) {
    // Their artists opened by id from "Go to artist" by anyone, as Beyond's (G7).
    let carded: Vec<(String, String)> = cards.iter().filter_map(|c| Some((c.artist_mbid.clone()?, c.artist.clone()))).collect();
    cratarr_records::app::beyond::keep_carded(&carded, cratarr_store::app::moment::now_secs());
    // No Bandcamp preview offered while Bandcamp is switched off (G1), nor one read with nothing to hear (CN4).
    let pages = cratarr_outside::bandcamp::shown_each(serve.catalogue(), cards.iter_mut().map(|c| c.bandcamp.take()).collect()).await;
    for (c, page) in cards.iter_mut().zip(pages) {
        c.bandcamp = page;
    }
    let Some(marks) = request_marks(app, serve).await else { return };
    for c in cards {
        c.request = cratarr_base::app::requests_base::mark_of(&marks, c.release_group.as_deref().or(Some(c.key.as_str())), &c.artist, &c.album);
    }
}

/// Around artists you play (0.9.7, app::around): the group showing, its seeds and their suggestions, and whether it is
/// still being made (asked again until it is not).
async fn discover_around(ctx: Ctx) -> Result<Json<AroundView>, ApiError> {
    let app = ctx.app.clone();
    let (serve, account) = discoverer(&ctx)?;
    let shown = cratarr_playing::app::around::showing(&app, &serve, &account).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(around_view(&app, &serve, shown).await))
}

/// Around's Refresh: on to the next group, the three most played artists not shown yet.
async fn discover_around_next(ctx: Ctx) -> Result<Json<AroundView>, ApiError> {
    let app = ctx.app.clone();
    let (serve, account) = discoverer(&ctx)?;
    let shown = cratarr_playing::app::around::next(&app, &serve, account.as_str()).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(around_view(&app, &serve, shown).await))
}

/// Around artists you play (0.9.7): the three artists shown, their related artists' albums as Discover's cards, each marked
/// (`mark_cards`), and whether the group is still being made (ask again).
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub(crate) struct AroundView {
    seeds: Vec<String>,
    albums: Vec<cratarr_records::app::discover::Suggestion>,
    making: bool,
}

async fn around_view(app: &App, serve: &cratarr_served::serve::Serve, (seeds, mut albums, making): (Vec<String>, Vec<cratarr_records::app::discover::Suggestion>, bool)) -> AroundView {
    mark_cards(app, serve, &mut albums).await;
    AroundView { seeds, albums, making }
}

#[derive(Deserialize)]
struct DiscoverKey {
    key: cratarr_domain::ids::AlbumKey,
}

/// A suggestion wanted: a request (decision 0070), handed to Lidarr at once where the account may (an administrator's,
/// or Auto-approve), else waiting for an answer.
async fn discover_want(ctx: Ctx, Json(b): Json<DiscoverKey>) -> Result<Json<super::common::WantAlbumAnswer>, ApiError> {
    let app = ctx.app.clone();
    let (serve, account) = discoverer(&ctx)?;
    let r = cratarr_requests::app::requests::ask(&app, &serve, account.as_str(), &b.key, &ctx.acting).await.map_err(refused_as_said)?;
    let task = want_read(&serve, account.as_str(), r.record).await;
    // Where it stands with it (G11), as every view reads it; the record's read beside it, where one runs (LK.P3).
    Ok(Json(super::common::WantAlbumAnswer { request: cratarr_requests::app::requests::as_viewed(&app, &serve, &account, r, &ctx.acting).await, task }))
}

/// An artist's missing albums (0.9.3): their albums and EPs the library has none of, newest first; read when asked
/// (a MusicBrainz call or two the first time, kept for every account).
/// An artist asked for by id (`ar-<n>`), else by name: the first artist of it (C55).
#[derive(Deserialize)]
struct ArtistQuery {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: String,
}

/// An artist's records the library has none of (C53a): `{ albums, looking, reading?, no_list? }`, the kept rows at once and `looking`
/// while their lists are read in the background, so the page asks again until it is false; the source read now, else the sources
/// whose list could not be had (F8, `discover::ArtistMissing`).
async fn artist_missing(ctx: Ctx, Query(q): Query<ArtistQuery>) -> Result<Response, ApiError> {
    let app = ctx.app.clone();
    let serve = ctx.serve()?;
    let cat = app.library.catalogue();
    // F18.3: a page asked by a name no artist has finds the artist by the source that knows the name (made by that reference), or
    // says that none does.
    let (artist, mut missing) = match q.id.as_deref().and_then(cratarr_library::ids::artist_number) {
        Some(id) => (id, cratarr_records::app::discover::missing_albums(cat, ArtistId::from_raw(id), &cratarr_records::app::discover::artist_sources(&cratarr_records::app::discogs::Discogs::of(&serve)), cratarr_outside::app::outside::By::listed_page(&serve.outside())).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?),
        None => {
            let missing = cratarr_records::app::discover::missing_by_name(cat, &q.name, &cratarr_records::app::discover::artist_sources(&cratarr_records::app::discogs::Discogs::of(&serve)), cratarr_outside::app::outside::By::listed_page(&serve.outside())).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
            match missing.artist.as_deref().and_then(cratarr_library::ids::artist_number) {
                Some(id) => (id, missing),
                // A name no artist here has (LK.D4 row 17): a lookup, never a birth, asking no one.
                None => return Ok((StatusCode::NOT_FOUND, Json(super::common::ArtistUnknown::said())).into_response()),
            }
        }
    };
    // An artist forgotten (RT01b) says so, by their tombstone: asked where nothing is listed nor looked for, as for one unknown.
    if missing.albums.is_empty() && !missing.read.looking {
        let (c, id) = (app.library.catalogue(), cratarr_library::ids::artist(artist));
        if let Ok(Some(gone)) = cratarr_core::run::spawn_blocking(move || cratarr_base::app::retention_base::unknown_artist(&c, &id)).await {
            return Err(gone.into());
        }
    }
    if let Some(marks) = request_marks(&app, &serve).await {
        for a in &mut missing.albums {
            a.request = a.record.as_deref().and_then(cratarr_library::ids::record_number).and_then(|r| marks.of_record(r));
        }
    }
    // The discography fold (the owner, 2026-12-08): the versions of one title, kind and date as one card, each with its own mark.
    missing.albums = cratarr_records::app::discover::folded(std::mem::take(&mut missing.albums));
    Ok(Json(missing).into_response())
}

/// What a label's page asks for: the next hundred of one source's list (OQ10 (a)), `musicbrainz` or `discogs`.
#[derive(Deserialize)]
struct LabelQuery {
    /// The place its page or sheet is opened from (`label`: its own page, where Go to is none).
    #[serde(default)]
    from: Option<String>,
}

/// `GET /api/labels/la-<n>?from=<place>&without=<source>/<library>…`: the label's one answer for the viewer asking (SCENARIOS-DC3 LBL.1, RLB.4): `{ class: "label",
/// id, rev, epoch, properties: { name, number?, namesakes, title, references, picture, count, line?, favorite }, state, actions,
/// sections, lists: [{ name: "had" | "not_had", title, rows }], reads: [{ source, at?, said?, reading, more }], links }`. "In your
/// library" by `holding()` in the viewer's set (the libraries they switched on), the rest with its sources' kept rows, each row with
/// its open request's mark and its editions folded (F12.1, RG6). A GET reads only what is stored and asks no source: the lists are
/// read by the label's open's job (`POST /api/labels/open { label }`). An id never given answers 404; a forgotten one its tombstone.
async fn label_page(ctx: Ctx, Path(id): Path<String>, Query(q): Query<LabelQuery>, RawQuery(raw): RawQuery) -> Result<Json<cratarr_app::app::core::labels::LabelEntity>, ApiError> {
    let app = ctx.app.clone();
    let serve = ctx.serve()?;
    let label = cratarr_library::ids::label_number(&id).ok_or_else(|| ToggleError::Refused("That is not a label.".into()))?;
    let viewer = cratarr_base::app::requests_base::viewer(&serve, &ctx.acting);
    // LC6: the switch the request sends (`without`), as every list reads it: the artist's page, the record's editions, search, the
    // crates. Never the stored one, which a device's PUT may not have reached yet.
    let off = app.library.folders_off(&without_of(raw.as_deref()));
    let (s, o) = (serve.clone(), off.clone());
    let entity = cratarr_core::run::spawn_blocking(move || cratarr_app::app::core::labels::label_entity(&s, label, &viewer, &o, q.from.as_deref()))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    let mut entity = entity.ok_or_else(|| ToggleError::NotFound(cratarr_domain::label::said::GONE.into()))?;
    for list in &mut entity.lists {
        // F12.1 (the owner: "One card, 2 editions"): the editions of one album, one row; RG6: of those the viewer's libraries hold.
        cratarr_records::app::editions::fold_rows(&app.library, &mut list.rows, &off).await;
    }
    if let Some(marks) = request_marks(&app, &serve).await {
        for row in entity.lists.iter_mut().flat_map(|l| l.rows.iter_mut()) {
            row.request = row.record.as_deref().and_then(cratarr_library::ids::record_number).and_then(|r| marks.of_record(r));
        }
    }
    Ok(Json(entity))
}

/// What `POST /api/labels/{id}/favorite` answers, in `Applied` (SCENARIOS-S3 T1: a named answer, from which its TypeScript is
/// generated): the label's heart now.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct LabelFavoriteAnswer {
    favorite: bool,
}

/// A label's heart (SCENARIOS-DC3 LBL.6, `POST /api/labels/la-<n>/favorite?on=`): kept by label id, for the account asking alone, the
/// device's time deciding where two meet (decision 0087, `X-Cratarr-At`); `decide()`'s right (a signed-in account, never a key). It
/// logs `(label, la-<n>)` for that account alone. A heart has no Undo (T-DC3-24).
async fn label_favorite(ctx: Ctx, at: ChangeAt, Path(id): Path<String>, Query(f): Query<Favorite>) -> Result<Json<Applied<LabelFavoriteAnswer>>, ApiError> {
    let serve = ctx.serve()?;
    let label = cratarr_library::ids::label_number(&id).ok_or_else(|| ToggleError::NotFound(cratarr_domain::label::said::GONE.into()))?;
    let viewer = cratarr_base::app::requests_base::viewer(&serve, &ctx.acting);
    let account = ctx.account().filter(|a| !a.as_str().is_empty());
    match (cratarr_domain::label::decide(&viewer, cratarr_domain::label::Action::Favourite, true), &account) {
        (cratarr_domain::can::Decision::Allow, Some(_)) => {}
        (cratarr_domain::can::Decision::Deny(cratarr_domain::can::Why::Right(words)), _) => return Err(ToggleError::Forbidden(words.into()).into()),
        _ => return Err(ToggleError::Forbidden(cratarr_domain::label::said::HEART.into()).into()),
    }
    let account = account.map(|a| a.to_string()).unwrap_or_default() /* I2: '' = no account */;
    let cat = serve.catalogue().clone();
    if cratarr_core::run::spawn_blocking(move || cat.label(label)).await.map_err(|e| ToggleError::Refused(format!("{e}")))?.map_err(|e| ToggleError::Refused(format!("{e:#}")))?.is_none() {
        return Err(ToggleError::NotFound(cratarr_domain::label::said::GONE.into()).into());
    }
    let item = format!("label:{id}");
    let w = LastWins::of(&ctx, at, ChangeKind::Favourite, item);
    let (ud, a, i) = (serve.userdata.clone(), account.clone(), id.clone());
    let hearted = move || -> anyhow::Result<bool> { Ok(ud.starred(&AccountId::from_raw(a.clone()) /* I2: api next */, cratarr_store::userdata::Kind::Label)?.contains(&i)) };
    if is_older(&w) {
        let now = cratarr_core::run::spawn_blocking(hearted).await.map_err(|e| ToggleError::Refused(format!("{e}")))?.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
        return Ok(applied(LabelFavoriteAnswer { favorite: now }, at, false));
    }
    let (ud, a, i, on) = (serve.userdata.clone(), account.clone(), id.clone(), f.on);
    cratarr_core::run::spawn_blocking(move || -> anyhow::Result<()> {
        ud.set_starred(&AccountId::from_raw(a.clone()) /* I2: api next */, cratarr_store::userdata::Kind::Label, std::slice::from_ref(&i), on)?;
        ud.label_changed_for(&AccountId::from_raw(a.clone()) /* I2: api next */, &i)
    })
    .await
    .map_err(|e| ToggleError::Refused(format!("{e}")))?
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    if let Some(w) = &w {
        w.made(Op::of(f.on));
    }
    Ok(applied(LabelFavoriteAnswer { favorite: f.on }, at, true))
}

/// What `POST /api/records/open` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): the record
/// opened, and the read it follows, where one is running.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct OpenRecordAnswer {
    record: String,
    task: Option<cratarr_runner::Task>,
}

/// A list's row opened (C56, Q33: "kept at open"; C57's Beyond too): `{ record: "al-<n>" }`, the record that holds its reference,
/// as merged now, else one made now with it. Never by its names alone: a row with no reference is refused.
async fn open_record(ctx: Ctx, Json(body): Json<serde_json::Value>) -> Result<Json<OpenRecordAnswer>, ApiError> {
    // The place it opens from (LK.B1: `from: "incoming"`, the Arrival section's open), beside what the record is opened by.
    let from = body.get("from").and_then(serde_json::Value::as_str).map(str::to_string);
    let mut b: cratarr_records::app::labels::Opened = serde_json::from_value(body).map_err(|e| ToggleError::Refused(format!("{e}")))?;
    // SRC-5, LK.P3: the page the card showed goes along, but one Discover's search guessed by a name is never a record's reference
    // (BC-8); unsure, left out.
    if let Some(page) = b.bandcamp.take().and_then(|p| cratarr_store::bandcamp_ids::album_page(&p)) {
        let guessed = match ctx.serve() {
            Ok(served) => {
                let (ud, p) = (served.userdata.clone(), page.clone());
                cratarr_core::run::spawn_blocking(move || ud.bandcamp_found_page(&p)).await.ok().and_then(Result::ok).unwrap_or(true)
            }
            Err(_) => true,
        };
        b.bandcamp = (!guessed).then_some(page);
    }
    let cat = ctx.app.library.catalogue();
    let by_id = b.record.is_some();
    let c = cat.clone();
    let record = cratarr_core::run::spawn_blocking(move || cratarr_records::app::labels::open_record(&c, &b))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    let record = match record {
        Some(r) => r,
        None if by_id => return Err(ToggleError::NotFound(cratarr_domain::words::GONE.into()).into()),
        None => return Err(ToggleError::Refused("An album is opened by what MusicBrainz or Discogs knows it by, and its title.".into()).into()),
    };
    // RV12: the record's read begins at its open, as a job (never on its GET): a record not had's sources read, what they say learnt;
    // a had record's references read for its References (the owner: every lookup a job begun by an open or a schedule).
    match ctx.serve() {
        Ok(served) => {
            let _ = cratarr_records::app::references::begin_read(served.clone(), record, cratarr_outside::app::outside::By::listed_page(&served.outside())).await;
            // RN2.2: any account's open of a record begins its own reads, one job keyed by it, what is due of it alone: its release's
            // facts, types and works, and its Discogs read (CRED.11: once while its facts are fresh, the one due marker; only while
            // Discogs is on; by MusicBrainz's link or a reference that counts, T-CRED-13); never a GET.
            let _ = cratarr_records::app::references::event_reads(served, record, cratarr_domain::event_reads::Event::Open).await;
        }
        Err(_) => {
            let outside = ctx.app.outside();
            let by = cratarr_outside::app::outside::By::listed_page(&outside);
            let _ = cratarr_records::app::references::read_at_open(&cat, &outside, record, cratarr_store::app::moment::now_secs(), move |r| cratarr_records::app::references_door::read(None, r, by.clone())).await;
        }
    }
    // Answered at once from what is kept (SCENARIOS-LOOKUPS, 2026-11-21): the record, and the read's task (a Cratarr job, no
    // account's: one read of a record whoever opens it), followed by this account by its id (N8: `GET /api/tasks` lists it, its
    // patches reach this account's pages); none where no read was begun. What it learns reaches the page by `changed`.
    let task = ctx.account().and_then(|a| cratarr_runner::runner().follow(cratarr_records::app::references::READ_KIND, &cratarr_library::ids::record(record), a.as_str()));
    // LK.B1 (OQ-LK-3 (a)): an administrator's open of an arrival, from the Incoming place, begins its hearing (AcoustID, a Cratarr job
    // keyed by the record; one running followed); a user's begins none, and a GET never does. Its task beside the record.
    let album = cratarr_library::ids::record(record);
    if from.as_deref() == Some("incoming")
        && cratarr_served::serve::access::administering(ctx.served.as_deref(), &ctx.acting)
        && let Ok(served) = ctx.serve()
    {
        let (s, a) = (served.clone(), album.clone());
        let at = cratarr_core::run::spawn_blocking(move || cratarr_requests::app::intake_card::arrival_copy(&s, &a)).await.ok().and_then(Result::ok).flatten();
        if cratarr_requests::app::intake_card::hear_at_open(served, &album, at).await.is_some() {
            let hearing = ctx.account().and_then(|a| cratarr_runner::runner().follow(cratarr_requests::app::intake_card::KIND, &album, a.as_str()));
            return Ok(Json(OpenRecordAnswer { record: album, task: hearing }));
        }
    }
    Ok(Json(OpenRecordAnswer { record: album, task }))
}

/// What `POST /api/albums/{source}/{album}/open` answers (BCA.6): the lookup of its artist it follows for the account, `null`
/// where none runs (none needed, or kept).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct OpenAlbumAnswer {
    task: Option<cratarr_runner::Task>,
}

/// One of a Bandcamp credit's candidates picked (BCA.8): `{ mbid }`.
#[derive(Debug, Deserialize)]
struct PickedCredit {
    mbid: String,
}

/// A Bandcamp album's credit picked among its candidates (BCA.8), by any signed-in account, for every account: kept found (how:
/// picked), never asked again; its views told. One none of its candidates refused.
async fn pick_credit(ctx: Ctx, Path((source, album)): Path<(String, String)>, Json(b): Json<PickedCredit>) -> Result<StatusCode, ApiError> {
    let refused = || ToggleError::Refused("Only one of the artists offered for that album is picked.".into());
    if source != cratarr_store::bandcamp_ids::SOURCE {
        return Err(refused().into());
    }
    let (page, _) = cratarr_store::bandcamp_ids::read_id(&album).ok_or_else(refused)?;
    let cat = ctx.serve()?.catalogue().clone();
    let picked = cratarr_core::run::spawn_blocking(move || cratarr_records::app::bandcamp_credit::pick(&cat, &page, &b.mbid, cratarr_store::app::moment::now_secs()))
        .await
        .map_err(anyhow::Error::from)
        .and_then(|r| r)
        .map_err(ToggleError::from)?;
    if picked { Ok(StatusCode::NO_CONTENT) } else { Err(refused().into()) }
}

/// The artist `GET /api/artists/bandcamp-found` is asked of, by their MusicBrainz id.
#[derive(Debug, Deserialize)]
struct FoundQuery {
    mbid: String,
}

/// How Bandcamp albums' lookups found an artist (BCA.5's About sources line, BCA.8's choosing again): each album's page, credit,
/// how, and a shared name's candidates. None known: an empty list.
async fn bandcamp_found(ctx: Ctx, Query(q): Query<FoundQuery>) -> Json<Vec<cratarr_records::app::bandcamp_credit::FoundBy>> {
    let Some(cat) = ctx.served.as_ref().map(|s| s.catalogue().clone()) else { return Json(Vec::new()) };
    let found = cratarr_core::run::spawn_blocking(move || cratarr_records::app::bandcamp_credit::found_by(&cat, &q.mbid)).await.ok().and_then(Result::ok).unwrap_or_default();
    Json(found)
}

/// What `POST /api/albums/{source}/{album}/open` takes (BCA.9): the artists the card that opened the view credited, by id.
#[derive(Debug, Default, Deserialize)]
struct OpenAlbum {
    #[serde(default)]
    artists: Vec<cratarr_records::app::bandcamp_credit::Given>,
}

/// A Bandcamp album view's open (BCA.6), a POST beside its GET: who its credit is on MusicBrainz asked as a job where needed,
/// never by the GET or a list showing it. Another source's view has nothing to begin.
async fn open_album(ctx: Ctx, Path((source, album)): Path<(String, String)>, Json(body): Json<OpenAlbum>) -> Result<Json<OpenAlbumAnswer>, ApiError> {
    if source != cratarr_store::bandcamp_ids::SOURCE {
        return Ok(Json(OpenAlbumAnswer { task: None }));
    }
    let (page, _) = cratarr_store::bandcamp_ids::read_id(&album).ok_or_else(|| ToggleError::Refused("That is not an album on Bandcamp.".into()))?;
    let given = body.artists;
    let account = ctx.account();
    let task = cratarr_records::app::bandcamp_credit::begin(ctx.serve()?, &page, given, account.as_ref().map(AccountId::as_str)).await;
    Ok(Json(OpenAlbumAnswer { task }))
}

/// What `POST /api/labels/open` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): the label,
/// and the read it follows for the account, `null` where none is (always written: none and not asked are one).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct OpenLabelAnswer {
    id: String,
    task: Option<cratarr_runner::Task>,
}

/// A label About shows, opened (F9): `{ source: "discogs" | "musicbrainz", id, name }` answers `{ id: "la-<n>" }`, the label that
/// holds that reference, else the one label of its name given it, or one made now with it (`labels::open_label`): only by a reference
/// an album's labels were kept with, by that name, or by an administrator. Never by a name alone: no reference is refused (409); one nothing kept names, for one who is
/// no administrator, too (403).
async fn open_label(ctx: Ctx, Json(b): Json<cratarr_records::app::labels::LabelOpened>) -> Result<Json<OpenLabelAnswer>, ApiError> {
    use cratarr_records::app::labels::LabelOpen;
    // RLB.4, LK.D6: a label here opened by its own id (its page's open, any account's): answered at once with what is kept, its lists'
    // read begun as a job where due (`{ more }`: that source's next hundred), never on its GET.
    if let Some(given) = b.label.as_deref() {
        let label = cratarr_library::ids::label_number(given).ok_or_else(|| ToggleError::Refused("That is not a label.".into()))?;
        let more = match b.more.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
            Some(m) => Some(cratarr_records::app::labels::source_named(m).ok_or_else(|| ToggleError::Refused("A label's list reads on at MusicBrainz or Discogs.".into()))?),
            None => None,
        };
        let served = ctx.serve()?;
        let cat = served.catalogue().clone();
        let known = cratarr_core::run::spawn_blocking(move || cat.label(label)).await.map_err(|e| ToggleError::Refused(format!("{e}")))?.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
        if known.is_none() {
            return Err(ToggleError::NotFound(cratarr_domain::label::said::GONE.into()).into());
        }
        let dc = cratarr_records::app::discogs::Discogs::of(&served);
        cratarr_records::app::labels::begin_read(served, label, more, cratarr_records::app::labels::sources(&dc)).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
        let id = cratarr_library::ids::label(label);
        let task = ctx.account().and_then(|a| cratarr_runner::runner().follow(cratarr_records::app::labels::READ_KIND, &id, a.as_str()));
        return Ok(Json(OpenLabelAnswer { id, task }));
    }
    let (cat, served) = (ctx.app.library.catalogue(), ctx.serve()?);
    let administering = cratarr_served::serve::access::administering(Some(&*served), &ctx.acting);
    let opened = cratarr_core::run::spawn_blocking(move || cratarr_records::app::labels::open_label(&cat, &b, |r| cratarr_records::app::discogs_facts::label_named(&served, r), administering))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    match opened {
        LabelOpen::Opened(id) => Ok(Json(OpenLabelAnswer { id: cratarr_library::ids::label(id), task: None })),
        LabelOpen::NoReference => Err(ToggleError::Refused("A label is opened by its Discogs id or its MusicBrainz id.".into()).into()),
        LabelOpen::NotNamed => Err(ToggleError::Forbidden("Only a label an album names is made here, by that name; an administrator may make any.".into()).into()),
    }
}

#[derive(Deserialize)]
struct MbSearch {
    #[serde(default)]
    q: String,
    #[serde(default)]
    limit: Option<usize>,
}

/// "Find more music" (0.9.3): the words looked up on MusicBrainz, albums and artists, each marked where the library
/// has it.
async fn musicbrainz_search(ctx: Ctx, Query(q): Query<MbSearch>) -> Result<Response, ApiError> {
    let (limit, offset) = search_page(q.limit, None);
    kept_search_answer(&ctx, &q.q, &["musicbrainz".to_string()], &[], limit, offset).await
}

/// What `GET /api/discover/missing` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): the records
/// missing, and how many artists they are by.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct DiscoverMissingAnswer {
    albums: Vec<cratarr_records::app::discover::Missing>,
    artists: usize,
}

/// Every missing album of the library's artists Discover has read (Insights › Discovery › Missing albums, 0.9.3).
async fn discover_missing(ctx: Ctx) -> Result<Json<DiscoverMissingAnswer>, ApiError> {
    let app = ctx.app.clone();
    let serve = ctx.serve()?;
    let (mut albums, artists) = cratarr_records::app::discover::all_missing(app.library.catalogue()).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    // None by an artist the account excluded everywhere (decision 0083): a missing record's credited artists by id, the record of an
    // entry kept as its own list, or its artist line by an entry naming no artist here (NAMES.17).
    if let Some(account) = ctx.account() {
        let (s, cat) = (serve.clone(), app.library.catalogue());
        let kept = std::mem::take(&mut albums);
        albums = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<Vec<cratarr_records::app::discover::Missing>> {
            let out = s.out_everywhere(account.as_str())?;
            let mut left = Vec::with_capacity(kept.len());
            for a in kept {
                // A list row (ENT.14 (e)) is its list's artist's.
                let credited: Vec<String> = match (a.record.as_deref().and_then(cratarr_library::ids::record_number), a.of) {
                    (Some(r), _) => cat.record_artists(r)?,
                    (None, of) => of.into_iter().collect(),
                }
                .into_iter()
                .map(cratarr_library::ids::artist)
                .collect();
                let gone = cratarr_rules::excluded_artists::out_of(&credited, &[], a.record.as_deref(), &out) || cratarr_rules::excluded_artists::named_out(&a.artist, &out);
                if !gone {
                    left.push(a);
                }
            }
            Ok(left)
        })
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    }
    if let Some(marks) = request_marks(&app, &serve).await {
        for a in &mut albums {
            a.request = a.record.as_deref().and_then(cratarr_library::ids::record_number).and_then(|r| marks.of_record(r));
        }
    }
    Ok(Json(DiscoverMissingAnswer { albums, artists }))
}

/// The account's Discover exclusions (Insights › Discovery › Discovery exclusions, 0.9.3): albums and artists.
async fn discover_excluded(ctx: Ctx) -> Result<Json<cratarr_records::app::discover::Exclusions>, ApiError> {
    let (serve, account) = discoverer(&ctx)?;
    let (albums, artists) = cratarr_core::run::spawn_blocking(move || cratarr_records::app::discover::exclusions(&serve, account.as_str()))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(cratarr_records::app::discover::Exclusions { albums, artists }))
}

#[derive(Deserialize)]
struct TakeBack {
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    artist: Option<String>,
}

/// An exclusion taken back, any time: an album suggested again, or an artist.
async fn discover_take_back(ctx: Ctx, Query(q): Query<TakeBack>) -> Result<StatusCode, ApiError> {
    let (serve, account) = discoverer(&ctx)?;
    cratarr_core::run::spawn_blocking(move || cratarr_records::app::discover::take_back(&serve, &account, q.key.as_deref(), q.artist.as_deref()))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(StatusCode::NO_CONTENT)
}

/// A preview's cover: its album page's picture, kept by Cratarr (app::cover_cache).
async fn bandcamp_cover(served: Option<Arc<cratarr_served::serve::Serve>>, id: &str) -> Response {
    let Some((page, _)) = cratarr_store::bandcamp_ids::read_id(id) else { return refused(StatusCode::NOT_FOUND, "no cover") };
    kept_cover(served, cratarr_store::catalogue::records::Of::Bandcamp(page)).await
}

/// A cover Cratarr keeps for an album not in the library (0.9.5), as an image; 404 where it has none.
async fn kept_cover(served: Option<Arc<cratarr_served::serve::Serve>>, of: cratarr_store::catalogue::records::Of) -> Response {
    let Some(served) = served else { return refused(StatusCode::NOT_FOUND, "no cover") };
    match cratarr_records::app::cover_cache::cover(&served, &of, cratarr_outside::app::outside::By::listed_page(&served.outside())).await {
        Ok(Some((bytes, mime))) => {
            ([(header::CONTENT_TYPE, HeaderValue::from_static(mime)), (header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=604800"))], bytes).into_response()
        }
        // A short while (O6): a page showing many records with no cover does not ask again at each view.
        Ok(None) => (StatusCode::NOT_FOUND, [(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=900"))], Json(cratarr_served::serve::error_body::ErrorBody::new("no cover"))).into_response(),
        Err(e) => {
            tracing::debug!("cover of {of:?}: {e:#}");
            refused(StatusCode::NOT_FOUND, "no cover")
        }
    }
}

/// What a Discover mark answers, Not interested (an album's or an artist's) or Hide (SCENARIOS-S3 T1: a named answer, from which
/// its TypeScript is generated): its undo, Discover's own token (not a Change's, so a string).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct DiscoverMarkAnswer {
    undo: String,
}

/// A suggestion not wanted: it never comes back. Its undo token.
async fn discover_no(ctx: Ctx, Json(b): Json<DiscoverKey>) -> Result<Json<DiscoverMarkAnswer>, ApiError> {
    let (serve, account) = discoverer(&ctx)?;
    let undo = cratarr_core::run::spawn_blocking(move || cratarr_records::app::discover::not_interested(&serve, &account, &b.key))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(DiscoverMarkAnswer { undo }))
}

/// Not interested in an artist (the owner, 2026-10-29): they and every record of theirs leave Discover for good. Its
/// undo token.
async fn discover_artist_not(ctx: Ctx, Path(name): Path<String>) -> Result<Json<DiscoverMarkAnswer>, ApiError> {
    let (serve, account) = discoverer(&ctx)?;
    let undo = cratarr_core::run::spawn_blocking(move || cratarr_records::app::discover::artist_not_interested(&serve, &account, &name))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(DiscoverMarkAnswer { undo }))
}

/// A suggestion hidden: it leaves the list, its artist not held against it. Its undo token.
async fn discover_hide(ctx: Ctx, Json(b): Json<DiscoverKey>) -> Result<Json<DiscoverMarkAnswer>, ApiError> {
    let (serve, account) = discoverer(&ctx)?;
    let undo = cratarr_core::run::spawn_blocking(move || cratarr_records::app::discover::hide(&serve, &account, &b.key))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(DiscoverMarkAnswer { undo }))
}

#[derive(Deserialize)]
struct PicksQuery {
    name: String,
    /// Their id (`ar-<n>`, G6) where the page knows it: their own tracks, not a namesake's.
    id: Option<String>,
    without: Option<String>,
}

/// How many Top recommendations an artist's page shows.
const PICKS: usize = 5;

/// What `GET /api/artists/picks` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct ArtistPicksAnswer {
    ids: Vec<String>,
}

/// An artist's Top recommendations: their tracks that fit the asking account's taste best (song ids, best first).
async fn artist_picks(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(q): Query<PicksQuery>) -> Result<Json<ArtistPicksAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let without: Vec<String> = q.without.as_deref().unwrap_or("").split(',').filter(|s| !s.is_empty()).map(str::to_string).collect();
    // By their id (G6): their own tracks, as their page lists them.
    let only = match q.id.as_deref().filter(|i| cratarr_library::ids::artist_number(i).is_some()) {
        Some(id) => Some(app.playing.artist_view(cratarr_base::source::cratarr::KIND.id, &q.name, Some(id), &without, acting).await?.rows.into_iter().filter_map(|r| r.id).collect()),
        None => None,
    };
    Ok(Json(ArtistPicksAnswer { ids: app.crates.artist_picks(&q.name, &without, PICKS, only, acting).await? }))
}

/// An artist by name; on an artist page's own routes, Cratarr's own by their id for life (`id=ar-<n>`, C55), which goes first.
#[derive(Deserialize)]
struct AboutQuery {
    #[serde(default)]
    name: String,
    #[serde(default)]
    id: Option<String>,
    /// A Listed artist's MusicBrainz id, where the page has one (LK.D5: a new artist's albums are kept by it).
    #[serde(default)]
    mbid: Option<String>,
}

/// The artist an artist page asks about (C55, `related::asked`): by id, that one, though another has the name; by name, the first.
async fn artist_asked(served: &Arc<cratarr_served::serve::Serve>, id: Option<&str>, name: &str) -> Option<cratarr_records::app::related::Asked> {
    let (s, id, name) = (served.clone(), id.map(str::to_string), name.to_string());
    match cratarr_core::run::spawn_blocking(move || cratarr_records::app::related::asked(&s, id.as_deref(), &name)).await {
        Ok(Ok(asked)) => asked,
        Ok(Err(e)) => {
            tracing::debug!("an artist asked about: {e:#}");
            None
        }
        Err(e) => {
            tracing::debug!("an artist asked about: {e}");
            None
        }
    }
}

/// What `GET /api/artists/about` answers (SCENARIOS-S3 T1: one answer, told apart by `id`, from which its TypeScript is
/// generated): the artist found, with their description, photo, its credit and picture; or none, `id` null.
#[derive(Debug, Serialize)]
#[serde(untagged)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
enum ArtistAboutAnswer {
    Found {
        id: String,
        bio: Option<String>,
        photo: bool,
        photo_credit: Option<cratarr_domain::artist::Credit>,
        picture: cratarr_domain::artist::Picture,
    },
    NotFound {
        id: (),
        bio: (),
        #[cfg_attr(test, ts(type = "false"))]
        photo: super::common::FalseTag,
    },
}

/// About an artist, for their page (the owner, 2026-10-23): TheAudioDB's description and its one picture (PIC: `picture`, and
/// `photo` whether it has one, its address answering then), as stored: read by the artist's open, the builder or Discover's look,
/// never here (SCENARIOS-LOOKUPS LK.D3); by `name`, or `id` (C55), kept by the artist's id. Nothing known: nulls.
async fn artist_about(ctx: Ctx, Query(q): Query<AboutQuery>) -> Json<ArtistAboutAnswer> {
    let app = ctx.app.clone();
    let found = async {
        let served = ctx.served.clone()?;
        let store = app.artists.clone()?;
        let a = artist_asked(&served, q.id.as_deref(), &q.name).await?;
        let picture = store.picture(&a.id);
        let bio = store.info(&a.id).and_then(|i| i.bio);
        Some(ArtistAboutAnswer::Found { id: a.id, bio, photo: !picture.stand_in, photo_credit: picture.credit.clone(), picture })
    }
    .await;
    Json(found.unwrap_or(ArtistAboutAnswer::NotFound { id: (), bio: (), photo: super::common::FalseTag }))
}

/// An artist opened: one here by its id (`artist`, NAMES.14 (b)), or one of Beyond's (C57) by their MusicBrainz id and name.
#[derive(Deserialize)]
struct ArtistOpened {
    #[serde(default)]
    artist: Option<String>,
    /// A credited person's Discogs id (CRED.12 (c), DC3's M4).
    #[serde(default)]
    discogs: Option<String>,
    #[serde(default)]
    mbid: String,
    #[serde(default)]
    name: String,
}

/// What `POST /api/artists/open` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): the artist,
/// and the reads it began or follows, `null` where none (always written: none and not asked are one).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct OpenArtistAnswer {
    artist: String,
    task: Option<cratarr_runner::Task>,
}

/// An artist of Beyond's opened (C57, OQ12 (a)): `{ artist: "ar-<n>" }`, the artist who holds their MusicBrainz id, else the one
/// live artist of the name who holds none where the id is MusicBrainz's first sure match for the name, asked now (Z2, T6:
/// `beyond::open_asking`), else one of their own made now, though another has the name. Never by the name alone: one with no
/// MusicBrainz id is refused. By anyone only as Beyond or a card listed them within the day, by the name it listed (U6: another
/// name refused); by an administrator, any (Z8).
async fn open_artist(ctx: Ctx, Json(b): Json<ArtistOpened>) -> Result<Json<OpenArtistAnswer>, ApiError> {
    // NAMES.14 (b): an artist here opened by its id, by any account: its name's read begun as a job, once while it is fresh, never on
    // a GET (the owner, 2026-11-21 04:43). What it learns reaches the page by the change log's `artist` row. One open, extended run by
    // run (3a-4's LK.D3 adds its facts and photo).
    if let Some(id) = b.artist.as_deref() {
        let artist = cratarr_library::ids::artist_number(id).ok_or_else(|| ToggleError::NotFound(cratarr_domain::artist::said::UNKNOWN.into()))?;
        let serve = ctx.serve()?;
        let cat = serve.catalogue().clone();
        match cratarr_core::run::spawn_blocking(move || cat.artist_state(ArtistId::from_raw(artist))).await.map_err(anyhow::Error::from).and_then(|r| r).map_err(ToggleError::from)? {
            cratarr_store::catalogue::ArtistState::Known => {}
            cratarr_store::catalogue::ArtistState::Never => return Err(ToggleError::NotFound(cratarr_domain::artist::said::UNKNOWN.into()).into()),
            _ => return Err(ToggleError::Refused(cratarr_domain::artist::said::NO_LONGER.into()).into()),
        }
        let task = cratarr_app::app::core::artists::begin_reads(serve, ctx.app.artists.clone(), ArtistId::from_raw(artist), ctx.account().as_ref().map(AccountId::as_str)).await;
        return Ok(Json(OpenArtistAnswer { artist: cratarr_library::ids::artist(artist), task }));
    }
    // CRED.12 (c) (DC3's M4): a person a stored credit names by their Discogs id opens for any signed-in account, made by that id
    // (the one holding it, else one of their own: never by the name), kept at open; an administrator may open any. Asks no one.
    if let Some(id) = b.discogs.as_deref().map(str::trim).filter(|i| !i.is_empty()) {
        let (cat, id, name) = (ctx.app.library.catalogue(), id.trim_start_matches("dc:").to_string(), b.name.trim().to_string());
        if name.is_empty() || name.chars().count() > cratarr_domain::artist::NAME_MOST {
            return Err(ToggleError::BadSettings(cratarr_domain::artist::said::NAME_LENGTH.into()).into());
        }
        let admin = cratarr_served::serve::access::administering(ctx.served.as_deref(), &ctx.acting);
        let made = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<Option<i64>> {
            if !admin && !cat.credited("discogs", &id)? {
                return Ok(None);
            }
            Ok(Some(cat.artist_by_reference(&cratarr_store::catalogue::records::Ref::new("discogs", "artist", &id), &name, "search", false)?))
        })
        .await
        .map_err(|e| ToggleError::Upstream(anyhow::anyhow!("{e}")))?
        .map_err(ToggleError::from)?;
        let Some(artist) = made else {
            return Err(ToggleError::Forbidden("Only a person a credit here names is opened by their Discogs id; an administrator may open any.".into()).into());
        };
        return Ok(Json(OpenArtistAnswer { artist: cratarr_library::ids::artist(artist), task: None }));
    }
    // T-CRED-9 (SCENARIOS-CRED CRED.12): a person a stored credit names opens for any signed-in account, made here, kept at open.
    let (cat, id) = (ctx.app.library.catalogue(), b.mbid.trim().to_ascii_lowercase());
    let credited = cratarr_core::run::spawn_blocking(move || cat.credited("musicbrainz", &id)).await.ok().and_then(Result::ok).unwrap_or(false);
    // BCA.7: an artist a Bandcamp view's lookup found or offered, by the credit's name, for any account.
    let (cat, id, given) = (ctx.app.library.catalogue(), b.mbid.clone(), b.name.clone());
    let kept = cratarr_core::run::spawn_blocking(move || cratarr_records::app::bandcamp_credit::kept_open(&cat, &id, &given)).await.ok().and_then(Result::ok).flatten();
    let Some(name) = kept.or_else(|| cratarr_records::app::beyond::may_open(&b.mbid, &b.name, cratarr_served::serve::access::administering(ctx.served.as_deref(), &ctx.acting) || credited, cratarr_store::app::moment::now_secs())) else {
        return Err(ToggleError::Forbidden("Only an artist Beyond found is opened here, by the name it found; an administrator may open any.".into()).into());
    };
    // LK.P1: answered at once from what is kept; where MusicBrainz's answer decides, its question a job the page follows.
    let opened = cratarr_records::app::beyond::opened(ctx.app.library.catalogue(), &b.mbid, &name)
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .ok_or_else(|| ToggleError::Refused("An artist is opened by their MusicBrainz id, and their name.".into()))?;
    Ok(Json(match opened {
        cratarr_records::app::beyond::Opened::Held(artist) | cratarr_records::app::beyond::Opened::New(artist) => OpenArtistAnswer { artist: cratarr_library::ids::artist(artist), task: None },
        cratarr_records::app::beyond::Opened::Decides(artist) => {
            let task = cratarr_records::app::beyond::begin_open(ctx.serve()?, &b.mbid, &name, ctx.account().as_ref().map(AccountId::as_str));
            OpenArtistAnswer { artist: cratarr_library::ids::artist(artist), task }
        }
    }))
}

/// Related artists to explore on an artist's page (0.9.2, app::related), by the artist's name or their id (C55): as last
/// looked up by the artist's open's job (SCENARIOS-DC3 REL.8; SCENARIOS-LOOKUPS LK.D4 row 15), by every MusicBrainz id it holds, one
/// list (MATCH.8 (f)); whether a look runs now and the source it asks, else the sources the last could not hear (`related::Answer`,
/// F8). Asks nothing, begins nothing. An artist without a MusicBrainz id has none.
async fn artist_related(ctx: Ctx, Query(q): Query<AboutQuery>) -> Result<Json<cratarr_records::app::related::Answer>, ApiError> {
    let serve = ctx.serve()?;
    let Some(asked) = artist_asked(&serve, q.id.as_deref(), &q.name).await else { return Ok(Json(Default::default())) };
    if asked.mbids.is_empty() {
        return Ok(Json(Default::default()));
    }
    // LK.D4 row 15 (REL.8): what the artist's open's job kept, by every id it holds (MATCH.8 (f)); a GET begins no look.
    let mut answer = cratarr_records::app::related::kept_answer(&serve, &asked.mbids, &asked.id, cratarr_store::app::moment::now_secs()).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    let mut artists = std::mem::take(&mut answer.artists);
    // No Bandcamp preview offered while Bandcamp is switched off (G1), nor one read with nothing to hear (CN4).
    let pages = cratarr_outside::bandcamp::shown_each(serve.catalogue(), artists.iter_mut().map(|a| a.bandcamp.take()).collect()).await;
    for (a, page) in artists.iter_mut().zip(pages) {
        a.bandcamp = page;
    }
    // Their numbers for their names (G5), read once for those the library has.
    let ids: Vec<ArtistId> = artists.iter().filter_map(|a| a.id.as_deref().and_then(cratarr_library::ids::artist_number)).map(ArtistId::from_raw).collect();
    let cat = ctx.app.library.catalogue();
    if !ids.is_empty()
        && let Ok(Ok(numbers)) = cratarr_core::run::spawn_blocking(move || cat.artist_numbers(&ids)).await
    {
        for a in &mut artists {
            a.number = a.id.as_deref().and_then(cratarr_library::ids::artist_number).and_then(|n| numbers.get(&n).copied());
        }
    }
    // Each one the library has, with their one picture (PIC.2): never RelatedArtists' fallback to Discover's photo by name.
    let here: Vec<String> = artists.iter().filter_map(|a| a.id.clone()).collect();
    if !here.is_empty() {
        let pictures = artist_pictures(&ctx.app, here).await;
        for a in &mut artists {
            a.picture = a.id.as_ref().and_then(|id| pictures.get(id).cloned());
        }
    }
    answer.artists = artists;
    Ok(Json(answer))
}

/// What `GET /api/discover/artist` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): the
/// artist's description and whether a photo and its credit are kept, each `null` or false where nothing was found.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct DiscoverArtistAnswer {
    bio: Option<String>,
    photo: bool,
    photo_credit: Option<cratarr_domain::artist::Credit>,
}

/// An artist new to the library, for Discover's New to you (0069 amended, 0.9.1): TheAudioDB's description by name and whether
/// there is a photo, as stored: Discover's look reads its new artists (SCENARIOS-LOOKUPS LK.D3), never this GET. A name an artist
/// here has is that artist's, by its id (the owner, 2026-10-25; PIC.3); else a Listed artist's, by the name.
async fn discover_artist(ctx: Ctx, Query(q): Query<AboutQuery>) -> Json<DiscoverArtistAnswer> {
    let found = async {
        let store = ctx.app.artists.clone()?;
        let served = ctx.served.clone()?;
        let name = q.name.trim().to_string();
        let (key, _) = cratarr_core::run::spawn_blocking(move || cratarr_records::app::artists::key_of_name(&served, &name)).await.ok()?.ok()?;
        let info = store.info(&key)?;
        Some(DiscoverArtistAnswer { bio: info.bio, photo: !info.picture.stand_in, photo_credit: info.picture.credit })
    }
    .await;
    Json(found.unwrap_or(DiscoverArtistAnswer { bio: None, photo: false, photo_credit: None }))
}

/// What `GET /api/discover/artist/albums` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct DiscoverArtistAlbumsAnswer {
    albums: Option<u32>,
}

/// How many full-length studio albums an artist new to the library has released (0.9.3), as kept by the tap's read (SCENARIOS-LOOKUPS
/// LK.D5: this GET asks nothing; `POST` reads them): by its MusicBrainz id, else its name. None read yet: null.
async fn discover_artist_albums(Query(q): Query<AboutQuery>) -> Json<DiscoverArtistAlbumsAnswer> {
    Json(DiscoverArtistAlbumsAnswer { albums: cratarr_records::app::discover::kept_albums(q.mbid.as_deref().unwrap_or_default(), q.name.trim(), cratarr_store::app::moment::now_secs()).flatten() })
}

/// A tap on a new artist's albums (LK.D5): `{ mbid, name }`.
#[derive(Deserialize)]
struct AlbumsOf {
    #[serde(default)]
    mbid: String,
    #[serde(default)]
    name: String,
}

/// What `POST /api/discover/artist/albums` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated):
/// the count of the artist's albums kept, where one is, and the read it began.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct DiscoverArtistAlbumsReadAnswer {
    albums: Option<u32>,
    task: Option<cratarr_runner::Task>,
}

/// `POST /api/discover/artist/albums { mbid, name }` (LK.D5): the count kept, at once, else its read begun as one Cratarr-owned job
/// an artist (`discover::ALBUMS_KIND`, keyed by its MusicBrainz id: two accounts tapping one artist follow one job): `{ albums, task }`.
async fn discover_artist_albums_read(ctx: Ctx, Json(b): Json<AlbumsOf>) -> Result<Json<DiscoverArtistAlbumsReadAnswer>, ApiError> {
    let serve = ctx.serve()?;
    let (albums, task) = cratarr_records::app::discover::begin_albums(serve, b.mbid.trim(), b.name.trim(), ctx.account().as_ref().map(AccountId::as_str)).await;
    Ok(Json(DiscoverArtistAlbumsReadAnswer { albums, task }))
}

/// What `GET /api/discover/preview` is asked of: a card's own names, as it shows them.
#[derive(Debug, Deserialize)]
struct PreviewQuery {
    #[serde(default)]
    artist: String,
    #[serde(default)]
    album: String,
}

/// What `GET /api/discover/preview` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): a track's
/// thirty seconds, and whose it is.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct DiscoverPreview {
    url: String,
    track: String,
    album: String,
    artist: String,
}

/// A Discover card's thirty seconds (the owner, 2026-12-20: "Hoe weet ik dan of het vet is voor dat ik besluit te downloaden?"),
/// heard before the album is asked for: Deezer's one preview of the album that is both the card's title and its artist (`204` where
/// it has none), from `outside::deezer`. A POST because it reaches a source (LK.0: no GET asks one), asked while the person waits —
/// there is nothing to poll, one album search and one fetch being all of it — and a page's question (OS2). Its answer is kept ten
/// minutes either way (`deezer::KEPT_SECS`), so a second look at the same card asks Deezer nothing.
async fn discover_preview(ctx: Ctx, Json(q): Json<PreviewQuery>) -> Result<Response, ApiError> {
    let by = cratarr_outside::app::outside::By::listed_page(&ctx.app.outside());
    let (artist, album) = (q.artist.trim(), q.album.trim());
    if artist.is_empty() || album.is_empty() {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    let now = cratarr_store::app::moment::now_secs();
    let found = cratarr_outside::app::deezer::preview_kept(artist, album, by, now).await.map_err(ToggleError::Upstream)?;
    Ok(match found {
        Some(p) => Json(DiscoverPreview { url: p.url, track: p.track, album: p.album, artist: p.artist }).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    })
}

/// That artist's photo, as the artist store keeps it: the one it shows, by the artist a name is here, else the Listed one's;
/// unversioned, so asked again each time (PIC.5).
async fn discover_artist_photo(ctx: Ctx, Query(q): Query<AboutQuery>) -> Response {
    let found = async {
        let store = ctx.app.artists.clone()?;
        let served = ctx.served.clone()?;
        let name = q.name.trim().to_string();
        let (key, _) = cratarr_core::run::spawn_blocking(move || cratarr_records::app::artists::key_of_name(&served, &name)).await.ok()?.ok()?;
        let (picture, path) = store.shown(&key)?;
        Some((tokio::fs::read(path).await.ok()?, cratarr_domain::artist::photo_cache(None, &picture)))
    }
    .await;
    photo_answer(found)
}

/// A photo's answer: its bytes with the cache the pure core gives (PIC.5); none: 404, asked again each time.
fn photo_answer(found: Option<(Vec<u8>, &'static str)>) -> Response {
    match found {
        Some((bytes, cache)) => ([(header::CONTENT_TYPE, HeaderValue::from_static("image/jpeg")), (header::CACHE_CONTROL, HeaderValue::from_static(cache))], bytes).into_response(),
        None => (StatusCode::NOT_FOUND, [(header::CACHE_CONTROL, HeaderValue::from_static(cratarr_domain::artist::PHOTO_FRESH))], Json(cratarr_served::serve::error_body::ErrorBody::new("no photo"))).into_response(),
    }
}

/// A photo's version asked (`?v=`, PIC.5).
#[derive(Deserialize)]
struct PhotoQuery {
    #[serde(default)]
    v: Option<String>,
}

/// An artist's photo by their id for life (`ar-<n>`), the one their picture field shows (PIC.1), so one with no album here has theirs
/// too: its versioned address (`?v=`, the field's) kept for good, any other asked again each time (PIC.5: never a day stale).
async fn artist_photo(ctx: Ctx, Path(id): Path<String>, Query(q): Query<PhotoQuery>) -> Response {
    let found = async {
        let store = ctx.app.artists.clone()?;
        cratarr_library::ids::artist_number(&id)?;
        let (picture, path) = store.shown(&id)?;
        Some((tokio::fs::read(path).await.ok()?, cratarr_domain::artist::photo_cache(q.v.as_deref(), &picture)))
    }
    .await;
    photo_answer(found)
}

/// Albums like an album, of Cratarr's own library (the one similarity): `[{id, alike}]`, the closest first.
async fn similar_albums(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path((source, album)): Path<(String, String)>) -> Result<Json<Vec<Alike>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    if source != "cratarr" {
        return Ok(Json(Vec::new()));
    }
    let found = cratarr_playing::app::radio::similar_albums(&app.served.clone().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?, &album, SIMILAR_LISTS, acting).await?;
    Ok(Json(Alike::all(found)))
}

/// What `POST /api/track/{source}/{id}/played` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct TrackPlayedAnswer {
    counted: bool,
}

/// The local player played most of the track: one play counts (decision 0022).
async fn track_played(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path((source, id)): Path<(String, String)>) -> Result<Json<TrackPlayedAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    app.playing.count_play(&source, &id, acting).await?;
    Ok(Json(TrackPlayedAnswer { counted: true }))
}

// ---- Discogs' facts (0.9.8)

/// An album's facts on Discogs as kept: its master's genres, styles and year, its credits, its page; its labels as About shows them
/// (F9: Discogs' main release's, then MusicBrainz's of the files' release of a name Discogs names none of, each `{ name, catno?,
/// id?, ref? }`, `discogs_facts::answer`); `{}` where neither says anything. Every account's, and it asks no source and keeps
/// nothing (SCENARIOS-CRED CRED.11 (i), CRED.21; DC3's REL.9; the owner's 04:43 rule): the record's open and the one scheduled
/// Discogs job read Discogs, as jobs.
async fn album_discogs(ctx: Ctx, Path((source, album)): Path<(String, String)>) -> Result<Json<cratarr_records::app::discogs_facts::AlbumAnswer>, ApiError> {
    own_album(&source)?;
    let served = ctx.serve()?;
    let answer = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<cratarr_records::app::discogs_facts::AlbumAnswer> {
        let facts = cratarr_records::app::discogs_facts::album_kept(&served, &album)?;
        cratarr_records::app::discogs_facts::answer(&served, &album, facts.as_ref())
    })
    .await
    .map_err(|e| ToggleError::Refused(format!("{e}")))?
    .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(answer))
}

/// An artist's facts on Discogs, as stored (SCENARIOS-DC3 REL.9; SCENARIOS-LOOKUPS LK.D7 row 24): profile (plain), real name, aliases,
/// name variations, members and groups, links, page; `{}` where none are kept. By the artist here (`id`, else its name, C55's
/// `related::asked`). Every account's, the same for each; it asks no source and keeps nothing: the artist's open's job reads Discogs
/// (REL.8). The MusicBrainz id the page sends beside the name goes unread.
async fn artist_discogs(ctx: Ctx, Query(q): Query<AboutQuery>) -> Result<Json<cratarr_records::app::discogs_facts::ArtistAnswer>, ApiError> {
    let served = ctx.serve()?;
    let Some(asked) = artist_asked(&served, q.id.as_deref(), &q.name).await else { return Ok(Json(None.into())) };
    let Some(artist) = cratarr_library::ids::artist_number(&asked.id) else { return Ok(Json(None.into())) };
    let facts = cratarr_core::run::spawn_blocking(move || cratarr_records::app::discogs_facts::artist_kept(&served, ArtistId::from_raw(artist)))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(facts.into()))
}

// ---- Single-track replacement (0.9.8)

/// The album's MusicBrainz release as its open's job kept it, each track with the file that holds it (none: missing); 404 where it
/// is not read yet (SCENARIOS-LOOKUPS LK.B2: a GET reads only what is kept and asks nothing).
async fn album_release(ctx: Ctx, Path((source, album)): Path<(String, String)>) -> Result<Json<cratarr_records::app::track_fetch_records::ReleaseView>, ApiError> {
    own_album(&source)?;
    let served = ctx.serve()?;
    match cratarr_requests::app::track_fetch::kept_release(&ctx.app.soulseek, &served, &album).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))? {
        Some(view) => Ok(Json(view)),
        None => Err(ToggleError::NotFound(cratarr_domain::words::RELEASE_NOT_READ.into()).into()),
    }
}

/// An administrator's open of the album's release (LK.B2, R-M2): 200 with the release kept; else 202 with the task of its job
/// (Cratarr's own, keyed by the album, followed by this account: N8), which reads MusicBrainz on its turn. Never waits on it.
async fn open_album_release(ctx: Ctx, Path((source, album)): Path<(String, String)>) -> Result<axum::response::Response, ApiError> {
    use cratarr_requests::app::track_fetch::ReleaseOpened;
    own_album(&source)?;
    let served = ctx.serve()?;
    let account = ctx.account().map(|a| a.to_string()).unwrap_or_default() /* I2: '' = no account */;
    Ok(match cratarr_requests::app::track_fetch::open_release(&ctx.app.soulseek, &served, &album, account.as_str()).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))? {
        ReleaseOpened::Kept(view) => Json(view).into_response(),
        ReleaseOpened::Reading(task) => (StatusCode::ACCEPTED, Json(super::common::Started { task })).into_response(),
    })
}

/// An album's covers to choose from (its Discogs master's and releases', the Cover Art Archive's) and its own.
async fn album_covers(State(app): State<Arc<App>>, Path((source, album)): Path<(String, String)>) -> Result<Json<cratarr_incoming::app::covers::Covers>, ApiError> {
    own_album(&source)?;
    Ok(Json(cratarr_incoming::app::covers::candidates(&app.served.clone().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?, &album, cratarr_outside::app::outside::By::listed_page(&app.outside())).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?))
}

/// The covers looked for as a task (0.9.6), its progress on the live channel, its result as `GET …/covers` answers.
async fn look_album_covers(ctx: Ctx, Path((source, album)): Path<(String, String)>) -> super::common::StartedAnswer {
    own_album(&source)?;
    let account = ctx.account().ok_or_else(|| ToggleError::Refused("No one is signed in.".into()))?;
    started(cratarr_incoming::app::covers::start(ctx.serve()?, account.as_str(), &album))
}

/// Upload cover (0.9.6): the picture sent as the body (JPEG, PNG or WebP) kept as the record's chosen cover, as a chosen one is
/// (COU.11); its Undo as there.
async fn upload_album_cover(ctx: Ctx, headers: HeaderMap, Path((source, album)): Path<(String, String)>, body: axum::body::Bytes) -> Result<Json<Answer<Option<String>>>, ApiError> {
    crate::serve::views::record::decided(&ctx, &source, &album, cratarr_domain::record::Handler::ChangeCover, None, None, &ctx.acting).await?;
    own_album(&source)?;
    let (serve, record) = (ctx.serve()?, cover_record(&album)?);
    let pick = cratarr_incoming::app::covers::PickCover::uploaded(serve.clone(), record, body.to_vec()).map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(Json(ctx.app.commands.run(&cratarr_base::app::requests_base::viewer(&serve, &ctx.acting), idempotency_key(&headers), &pick).await?))
}

/// Reset of Change cover (COU.11, FA14): the record's chosen cover let go, its files' picture shown again; an Undo puts it back.
async fn reset_album_cover(ctx: Ctx, headers: HeaderMap, Path((source, album)): Path<(String, String)>) -> Result<Json<Answer<Option<String>>>, ApiError> {
    crate::serve::views::record::decided(&ctx, &source, &album, cratarr_domain::record::Handler::ChangeCover, None, None, &ctx.acting).await?;
    own_album(&source)?;
    let (serve, record) = (ctx.serve()?, cover_record(&album)?);
    let reset = cratarr_incoming::app::covers::PickCover { serve: serve.clone(), record, picture: None };
    Ok(Json(ctx.app.commands.run(&cratarr_base::app::requests_base::viewer(&serve, &ctx.acting), idempotency_key(&headers), &reset).await?))
}

/// The record a cover route names (`al-<n>`).
fn cover_record(album: &str) -> Result<i64, ApiError> {
    Ok(cratarr_library::ids::record_number(album).ok_or_else(|| ToggleError::Refused("No such album in Cratarr's own library".into()))?)
}

/// Renumber's look (0.9.6) as a task: its result the preview, what `POST …/renumber` would write.
async fn look_renumber(ctx: Ctx, Path((source, album)): Path<(String, String)>) -> super::common::StartedAnswer {
    own_album(&source)?;
    let account = ctx.account().ok_or_else(|| ToggleError::Refused("No one is signed in.".into()))?;
    started(cratarr_incoming::app::renumber::start(ctx.serve()?, account.as_str(), &album))
}

/// A record's references (0.14): each source agreeing, differing, found or missing, the one that counts, by hand.
async fn album_references(State(app): State<Arc<App>>, Path((source, album)): Path<(String, String)>) -> Result<Json<cratarr_records::app::references::References>, ApiError> {
    own_album(&source)?;
    Ok(Json(cratarr_records::app::references::of(&app, &album).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?))
}

/// "Use this" (`counting`: a source, or null), "Paste a link" (`link`), "Checked by hand" (`by_hand`): the record's
/// references as they are then.
async fn choose_references(
    State(app): State<Arc<App>>,
    Path((source, album)): Path<(String, String)>,
    Json(b): Json<cratarr_records::app::references::Choose>,
) -> Result<Json<cratarr_records::app::references::References>, ApiError> {
    own_album(&source)?;
    Ok(Json(cratarr_records::app::references::choose(&app, &album, b, cratarr_outside::app::outside::By::listed_page(&app.outside())).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?))
}

/// One record's intake card: of its copy in Incoming, in library `from` where it waits in several.
async fn intake_card(State(app): State<Arc<App>>, Path((source, album)): Path<(String, String)>, Query(q): Query<NamedCopy>) -> Result<Json<cratarr_requests::app::intake_card::Card>, ApiError> {
    own_album(&source)?;
    let view = app.incoming.list(Some(&source)).await;
    let waiting = |a: &&cratarr_store::source::Album| a.id == album && q.from.as_ref().is_none_or(|f| a.library.as_ref() == Some(f));
    let (at, library) = view
        .sources
        .iter()
        .find_map(|s| s.albums.iter().find(waiting).map(|a| (a.copies.first().map(|c| (c.folder.number(), c.dir.clone())), a.library.clone())))
        .unwrap_or((None, None));
    Ok(Json(cratarr_requests::app::intake_card::card(&app, &album, at, library).await.map_err(|e| ToggleError::Refused(format!("{e:#}")))?))
}

/// The "Which release" row's Confirm (F53.7 (b), (d); OQ-F53-1 (a)): `{ source, kind, value }`, one of the row's guesses made the
/// record's reference by hand; answered with the card as it reads then. Refused where the record holds a sure reference already (a
/// section read before another's Confirm): 409 in GF's one refusal shape, nothing kept.
async fn confirm_card_guess(
    State(app): State<Arc<App>>,
    Path((source, album)): Path<(String, String)>,
    Query(q): Query<NamedCopy>,
    Json(r): Json<cratarr_domain::facts::Reference>,
) -> Result<Json<cratarr_requests::app::intake_card::Card>, ApiError> {
    use cratarr_requests::app::intake_card::Confirmed;
    own_album(&source)?;
    let served = app.served.clone().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open".into()))?;
    let (s, a) = (served.clone(), album.clone());
    let done = cratarr_core::run::spawn_blocking(move || cratarr_requests::app::intake_card::confirm(&s, &a, &r))
        .await
        .map_err(|e| ToggleError::Refused(format!("{e}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    match done {
        // RN2.2: a reference newly kept begins the record's own reads, what is due of it.
        Confirmed::Kept => {
            if let Some(record) = cratarr_library::ids::record_number(&album) {
                cratarr_records::app::references::event_reads(served.clone(), record, cratarr_domain::event_reads::Event::Kept).await;
            }
        }
        Confirmed::ChangedSince => return Err(ToggleError::Refused(cratarr_domain::change::said::CHANGED_SINCE.into()).into()),
        Confirmed::NoSuchGuess => return Err(ToggleError::NotFound("That is no guess of this record's.".into()).into()),
    }
    intake_card(State(app), Path((source, album)), Query(q)).await
}

/// The findings Health has of one record, each with only its items, and its tracks' file problems (0.14).
async fn album_health(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path((source, album)): Path<(String, String)>) -> Result<Json<cratarr_health::app::health::RecordHealth>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.record_health(&source, &album, acting).await.map_err(ToggleError::from)?))
}

#[derive(Deserialize)]
struct SetCover {
    url: String,
}

/// Change cover (COU.11, COU.21, FA14): one of its candidates, or any https image an administrator gives by name (public only), kept
/// as the record's chosen cover in Cratarr's store, a command on the one path. Answered at once with its run (202 `{ task }`): the
/// picture is fetched inside it, never here (lookups are jobs). The run's result is the path's answer, `{ result: its stamp, undo,
/// rev }`; a refusal is its error, in its own words. Every surface shows it, and no file changes (GEN.58). Undo gives back the cover
/// shown before. An address not https, or by number, is refused at once, no run begun.
async fn set_album_cover(ctx: Ctx, headers: HeaderMap, Path((source, album)): Path<(String, String)>, Json(b): Json<SetCover>) -> super::common::StartedAnswer {
    crate::serve::views::record::decided(&ctx, &source, &album, cratarr_domain::record::Handler::ChangeCover, None, None, &ctx.acting).await?;
    own_album(&source)?;
    let (serve, record) = (ctx.serve()?, cover_record(&album)?);
    let key = idempotency_key(&headers).map(str::to_string);
    started(cratarr_incoming::app::covers::choose(ctx.app.commands.clone(), serve.clone(), cratarr_base::app::requests_base::viewer(&serve, &ctx.acting), key, record, &b.url))
}

/// A release group's cover for albums not in the library (0.9.5): to the Cover Art Archive's, else Discogs' master's;
/// 404 where neither has one.
async fn release_group_cover(State(app): State<Arc<App>>, Path(rg): Path<String>) -> Response {
    if !cratarr_store::userdata::is_mbid(&rg) {
        return StatusCode::NOT_FOUND.into_response();
    }
    kept_cover(app.served.clone(), cratarr_store::catalogue::records::Of::ReleaseGroup(rg)).await
}

/// A track's own words set by hand (0.15, decision 0097's track Edit), Cratarr's own library's: `{genre?, style?, mood?,
/// tag?}`, each a list (its own) or null (back to its record's); a kind left out stays. The track's own as kept.
async fn track_words_set(ctx: Ctx, Path((source, id)): Path<(String, String)>, Json(b): Json<serde_json::Map<String, serde_json::Value>>) -> Result<Json<cratarr_base::app::words::store::TrackOwnWords>, ApiError> {
    if source != cratarr_base::source::cratarr::KIND.id {
        return Err(ToggleError::Refused("Only a track of Cratarr's own library has words of its own.".into()).into());
    }
    let mut set: Vec<(String, Option<Vec<String>>)> = Vec::new();
    for (kind, value) in b {
        if cratarr_base::app::words::store::Kind::of(&kind).is_none() {
            return Err(ToggleError::BadSettings(format!("{kind} is not a kind of word (genre, style, mood, tag).")).into());
        }
        let list = match value {
            serde_json::Value::Null => None,
            v => {
                let words: Vec<String> = serde_json::from_value(v).map_err(|_| ToggleError::BadSettings(format!("{kind}: a list of words, or null.")))?;
                Some(words.into_iter().map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect())
            }
        };
        set.push((kind, list));
    }
    let s = ctx.serve()?;
    let out = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<cratarr_base::app::words::store::TrackOwnWords> {
        // A word typed into the genre or the style row edits its own row as the track shows it (GEN.25).
        let set = if set.iter().any(|(k, l)| matches!(k.as_str(), "genre" | "style") && l.is_some()) {
            let stored = cratarr_base::app::words::stored(&s)?;
            let album = s.library.song_album_map()?.get(&id).cloned();
            cratarr_base::app::words::track_by_hand(&stored, album.as_deref(), &id, set)
        } else {
            set
        };
        for (kind, list) in &set {
            s.userdata.set_track_words(&id, kind, list.as_deref())?;
        }
        // Its own words now, by kind (a kind only the words store sets: none other is kept).
        let own = s.userdata.all_track_words()?.into_iter().filter(|(t, _, _)| *t == id).filter_map(|(_, k, w)| Some((cratarr_base::app::words::store::Kind::of(&k)?, Some(w)))).collect();
        Ok(cratarr_base::app::words::store::TrackOwnWords(own))
    })
    .await
    .map_err(|e| words_refused(e.into()))?
    .map_err(words_refused)?;
    ctx.app.collection.tell_changed();
    cratarr_base::app::words::tell_changed();
    Ok(Json(out))
}

#[cfg(test)]
#[path = "cover_steps_tests.rs"]
mod cover_steps_tests;
