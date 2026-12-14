use cratarr_served::serve::error_body::refused;
use cratarr_domain::ids::AccountId;
use std::sync::Arc;
use axum::{Json, Router};
use axum::extract::{Path, Query, RawQuery, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use serde_json::json;
use cratarr_app::app::App;
use cratarr_playing::{app::playing::StateView, app::playon::QueueTracks as _};
// The Play On answers' types (TYPED-CONTRACT-T1): the page's and the app's one shape of each.
use cratarr_base::app::playon_base::{CommandAnswer, LogLast, NextAnswer, Now, PlayersAnswer, PlayersEvent};
use cratarr_store::app::error::ToggleError;
use crate::ctx::{ChangeAt, Ctx};
use cratarr_store::serve::listener::Listener;
use cratarr_library::change_log::{ChangeKind, Op, item_id};
use cratarr_served::serve::form_urlencoded_segment;
use super::common::{ApiError, ChannelWriter, Favorite, Follow, LastWins, bandcamp_failed, bandcamp_relay, copy_gains, may_keep, own_group, plain_id, replay_gain_of, served_song, with_log, without_of};

pub(crate) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/state", get(state))
        .route("/api/events", get(events))
        .route("/api/events/players", get(players_events))
        .route("/api/stream/{source}/{id}", get(stream))
        .route("/api/stream/{source}/{id}/rewind", get(stream_rewind))
        .route("/api/stream/{source}/{id}/wind", get(stream_wind))
        .route("/api/offline", post(offline_facts))
        .route("/api/offline/prepare", post(offline_prepare))
        .route("/api/offline/crates/{id}", get(offline_crate))
        .route("/api/players", get(players))
        .route("/api/players/{name}/log", get(player_log_last).post(player_log_add))
        .route("/api/players/{name}", get(player))
        .route("/api/players/{name}/command", post(player_command))
        .route("/api/players/{name}/state", axum::routing::put(player_state))
        .route("/api/players/{name}/sample", post(player_sample))
        .route("/api/players/{name}/delay", axum::routing::put(player_delay))
        .route("/api/players/{name}/shared", axum::routing::put(player_shared))
        .route("/api/time", get(time_now))
        .route("/api/sync/measure", get(sync_measure))
        .route("/api/radio/next", post(radio_next))
        .route("/api/players/{name}/connect", get(player_connect))
        .route("/api/queue/add", post(queue_add))
        .route("/api/queue/jump", post(queue_jump))
        .route("/api/queue/playlist", post(queue_playlist))
        .route("/api/play", post(play_collection))
        .route("/api/favorite", post(favorite))
        .route("/api/player/handover", post(handover))
        .route("/api/player/{command}", post(transport))
        .route("/api/preview/bandcamp", get(preview_bandcamp))
        .route("/api/preview/bandcamp/artist", get(preview_bandcamp_artist))
}

pub(crate) fn admin_routes() -> Router<Arc<App>> {
    Router::new()
            .route("/api/players/settings", get(play_on_settings).put(save_play_on_settings))
            .route("/api/sync/targets", get(sync_targets))
}

#[derive(Deserialize)]
struct LogOf {
    /// The name of the player's log (a new one each time its log starts over).
    log: String,
}

/// The last line Cratarr holds of a player's own log (decision 0045 item 2): the player sends the lines after it.
async fn player_log_last(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(name): Path<String>, Query(q): Query<LogOf>) -> Result<Json<LogLast>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    own_player(&app, &name, acting)?;
    let last = with_log(move |d| d.last_line(&name, &q.log)).await?;
    Ok(Json(LogLast { last }))
}

#[derive(Deserialize)]
struct LogLines {
    log: String,
    lines: Vec<cratarr_core::diagnostics::DeviceLine>,
}

/// Lines of a player's own log, their times on Cratarr's clock: added after the last one held, which is the answer.
async fn player_log_add(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(name): Path<String>, Json(b): Json<LogLines>) -> Result<Json<LogLast>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    own_player(&app, &name, acting)?;
    let last = with_log(move |d| d.add_lines(&name, &b.log, &b.lines)).await?;
    Ok(Json(LogLast { last }))
}

/// A player of the request's own, or one not known yet (decision 0051): another's is as if there were none; one shared
/// with everyone (0.9.8) is played on but its log stays its owner's.
fn own_player(app: &App, name: &str, acting: &cratarr_core::serve::who::Acting) -> Result<(), ApiError> {
    Ok(app.play_on.owned(name, acting)?)
}

/// The page's live channel (server-sent events, app/events.rs): `state`, `jobs` and `changed`, each when it changes.
async fn events(
    State(app): State<Arc<App>>,
    who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Query(f): Query<Follow>,
) -> axum::response::sse::Sse<impl tokio_stream::Stream<Item = Result<axum::response::sse::Event, std::convert::Infallible>>> {
    use tokio_stream::StreamExt;
    // Who the page is signed in as (A2), else Cratarr's own work (an open route).
    let acting = who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let rx = cratarr_app::app::events(&app, f.source, &acting);
    let stream = tokio_stream::wrappers::ReceiverStream::new(rx)
        .map(|m| Ok(axum::response::sse::Event::default().event(m.name).data(m.data)));
    axum::response::sse::Sse::new(stream).keep_alive(axum::response::sse::KeepAlive::new().interval(std::time::Duration::from_secs(15)))
}

/// Cratarr's own players (Play On) as server-sent events: `players`, the same JSON as `GET /api/players`, at once and on
/// every change. Unlike `/api/events` it leaves the servers' players unwatched, so a client that stays connected for
/// good (Home Assistant) costs nothing while nothing changes.
async fn players_events(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
) -> axum::response::sse::Sse<impl tokio_stream::Stream<Item = Result<axum::response::sse::Event, std::convert::Infallible>>> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    use tokio::sync::broadcast::error::RecvError;
    use tokio_stream::StreamExt;
    let mut changed = app.play_on.subscribe();
    // The sync groups' visuals (decision 0046, amended): each change as it comes (`visuals`), with the group's whole
    // settings; behind, every group's as it is now.
    let mut visuals = app.visuals.subscribe();
    let (out, rx) = tokio::sync::mpsc::channel::<(&'static str, String)>(8);
    cratarr_core::run::spawn(async move {
        // The page's account, handed to its channel's task (it was carried there before).
        let acting = &acting;
        let mut sent = String::new();
        loop {
            // With the account's queue requests' version (decision 0079): a request of theirs answered, or one to them,
            // reaches their pages even where no player of theirs changed.
            let requests = app.play_on.requests.version_of(app.play_on.whose(acting).as_ref().map(AccountId::as_str));
            let now = serde_json::to_string(&PlayersEvent { players: app.play_on.list(acting), queue_requests: requests }).unwrap_or_default();
            if now != sent {
                if out.send(("players", now.clone())).await.is_err() {
                    return;
                }
                sent = now;
            }
            // Behind (`Lagged`): the list now says it all.
            tokio::select! {
                r = changed.recv() => if matches!(r, Err(RecvError::Closed)) { return },
                v = visuals.recv() => {
                    let all = match v {
                        Ok(c) => vec![c],
                        Err(RecvError::Lagged(_)) => app.visuals.all(),
                        Err(RecvError::Closed) => return,
                    };
                    for c in all.into_iter().filter(|c| own_group(&app, &c.group, acting)) {
                        if out.send(("visuals", json!(c).to_string())).await.is_err() {
                            return;
                        }
                    }
                }
                () = out.closed() => return,
            }
        }
    });
    let stream = tokio_stream::wrappers::ReceiverStream::new(rx).map(|(kind, d)| Ok(axum::response::sse::Event::default().event(kind).data(d)));
    axum::response::sse::Sse::new(stream).keep_alive(axum::response::sse::KeepAlive::new().interval(std::time::Duration::from_secs(15)))
}

async fn state(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(f): Query<Follow>) -> Result<Json<StateView>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.playing.state(f.source.as_deref(), acting).await.map_err(ToggleError::from)?))
}

async fn favorite(ctx: Ctx, Query(f): Query<Favorite>) -> Result<Json<StateView>, ApiError> {
    let view = ctx.app.playing.set_favorite(f.source.as_deref(), f.on, &ctx.acting).await?;
    // Made now (decision 0087): the track is known only once it is done.
    if let Some(np) = &view.now_playing
        && let Some(w) = LastWins::of(&ctx, ChangeAt(None), ChangeKind::Favourite, item_id("track", &np.source, &np.id))
    {
        w.made(Op::of(f.on));
    }
    Ok(Json(view))
}

