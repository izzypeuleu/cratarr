use cratarr_domain::ids::AccountId;
use std::sync::Arc;
use axum::Json;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;
use cratarr_app::app::App;
use cratarr_store::app::error::ToggleError;
use crate::ctx::{ChangeAt, Ctx};
use cratarr_store::serve::listener::Listener;
use cratarr_library::change_log::{ChangeKind, Op};

/// What went wrong behind an answer's words, where the words say less (`ApiError`'s Upstream): its line carries it.
#[derive(Clone)]
pub(crate) struct Cause(pub(crate) String);

/// The diagnostics log (decision 0045), off the async threads; refused while it is not open.
pub(crate) async fn with_log<T: Send + 'static>(f: impl FnOnce(&cratarr_core::diagnostics::Diagnostics) -> anyhow::Result<T> + Send + 'static) -> Result<T, ApiError> {
    let Some(d) = cratarr_core::diagnostics::get() else { return Err(ToggleError::Refused("The diagnostics log is not open.".into()).into()) };
    let done = cratarr_core::run::spawn_blocking(move || f(&d)).await.map_err(anyhow::Error::from).and_then(|r| r);
    done.map_err(|e| ToggleError::Upstream(e).into())
}

/// An id from outside is taken only as a short plain token: it goes into logs and headers.
pub(crate) fn plain_id(v: &str) -> bool {
    (1..=64).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// `?source=<id>`: follow that source; absent (or unknown): whichever started playing most recently.
#[derive(Deserialize)]
pub(crate) struct Follow {
    pub(crate) source: Option<String>,
}

/// `member`: the state wanted (idempotent); absent, the entry is flipped.
#[derive(Deserialize)]
pub(crate) struct Membership {
    pub(crate) source: Option<String>,
    pub(crate) member: Option<bool>,
}

pub(crate) use cratarr_served::serve::error_body::refused;

/// Whether `group` is one of the request's own players, or a group one of them plays in (decision 0051).
pub(crate) fn own_group(app: &App, group: &str, acting: &cratarr_core::serve::who::Acting) -> bool {
    app.play_on.list(acting).iter().any(|p| p.name == group || p.group.as_deref() == Some(group))
}

/// `on`: the state wanted, so a retried request changes nothing more.
#[derive(Deserialize)]
pub(crate) struct Favorite {
    pub(crate) source: Option<String>,
    pub(crate) on: bool,
}

/// A favourite's or a rating's write, the last change winning (0.12, decision 0087): the account's, the item as the
/// change log names it, and the change's time (`X-Cratarr-At`, else now). None without an account to keep it for:
/// then every write is made, as before.
pub(crate) struct LastWins {
    pub(crate) ud: Arc<cratarr_store::userdata::UserData>,
    pub(crate) account: String,
    pub(crate) kind: ChangeKind,
    pub(crate) item: String,
    pub(crate) at: i64,
}

impl LastWins {
    pub(crate) fn of(ctx: &Ctx, at: ChangeAt, kind: ChangeKind, item: String) -> Option<Self> {
        let account = ctx.account()?;
        Some(Self { ud: ctx.served.as_ref()?.userdata.clone(), account: account.to_string(), kind, item, at: at.or_now() })
    }

    /// Whether a later change was made already: this one is then not made. Not readable: made.
    pub(crate) fn older(&self) -> bool {
        self.ud.change_is_older(&AccountId::from_raw(self.account.clone()) /* I2: api next */, self.kind, &self.item, self.at).unwrap_or_else(|e| {
            tracing::warn!("{}: when it last changed not read: {e:#}", self.item);
            false
        })
    }

    /// Made: its time kept, and the change logged.
    pub(crate) fn made(&self, op: Op) {
        if let Err(e) = self.ud.mark_changed(&AccountId::from_raw(self.account.clone()) /* I2: api next */, self.kind, &self.item, op, self.at) {
            tracing::warn!("{}: its change not kept: {e:#}", self.item);
        }
    }
}

/// Whether `w`'s change is older than one made already (none: made).
pub(crate) fn is_older(w: &Option<LastWins>) -> bool {
    w.as_ref().is_some_and(LastWins::older)
}

/// A change's answer and whether it was made (decision 0087; SCENARIOS-S3 T1: one wrapper, from which its TypeScript is
/// generated, `{ applied?: boolean } & T`): `applied` only where the device sent its time, the answer's keys beside it.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub(crate) struct Applied<T> {
    #[serde(flatten)]
    #[cfg_attr(test, ts(flatten))]
    answer: T,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    applied: Option<bool>,
}

/// An answer saying whether the change was made (decision 0087): `applied`, where the device sent its time.
/// One fact as a request changes it (decision 0089): left as it is (its key absent), put back to what Cratarr finds (null),
/// or set (a value). Absent and null mean two things here, as the request's own meaning.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) enum Change<T> {
    #[default]
    Keep,
    Reset,
    Set(T),
}