#[derive(Deserialize)]
struct StreamFrom {
    /// Start at the frame holding this moment (milliseconds; FLAC and Opus), for seeking.
    #[serde(default)]
    from_ms: u64,
    /// `opus`: a lossless track as Opus (a phone's stream, the owner 2026-10-24); `alac` or `mp3` (0.9.8): for a browser
    /// that takes neither FLAC nor Opus in MP4. A lossy one comes as it is.
    #[serde(default, rename = "as")]
    as_: Option<String>,
    /// The stream from its start kept whole (0.9.8, the installed web app's offline play): a length and ranges, the
    /// same bytes and headers; a conflict while it is still being made (`offline/prepare` says when it is ready).
    #[serde(default)]
    whole: Option<u8>,
    /// `1`: an MP3 starts near `from_ms` too, at a frame boundary, `x-start-ms` saying that frame's time (0.9.14; asked
    /// for, as a page that does not read the header would place the sound at 0).
    #[serde(default)]
    mp3_from: Option<u8>,
    /// The copy to hear, a library's id: the intake card's snippets are of the copy waiting, which plays for no one else. It
    /// counts for this stream alone, and a copy in a library off still never plays.
    #[serde(default)]
    from: Option<String>,
}

/// A track's audio for the local player (decision 0022): FLAC as fragmented MP4, MP3 as it is, read from Cratarr's own
/// mount one piece at a time (a fragment of about a second, or 64 KB) so memory stays small. With `?as=opus` (a
/// phone), a lossless track as Opus in fragmented MP4 instead.
// --- Play On (decision 0031; app/playon.rs) ---

async fn players(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>) -> Json<PlayersAnswer> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Json(PlayersAnswer { players: app.play_on.list(acting) })
}

async fn player(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(name): Path<String>) -> Result<Response, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    match app.play_on.get(&name, acting) {
        Some(p) => Ok(Json(p).into_response()),
        None => Ok(refused(StatusCode::NOT_FOUND, format!("No player is called {name}."))),
    }
}

/// A command to one of Cratarr's players: 204, or for a shuffle or a clear that changed what was to come, its Undo to
/// send back as it is (`{"undo": {"command": "restore", "tracks": [...]}}`).
async fn player_command(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(name): Path<String>, Json(c): Json<cratarr_base::app::playon_base::Command>) -> Result<Response, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(match app.play_on.answer(&name, c, acting).await? {
        Some(undo) => Json(CommandAnswer { undo }).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    })
}

async fn player_state(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(name): Path<String>, Json(r): Json<cratarr_playing::app::playon::Report>) -> Result<StatusCode, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    app.play_on.report_off(name, r, acting).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Cratarr's time, for the players' clock exchange (sync play, decision 0037): epoch ms, to the microsecond.
async fn time_now() -> Json<Now> {
    Json(Now { now_ms: cratarr_playing::app::together::now_ms() })
}

/// A player's answer to a measurement (sync play, step 1).
async fn player_sample(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(name): Path<String>, Json(s): Json<cratarr_playing::app::together::Sample>) -> Result<StatusCode, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    app.play_on.sample(&name, s, acting)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(serde::Deserialize)]
struct DelayBody {
    ms: u16,
}

/// What `PUT /api/players/{name}/delay` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct PlayerDelayAnswer {
    ms: u16,
}

/// A player's speaker delay (sync play, decision 0037): heard at once in a group.
async fn player_delay(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(name): Path<String>, Json(b): Json<DelayBody>) -> Result<Json<PlayerDelayAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let ms = app.play_on.set_delay(&name, b.ms, acting).await?;
    Ok(Json(PlayerDelayAnswer { ms }))
}

/// Every online player's place at one moment, and how far apart those on the same track are (sync play, step 1).
async fn sync_measure(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>) -> Json<cratarr_playing::app::together::Measure> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Json(app.play_on.measure(acting).await)
}

/// The radio's next tracks for the player that plays (decision 0036): already in the radio lane.
async fn radio_next(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Json(r): Json<cratarr_playing::app::radio::NextRequest>) -> Result<Json<NextAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    // SCENARIOS-RD1 RD1.5: an empty answer carries why (rules::radio::nothing_why), the player's to say in its one line.
    let next = cratarr_playing::app::radio::next(&app, r, acting, cratarr_outside::app::outside::By::listed_page(&app.outside())).await?;
    Ok(Json(NextAnswer { tracks: next.tracks, why: next.why.map(|why| why.word().to_string()) }))
}

/// The player's own connection: the commands for it, as server-sent events (`command`).
#[derive(Deserialize)]
struct ConnectAs {
    /// `browser`: a page that plays here joins as a player while it is open (decision 0033; 0031 amended).
    #[serde(default)]
    kind: Option<String>,
    /// The page's own id (one per tab): another page may not take a name one holds.
    #[serde(default)]
    page: Option<String>,
}

async fn player_connect(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Path(name): Path<String>,
    Query(q): Query<ConnectAs>,
    headers: HeaderMap,
) -> Result<axum::response::sse::Sse<impl tokio_stream::Stream<Item = Result<axum::response::sse::Event, std::convert::Infallible>>>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    use tokio_stream::StreamExt;
    let commands = if q.kind.as_deref() == Some("browser") {
        app.play_on.connect_browser(&name, q.page.as_deref(), acting)?
    } else {
        // The id the app gave this connection (decision 0045), for the log.
        let conn = headers.get("x-cratarr-connection").and_then(|v| v.to_str().ok()).filter(|v| plain_id(v));
        app.play_on.connect_app(&name, conn, acting)?
    };
    let stream = commands.map(|c| Ok(axum::response::sse::Event::default().event("command").data(c)));
    Ok(axum::response::sse::Sse::new(stream).keep_alive(axum::response::sse::KeepAlive::new().interval(std::time::Duration::from_secs(15))))
}

async fn play_on_settings(State(app): State<Arc<App>>) -> Json<cratarr_playing::app::playon::PlayOnSettingsView> {
    Json(app.play_on.settings_view())
}

async fn save_play_on_settings(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Json(s): Json<cratarr_playing::app::playon::PlayOnSettings>) -> Result<Json<cratarr_playing::app::playon::PlayOnSettingsView>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(app.play_on.save_settings(s, acting).await?))
}

/// The most tracks one offline call takes (an album, a playlist).
const OFFLINE_MOST: usize = 500;

#[derive(Deserialize)]
struct OfflineTracks {
    tracks: Vec<TrackRefOf>,
    /// "opus" (the default: lossless as its Opus copy, the rest as it is), "original", or "stream": the form the
    /// browser player streams (`/api/stream`), kept whole (`?whole=1`), with `opus` for a lossless track as Opus.
    #[serde(default, rename = "as")]
    as_: Option<String>,
    #[serde(default)]
    opus: bool,
    /// The stream's form (0.9.8 page): "opus", "alac", "mp3", "original", or "aac" (not made: such tracks say so);
    /// over `opus`.
    #[serde(default)]
    form: Option<String>,
}

/// What form an offline call asks for.
#[derive(Clone, Copy)]
enum OfflineAs {
    /// The file (`/api/file`), lossless as its Opus copy where `opus`.
    File { opus: bool },
    /// The browser player's stream kept whole, lossless in the form asked for.
    Stream(Lossless),
    /// A form Cratarr does not make (yet): each track says so.
    Unmade(&'static str),
}

impl OfflineTracks {
    fn form(&self) -> OfflineAs {
        match self.as_.as_deref() {
            Some("stream") => match self.form.as_deref() {
                Some("aac") => OfflineAs::Unmade("AAC is not made: ask for ALAC or MP3."),
                Some(f) => match Lossless::of(Some(f)) {
                    Some(l) => OfflineAs::Stream(l),
                    None => OfflineAs::Unmade("That form is not made."),
                },
                None => OfflineAs::Stream(if self.opus { Lossless::Opus } else { Lossless::Original }),
            },
            Some("original") => OfflineAs::File { opus: false },
            _ => OfflineAs::File { opus: true },
        }
    }
}

#[derive(Deserialize, Clone)]
struct TrackRefOf {
    source: String,
    id: String,
}

/// How a track's offline file is fetched: the player's stream kept whole, its Opus copy, or the file as it is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(test, derive(ts_rs::TS))]
enum OfflineForm {
    Stream,
    Opus,
    Original,
}

/// A track's file as a device keeps it for offline play: where to fetch it, its type, as what, whether it is ready (a
/// copy being made has no length yet: the device waits for it), and its length.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
struct OfflineFile {
    url: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "as")]
    form: OfflineForm,
    ready: bool,
    bytes: Option<u64>,
}

/// A track's offline answer, from `offline/prepare` and `offline` (SCENARIOS-S3 T1: one answer, tagged by `offline`, from
/// which its TypeScript is generated, that the page and the app read): kept, with its file and (from `offline`) its
/// facts, or not, with why.
#[derive(Debug, Serialize)]
#[serde(untagged)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
enum OfflineAnswer {
    Kept {
        source: String,
        id: String,
        #[cfg_attr(test, ts(type = "true"))]
        offline: super::common::TrueTag,
        file: OfflineFile,
        /// `offline`'s facts: a library track's row (with the account's plays), its cover's, gains' and waveform's.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(test, ts(optional))]
        track: Option<cratarr_store::serve::read::TrackRow>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(test, ts(optional))]
        cover: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(test, ts(optional))]
        gain: Option<cratarr_store::serve::api::GainView>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(test, ts(optional))]
        waveform: Option<String>,
    },
    Not {
        source: String,
        id: String,
        #[cfg_attr(test, ts(type = "false"))]
        offline: super::common::FalseTag,
        error: String,
    },
}

impl OfflineAnswer {
    fn kept(t: &TrackRefOf, file: OfflineFile) -> Self {
        OfflineAnswer::Kept { source: t.source.clone(), id: t.id.clone(), offline: super::common::TrueTag, file, track: None, cover: None, gain: None, waveform: None }
    }

    fn not(t: &TrackRefOf, error: impl Into<String>) -> Self {
        OfflineAnswer::Not { source: t.source.clone(), id: t.id.clone(), offline: super::common::FalseTag, error: error.into() }
    }
}

/// What `POST /api/offline/prepare` and `POST /api/offline` answer (SCENARIOS-S3 T1: a named answer, from which its
/// TypeScript is generated): each track asked, in order.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct OfflineTracksAnswer {
    tracks: Vec<OfflineAnswer>,
}

/// A track's file as a device keeps it for offline play: where to fetch it, as what, and whether it is ready (a copy
/// being made has no length yet: the device waits for it).
async fn offline_file(app: &App, who: &Listener, t: &TrackRefOf, form: OfflineAs) -> OfflineAnswer {
    if let Some(refused) = never_offline(t) {
        return refused;
    }
    let (cat, listener) = (app.library.catalogue(), who.clone());
    let (source, id) = (t.source.clone(), t.id.clone());
    let Some((path, kind, _)) = cratarr_core::run::spawn_blocking(move || cratarr_playing::stream::locate(&cat, &listener, &source, &id)).await.ok().flatten() else {
        return OfflineAnswer::not(t, "That track is not in the library.");
    };
    let opus = match form {
        OfflineAs::Unmade(why) => return OfflineAnswer::not(t, why),
        OfflineAs::File { opus } => opus,
        OfflineAs::Stream(wanted) => {
            let url = format!("/api/stream/{}/{}?whole=1{}", form_urlencoded_segment(&t.source), form_urlencoded_segment(&t.id), wanted.query());
            let Some(sf) = stream_form(&path, kind, wanted).await else {
                // An MP3 streams as it is.
                let bytes = tokio::fs::metadata(&path).await.ok().map(|m| m.len());
                return OfflineAnswer::kept(t, OfflineFile { url, kind: "audio/mpeg".into(), form: OfflineForm::Stream, ready: true, bytes });
            };
            let kept = match &app.opus_copies {
                Some(copies) => copies.prepare_stream(path, sf).await,
                None => None,
            };
            let Some(kept) = kept else {
                return OfflineAnswer::not(t, "Cratarr cannot keep this track.");
            };
            let kind = match sf {
                cratarr_playing::opus_copies::Form::Opus { .. } => "audio/mp4; codecs=\"opus\"",
                cratarr_playing::opus_copies::Form::Alac => "audio/mp4; codecs=\"alac\"",
                cratarr_playing::opus_copies::Form::Mp3 => "audio/mpeg",
                cratarr_playing::opus_copies::Form::Flac => "audio/mp4",
            };
            return OfflineAnswer::kept(t, OfflineFile { url, kind: kind.into(), form: OfflineForm::Stream, ready: kept.is_some(), bytes: kept });
        }
    };
    let base = format!("/api/file/{}/{}", form_urlencoded_segment(&t.source), form_urlencoded_segment(&t.id));
    if opus && let Some(copies) = &app.opus_copies {
        // The copy the phone keeps carries the track's gains and shown title (one rule per shown fact).
        let (gain, title) = served_song(app, who, &t.source, &t.id).await.map_or((None, None), |s| (s.replay_gain, Some(s.title)));
        if let Some(kept) = copies.prepare(path.clone(), copy_gains(gain.as_ref()), title).await {
            return OfflineAnswer::kept(t, OfflineFile { url: format!("{base}?as=opus"), kind: "audio/ogg".into(), form: OfflineForm::Opus, ready: kept.is_some(), bytes: kept });
        }
    }
    let bytes = tokio::fs::metadata(&path).await.ok().map(|m| m.len());
    let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
    let kind = match ext.as_str() {
        "flac" => "audio/flac",
        "mp3" => "audio/mpeg",
        "m4a" | "alac" | "aac" => "audio/mp4",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    };
    OfflineAnswer::kept(t, OfflineFile { url: base, kind: kind.into(), form: OfflineForm::Original, ready: true, bytes })
}

/// A track never kept on a device nor copied (a Bandcamp preview, decision 0071): its offline answer, before any file
/// or Opus copy is looked for.
fn never_offline(t: &TrackRefOf) -> Option<OfflineAnswer> {
    (t.source == cratarr_store::bandcamp_ids::SOURCE).then(|| OfflineAnswer::not(t, cratarr_store::bandcamp_ids::NOT_KEPT))
}

/// What `GET /api/offline/crates/{id}` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct OfflineCrateAnswer {
    source: String,
    tracks: Vec<cratarr_app::app::kept::Track>,
}

/// `GET /api/offline/crates/{id}?source=&without=`: a crate's tracks for Download…'s offline listening (SCENARIOS-DC1b CT2, T-DC1b-24),
/// the one list Sync (`/api/kept`) takes: its own rows, then the switch, every one, so Download never stops where Sync goes on. A door
/// that keeps music: "Download" first (T-DC1b-26).
async fn offline_crate(ctx: Ctx, Path(id): Path<cratarr_domain::ids::CrateId>, Query(f): Query<Follow>, RawQuery(q): RawQuery) -> Result<Json<OfflineCrateAnswer>, ApiError> {
    may_keep(&ctx, &ctx.acting)?;
    let source = f.source.as_deref().unwrap_or(cratarr_base::source::cratarr::KIND.id);
    ctx.app.crates.crate_def(&id, &ctx.acting).await?;
    let (source, tracks) = cratarr_app::app::kept::crate_tracks(&ctx.app, id.as_str(), source, &without_of(q.as_deref()), &ctx.acting).await.map_err(ToggleError::Refused)?;
    Ok(Json(OfflineCrateAnswer { source, tracks }))
}

/// Offline play (0.9.8, the installed web app): the tracks' files readied, each with where to fetch it and whether it
/// is ready yet; asked again until all are.
async fn offline_prepare(ctx: Ctx, Json(b): Json<OfflineTracks>) -> Result<Json<OfflineTracksAnswer>, ApiError> {
    may_keep(&ctx, &ctx.acting)?;
    let (app, who) = (ctx.app.clone(), ctx.listener());
    if b.tracks.len() > OFFLINE_MOST {
        return Err(ToggleError::Refused(format!("At most {OFFLINE_MOST} tracks at once.")).into());
    }
    let form = b.form();
    let mut out = Vec::with_capacity(b.tracks.len());
    for t in &b.tracks {
        out.push(offline_file(&app, &who, t, form).await);
    }
    Ok(Json(OfflineTracksAnswer { tracks: out }))
}

/// Offline play's facts (0.9.8): each track's row (as the Tracks list has it, with the account's plays), its gains and
/// what levelling turns it down by, its cover's and waveform's addresses (fetched and kept as they are), and its file
/// (as `offline/prepare` gives it).
async fn offline_facts(ctx: Ctx, Json(b): Json<OfflineTracks>) -> Result<Json<OfflineTracksAnswer>, ApiError> {
    may_keep(&ctx, &ctx.acting)?;
    let (app, who) = (ctx.app.clone(), ctx.listener());
    if b.tracks.len() > OFFLINE_MOST {
        return Err(ToggleError::Refused(format!("At most {OFFLINE_MOST} tracks at once.")).into());
    }
    let form = b.form();
    let own: Vec<String> = b.tracks.iter().filter(|t| t.source == cratarr_base::source::cratarr::KIND.id).map(|t| t.id.clone()).collect();
    // SCENARIOS-S3 A2: the account read here, on the request, and handed to the blocking work by name; read inside it (the task's
    // account, not carried there), a device's offline facts came without its account's own plays and stars.
    let account = ctx.account();
    let (rows, stamps) = match ctx.served.clone() {
        Some(served) => cratarr_core::run::spawn_blocking(move || -> anyhow::Result<_> {
            let mut rows = served.library.track_rows_by_id(&own)?;
            if let Some(user) = account.as_ref().map(AccountId::as_str) {
                cratarr_app::app::tracks::of_account(&served, user, &mut rows)?;
            }
            Ok((rows, served.cover_stamps()))
        })
        .await
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?,
        None => (Vec::new(), Arc::default()),
    };
    let rows: std::collections::HashMap<String, cratarr_store::serve::read::TrackRow> = rows.into_iter().map(|r| (r.id.clone(), r)).collect();
    let mut out = Vec::with_capacity(b.tracks.len());
    for t in &b.tracks {
        let mut v = offline_file(&app, &who, t, form).await;
        let OfflineAnswer::Kept { track, cover, gain, waveform, .. } = &mut v else {
            out.push(v);
            continue;
        };
        let (s, i) = (form_urlencoded_segment(&t.source), form_urlencoded_segment(&t.id));
        let row = rows.get(&t.id).filter(|_| t.source == cratarr_base::source::cratarr::KIND.id);
        if let Some(r) = row {
            *track = Some(r.clone());
            let stamp = stamps.get(&r.album_id).map(|p| format!("?v={p}")).unwrap_or_default();
            *cover = Some(format!("/api/albums/{s}/{}/cover{stamp}", form_urlencoded_segment(&r.album_id)));
        } else {
            *cover = Some(format!("/api/cover/{s}/{i}"));
        }
        *gain = Some(cratarr_store::serve::api::GainView::of(replay_gain_of(&app, &who, &t.source, &t.id).await.as_ref()));
        *waveform = Some(format!("/api/track/{s}/{i}/waveform"));
        out.push(v);
    }
    Ok(Json(OfflineTracksAnswer { tracks: out }))
}