impl<T: serde::de::DeserializeOwned + serde::Serialize> Change<T> {
    /// A fact as the store's check left it: none, reset; a value, set as its kind.
    pub(crate) fn of_kept(kept: Option<serde_json::Value>) -> serde_json::Result<Self> {
        kept.map_or(Ok(Change::Reset), |v| serde_json::from_value(v).map(Change::Set))
    }

    /// The fact as the store keeps it, by its name: none where kept as it is.
    pub(crate) fn fact(&self, field: &str) -> serde_json::Result<Option<(String, Option<serde_json::Value>)>> {
        Ok(match self {
            Change::Keep => None,
            Change::Reset => Some((field.to_string(), None)),
            Change::Set(v) => Some((field.to_string(), Some(serde_json::to_value(v)?))),
        })
    }
}

pub(crate) fn applied<T>(answer: T, at: ChangeAt, made: bool) -> Json<Applied<T>> {
    Json(Applied { answer, applied: at.sent().then_some(made) })
}

/// A track as Cratarr's library serves it to `who`: its gains and tempo from its analysis, else from its file's tags, of
/// the file that plays for them.
pub(crate) async fn served_song(app: &App, who: &Listener, source: &str, id: &str) -> Option<cratarr_store::serve::api::Song> {
    let (cat, who, source, id) = (app.library.catalogue(), who.clone(), source.to_string(), id.to_string());
    cratarr_core::run::spawn_blocking(move || who.song(&cat, &source, &id)).await.ok().flatten()
}

/// A track's ReplayGain as Cratarr's library serves it (its analysis, else its file's tags), of the file that plays for
/// `who`: what levels it, and what its Opus copy is written with.
pub(crate) async fn replay_gain_of(app: &App, who: &Listener, source: &str, id: &str) -> Option<cratarr_store::serve::api::ReplayGain> {
    served_song(app, who, source, id).await?.replay_gain
}

/// `?stored=1` (0.12, a track's menu and its snippet): only what the analysis kept, 404 where there is none, never a
/// decode now (a menu opened on each of many tracks must not queue a decode each on the server).
#[derive(Deserialize)]
pub(crate) struct Kept {
    #[serde(default, deserialize_with = "flag")]
    pub(crate) stored: bool,
}

/// `1`/`true` (or present and empty) as true; absent, `0`, `false` as false.
pub(crate) fn flag<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let s = <Option<String> as serde::Deserialize>::deserialize(d)?;
    Ok(s.is_some_and(|v| !matches!(v.as_str(), "0" | "false")))
}

/// "Download" (T-DC1b-26): every door that keeps music asks `decide()` first, whatever it keeps (offline listening, Export as files,
/// the device's sync); never playback's `/api/file` or `/api/stream`. Refused: a 403 in the right's one refusal, logged.
pub(crate) fn may_keep(ctx: &Ctx, acting: &cratarr_core::serve::who::Acting) -> Result<(), ApiError> {
    use cratarr_domain::can::{Decision, Why};
    let Some(serve) = ctx.served.as_deref() else { return Ok(()) };
    let v = cratarr_base::app::requests_base::viewer(serve, acting);
    match cratarr_domain::can::subjects::keeps(&v) {
        Decision::Allow | Decision::AskFirst(_) => Ok(()),
        Decision::Deny(why) => {
            tracing::info!(target: "rights", account = %v.account, words = why.words(), "keeping music refused");
            Err(match why {
                Why::Right(words) => ToggleError::Forbidden(words.into()),
                Why::State(words) => ToggleError::Refused(words.into()),
                Why::Hidden => ToggleError::NotFound(why.words().into()),
            }
            .into())
        }
    }
}

/// The pictures of these artists here, by id (`ar-<n>`), each as `artist_picture` gives it: a list's rows (PIC.2).
pub(crate) async fn artist_pictures(app: &App, ids: Vec<String>) -> std::collections::HashMap<String, cratarr_domain::artist::Picture> {
    let Some(store) = app.artists.clone() else { return ids.into_iter().map(|id| (id, cratarr_domain::artist::Picture::stand_in())).collect() };
    cratarr_core::run::spawn_blocking(move || store.pictures(&ids)).await.unwrap_or_default()
}