async fn stream(ctx: Ctx, Path((source, id)): Path<(String, String)>, Query(q): Query<StreamFrom>, headers: HeaderMap) -> Response {
    use cratarr_playing::{stream::FlacToMp4, stream::Kind};
    let app = ctx.app.clone();
    if source == cratarr_store::bandcamp_ids::SOURCE {
        // Its MP3 as it is, whatever form was asked (`as`, `whole`): it is lossy already. A moment to start at, as the
        // place in the file it is at; else the player's own range.
        return bandcamp_relay(ctx.served.as_deref(), &id, headers.get(header::RANGE).and_then(|v| v.to_str().ok()), q.from_ms, &ctx.acting).await;
    }
    let (cat, mut who) = (app.library.catalogue(), ctx.listener());
    who.from = q.from.as_deref().and_then(|l| ctx.served.as_ref()?.folder_of_library(l));
    let found = cratarr_core::run::spawn_blocking(move || cratarr_playing::stream::locate(&cat, &who, &source, &id)).await.ok().flatten();
    let Some((path, kind, duration_ms)) = found else {
        return refused(StatusCode::NOT_FOUND, "That track is not in the library.");
    };
    if q.whole == Some(1) {
        return whole_stream(&app, path, kind, duration_ms, Lossless::of(q.as_.as_deref()).unwrap_or(Lossless::Original), &headers).await;
    }
    if q.as_.as_deref() == Some("opus")
        && let Some(opus) = opus_stream(path.clone(), q.from_ms, false).await
    {
        return opus;
    }
    // ALAC or MP3 for a browser that takes neither FLAC nor Opus in MP4 (0.9.8); a lossy file comes as it is.
    if let Some(l @ (Lossless::Alac | Lossless::Mp3)) = Lossless::of(q.as_.as_deref())
        && let Some(r) = lossless_as(path.clone(), q.from_ms, l == Lossless::Mp3).await
    {
        return r;
    }
    let Some(kind) = kind else {
        // Neither FLAC nor MP3 (ALAC, AAC, WAV, AIFF, Ogg Vorbis): decoded here and sent as Opus, which every browser's
        // stream takes.
        if let Some(opus) = opus_stream(path, q.from_ms, true).await {
            return opus;
        }
        return refused(StatusCode::UNSUPPORTED_MEDIA_TYPE, "This file's format does not play here.");
    };
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<axum::body::Bytes, std::io::Error>>(2);
    let mut headers = HeaderMap::new();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    match kind {
        Kind::Flac => {
            let from = q.from_ms;
            let opened = cratarr_core::run::spawn_blocking(move || FlacToMp4::open(&path, from)).await;
            let mut flac = match opened {
                Ok(Ok(f)) => f,
                Ok(Err(e)) => return refused(StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")),
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            };
            headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/mp4"));
            let info = flac.info().clone();
            headers.insert("x-sample-rate", HeaderValue::from(info.sample_rate));
            if let Some(total) = info.total_samples {
                headers.insert("x-total-samples", HeaderValue::from(total));
            }
            cratarr_core::run::spawn_blocking(move || {
                if tx.blocking_send(Ok(flac.init().into())).is_err() {
                    return;
                }
                loop {
                    let next = match flac.next_fragment() {
                        Ok(Some(f)) => Ok(f.into()),
                        Ok(None) => return,
                        Err(e) => Err(std::io::Error::other(format!("{e:#}"))),
                    };
                    let failed = next.is_err();
                    // A closed channel: the page stopped reading (a skip, a seek); stop reading the file too.
                    if tx.blocking_send(next).is_err() || failed {
                        return;
                    }
                }
            });
        }
        Kind::Mp3 => {
            headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/mpeg"));
            // An MP3 without a LAME/Xing header (constant bitrate) does not say its length: the page shows this one
            // (and can seek by it) until the whole track is in.
            if let Some(ms) = duration_ms {
                headers.insert("x-duration-ms", HeaderValue::from(ms));
            }
            // From its first frame (0.9.8: an ID3v2 tag with a large cover held the sound back by seconds on a phone's
            // connection); its LAME header frame comes first, as the page trims by it. Asked to start later
            // (`mp3_from`): at the frame near that moment, its time said, not after every byte before it.
            let (p, from) = (path.clone(), (q.mp3_from == Some(1) && q.from_ms > 0).then_some(q.from_ms));
            let (skip, start) = cratarr_core::run::spawn_blocking(move || {
                let skip = cratarr_media::analysis::after_id3(&p);
                (skip, from.and_then(|ms| cratarr_playing::stream::mp3_from(&p, skip, ms)))
            })
            .await
            .unwrap_or((0, None));
            let skip = start.map_or(skip, |(byte, ms)| {
                headers.insert("x-start-ms", HeaderValue::from(ms));
                byte
            });
            cratarr_core::run::spawn(async move {
                use tokio::io::{AsyncReadExt, AsyncSeekExt};
                let Ok(mut file) = tokio::fs::File::open(&path).await else { return };
                if skip > 0 && file.seek(std::io::SeekFrom::Start(skip)).await.is_err() {
                    return;
                }
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    match file.read(&mut buf).await {
                        Ok(0) => return,
                        Ok(n) => {
                            if tx.send(Ok(axum::body::Bytes::copy_from_slice(&buf[..n]))).await.is_err() {
                                return;
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(Err(e)).await;
                            return;
                        }
                    }
                }
            });
        }
    }
    (headers, axum::body::Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(rx))).into_response()
}

/// The form a lossless track is asked for in (`as`): as it is, or Opus, ALAC or MP3 (0.9.8: the page picks by what the
/// browser's media source takes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lossless {
    Original,
    Opus,
    Alac,
    Mp3,
}

impl Lossless {
    fn of(s: Option<&str>) -> Option<Self> {
        Some(match s {
            None | Some("original") => Self::Original,
            Some("opus") => Self::Opus,
            Some("alac") => Self::Alac,
            Some("mp3") => Self::Mp3,
            Some(_) => return None,
        })
    }

    /// Its part of a stream's address.
    fn query(self) -> &'static str {
        match self {
            Self::Original => "",
            Self::Opus => "&as=opus",
            Self::Alac => "&as=alac",
            Self::Mp3 => "&as=mp3",
        }
    }
}

/// The form `/api/stream` sends a track in from its start, for keeping whole (0.9.8): a lossless one in the form asked
/// for, FLAC as fragmented MP4, MP3 as it is (`None`), anything else as Opus.
async fn stream_form(path: &std::path::Path, kind: Option<cratarr_playing::stream::Kind>, wanted: Lossless) -> Option<cratarr_playing::opus_copies::Form> {
    use cratarr_playing::opus_copies::Form;
    use cratarr_playing::stream::Kind;
    let p = path.to_path_buf();
    let lossless = || async move { cratarr_core::run::spawn_blocking(move || cratarr_media::convert::Source::open(&p).ok().flatten().is_some()).await.unwrap_or(false) };
    let made = match wanted {
        Lossless::Original => None,
        Lossless::Opus => Some(Form::Opus { lossy_too: false }),
        Lossless::Alac => Some(Form::Alac),
        Lossless::Mp3 => Some(Form::Mp3),
    };
    if let Some(form) = made
        && lossless().await
    {
        return Some(form);
    }
    match kind {
        Some(Kind::Flac) => Some(Form::Flac),
        Some(Kind::Mp3) => None,
        None => Some(Form::Opus { lossy_too: true }),
    }
}

/// The stream kept whole (`?whole=1`): the kept form with its headers, length and ranges; an MP3 as its file.
async fn whole_stream(app: &App, path: std::path::PathBuf, kind: Option<cratarr_playing::stream::Kind>, duration_ms: Option<u64>, wanted: Lossless, headers: &HeaderMap) -> Response {
    let Some(form) = stream_form(&path, kind, wanted).await else {
        let mut r = cratarr_served::serve::files::serve_file(&path, headers, false).await;
        r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/mpeg"));
        if let Some(ms) = duration_ms {
            r.headers_mut().insert("x-duration-ms", HeaderValue::from(ms));
        }
        return r;
    };
    let Some(copies) = &app.opus_copies else {
        return refused(StatusCode::CONFLICT, "Cratarr keeps no copies without its data folder.");
    };
    match copies.serve_stream(path, form, headers).await {
        Some(r) => r,
        None => refused(StatusCode::CONFLICT, "Not ready yet."),
    }
}