/// `application/x-www-form-urlencoded` value: `+` is a space, `%XX` a byte (UTF-8 as a whole).
pub(crate) fn form_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(x) => {
                        out.push(x);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn without_of(query: Option<&str>) -> Vec<String> {
    keys_of(query, "without")
}

/// The values of a repeated query key (`without`, a crate's own rows' `off`), each decoded, none empty.
pub(crate) fn keys_of(query: Option<&str>, key: &str) -> Vec<String> {
    let pairs = query.unwrap_or("").split('&').filter_map(|p| p.split_once('='));
    pairs.filter(|(k, _)| form_decode(k) == key).map(|(_, v)| form_decode(v)).filter(|v| !v.is_empty()).collect()
}

/// The switches on a list of no library with a Filter sheet (Discover, Spotify, the Crates page: LK4's doors), as `switch` (repeated,
/// as `without`), of its kind: a key it has not refused in words.
pub(crate) fn switches_of(query: Option<&str>, kind: &str) -> Result<Vec<String>, ApiError> {
    let pairs = query.unwrap_or("").split('&').filter_map(|p| p.split_once('='));
    let on = pairs.filter(|(k, _)| form_decode(k) == "switch").map(|(_, v)| form_decode(v)).filter(|v| !v.is_empty()).collect();
    Ok(cratarr_app::app::filter::door_switches(kind, on)?)
}

/// An artist, by their name as the page shows it.
#[derive(Deserialize)]
pub(crate) struct ArtistNamed {
    #[serde(default)]
    pub(crate) name: Option<String>,
}

/// The `Idempotency-Key` a command came with: its Change keeps it, so a resend finds it (`idempotent::once` makes the request once).
pub(crate) fn idempotency_key(headers: &HeaderMap) -> Option<&str> {
    headers.get("idempotency-key").and_then(|v| v.to_str().ok()).map(str::trim).filter(|k| !k.is_empty())
}

/// The gains written into a track's Opus copy (its name says them: the same gains, the same copy).
pub(crate) fn copy_gains(g: Option<&cratarr_store::serve::api::ReplayGain>) -> (Option<f64>, Option<f64>) {
    g.map_or((None, None), |g| (g.track_gain, g.album_gain))
}

/// A blocking writer into a response body, a piece at a time; it fails once the receiver has gone (the download was
/// stopped), so the copy stops too.
pub(crate) struct ChannelWriter {
    pub(crate) tx: tokio::sync::mpsc::Sender<Result<axum::body::Bytes, std::io::Error>>,
    pub(crate) buf: Vec<u8>,
}

impl ChannelWriter {
    pub(crate) const PIECE: usize = 64 * 1024;

    pub(crate) fn send(&mut self) -> std::io::Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        let piece = std::mem::replace(&mut self.buf, Vec::with_capacity(Self::PIECE));
        self.tx.blocking_send(Ok(piece.into())).map_err(|_| std::io::Error::from(std::io::ErrorKind::BrokenPipe))
    }
}

impl std::io::Write for ChannelWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(data);
        if self.buf.len() >= Self::PIECE {
            self.send()?;
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.send()
    }
}

/// Which copy of a record an action is on: a library's id. It holds `/`, so it goes in the query or the body, never the
/// path. With a record of several copies it must be said.
#[derive(Deserialize, Default)]
pub(crate) struct NamedCopy {
    #[serde(default)]
    pub(crate) from: Option<String>,
}

pub struct ApiError(pub(crate) ToggleError);

impl From<ToggleError> for ApiError {
    fn from(e: ToggleError) -> Self {
        Self(e)
    }
}

/// What an album wanted answers, from Want (`POST /api/requests/want`) or Discover (`POST /api/discover/want`) (SCENARIOS-S3
/// T1: a named answer, from which its TypeScript is generated): the request as its asker sees it, and the read it began, where one.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub(crate) struct WantAlbumAnswer {
    pub(crate) request: cratarr_base::app::requests_base::View,
    pub(crate) task: Option<cratarr_runner::Task>,
}

/// What a player command answers (SCENARIOS-S3 T1: a named answer, from which its TypeScript is generated): the player it went
/// to. `POST /api/player/{command}`, the handover, the queue's add and jump, and an album played.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub(crate) struct PlayerCommandAnswer {
    pub(crate) player: String,
}

/// The tag `true` of an answer told apart by a bool (SCENARIOS-S3 T1: serde names a tag by a string only): a track kept
/// offline, an artist known. Its TypeScript is the literal, given where it is used (`ts(type = "true")`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TrueTag;

/// The tag `false` of an answer told apart by a bool (`TrueTag`'s other half).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FalseTag;

impl serde::Serialize for TrueTag {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bool(true)
    }
}

impl serde::Serialize for FalseTag {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bool(false)
    }
}

/// A name no artist here has (ENT.2; 404): `known` false and why, the artist lookup's and an artist's missing records' alike.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub(crate) struct ArtistUnknown {
    #[cfg_attr(test, ts(type = "false"))]
    known: FalseTag,
    #[cfg_attr(test, ts(as = "String"))]
    error: &'static str,
}

impl ArtistUnknown {
    pub(crate) fn said() -> Self {
        ArtistUnknown { known: FalseTag, error: cratarr_domain::artist::said::UNKNOWN }
    }
}

/// Long work begun: the task the page follows (`app::tasks`).
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub(crate) struct Started {
    pub(crate) task: cratarr_runner::Task,
}

/// What a route that begins long work answers.
pub(crate) type StartedAnswer = Result<(StatusCode, Json<Started>), ApiError>;

/// Long work begun as a task: 202 with the task, which the page follows (`app::tasks`).
pub(crate) fn started(task: Result<cratarr_runner::Task, String>) -> StartedAnswer {
    let task = task.map_err(ToggleError::Refused)?;
    Ok((StatusCode::ACCEPTED, Json(Started { task })))
}

/// Every open request's mark (0.9.5), for lists of albums not in the library; none when they cannot be read (the list
/// is shown without them).
pub(crate) async fn request_marks(app: &App, serve: &cratarr_served::serve::Serve) -> Option<Arc<cratarr_base::app::requests_base::Marks>> {
    cratarr_requests::app::requests::marks(app, serve).await.inspect_err(|e| tracing::debug!("the requests' marks not read: {e:#}")).ok()
}

pub(crate) fn discoverer(ctx: &Ctx) -> Result<(Arc<cratarr_served::serve::Serve>, AccountId), ApiError> {
    let serve = ctx.serve()?;
    let account = ctx.account().ok_or_else(|| ToggleError::Refused("Sign in first: Discover is an account's own.".into()))?;
    Ok((serve, account))
}

/// A Want refused: a right as `decide()` said it (a 403, CN2), anything else as it is (a 409).
pub(crate) fn refused_as_said(e: anyhow::Error) -> ToggleError {
    match e.downcast::<ToggleError>() {
        Ok(said) => said,
        Err(e) => ToggleError::Refused(format!("{e:#}")),
    }
}

/// A Want is an open of its record (SCENARIOS-LOOKUPS LK.P3, RV12): a record not had has its read begun as its job, which reads its
/// pages by their links (Bandcamp's at most once a day, 0109), followed by the account. Its task, where one runs or ran its hour.
pub(crate) async fn want_read(serve: &Arc<cratarr_served::serve::Serve>, account: &str, record: Option<i64>) -> Option<cratarr_runner::jobs::Task> {
    let record = record?;
    let cat = serve.catalogue().clone();
    let had = cratarr_core::run::spawn_blocking(move || cat.record(record)).await.ok().and_then(Result::ok).flatten().is_none_or(|r| r.had);
    if had {
        return None;
    }
    let _ = cratarr_records::app::references::begin_read(serve.clone(), record, cratarr_outside::app::outside::By::listed_page(&serve.outside())).await;
    cratarr_runner::runner().follow(cratarr_records::app::references::READ_KIND, &cratarr_library::ids::record(record), account)
}

/// What a Bandcamp read that failed says to the asker (O1): an administrator its cause; anyone else a plain word, never an address or a
/// connection's details (they told which addresses at home answer).
pub(crate) fn bandcamp_failed(served: Option<&cratarr_served::serve::Serve>, e: &anyhow::Error, acting: &cratarr_core::serve::who::Acting) -> String {
    if cratarr_served::serve::access::administering(served, acting) {
        format!("{e:#}")
    } else if cratarr_outside::bandcamp::not_read(e) {
        e.to_string()
    } else {
        "Bandcamp could not be read".into()
    }
}

/// The most of a preview's stream read before it is sent when it starts at a moment, to find its first whole frame
/// there (a frame is 417 or 418 bytes at 128 kb/s).
const PREVIEW_HEAD: usize = 4096;