/// A lossless track as ALAC in fragmented MP4, or as MP3 (`stream_forms`), made as it is sent from `from_ms`; `None`
/// when it is not lossless (it streams as it is). The headers place it, as the forms say.
async fn lossless_as(path: std::path::PathBuf, from_ms: u64, mp3: bool) -> Option<Response> {
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<axum::body::Bytes, std::io::Error>>(2);
    let (said, heard) = tokio::sync::oneshot::channel::<cratarr_playing::stream_forms::Head>();
    cratarr_core::run::spawn_blocking(move || {
        let failed = tx.clone();
        let out = ChannelWriter { tx, buf: Vec::with_capacity(ChannelWriter::PIECE) };
        let told = |h| {
            let _ = said.send(h);
        };
        let made = if mp3 { cratarr_playing::stream_forms::mp3(&path, from_ms, told, out) } else { cratarr_playing::stream_forms::alac_mp4(&path, from_ms, told, out) };
        if let Err(e) = made {
            // A closed body: the page stopped reading (a skip, a seek).
            let stopped = e.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == std::io::ErrorKind::BrokenPipe);
            if !stopped {
                tracing::warn!("{} stream of {}: {e:#}", if mp3 { "MP3" } else { "ALAC" }, path.display());
                let _ = failed.blocking_send(Err(std::io::Error::other(format!("{e:#}"))));
            }
        }
    });
    let head = heard.await.ok()?;
    let mut headers = HeaderMap::new();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    for (k, v) in head {
        if let (Ok(k), Ok(v)) = (header::HeaderName::from_bytes(k.as_bytes()), HeaderValue::from_str(&v)) {
            headers.insert(k, v);
        }
    }
    Some((headers, axum::body::Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(rx))).into_response())
}

/// Where Tape rewind starts, and how it sounds (`rewind::Shape`, the device's four controls; each left out as it is
/// out of the box): its length (ms), its cruising speed, each piece's length (ms), the share spinning up and braking take.
#[derive(Deserialize)]
struct RewindFrom {
    from_ms: u64,
    ms: Option<u64>,
    speed: Option<f64>,
    piece_ms: Option<u64>,
    ramp: Option<f64>,
    /// The copy to hear, as `/api/stream` takes it.
    #[serde(default)]
    from: Option<String>,
}

/// How long Tape rewind and a wind wait for a turn ([`cratarr_incoming::app::analysis_pass::wind_turn`]) before the player goes on
/// without them.
const REWIND_TURN: std::time::Duration = std::time::Duration::from_secs(2);

/// Tape rewind (0.9.9, `rewind`): the track heard backwards from `from_ms` to its start in exactly `ms`, as 16-bit WAV
/// made as it is sent. 404 for a track Cratarr does not keep the file of; 503 while another decode holds the turn: the
/// player then starts the track over without it.
async fn stream_rewind(ctx: Ctx, Path((source, id)): Path<(String, String)>, Query(q): Query<RewindFrom>) -> Response {
    let app = ctx.app.clone();
    // Each step timed from the request (0.9.11, the owner: a rewind took far longer than its clip; where it goes).
    let asked = std::time::Instant::now();
    let since = move || asked.elapsed().as_millis() as u64;
    let what = format!("{source}/{id}");
    if source == cratarr_store::bandcamp_ids::SOURCE {
        return refused(StatusCode::NOT_FOUND, cratarr_outside::bandcamp::NO_TAPE);
    }
    let (cat, mut who) = (app.library.catalogue(), ctx.listener());
    who.from = q.from.as_deref().and_then(|l| ctx.served.as_ref()?.folder_of_library(l));
    let found = cratarr_core::run::spawn_blocking(move || cratarr_playing::stream::locate(&cat, &who, &source, &id)).await.ok().flatten();
    let Some((path, _, duration_ms)) = found else {
        return refused(StatusCode::NOT_FOUND, "That track is not in the library.");
    };
    let located = since();
    let Some(turn) = cratarr_incoming::app::analysis_pass::wind_turn(REWIND_TURN).await else {
        tracing::warn!(target: "rewind", track = %what, located, waited = since() - located, "the wind's turn did not come: not rendered");
        return refused(StatusCode::SERVICE_UNAVAILABLE, "Other winds hold the turns.");
    };
    let turned = since();
    let from_ms = duration_ms.map_or(q.from_ms, |d| q.from_ms.min(d));
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Result<axum::body::Bytes, std::io::Error>>();
    let (said, heard) = tokio::sync::oneshot::channel();
    let what2 = what.clone();
    cratarr_core::run::spawn_blocking(move || {
        let _turn = turn;
        let _job = cratarr_core::memwatch::job(format!("tape rewind: {}", path.display()));
        let what = what2;
        let mut sound = match cratarr_media::analysis::Reading::open(&path) {
            Ok(s) => s,
            Err(e) => {
                let _ = said.send(Err(format!("{e:#}")));
                return;
            }
        };
        let d = cratarr_media::rewind::Shape::default();
        let shape = cratarr_media::rewind::Shape { ms: q.ms.unwrap_or(d.ms), speed: q.speed.unwrap_or(d.speed), piece_ms: q.piece_ms.unwrap_or(d.piece_ms), ramp: q.ramp.unwrap_or(d.ramp) };
        let rewind = cratarr_media::rewind::Rewind::new(sound.rate(), sound.channels(), from_ms, shape);
        let opened = since();
        let _ = said.send(Ok(rewind.bytes()));
        // The whole clip is a few MB at most: made as fast as it goes, the turn not held while the player reads.
        let (mut first, mut blocks) = (None, 0u32);
        let rendered = rewind.render(&mut sound, |b| {
            // The header goes first; the first block of sound after it.
            if blocks == 1 {
                first = Some(since());
            }
            blocks += 1;
            tx.send(Ok(b.into())).is_ok()
        });
        if let Err(e) = rendered {
            tracing::warn!("tape rewind of {}: {e:#}", path.display());
            let _ = tx.send(Err(std::io::Error::other(format!("{e:#}"))));
        }
        tracing::info!(target: "rewind", track = %what, from_ms, ms = shape.ms, speed = shape.speed, piece_ms = shape.piece_ms, ramp = shape.ramp,
            located, turn_wait = turned - located, opened, first_block = first, rendered = since(), blocks, "rendered (ms since the request)");
    });
    let bytes = match heard.await {
        Ok(Ok(n)) => n,
        Ok(Err(e)) => return refused(StatusCode::UNPROCESSABLE_ENTITY, e),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/wav"));
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(bytes));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    // When the player has taken the last of it (handed to the connection): how fast it reads.
    let mut taken = 0u64;
    let body = tokio_stream::StreamExt::map(tokio_stream::wrappers::UnboundedReceiverStream::new(rx), move |chunk| {
        if let Ok(b) = &chunk {
            taken += b.len() as u64;
            if taken == bytes {
                tracing::info!(target: "rewind", track = %what, bytes, taken_at = since(), "taken (ms since the request)");
            }
        }
        chunk
    });
    (headers, axum::body::Body::from_stream(body)).into_response()
}

/// A wind (decision 0074): from where, which way, how fast, how much quieter; to where (none: the edge); condensed to a
/// wall length with the player's envelope (all four of `fit_ms`, `attack_ms`, `release_ms`, `piece_ms`), else open-ended.
#[derive(Deserialize)]
struct WindAsk {
    from_ms: u64,
    dir: String,
    #[serde(default)]
    speed: Option<f64>,
    #[serde(default)]
    gain_db: Option<f64>,
    #[serde(default)]
    to_ms: Option<u64>,
    #[serde(default)]
    fit_ms: Option<u64>,
    #[serde(default)]
    attack_ms: Option<u64>,
    #[serde(default)]
    release_ms: Option<u64>,
    #[serde(default)]
    piece_ms: Option<u64>,
    #[serde(default, rename = "as")]
    as_: Option<String>,
    #[serde(default)]
    through: Option<String>,
    /// A hold that speeds up (0.9.12): its speed doubles every `accel_s` seconds of the stream, up to `max` (64 at most).
    #[serde(default)]
    accel_s: Option<f64>,
    #[serde(default)]
    max: Option<f64>,
    /// `1`: the wind's plan alone, as JSON, no sound (a page's player cannot read the stream's headers).
    #[serde(default)]
    map: Option<u8>,
    /// `1` with `fit_ms`: a flying wind to a point (`wind::Fit::fly`), its rate resting on the track's own speed.
    #[serde(default)]
    fly: Option<u8>,
    /// A hold's flight on past `max` to this (×), heard at `max` in pieces of `piece_ms` (0.9.14); `x-flight-max` says
    /// it was.
    #[serde(default)]
    flight_max: Option<f64>,
    /// A let-go's brake (0.9.14-3, `wind::Brake`): from `brake_v0` × to `brake_to` × over `brake_ms`, the stream from
    /// `brake_at_ms` into it, heard at most at `max` (pieces of `piece_ms` above), ending at its aim. Played at 1×.
    #[serde(default)]
    brake_v0: Option<f64>,
    #[serde(default)]
    brake_to: Option<f64>,
    #[serde(default)]
    brake_ms: Option<u64>,
    #[serde(default)]
    brake_at_ms: Option<u64>,
    /// The copy to hear, as `/api/stream` takes it.
    #[serde(default)]
    from: Option<String>,
}

/// The most tracks a hold winds on into past its own (0.9.14-2; 8 before: a hold back stopped at the start of the
/// eighth track before). Each is opened only as the wind reaches it.
const WIND_THROUGH: usize = 64;

/// What `GET /api/stream/{source}/{id}/wind?map=1` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is
/// generated): each moment's place in the queue's tracks as `[stream ms, track, track ms]`, the speed, the length, and the
/// flight's top where one was asked with sound (null otherwise).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct WindPlan {
    map: Vec<(u64, usize, u64)>,
    speed: f64,
    length_ms: u64,
    flight_max: Option<f64>,
}

/// Winding (decision 0074): the track from `from_ms` backwards or forwards at a constant speed, as 16-bit WAV made as
/// the player reads it (a hold lasts as long as it reads). Its headers place it: `x-wind-speed` (lower than asked where
/// a condensed wind got there sooner), `x-wind-dir`, and `x-wind-map`, knots `[[stream_ms, track, track_ms], …]`, linear
/// between, a cut two knots at one moment. 404 where it cannot be rendered (the player jumps), 503 while another decode
/// holds the turn, 400 for what is not there yet (another form than WAV, winding through the queue).
async fn stream_wind(ctx: Ctx, Path((source, id)): Path<(String, String)>, Query(q): Query<WindAsk>) -> Response {
    let app = ctx.app.clone();
    use cratarr_media::{wind::Ask, wind::Dir, wind::Fit, wind::Wind};
    let asked = std::time::Instant::now();
    let since = move || asked.elapsed().as_millis() as u64;
    let what = format!("{source}/{id}");
    let bad_request = |why: &str| refused(StatusCode::BAD_REQUEST, why);
    // Not rendered, as any track Cratarr keeps no file of: the player jumps.
    if source == cratarr_store::bandcamp_ids::SOURCE {
        return refused(StatusCode::NOT_FOUND, cratarr_outside::bandcamp::NO_TAPE);
    }
    if q.as_.as_deref().is_some_and(|f| f != "wav") {
        return bad_request("Only WAV winds yet.");
    }
    // Winding on through the queue (0074): the tracks in the way, nearest first (`source:id` or `source/id`), at most
    // [WIND_THROUGH]; a hold only, to this track's edge.
    let through: Vec<(String, String)> = q
        .through
        .as_deref()
        .unwrap_or_default()
        .split(',')
        .filter_map(|t| t.trim().split_once([':', '/']).map(|(s, i)| (s.to_string(), i.to_string())))
        .take(WIND_THROUGH)
        .collect();
    if !through.is_empty() && (q.fit_ms.is_some() || q.to_ms.is_some()) {
        return bad_request("Only a hold winds on through the queue.");
    }
    let dir = match q.dir.as_str() {
        "back" => Dir::Back,
        "forward" => Dir::Forward,
        _ => return bad_request("dir is back or forward."),
    };
    let fit = match (q.fit_ms, q.attack_ms, q.release_ms, q.piece_ms) {
        (Some(ms), attack, release, piece) => {
            Some(Fit { ms, attack_ms: attack.unwrap_or(0), release_ms: release.unwrap_or(0), piece_ms: piece.unwrap_or(350), fly: q.fly == Some(1) })
        }
        (None, ..) => None,
    };
    // Flying past what is heard (0.9.14, `flight_max`): heard at most at `max`, the flight on to `flight_max` in pieces.
    let flight = q.flight_max.filter(|f| f.is_finite());
    let accel = q.accel_s.filter(|p| p.is_finite() && *p > 0.0).map(|p| {
        let max = q.max.filter(|m| m.is_finite()).unwrap_or(64.0).clamp(1.0, 64.0);
        match flight.filter(|f| *f > max) {
            Some(f) => cratarr_media::wind::Accel { period_s: p.clamp(0.2, 30.0), max: f.min(1024.0), audio: Some((max, q.piece_ms.unwrap_or(350).clamp(50, 2_000))), brake: None },
            None => cratarr_media::wind::Accel { period_s: p.clamp(0.2, 30.0), max, audio: None, brake: None },
        }
    });
    // A let-go's brake (0.9.14-3): the plan's curve carried by the stream, heard at most at `max`.
    let brake = match (q.brake_v0.filter(|v| v.is_finite() && *v > 0.0), q.brake_ms.filter(|ms| *ms > 0)) {
        (Some(v0), Some(ms)) => {
            let to = q.brake_to.filter(|t| t.is_finite()).unwrap_or(0.0).clamp(0.0, v0);
            let heard = q.max.filter(|m| m.is_finite()).unwrap_or(16.0).clamp(1.0, 64.0);
            let secs = ms.min(10_000) as f64 / 1000.0;
            let at = (q.brake_at_ms.unwrap_or(0) as f64 / 1000.0).min(secs);
            Some(cratarr_media::wind::Accel {
                period_s: 1.0,
                max: v0.min(1024.0),
                audio: (v0 > heard).then(|| (heard, q.piece_ms.unwrap_or(350).clamp(50, 2_000))),
                brake: Some(cratarr_media::wind::Brake { v0: v0.min(1024.0), to, secs, at }),
            })
        }
        _ => None,
    };
    let accel = brake.or(accel);
    let ask = Ask { dir, from_ms: q.from_ms, to_ms: q.to_ms, speed: q.speed.unwrap_or(6.0), gain_db: q.gain_db.unwrap_or(cratarr_media::wind::GAIN_DB_START), fit, accel };
    // One listener for all of it: the track and those it runs on into.
    let (cat, mut who) = (app.library.catalogue(), ctx.listener());
    who.from = q.from.as_deref().and_then(|l| ctx.served.as_ref()?.folder_of_library(l));
    let listener = who.clone();
    let found = cratarr_core::run::spawn_blocking(move || cratarr_playing::stream::locate(&cat, &listener, &source, &id)).await.ok().flatten();
    let Some((path, _, duration_ms)) = found else {
        return refused(StatusCode::NOT_FOUND, "That track is not in the library.");
    };
    let located = since();
    // The tracks in the way Cratarr has the files of; the first it has not (a preview, another server's) ends the chain.
    // All in one hold of the catalogue, not three takes of its lock for each of up to 64 (0.10.2: the slow answers of
    // 2026-10-30); their lengths place the stream (`x-wind-map`), so they are known before its headers.
    let cat = app.library.catalogue();
    let joins: Vec<(std::path::PathBuf, Option<u64>)> = if through.is_empty() {
        Vec::new()
    } else {
        cratarr_core::run::spawn_blocking(move || cratarr_playing::stream::locate_through(&cat, &who, &through)).await.unwrap_or_default()
    };
    let joined = since();
    // The plan alone (0.9.13, `map=1`): where each moment of the stream stands in the queue's tracks, its speed and length;
    // read from the files' headers, nothing decoded.
    if q.map == Some(1) {
        let plan = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<WindPlan> {
            let first = cratarr_media::analysis::Reading::open(&path)?;
            // The tracks in the way planned at the stream's rate (their own does not change the plan, `Wind::at_rate`).
            let mut tracks = vec![(first.rate(), first.channels(), duration_ms)];
            tracks.extend(joins.iter().map(|(_, d)| (first.rate(), first.channels(), *d)));
            let winds = if tracks.len() > 1 { cratarr_media::wind::chain(&tracks, ask)? } else { vec![Wind::new(tracks[0].0, tracks[0].1, duration_ms, ask)?] };
            let length: f64 = winds.iter().map(Wind::ms).sum();
            Ok(WindPlan {
                map: cratarr_media::wind::chain_map(&winds),
                speed: winds[0].speed(),
                length_ms: length.round() as u64,
                flight_max: ask.accel.and_then(|a| a.audio.map(|_| a.max)),
            })
        })
        .await;
        return match plan {
            // A flight honoured says so here too (0.9.14): a page's player cannot read the stream's headers.
            Ok(Ok(v)) => {
                let mut r = Json(v).into_response();
                if let Some(f) = accel.filter(|a| a.audio.is_some() && a.brake.is_none()).map(|a| a.max)
                    && let Ok(h) = HeaderValue::from_str(&f.to_string())
                {
                    r.headers_mut().insert("x-flight-max", h);
                }
                r
            }
            Ok(Err(e)) => refused(StatusCode::BAD_REQUEST, format!("{e:#}")),
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        };
    }
    let Some(turn) = cratarr_incoming::app::analysis_pass::wind_turn(REWIND_TURN).await else {
        tracing::warn!(target: "rewind", track = %what, located, through = joins.len(), joined, waited = since() - joined, "wind: the wind's turn did not come");
        return refused(StatusCode::SERVICE_UNAVAILABLE, "Other winds hold the turns.");
    };
    // When its turn came, and when its first sound went (the app gives a wind 1.5 s to sound).
    let turned = since();
    // Paced by the player's reading: a hold may last minutes, and only a few blocks wait for it at a time.
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<axum::body::Bytes, std::io::Error>>(16);
    let (said, heard) = tokio::sync::oneshot::channel();
    let what2 = what.clone();
    cratarr_core::run::spawn_blocking(move || {
        let _turn = turn;
        let _job = cratarr_core::memwatch::job(format!("wind: {}", path.display()));
        let sound = match cratarr_media::analysis::Reading::open(&path) {
            Ok(s) => s,
            Err(e) => {
                let _ = said.send(Err((StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}"))));
                return;
            }
        };
        let opened = since();
        // The tracks it winds on into (0.9.14-2, up to [WIND_THROUGH]): planned at the stream's rate, each opened only as
        // the wind reaches it, at its own (`Wind::at_rate`); never all at once.
        let mut tracks = vec![(sound.rate(), sound.channels(), duration_ms)];
        tracks.extend(joins.iter().map(|(_, d)| (sound.rate(), sound.channels(), *d)));
        let mut own = Some(sound);
        let winds = if tracks.len() > 1 { cratarr_media::wind::chain(&tracks, ask) } else { Wind::new(tracks[0].0, tracks[0].1, duration_ms, ask).map(|w| vec![w]) };
        let winds = match winds {
            Ok(w) => w,
            Err(e) => {
                let _ = said.send(Err((StatusCode::BAD_REQUEST, format!("{e:#}"))));
                return;
            }
        };
        let map: Vec<serde_json::Value> = cratarr_media::wind::chain_map(&winds).into_iter().map(|(c, i, t)| json!([c, i, t])).collect();
        let data: u64 = winds.iter().map(Wind::data).sum();
        let (rate, channels) = winds[0].stream();
        let _ = said.send(Ok((44 + data, winds[0].speed(), serde_json::Value::Array(map).to_string())));
        // Its headers on their way, and what each step before them took (0.10.2: the slow answers of 2026-10-30: a
        // wind's slow start showed only as a slow "stream", and its own line only when it ended).
        tracing::info!(target: "rewind", track = %what2, through = joins.len(), locate = located, locate_through = joined - located, turn_wait = turned - joined,
            open = opened - turned, headers = since(), "wind: headers (ms; headers since the request)");
        let mut blocks = 0u32;
        let mut first: Option<u64> = None;
        let mut send = |b: Vec<u8>| {
            blocks += 1;
            if blocks == 2 {
                first = Some(since());
            }
            tx.blocking_send(Ok(b.into())).is_ok()
        };
        let rendered = (|| -> anyhow::Result<()> {
            if !send(cratarr_media::rewind::wav_header(rate, channels, data)) {
                return Ok(());
            }
            // One shaper for the whole stream: a rising hold sounds alike across the queue's joins.
            let mut shaper = cratarr_media::wind::Shaper::new(channels);
            for (i, w) in winds.iter().enumerate() {
                let (mut s, w) = match own.take() {
                    Some(s) => (s, None),
                    None => match cratarr_media::analysis::Reading::open(&joins[i - 1].0) {
                        Ok(s) => {
                            let r = s.rate();
                            (s, Some(w.at_rate(r)))
                        }
                        // One that will not open now: silence for its way, so the stream stays as long as its map says.
                        Err(e) => {
                            tracing::warn!("wind: {} not opened: {e:#}", joins[i - 1].0.display());
                            let mut left = w.data() as usize;
                            while left > 0 {
                                let n = left.min(64 * 1024);
                                if !send(vec![0; n]) {
                                    return Ok(());
                                }
                                left -= n;
                            }
                            continue;
                        }
                    },
                };
                if !w.as_ref().unwrap_or(&winds[i]).sound(&mut s, &mut shaper, &mut send)? {
                    break;
                }
            }
            Ok(())
        })();
        if let Err(e) = rendered {
            tracing::warn!("wind of {}: {e:#}", path.display());
            let _ = tx.blocking_send(Err(std::io::Error::other(format!("{e:#}"))));
        }
        tracing::info!(target: "rewind", track = %what2, from_ms = ask.from_ms, to_ms = ?ask.to_ms, dir = ?ask.dir, speed = ask.speed, fit = ?ask.fit,
            tracks = winds.len(), blocks, turned, first, ended = since(), "wind (ms since the request)");
    });
    let (bytes, speed, map) = match heard.await {
        Ok(Ok(h)) => h,
        Ok(Err((status, e))) => return refused(status, e),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/wav"));
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(bytes));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert("x-wind-dir", HeaderValue::from_static(if q.dir == "back" { "back" } else { "forward" }));
    if let Some(f) = accel.filter(|a| a.audio.is_some() && a.brake.is_none()).map(|a| a.max)
        && let Ok(v) = HeaderValue::from_str(&f.to_string())
    {
        headers.insert("x-flight-max", v);
    }
    if let Ok(v) = HeaderValue::from_str(&format!("{speed:.4}")) {
        headers.insert("x-wind-speed", v);
    }
    if let Ok(v) = HeaderValue::from_str(&map) {
        headers.insert("x-wind-map", v);
    }
    (headers, axum::body::Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(rx))).into_response()
}