/// A preview's track relayed from Bandcamp as it is sent (nothing kept): its MP3 as it is, whatever form a player asks
/// for, with its length from its album's page (`x-duration-ms`).
/// - From its start: its status, length and ranges as Bandcamp gives them (`range`, the player's own, passed on), so a
///   player can seek in it.
/// - From a moment (`from_ms`, the page's stream): from the place in the file it is at (128 kb/s throughout), at the
///   first whole frame there, its time said as a library MP3's is (`x-start-ms`), with no length of its own.
pub(crate) async fn bandcamp_relay(served: Option<&cratarr_served::serve::Serve>, id: &str, range: Option<&str>, from_ms: u64, acting: &cratarr_core::serve::who::Acting) -> Response {
    let Some((url, n)) = cratarr_store::bandcamp_ids::read_id(id).filter(|(_, n)| *n > 0) else {
        return refused(StatusCode::NOT_FOUND, "No such preview.");
    };
    let at = (from_ms > 0).then(|| format!("bytes={}-", from_ms * cratarr_outside::bandcamp::BYTES_PER_SEC / 1000));
    let (mut resp, duration) = match cratarr_outside::bandcamp::Bandcamp::get().stream(&url, n, at.as_deref().or(range), cratarr_outside::app::outside::By::listed_page(&served.map_or_else(cratarr_outside::app::outside::Outside::new, |s| s.outside()))).await {
        Ok(r) => r,
        Err(e) => return refused(StatusCode::BAD_GATEWAY, bandcamp_failed(served, &e, acting)),
    };
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/mpeg"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some(d) = duration {
        headers.insert("x-duration-ms", HeaderValue::from((d * 1000.0) as u64));
    }
    // A moment asked and Bandcamp sent from there: from its first whole frame. Else as Bandcamp sent it (from its start
    // where it took no range: the player places it as a whole track).
    let moved = at.is_some() && resp.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    let (mut head, mut ended) = (Vec::new(), false);
    let mut status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::OK);
    if moved {
        while head.len() < PREVIEW_HEAD && !ended {
            match resp.chunk().await {
                Ok(Some(b)) => head.extend_from_slice(&b),
                Ok(None) => ended = true,
                Err(_) => return refused(StatusCode::BAD_GATEWAY, "Bandcamp stopped sending it."),
            }
        }
        let skip = cratarr_playing::stream::first_frame(&head).unwrap_or(0);
        head = head.split_off(skip);
        headers.insert("x-start-ms", HeaderValue::from(from_ms + skip as u64 * 1000 / cratarr_outside::bandcamp::BYTES_PER_SEC));
        status = StatusCode::OK;
    } else {
        for h in [header::CONTENT_LENGTH, header::CONTENT_RANGE, header::ACCEPT_RANGES] {
            if let Some(v) = resp.headers().get(&h) {
                headers.insert(h, v.clone());
            }
        }
    }
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<axum::body::Bytes, std::io::Error>>(4);
    cratarr_core::run::spawn(async move {
        if !head.is_empty() && tx.send(Ok(axum::body::Bytes::from(head))).await.is_err() {
            return;
        }
        if ended {
            return;
        }
        loop {
            match resp.chunk().await {
                Ok(Some(b)) => {
                    if tx.send(Ok(b)).await.is_err() {
                        return;
                    }
                }
                Ok(None) => return,
                Err(e) => {
                    let _ = tx.send(Err(std::io::Error::other(e))).await;
                    return;
                }
            }
        }
    });
    (status, headers, axum::body::Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(rx))).into_response()
}

#[derive(Deserialize)]
pub(crate) struct SwitchedOn {
    pub(crate) on: bool,
}

/// The asking account's taste and what it avoids (Insights › Listening › Profile).
#[derive(serde::Deserialize)]
pub(crate) struct TasteQuery {
    pub(crate) source: Option<String>,
    /// The libraries switched off (`source/library`, comma-separated): Insights' switches.
    pub(crate) without: Option<String>,
    /// Insights' period (week, month, year, all; absent: all): the plays and skips within it.
    pub(crate) period: Option<cratarr_base::app::history::Period>,
}

/// A typed search's page (LK.D8): at most 50 rows, from at most 500 on.
pub(crate) fn search_page(limit: Option<usize>, offset: Option<usize>) -> (usize, usize) {
    (limit.unwrap_or(20).clamp(1, 50), offset.unwrap_or(0).min(500))
}

/// A typed search's GET (LK.D8): the answer its job kept for these words, sources, kinds and page, as `searched_answer` reads it; 404
/// where none is kept (its POST begins the job). Asks nothing.
pub(crate) async fn kept_search_answer(ctx: &Ctx, q: &str, sources: &[String], kinds: &[String], limit: usize, offset: usize) -> Result<Response, ApiError> {
    let serve = ctx.serve()?;
    let kept = cratarr_domain::lookups::search_key(q, sources, kinds, limit, offset).and_then(|key| cratarr_records::app::beyond::kept_search(&key, cratarr_store::app::moment::now_secs()));
    Ok(match kept {
        Some(found) => Json(searched_answer(&ctx.app, &serve, &found, kinds).await).into_response(),
        None => refused(StatusCode::NOT_FOUND, "Not searched for yet."),
    })
}

/// A typed search's answer (C57's Beyond): what its job found (`beyond::Searched`) with what is here by reference and the requests'
/// marks read now (A1.3: where what is here cannot be read, nothing is marked, nothing said not had), the kinds asked for alone.
pub(crate) async fn searched_answer(app: &Arc<App>, serve: &Arc<cratarr_served::serve::Serve>, found: &cratarr_records::app::beyond::Searched, kinds: &[String]) -> cratarr_records::app::beyond::BeyondFound {
    let (cat, a, d, p) = (app.library.catalogue(), found.albums.clone(), found.masters.clone(), found.artists.clone());
    let known = cratarr_core::run::spawn_blocking(move || cratarr_records::app::beyond::known(&cat, &a, &d, &p)).await.map_err(anyhow::Error::from).and_then(|k| k);
    if let Err(e) = &known {
        tracing::info!("beyond: what is here not read: {e:#}");
    }
    let marks = request_marks(app, serve).await;
    let mut out = found.answer(known.ok().as_ref(), marks.as_deref());
    let asked = |kind: &str| kinds.is_empty() || kinds.iter().any(|k| k == kind);
    if !asked("albums") {
        out.albums.clear();
    }
    if !asked("artists") {
        out.artists.clear();
    }
    out
}

/// How many similar lists a list shows at its foot.
pub(crate) const SIMILAR_LISTS: usize = 12;

/// A list or an album like the one asked for (the one similarity), and how alike, 0..1: a similar list's answer is these,
/// the closest first.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub(crate) struct Alike {
    pub(crate) id: String,
    pub(crate) alike: f64,
}

impl Alike {
    pub(crate) fn all(found: Vec<(String, f64)>) -> Vec<Self> {
        found.into_iter().map(|(id, alike)| Self { id, alike }).collect()
    }
}

/// Change cover (0.9.5): only for Cratarr's own library's albums, whose files Cratarr holds.
pub(crate) fn own_album(source: &str) -> Result<(), ApiError> {
    if source != cratarr_base::source::cratarr::KIND.id {
        return Err(ToggleError::Refused("Covers are changed for Cratarr's own library's albums.".into()).into());
    }
    Ok(())
}

pub(crate) fn words_refused(e: anyhow::Error) -> ApiError {
    ToggleError::Refused(format!("{e:#}")).into()
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        // Being prepared (SCENARIOS-S3.1): no error, an answer that says so; the page keeps its loader and asks again (lib/api).
        // The crate facts being prepared, however the error came (SCENARIOS-S3 ruling 5: `FactsPreparing`): the same answer.
        let facts_preparing = match &self.0 {
            ToggleError::Upstream(e) => e.chain().any(|c| c.is::<cratarr_store::catalogue::FactsPreparing>()) || format!("{e:#}").contains(cratarr_store::catalogue::FactsPreparing::WORDS),
            _ => false,
        };
        if facts_preparing || matches!(self.0, ToggleError::Preparing) {
            return (StatusCode::OK, Json(json!({ "preparing": true }))).into_response();
        }
        let status = match self.0 {
            ToggleError::NothingPlaying
            | ToggleError::NotInLibrary
            | ToggleError::NotOffered
            | ToggleError::NothingToUndo
            | ToggleError::Exists => StatusCode::CONFLICT,
            ToggleError::BadName | ToggleError::BadSettings(_) => StatusCode::BAD_REQUEST,
            ToggleError::Unanswerable(_) => StatusCode::UNPROCESSABLE_ENTITY,
            ToggleError::SettingsReadOnly | ToggleError::CannotPlay(_) | ToggleError::Refused(_) | ToggleError::NoMusicFolder | ToggleError::NameTaken(_) => {
                StatusCode::CONFLICT
            }
            ToggleError::UnknownPlaylist | ToggleError::NotFound(_) => StatusCode::NOT_FOUND,
            ToggleError::Gone(_) => StatusCode::GONE,
            ToggleError::Forbidden(_) | ToggleError::Fenced => StatusCode::FORBIDDEN,
            ToggleError::Upstream(_) => StatusCode::BAD_GATEWAY,
            ToggleError::Preparing => StatusCode::OK,
            ToggleError::Superseded => StatusCode::CONFLICT,
        };
        // Its cause rides on the answer: the request layer's one line carries it (SCENARIOS-LOG LOG.1), none of its own here.
        let cause = matches!(self.0, ToggleError::Upstream(_)).then(|| Cause(format!("{:#}", self.0)));
        let body = cratarr_served::serve::error_body::ErrorBody {
            // The device takes another name (decision 0051).
            taken: matches!(self.0, ToggleError::NameTaken(_)),
            // Another user's shared device, away from home: the page says so as it says any refusal.
            fenced: matches!(self.0, ToggleError::Fenced),
            // A newer filter from the same place took its place (FB1): the page reads it by this, and drops it quietly.
            superseded: matches!(self.0, ToggleError::Superseded),
            ..cratarr_served::serve::error_body::ErrorBody::new(cratarr_store::app::error::plain(self.0.to_string()))
        };
        let mut r = (status, Json(body)).into_response();
        if let Some(c) = cause {
            r.extensions_mut().insert(c);
        }
        r
    }
}

#[cfg(test)]
mod t1_tests {
    use super::*;
    use cratarr_base::app::describe::{DescribeAnswer, Described};
    use cratarr_listening::app::plays::PlaysAnswer;
    use cratarr_store::serve::api::{GainView, ReplayGain};
    use serde_json::to_value;