/// A track as Opus in fragmented MP4, made as it is sent: a lossless one for a phone's stream, and with `lossy_too` one
/// the browser cannot take as it is. `None` when it makes none (a lossy file for a phone streams as it is). The headers
/// place it: 48 kHz, the encoder's delay (`x-pre-skip`) and the track's length.
async fn opus_stream(path: std::path::PathBuf, from_ms: u64, lossy_too: bool) -> Option<Response> {
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<axum::body::Bytes, std::io::Error>>(2);
    let (said, heard) = tokio::sync::oneshot::channel();
    cratarr_core::run::spawn_blocking(move || {
        let failed = tx.clone();
        let out = ChannelWriter { tx, buf: Vec::with_capacity(ChannelWriter::PIECE) };
        let told = |h| {
            let _ = said.send(h);
        };
        if let Err(e) = cratarr_playing::opus_copy::stream_mp4(&path, from_ms, lossy_too, told, out) {
            // A closed body: the page stopped reading (a skip, a seek).
            let stopped = e.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == std::io::ErrorKind::BrokenPipe);
            if !stopped {
                tracing::warn!("Opus stream of {}: {e:#}", path.display());
                let _ = failed.blocking_send(Err(std::io::Error::other(format!("{e:#}"))));
            }
        }
    });
    let head = heard.await.ok()?;
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/mp4; codecs=\"opus\""));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert("x-sample-rate", HeaderValue::from(48_000u32));
    headers.insert("x-pre-skip", HeaderValue::from(head.pre_skip));
    if let Some(total) = head.total {
        headers.insert("x-total-samples", HeaderValue::from(total));
    }
    Some((headers, axum::body::Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(rx))).into_response())
}

/// What a playlist can be linked to (decision 0014).
async fn sync_targets(State(app): State<Arc<App>>) -> Json<Vec<cratarr_base::app::sync::TargetChoice>> {
    Json(app.playlists.targets().await)
}

async fn transport(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Path(command): Path<String>,
    Query(f): Query<Follow>,
) -> Result<Json<super::common::PlayerCommandAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let command: cratarr_store::source::Transport = serde_json::from_value(json!(command))
        .map_err(|_| ToggleError::CannotPlay("unknown player command (previous, play-pause, next)".into()))?;
    Ok(Json(super::common::PlayerCommandAnswer { player: app.playing.transport(f.source.as_deref(), command, acting).await? }))
}

/// A track (`id`) or several (`ids`, a crate's: decision 0024) for the queue of the player that plays (decision 0019).
#[derive(Deserialize)]
struct QueueAdd {
    id: Option<String>,
    #[serde(default)]
    ids: Vec<String>,
    mode: QueueMode,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum QueueMode {
    Next,
    Last,
    Now,
}

async fn queue_add(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(f): Query<Follow>, Json(q): Json<QueueAdd>) -> Result<Json<super::common::PlayerCommandAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let how = match q.mode {
        QueueMode::Next => cratarr_store::source::PlayHow::Next,
        QueueMode::Last => cratarr_store::source::PlayHow::Last,
        QueueMode::Now => cratarr_store::source::PlayHow::Now,
    };
    let ids: Vec<String> = q.id.into_iter().chain(q.ids).collect();
    if ids.is_empty() {
        return Err(ApiError(ToggleError::Refused("No track to add.".into())));
    }
    Ok(Json(super::common::PlayerCommandAnswer { player: app.playing.queue_add(f.source.as_deref(), &ids, how, acting).await? }))
}

#[derive(Deserialize)]
struct QueueJump {
    id: String,
}

async fn queue_jump(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(f): Query<Follow>, Json(q): Json<QueueJump>) -> Result<Json<super::common::PlayerCommandAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(super::common::PlayerCommandAnswer { player: app.playing.queue_jump(f.source.as_deref(), &q.id, acting).await? }))
}