    /// `name`'s type as ts-rs writes it, afresh.
    fn written<T: ts_rs::TS + 'static>(name: &str) -> String {
        let out = std::env::temp_dir().join(format!("cratarr-t1-{name}-{}", std::process::id()));
        T::export_all(&ts_rs::Config::from_env().with_out_dir(&out)).unwrap();
        let text = std::fs::read_to_string(out.join(format!("{name}.ts"))).unwrap();
        std::fs::remove_dir_all(&out).ok();
        text
    }

    /// TYPED-CONTRACT-T1 ranks 5-7 (D9, D10): a track's gains, the tracks described and the plays counted, each as its type,
    /// are the `json!` they were, value for value; their generated types say what is always there.
    #[test]
    fn the_track_answers_are_their_json_as_types() {
        use cratarr_rules::level::turned_down;
        let some = ReplayGain { track_gain: Some(-7.5), track_peak: Some(0.98), album_gain: None, album_peak: None };
        let all = ReplayGain { track_gain: Some(-3.0), track_peak: Some(1.0), album_gain: Some(-6.5), album_peak: Some(0.99) };
        for gain in [None, Some(ReplayGain::default()), Some(some), Some(all)] {
            let mut was = gain.as_ref().map_or(json!({}), |g| to_value(g).unwrap());
            was["trackDown"] = json!(gain.as_ref().and_then(|g| turned_down(g.track_gain, g.track_peak)));
            was["albumDown"] = json!(gain.as_ref().and_then(|g| turned_down(g.album_gain.or(g.track_gain), g.album_peak.or(g.track_peak))));
            assert_eq!(to_value(GainView::of(gain.as_ref())).unwrap(), was, "{gain:?}");
        }
        let view = written::<GainView>("GainView");
        assert!(view.contains("trackDown: number | null,") && view.contains("albumDown: number | null,") && view.contains("ReplayGain"), "{view}");
        assert!(written::<ReplayGain>("ReplayGain").contains("trackGain?: number,"));

        let track = Described {
            source: "cratarr".into(),
            id: "tr-1".into(),
            name: "One".into(),
            artist: Some("Ann".into()),
            album_id: Some("al-1".into()),
            album_type: Some("album".into()),
            album_secondary: vec!["live".into()],
            duration_secs: Some(201.5),
            addable: true,
            favorite: None,
            found: true,
            path: Some("/music/one.flac".into()),
            ..Default::default()
        };
        let bare = Described { source: "bandcamp".into(), id: "b-2".into(), ..Default::default() };
        let tracks = vec![track, bare];
        assert_eq!(to_value(DescribeAnswer { tracks: tracks.clone() }).unwrap(), json!({ "tracks": tracks }));
        assert!(written::<DescribeAnswer>("DescribeAnswer").contains("tracks: Array<Described>,"));
        let described = written::<Described>("Described");
        assert!(described.contains("album_type?: string,") && described.contains("favorite: boolean | null,") && !described.contains("path"), "{described}");

        let done = vec!["e-1".to_string(), "e-2".to_string()];
        assert_eq!(to_value(PlaysAnswer { done: done.clone() }).unwrap(), json!({ "done": done }));
        assert!(written::<PlaysAnswer>("PlaysAnswer").contains("done: Array<string>,"));
    }

    /// TYPED-CONTRACT-T1 ranks 8-9 (D2, D3): a crate saved and an Undo's answer, its two shapes and its one refusal, each as
    /// its type, are the `json!` they were, value for value; their generated types say what is always there.
    #[test]
    fn the_writes_answers_are_their_json_as_types() {
        use cratarr_base::app::commands::{RefusedOne, UndoAnswer, UndoRefused, UndoReply, UndoneOne};
        use cratarr_crates::app::crates::CrateSaved;
        for undo in [Some("c-12".to_string()), None] {
            let saved = CrateSaved { id: "cr-1".into(), undo: undo.clone(), rev: 31 };
            assert_eq!(to_value(&saved).unwrap(), json!({ "id": "cr-1", "undo": undo, "rev": 31 }), "a crate saved");
        }
        assert!(written::<CrateSaved>("CrateSaved").contains("undo: string | null, rev: number,"));

        let (redo, restored) = (vec!["c-7".to_string()], vec!["An album".to_string()]);
        let theirs = UndoReply { redo: redo.clone(), restored: restored.clone(), undone: None, refused: None, rev: None };
        assert_eq!(to_value(&theirs).unwrap(), json!({ "redo": redo, "restored": restored }), "the kinds not on the path");
        let a = UndoAnswer {
            undone: vec![UndoneOne { token: "j1".into(), name: "A crate".into(), redo: Some("j2".into()) }],
            refused: vec![RefusedOne { token: "j3".into(), part: None, status: 409, error: "Changed since.".into(), why: Some("changed".into()) }],
            rev: 44,
        };
        let path = UndoReply { redo: redo.clone(), restored: restored.clone(), undone: Some(a.undone.clone()), refused: Some(a.refused.clone()), rev: Some(a.rev) };
        assert_eq!(
            to_value(&path).unwrap(),
            json!({ "undone": a.undone, "refused": a.refused, "rev": a.rev, "redo": redo, "restored": restored }),
            "the path's"
        );
        let reply = written::<UndoReply>("UndoReply");
        assert!(reply.contains("redo: Array<string>,") && reply.contains("undone?: Array<UndoneOne>,") && reply.contains("rev?: number,"), "{reply}");

        // One token refused: `{error, why?}`, as it was built.
        for why in [Some("changed".to_string()), None] {
            let mut was = json!({ "error": "Changed since." });
            if let Some(why) = &why {
                was["why"] = why.clone().into();
            }
            assert_eq!(to_value(UndoRefused { error: "Changed since.".into(), why }).unwrap(), was, "a refusal");
        }
        assert!(written::<UndoRefused>("UndoRefused").contains("why?: string,"));
    }

    /// `T`'s types, written afresh by ts-rs, are the ones kept in `web/src/lib/generated`, byte for byte (TY2's way): a stale or
    /// missing one fails.
    fn kept_as_written<T: ts_rs::TS + 'static>(scratch: &str) {
        let out = std::env::temp_dir().join(format!("cratarr-t1-kept-{scratch}-{}", std::process::id()));
        T::export_all(&ts_rs::Config::from_env().with_out_dir(&out)).unwrap();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../web/src/lib/generated");
        for entry in std::fs::read_dir(&out).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let fresh = std::fs::read_to_string(&path).unwrap();
            let kept = std::fs::read_to_string(dir.join(&name)).unwrap_or_default().replace('\r', "");
            assert_eq!(kept, fresh, "web/src/lib/generated/{name} is not the server's type: write it again");
        }
        std::fs::remove_dir_all(&out).ok();
    }

    /// TYPED-CONTRACT-T1 ranks 12, 13, 16, 17 (D6): health and the preferences, each as its type, are the `json!` they were, value
    /// for value; and those, an exclusion's answer (`Answer<Outed>`) and the excluded artists have their types kept.
    #[test]
    fn the_settings_answers_are_their_json_as_types() {
        use cratarr_served::serve::Health;
        use cratarr_store::userdata::preferences::{Preference, PreferencesView};
        for (instance, web) in [(Some("i-1".to_string()), Some(json!({ "version": "0.19.0", "built": 1_760_000_000 }))), (None, None)] {
            let health = Health { status: "ok", instance: instance.clone(), web: web.clone(), short_of_space: true, facts: false };
            assert_eq!(
                to_value(&health).unwrap(),
                json!({ "status": "ok", "instance": instance, "web": web, "short_of_space": true, "facts": false }),
                "health"
            );
        }
        let values = std::collections::BTreeMap::from([("theme".to_string(), Preference { value: json!({ "dark": true }), changed: 1_760_000_000_000 })]);
        assert_eq!(to_value(PreferencesView { values: values.clone() }).unwrap(), json!({ "values": values }), "the preferences");

        kept_as_written::<Health>("health");
        kept_as_written::<PreferencesView>("preferences");
        kept_as_written::<cratarr_base::app::commands::Answer<cratarr_crates::app::crates::out::Outed>>("outed");
        kept_as_written::<cratarr_store::userdata::ExcludedArtist>("excluded-artist");
    }

    /// A refusal's body (SCENARIOS-S3 T1): today's keys, pinned, and the one named ErrorBody, for every mark it carries.
    #[tokio::test]
    async fn a_refusal_answers_the_one_error_body() {
        use cratarr_served::serve::error_body::ErrorBody;
        async fn body(e: ToggleError) -> serde_json::Value {
            serde_json::from_slice(&axum::body::to_bytes(ApiError(e).into_response().into_body(), 1 << 16).await.unwrap()).unwrap()
        }
        let cases = [
            (ToggleError::NotFound("No such crate.".into()), json!({ "error": "No such crate." }), ErrorBody::new("No such crate.")),
            (
                ToggleError::NameTaken("Kitchen".into()),
                json!({ "error": "Kitchen is another user's player.", "taken": true }),
                ErrorBody { taken: true, ..ErrorBody::new("Kitchen is another user's player.") },
            ),
            (ToggleError::Fenced, json!({ "error": "Works at home only.", "fenced": true }), ErrorBody { fenced: true, ..ErrorBody::new("Works at home only.") }),
            (
                ToggleError::Superseded,
                json!({ "error": "A newer filter took its place.", "superseded": true }),
                ErrorBody { superseded: true, ..ErrorBody::new("A newer filter took its place.") },
            ),
        ];
        for (e, today, named) in cases {
            let got = body(e).await;
            assert_eq!(got, today, "today's body");
            assert_eq!(got, to_value(&named).unwrap(), "the named body");
        }
    }
}