/// Plays a crate, a playlist, an album, an artist or tracks: the server picks at most 500 of them (app/play.rs), answers
/// with them, and queues them itself when asked (`on`).
async fn play_collection(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Query(f): Query<Follow>,
    Json(r): Json<cratarr_playing::app::play::Request>,
) -> Result<Json<cratarr_playing::app::play::Played>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(cratarr_playing::app::play::play(&app, f.source.as_deref(), r, acting).await?))
}

/// `ids`: the tracks (the local player's queue, on `source`); without, what the server's player plays and what comes next.
#[derive(Deserialize)]
struct QueuePlaylist {
    name: String,
    ids: Option<Vec<String>>,
    /// A track the queue plays twice stays twice (the page asked); else once.
    #[serde(default)]
    repeats: bool,
}

async fn queue_playlist(
    State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>,
    Query(f): Query<Follow>,
    Json(q): Json<QueuePlaylist>,
) -> Result<(StatusCode, Json<cratarr_playing::app::playing::FromQueue>), ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let made = app.playing.playlist_from_queue(f.source.as_deref(), &q.name, q.ids, q.repeats, acting).await?;
    Ok((StatusCode::CREATED, Json(made)))
}

#[derive(Deserialize)]
struct BandcampOf {
    url: String,
}

/// What `GET /api/preview/bandcamp` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct PreviewBandcampAnswer {
    album: String,
    artist: String,
    url: String,
    tracks: Vec<cratarr_base::app::playon_base::QueueTrack>,
}

/// A Bandcamp album to play as a preview (decision 0071): its tracks as players hold them (`QueueTrack`), each
/// streamed and its cover shown through Cratarr's own addresses.
async fn preview_bandcamp(ctx: Ctx, Query(q): Query<BandcampOf>) -> Result<Json<PreviewBandcampAnswer>, ApiError> {
    let a = cratarr_outside::bandcamp::Bandcamp::get().album(&q.url, cratarr_outside::app::outside::By::listed_page(&ctx.app.outside())).await.map_err(|e| ToggleError::Refused(bandcamp_failed(ctx.served.as_deref(), &e, &ctx.acting)))?;
    let tracks = a.queue_tracks();
    if tracks.is_empty() {
        return Err(ToggleError::Refused("None of its tracks can be heard on Bandcamp.".into()).into());
    }
    Ok(Json(PreviewBandcampAnswer { album: a.title, artist: a.artist, url: a.url, tracks }))
}

#[derive(Deserialize)]
struct BandcampArtistOf {
    name: String,
    #[serde(default)]
    mbid: Option<String>,
    /// Their own Bandcamp page where Discover found it (`artist_bandcamp`).
    #[serde(default)]
    page: Option<String>,
}

/// What `GET /api/preview/bandcamp/artist` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated):
/// the artist as asked, their own page where one was found (null otherwise), and their releases to hear, none where nothing was.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct PreviewBandcampArtistAnswer {
    artist: String,
    page: Option<String>,
    albums: Vec<PreviewBandcampArtistAlbum>,
}

/// One of an artist's releases on Bandcamp, as `/api/preview/bandcamp` gives its tracks; its year where Bandcamp says.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct PreviewBandcampArtistAlbum {
    album: String,
    url: String,
    year: Option<i32>,
    tracks: Vec<cratarr_base::app::playon_base::QueueTrack>,
}

/// An artist's releases on Bandcamp kept a while, by name: Bandcamp is asked once for them.
static BANDCAMP_ARTISTS: std::sync::Mutex<Option<std::collections::HashMap<String, (std::time::Instant, PreviewBandcampArtistAnswer)>>> = std::sync::Mutex::new(None);
/// How long they are kept.
const BANDCAMP_ARTIST_FOR: std::time::Duration = std::time::Duration::from_secs(6 * 3600);
/// The most of an artist's releases one Listen plays.
const BANDCAMP_ARTIST_RELEASES: usize = 10;

/// Everything an artist has on Bandcamp to play as previews (New to you's Listen, the owner 2026-10-27): their own
/// page, its releases newest first (at most 10), each as `/api/preview/bandcamp` gives it. None found: no albums.
async fn preview_bandcamp_artist(ctx: Ctx, Query(q): Query<BandcampArtistOf>) -> Result<Json<PreviewBandcampArtistAnswer>, ApiError> {
    let key = cratarr_rules::names::key(q.name.trim());
    {
        let kept = BANDCAMP_ARTISTS.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((at, v)) = kept.as_ref().and_then(|k| k.get(&key))
            && at.elapsed() < BANDCAMP_ARTIST_FOR
        {
            return Ok(Json(v.clone()));
        }
    }
    let (page, releases) = cratarr_records::app::discover::bandcamp_artist(q.name.trim(), q.mbid.as_deref(), q.page.as_deref(), cratarr_outside::app::outside::By::listed_page(&ctx.app.outside()))
        .await
        .map_err(|e| ToggleError::Refused(bandcamp_failed(ctx.served.as_deref(), &e, &ctx.acting)))?;
    let bc = cratarr_outside::bandcamp::Bandcamp::get();
    let mut albums = Vec::new();
    for r in releases.into_iter().take(BANDCAMP_ARTIST_RELEASES) {
        let Ok(a) = bc.album(&r.page, cratarr_outside::app::outside::By::listed_page(&ctx.app.outside())).await else { continue };
        let tracks = a.queue_tracks();
        if tracks.is_empty() {
            continue;
        }
        let year = a.released.as_deref().and_then(|d| d.get(..4)).and_then(|y| y.parse::<i32>().ok());
        albums.push(PreviewBandcampArtistAlbum { album: a.title, url: a.url, year, tracks });
    }
    let v = PreviewBandcampArtistAnswer { artist: q.name.trim().to_string(), page, albums };
    BANDCAMP_ARTISTS.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert_with(Default::default).insert(key, (std::time::Instant::now(), v.clone()));
    Ok(Json(v))
}

/// The local player hands its queue to the server's player (decision 0019 / 0022): these tracks, from `index`, starting
/// `position_secs` into that one.
#[derive(Deserialize)]
struct Handover {
    ids: Vec<String>,
    index: usize,
    position_secs: f64,
}

async fn handover(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Query(f): Query<Follow>, Json(h): Json<Handover>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let sources = app.library.connected_sources();
    let found = match f.source.as_deref() {
        Some(want) => sources.into_iter().find(|(s, _)| s == want),
        None => sources.into_iter().next(),
    };
    let Some((_, source)) = found else {
        return refused(StatusCode::NOT_FOUND, "No server is connected.");
    };
    let ids = h.ids.get(h.index..).unwrap_or_default();
    if ids.is_empty() {
        return refused(StatusCode::BAD_REQUEST, "Nothing to hand over.");
    }
    match source.play_from(ids, h.position_secs.max(0.0), acting).await {
        Ok(player) => Json(super::common::PlayerCommandAnswer { player }).into_response(),
        Err(e) => refused(StatusCode::CONFLICT, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
struct Shared {
    shared: bool,
}

/// What `PUT /api/players/{name}/shared` answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated).
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
struct PlayerSharedAnswer {
    shared: bool,
}

/// A device shared with everyone on this Cratarr, or not (0.9.8): its owner's, or an administrator's, to set.
async fn player_shared(State(app): State<Arc<App>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(name): Path<String>, Json(b): Json<Shared>) -> Result<Json<PlayerSharedAnswer>, ApiError> {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    Ok(Json(PlayerSharedAnswer { shared: app.play_on.set_shared(&name, b.shared, acting)? }))
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_preview_is_never_kept_offline_nor_copied() {
        let t = |source: &str| super::TrackRefOf { source: source.into(), id: "bc.x".into() };
        let refused = serde_json::to_value(super::never_offline(&t(cratarr_store::bandcamp_ids::SOURCE)).unwrap()).unwrap();
        assert_eq!((refused["offline"].as_bool(), refused["error"].as_str()), (Some(false), Some(cratarr_store::bandcamp_ids::NOT_KEPT)));
        assert!(super::never_offline(&t("cratarr")).is_none(), "a library track goes on to its file or copy");
    }

    /// A track's offline answer is today's body, kept with its file or not with why, tagged by `offline` (SCENARIOS-S3 T1).
    #[test]
    fn an_offline_answer_is_todays() {
        use serde_json::json;
        let t = super::TrackRefOf { source: "cratarr".into(), id: "tr-1".into() };
        let file = super::OfflineFile { url: "/api/file/cratarr/tr-1".into(), kind: "audio/flac".into(), form: super::OfflineForm::Original, ready: true, bytes: Some(5) };
        assert_eq!(
            serde_json::to_value(super::OfflineAnswer::kept(&t, file)).unwrap(),
            json!({ "source": "cratarr", "id": "tr-1", "offline": true, "file": { "url": "/api/file/cratarr/tr-1", "type": "audio/flac", "as": "original", "ready": true, "bytes": 5 } })
        );
        assert_eq!(
            serde_json::to_value(super::OfflineAnswer::not(&t, "That track is not in the library.")).unwrap(),
            json!({ "source": "cratarr", "id": "tr-1", "offline": false, "error": "That track is not in the library." })
        );
    }
}
