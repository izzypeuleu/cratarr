//! Scrobbling (the owner, 2026-10-24: "support last.fm and ListenBrainz's connections for sending listening behavior to
//! external sources using our connections"): every play Cratarr counts, from any of its players or a Subsonic app, sent
//! to the listening services the account connected. Imported listens never count, so none goes back.
//!
//! A counted play is queued in the same transaction that logs it (`userdata::UserData::record`, decision 0068's one way
//! in), one row per connected service; this sends the queue in batches, oldest first, again later with a growing pause
//! when a service is down, and stops for a service whose login fails until it is connected again (`broken`, shown in
//! Connections). It listens on the listening channel (`app::listening`): a counted play wakes it, and a track starting
//! is sent as "now playing" (best effort, never queued).
//!
//! - **ListenBrainz:** the user token from ListenBrainz's settings page, checked when given (`validate-token`).
//! - **Last.fm:** the API key and its shared secret the person made at last.fm/api, then Last.fm's web sign-in: Cratarr
//!   sends the browser to Last.fm, which comes back to `/api/scrobble/lastfm/callback` with a token Cratarr trades for a
//!   session key (`auth.getSession`); calls are signed with the secret.
//!
//! From 0.15 (decision 0091) this is one of two ways, the account's choice: through the server (this), or from each
//! device, which then holds the sign-ins. Through the server, a device hands over its plays of other servers' tracks
//! (`POST /api/scrobbles`), queued with their names (`userdata::scrobbles::Named`), never in the history. Switched to
//! the device, what is queued is sent first and each service's keys go once its part is empty.

use cratarr_domain::ids::AccountId;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};

use cratarr_served::serve::Serve;
use cratarr_store::userdata::Queued;
// A person's scrobble, "now playing" or sign-in is asked through the gate (OS1) on its service's kept client (O5): for someone, so
// the background pause never holds it; Last.fm's with the person's own key (`Source::LastFmAccount`), so its switch never does.
use cratarr_outside::app::outside::{Source, ask};

pub const LISTENBRAINZ: &str = "listenbrainz";
pub const LASTFM: &str = "lastfm";
const LB_API: &str = "https://api.listenbrainz.org/1";
const FM_API: &str = "https://ws.audioscrobbler.com/2.0/";
/// Last.fm takes at most 50 scrobbles a call; ListenBrainz many more, sent alike.
const BATCH: usize = 50;
/// How often the queue is looked at when nothing nudged it.
const EVERY: Duration = Duration::from_secs(60);

/// What a connected service keeps, as JSON in `scrobble_target.secret`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Secret {
    /// ListenBrainz's user token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// Last.fm's API key, its shared secret, and the session key once signed in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_secret: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}


/// The ListenBrainz user a token belongs to; refused when it is no token.
pub async fn listenbrainz_user(token: &str, by: cratarr_outside::app::outside::By) -> Result<String> {
    #[derive(Deserialize)]
    struct Valid {
        valid: bool,
        user_name: Option<String>,
    }
    let v: Valid = ask(Source::ListenBrainzAccount, by, |c| c.get(format!("{LB_API}/validate-token")).header("Authorization", format!("Token {token}")))
        .await
        .context("ListenBrainz did not answer")?
        .json()
        .await?;
    match (v.valid, v.user_name) {
        (true, Some(u)) => Ok(u),
        _ => bail!("ListenBrainz does not know that token"),
    }
}

/// Last.fm's signature over a call's parameters: each name and value in name order, then the secret, md5 in hex.
pub fn signature(params: &BTreeMap<&str, String>, secret: &str) -> String {
    let mut s = String::new();
    for (k, v) in params {
        if *k == "format" || *k == "callback" {
            continue;
        }
        s.push_str(k);
        s.push_str(v);
    }
    s.push_str(secret);
    Md5::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// A sign-in at Last.fm under way: whose account it is for, and whether it began in the Android app (then the way back
/// is the app's own link, `cratarr://connected/lastfm`). Found by a one-time code in the address Last.fm comes back to,
/// so the way back needs no sign-in to Cratarr: it may end in a browser that has none (the app opens Last.fm there).
#[derive(Debug, Clone)]
pub struct Pending {
    pub account: String,
    pub app: bool,
}

/// How long a sign-in at Last.fm may take.
const PENDING_FOR: Duration = Duration::from_secs(600);

fn pending_list() -> &'static std::sync::Mutex<std::collections::HashMap<String, (std::time::Instant, Pending)>> {
    static PENDING: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, (std::time::Instant, Pending)>>> = std::sync::OnceLock::new();
    PENDING.get_or_init(Default::default)
}

/// A new sign-in's one-time code.
pub fn pending(p: Pending) -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("the operating system's random source");
    let code: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let mut list = pending_list().lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|_, (at, _)| at.elapsed() < PENDING_FOR);
    list.insert(code.clone(), (std::time::Instant::now(), p));
    code
}

/// The sign-in a code was made for, once (and only within its ten minutes).
pub fn take_pending(code: &str) -> Option<Pending> {
    let mut list = pending_list().lock().unwrap_or_else(|e| e.into_inner());
    list.remove(code).filter(|(at, _)| at.elapsed() < PENDING_FOR).map(|(_, p)| p)
}

/// Where to send the browser to sign in to Last.fm, coming back to `callback`.
pub fn lastfm_sign_in(api_key: &str, callback: &str) -> Result<String> {
    let mut url = reqwest::Url::parse("https://www.last.fm/api/auth/")?;
    url.query_pairs_mut().append_pair("api_key", api_key).append_pair("cb", callback);
    Ok(url.to_string())
}

/// Trades the token Last.fm's sign-in came back with for a session key: (session key, Last.fm user).
pub async fn lastfm_session(api_key: &str, api_secret: &str, token: &str, by: cratarr_outside::app::outside::By) -> Result<(String, String)> {
    #[derive(Deserialize)]
    struct Session {
        key: String,
        name: String,
    }
    #[derive(Deserialize)]
    struct Answer {
        session: Option<Session>,
        message: Option<String>,
    }
    let mut p: BTreeMap<&str, String> = BTreeMap::new();
    p.insert("method", "auth.getSession".into());
    p.insert("api_key", api_key.into());
    p.insert("token", token.into());
    let sig = signature(&p, api_secret);
    p.insert("api_sig", sig);
    p.insert("format", "json".into());
    let a: Answer = ask(Source::LastFmAccount, by, |c| c.get(FM_API).query(&p)).await.context("Last.fm did not answer")?.json().await?;
    match a.session {
        Some(s) => Ok((s.key, s.name)),
        None => bail!("Last.fm refused the sign-in: {}", a.message.unwrap_or_default()),
    }
}

/// A queued play with its song's names, ready to send.
struct Play {
    at: i64,
    artist: String,
    title: String,
    album: String,
    length_secs: u64,
    album_artist: Option<String>,
    /// The recording's MusicBrainz id, where the device knew it.
    mbid: Option<String>,
}

impl Play {
    /// A play of a library song (SCENARIOS-MN MN.5, decision 0110): its names as the read model shows them, for every track.
    fn of_song(at: i64, s: &cratarr_store::serve::api::Song) -> Self {
        Play { at, artist: s.artist.clone(), title: s.title.clone(), album: s.album.clone(), length_secs: s.duration, album_artist: None, mbid: None }
    }

    fn named(at: i64, n: cratarr_store::userdata::scrobbles::Named) -> Self {
        Self { at, artist: n.artist, title: n.title, album: n.album, length_secs: n.duration_secs.unwrap_or(0), album_artist: n.album_artist, mbid: n.mbid }
    }
}

/// ListenBrainz's `track_metadata` for a play.
fn listenbrainz_track(p: &Play) -> serde_json::Value {
    let mut info = serde_json::json!({
        "media_player": "Cratarr",
        "submission_client": "Cratarr",
        "submission_client_version": env!("CARGO_PKG_VERSION"),
    });
    if p.length_secs > 0 {
        info["duration_ms"] = (p.length_secs * 1000).into();
    }
    if let Some(m) = &p.mbid {
        info["recording_mbid"] = m.clone().into();
    }
    serde_json::json!({ "artist_name": p.artist, "track_name": p.title, "release_name": p.album, "additional_info": info })
}

/// Why a send failed: try again later, or the login is no good (stop until connected again).
enum Failed {
    Later(String),
    Login(String),
}

/// What ListenBrainz said of a submission it answered: taken, or refused as it is (400: a listen in it it will never take).
enum Lb {
    Taken,
    Refused(String),
}

async fn send_listenbrainz(token: &str, plays: &[Play], by: cratarr_outside::app::outside::By) -> Result<(), Failed> {
    listenbrainz_each(plays, |batch| {
        let (body, token, by) = (listenbrainz_body(batch), token.to_string(), by.clone());
        async move { submit_listenbrainz(&token, &body, by).await }
    })
    .await
}

/// `plays` to ListenBrainz through `post`: taken whole, or, the batch refused (400 says it of the whole submission), each listen
/// alone, so only one it will never take goes (sending it again would block the queue). A listen not taken now (`Failed`) leaves
/// the batch to wait, whole (the 0.19.3 audit: one refused listen dropped all its batch's).
async fn listenbrainz_each<F, Fut>(plays: &[Play], post: F) -> Result<(), Failed>
where
    F: Fn(&[Play]) -> Fut,
    Fut: std::future::Future<Output = Result<Lb, Failed>>,
{
    let Lb::Refused(why) = post(plays).await? else { return Ok(()) };
    if plays.len() == 1 {
        listenbrainz_dropped(&why, plays[0].at);
        return Ok(());
    }
    for one in plays.chunks(1) {
        if let Lb::Refused(why) = post(one).await? {
            listenbrainz_dropped(&why, one[0].at);
        }
    }
    Ok(())
}

/// The log's line for a listen ListenBrainz refused, and so dropped: its words, and when it was heard.
fn listenbrainz_dropped(why: &str, at: i64) {
    tracing::warn!(target: "scrobble", body = %why, at, "ListenBrainz refused a listen; dropped");
}

/// ListenBrainz's submission of `plays`.
fn listenbrainz_body(plays: &[Play]) -> serde_json::Value {
    let payload: Vec<serde_json::Value> = plays
        .iter()
        .map(|p| serde_json::json!({ "listened_at": p.at, "track_metadata": listenbrainz_track(p) }))
        .collect();
    let kind = if plays.len() == 1 { "single" } else { "import" };
    serde_json::json!({ "listen_type": kind, "payload": payload })
}

async fn submit_listenbrainz(token: &str, body: &serde_json::Value, by: cratarr_outside::app::outside::By) -> Result<Lb, Failed> {
    let res = ask(Source::ListenBrainzAccount, by, |c| c.post(format!("{LB_API}/submit-listens")).header("Authorization", format!("Token {token}")).json(body)).await.map_err(|e| Failed::Later(format!("{e:#}")))?;
    match res.status().as_u16() {
        200..=299 => Ok(Lb::Taken),
        401 | 403 => Err(Failed::Login("ListenBrainz no longer takes the token".into())),
        400 => Ok(Lb::Refused(res.text().await.unwrap_or_default())),
        s => Err(Failed::Later(format!("ListenBrainz answered {s}"))),
    }
}

async fn send_lastfm(secret: &Secret, plays: &[Play], by: cratarr_outside::app::outside::By) -> Result<(), Failed> {
    let (Some(key), Some(sec), Some(sk)) = (&secret.api_key, &secret.api_secret, &secret.session) else {
        return Err(Failed::Login("Last.fm is not signed in".into()));
    };
    let mut p: BTreeMap<String, String> = BTreeMap::new();
    p.insert("method".into(), "track.scrobble".into());
    p.insert("api_key".into(), key.clone());
    p.insert("sk".into(), sk.clone());
    for (i, x) in plays.iter().enumerate() {
        p.insert(format!("artist[{i}]"), x.artist.clone());
        p.insert(format!("track[{i}]"), x.title.clone());
        p.insert(format!("timestamp[{i}]"), x.at.to_string());
        p.insert(format!("album[{i}]"), x.album.clone());
        if x.length_secs > 0 {
            p.insert(format!("duration[{i}]"), x.length_secs.to_string());
        }
        if let Some(a) = &x.album_artist {
            p.insert(format!("albumArtist[{i}]"), a.clone());
        }
        if let Some(m) = &x.mbid {
            p.insert(format!("mbid[{i}]"), m.clone());
        }
    }
    let signed: BTreeMap<&str, String> = p.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    let sig = signature(&signed, sec);
    p.insert("api_sig".into(), sig);
    p.insert("format".into(), "json".into());
    let res = ask(Source::LastFmAccount, by, |c| c.post(FM_API).form(&p)).await.map_err(|e| Failed::Later(format!("{e:#}")))?;
    let body: serde_json::Value = res.json().await.map_err(|e| Failed::Later(format!("{e:#}")))?;
    match body.get("error").and_then(|e| e.as_i64()) {
        None => Ok(()),
        // Invalid session, key or signature: the login.
        Some(4 | 9 | 10 | 13 | 14 | 26) => Err(Failed::Login(format!("Last.fm: {}", body["message"].as_str().unwrap_or("the sign-in is no longer valid")))),
        Some(_) => Err(Failed::Later(format!("Last.fm: {}", body["message"].as_str().unwrap_or("try again later")))),
    }
}

/// A pause before trying again: a minute, doubling, at most six hours.
fn later(tries: i64) -> i64 {
    60i64.saturating_mul(1 << tries.clamp(0, 9)).min(6 * 3600)
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// One pass over the queue: each account's due plays to each of its services, a batch at a time.
async fn pass(serve: &Arc<Serve>, by: cratarr_outside::app::outside::By) -> Result<()> {
    let ud = serve.userdata.clone();
    for (user, target) in cratarr_core::run::spawn_blocking(move || ud.keys_sent()).await?? {
        tracing::info!(target: "scrobble", user = %user, to = %target, "scrobbling moved to the devices: the queue sent, the keys gone");
    }
    let ud = serve.userdata.clone();
    let due: Vec<Queued> = cratarr_core::run::spawn_blocking(move || ud.due_scrobbles(now(), 500)).await??;
    if due.is_empty() {
        return Ok(());
    }
    // No songs is a library being built (a new layout drops them all at the first start), not every song gone: its plays
    // wait, or the ones kept safe through an outage would go here unsent. A device's plays name themselves.
    let lib = serve.library.clone();
    let building = cratarr_core::run::spawn_blocking(move || lib.counts()).await??.0 == 0;
    let mut groups: BTreeMap<(String, String), Vec<Queued>> = BTreeMap::new();
    for q in due.into_iter().filter(|q| !building || q.named.is_some()) {
        groups.entry((q.user.to_string(), q.target.clone())).or_default().push(q);
    }
    for ((user, target), rows) in groups {
        // Queued before the account switched its play history off (0.9.5): never sent.
        let (ud, u) = (serve.userdata.clone(), user.clone());
        if cratarr_core::run::spawn_blocking(move || -> Result<bool> {
            let off = !ud.tracking(&AccountId::from_raw(u.clone()) /* I2: listening next */);
            if off {
                ud.forget_scrobbles(&AccountId::from_raw(u.clone()) /* I2: listening next */)?;
            }
            Ok(off)
        })
        .await??
        {
            continue;
        }
        let (ud, u, t) = (serve.userdata.clone(), user.clone(), target.clone());
        let Some(secret) = cratarr_core::run::spawn_blocking(move || ud.scrobble_secret(&AccountId::from_raw(u.clone()) /* I2: listening next */, &t)).await?? else { continue };
        let secret: Secret = serde_json::from_str(&secret).unwrap_or_default();
        for chunk in rows.chunks(BATCH) {
            let (lib, ids) = (serve.library.clone(), chunk.iter().filter(|q| q.named.is_none()).map(|q| q.song.clone()).collect::<Vec<_>>());
            let songs = cratarr_core::run::spawn_blocking(move || lib.songs_by_id(&ids)).await??;
            let songs_by_id: std::collections::HashMap<&str, &cratarr_store::serve::api::Song> = songs.iter().map(|s| (s.id.as_str(), s)).collect();
            // Another server's play carries its names; a song gone from the library since has nothing to name it by,
            // so it goes, as does a handed-over play whose names no longer read.
            let mut plays = Vec::new();
            let mut gone = Vec::new();
            for q in chunk {
                let play = match &q.named {
                    Some(n) => serde_json::from_str(n).ok().map(|n| Play::named(q.at, n)),
                    None => songs_by_id.get(q.song.as_str()).map(|s| Play::of_song(q.at, s)),
                };
                match play {
                    Some(p) => plays.push(p),
                    None => gone.push(q),
                }
            }
            let sent = if plays.is_empty() {
                Ok(())
            } else if target == LISTENBRAINZ {
                match &secret.token {
                    Some(tok) => send_listenbrainz(tok, &plays, by.clone()).await,
                    None => Err(Failed::Login("ListenBrainz has no token".into())),
                }
            } else {
                send_lastfm(&secret, &plays, by.clone()).await
            };
            let ud = serve.userdata.clone();
            let ids: Vec<i64> = chunk.iter().map(|q| q.id).collect();
            let gone: Vec<i64> = gone.iter().map(|q| q.id).collect();
            let tries = chunk.iter().map(|q| q.tries).max().unwrap_or(0);
            let (u, t) = (user.clone(), target.clone());
            match sent {
                Ok(()) => {
                    tracing::info!(target: "scrobble", user = %user, to = %target, plays = plays.len(), "scrobbled");
                    cratarr_core::run::spawn_blocking(move || ud.scrobbled(&ids)).await??;
                }
                Err(Failed::Later(why)) => {
                    tracing::warn!(target: "scrobble", user = %user, to = %target, reason = %why, "scrobbles wait");
                    cratarr_core::run::spawn_blocking(move || {
                        ud.scrobbled(&gone)?;
                        ud.scrobbles_wait(&ids, now() + later(tries), &why)
                    })
                    .await??;
                    break;
                }
                Err(Failed::Login(why)) => {
                    tracing::warn!(target: "scrobble", user = %user, to = %target, reason = %why, "scrobbling stopped until connected again");
                    cratarr_core::run::spawn_blocking(move || ud.scrobble_broken(&AccountId::from_raw(u.clone()) /* I2: listening next */, &t, &why)).await??;
                    break;
                }
            }
        }
    }
    Ok(())
}

/// "Now playing" to `user`'s connected services: best effort, never queued (it is stale a minute later).
async fn now_playing(serve: Arc<Serve>, user: String, song: String, by: cratarr_outside::app::outside::By) -> Result<()> {
    let (ud, u) = (serve.userdata.clone(), user.clone());
    let secrets = cratarr_core::run::spawn_blocking(move || secrets_of(&ud, &u)).await??;
    if secrets.is_empty() {
        return Ok(());
    }
    let (lib, ids) = (serve.library.clone(), vec![song]);
    let Some(s) = cratarr_core::run::spawn_blocking(move || lib.songs_by_id(&ids)).await??.into_iter().next() else { return Ok(()) };
    let play = Play::of_song(now(), &s);
    send_now_playing(&user, secrets, &play, by).await
}

/// "Now playing" of another server's track, handed over by a device (`POST /api/scrobbles/now`): best effort, and per
/// account the latest only (one still sending when the next comes is dropped).
pub fn now_playing_named(serve: Arc<Serve>, user: AccountId, named: cratarr_store::userdata::scrobbles::Named, by: cratarr_outside::app::outside::By) {
    type Sending = std::sync::Mutex<std::collections::HashMap<String, tokio::task::AbortHandle>>;
    static SENDING: std::sync::OnceLock<Sending> = std::sync::OnceLock::new();
    let who = user.clone();
    let task = cratarr_core::run::spawn(async move {
        let (ud, u) = (serve.userdata.clone(), user.clone());
        let Ok(Ok(secrets)) = cratarr_core::run::spawn_blocking(move || secrets_of(&ud, u.as_str())).await else { return };
        if let Err(e) = send_now_playing(&user.as_str(), secrets, &Play::named(now(), named), by).await {
            tracing::debug!(target: "scrobble", user = %user, reason = %format!("{e:#}"), "now playing failed");
        }
    });
    if let Some(before) = SENDING.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner()).insert(who.to_string(), task.abort_handle()) {
        before.abort();
    }
}

/// The account's services that send now, with their secrets.
fn secrets_of(ud: &cratarr_store::userdata::UserData, user: &str) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for t in [LISTENBRAINZ, LASTFM] {
        if let Some(s) = ud.scrobble_secret(&AccountId::from_raw(user) /* I2: listening next */, t)? {
            out.push((t.to_string(), s));
        }
    }
    Ok(out)
}

/// "Now playing" to each of these services.
async fn send_now_playing(user: &str, secrets: Vec<(String, String)>, s: &Play, by: cratarr_outside::app::outside::By) -> Result<()> {
    for (target, secret) in secrets {
        let secret: Secret = serde_json::from_str(&secret).unwrap_or_default();
        let sent = if target == LISTENBRAINZ {
            let Some(token) = &secret.token else { continue };
            let body = serde_json::json!({ "listen_type": "playing_now", "payload": [{ "track_metadata": listenbrainz_track(s) }] });
            ask(Source::ListenBrainzAccount, by.clone(), |c| c.post(format!("{LB_API}/submit-listens")).header("Authorization", format!("Token {token}")).json(&body)).await.map(|_| ())
        } else {
            let (Some(key), Some(sec), Some(sk)) = (&secret.api_key, &secret.api_secret, &secret.session) else { continue };
            let mut p: BTreeMap<&str, String> = BTreeMap::new();
            p.insert("method", "track.updateNowPlaying".into());
            p.insert("api_key", key.clone());
            p.insert("sk", sk.clone());
            p.insert("artist", s.artist.clone());
            p.insert("track", s.title.clone());
            p.insert("album", s.album.clone());
            if s.length_secs > 0 {
                p.insert("duration", s.length_secs.to_string());
            }
            if let Some(a) = &s.album_artist {
                p.insert("albumArtist", a.clone());
            }
            let sig = signature(&p, sec);
            p.insert("api_sig", sig);
            p.insert("format", "json".into());
            ask(Source::LastFmAccount, by.clone(), |c| c.post(FM_API).form(&p)).await.map(|_| ())
        };
        if let Err(e) = sent {
            tracing::debug!(target: "scrobble", user = %user, to = %target, reason = %format!("{e:#}"), "now playing not sent");
        }
    }
    Ok(())
}

/// Nudges the queue's sender (plays a device handed over).
static WAKE: std::sync::OnceLock<Arc<tokio::sync::Notify>> = std::sync::OnceLock::new();

/// Look at the queue now: plays were queued outside the listening channel.
pub fn wake() {
    if let Some(w) = WAKE.get() {
        w.notify_one();
    }
}

/// Sends the queue: now, every minute, and whenever a counted play comes in; and "now playing" as tracks start
/// (decision 0068's channel).
pub fn run(serve: Arc<Serve>) {
    let wake = WAKE.get_or_init(|| Arc::new(tokio::sync::Notify::new())).clone();
    let (w, s) = (wake.clone(), serve.clone());
    let mut events = super::listening::subscribe();
    cratarr_core::run::job::background(move |job| async move {
        // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
        let by = cratarr_outside::app::outside::By::job(&s.outside(), &job);
        use cratarr_base::app::listening_base::Event;
        use tokio::sync::broadcast::error::RecvError;
        loop {
            match events.recv().await {
                Ok(Event::Heard { counted: true, .. }) => w.notify_one(),
                Ok(Event::Started { user, song, .. }) => {
                    let (s, by) = (s.clone(), by.clone());
                    cratarr_core::run::spawn(async move {
                        if let Err(e) = now_playing(s, user, song, by).await {
                            tracing::debug!(target: "scrobble", reason = %format!("{e:#}"), "now playing failed");
                        }
                    });
                }
                Ok(Event::Heard { .. }) => {}
                // Behind: what was missed is in the queue already; look at it.
                Err(RecvError::Lagged(_)) => w.notify_one(),
                Err(RecvError::Closed) => return,
            }
        }
    });
    cratarr_core::run::job::background(move |job| async move {
        // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
        let by = cratarr_outside::app::outside::By::job(&serve.outside(), &job);
        loop {
            if let Err(e) = pass(&serve, by.clone()).await {
                tracing::warn!(target: "scrobble", reason = %format!("{e:#}"), "scrobble pass failed");
            }
            let _ = tokio::time::timeout(EVERY, wake.notified()).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_fms_signature_is_its_names_and_values_in_order_then_the_secret() {
        // Last.fm's own example: api_key, method, token, in that order, then the secret, md5.
        let mut p: BTreeMap<&str, String> = BTreeMap::new();
        p.insert("token", "t".into());
        p.insert("method", "auth.getSession".into());
        p.insert("api_key", "k".into());
        p.insert("format", "json".into());
        let want: String = Md5::digest(b"api_keykmethodauth.getSessiontokents").iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(signature(&p, "s"), want, "format left out");
    }

    #[test]
    fn a_sign_ins_code_is_good_once() {
        let code = pending(Pending { account: "me".into(), app: true });
        assert_eq!(code.len(), 32);
        assert!(take_pending(&code).is_some_and(|p| p.account == "me" && p.app));
        assert!(take_pending(&code).is_none(), "used");
        assert!(take_pending("not a code").is_none());
    }

    fn served_with_a_service(secret: &str) -> Arc<Serve> {
        let serve = Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        serve.userdata.set_scrobble_target(&AccountId::from_raw("me"), LISTENBRAINZ, "me", secret).unwrap();
        serve
    }

    /// A counted play of `song`, queued as `record` queues it.
    fn played(serve: &Serve, song: &str) {
        serve.userdata.record(&AccountId::from_raw("me"), (song, "pid"), "al-1", &[], &cratarr_store::userdata::Heard::counted(now() - 60)).unwrap();
    }

    #[tokio::test]
    async fn the_plays_of_a_library_being_built_wait_in_the_queue() {
        let serve = served_with_a_service(r#"{"token":"t"}"#);
        played(&serve, "tr-1");
        pass(&serve, cratarr_outside::app::outside::By::for_tests()).await.unwrap();
        let left = serve.userdata.due_scrobbles(now(), 500).unwrap();
        assert_eq!(left.iter().map(|q| q.song.as_str()).collect::<Vec<_>>(), ["tr-1"], "not scrobbled with nothing sent");
        assert_eq!(left[0].tries, 0, "and no failure: nothing was tried");
    }

    #[tokio::test]
    async fn a_devices_plays_go_on_while_the_library_is_built() {
        // No token: the pass gets as far as sending, which stops the service, and that is what shows it went on.
        let serve = served_with_a_service("{}");
        played(&serve, "tr-1");
        let named = cratarr_store::userdata::scrobbles::Named {
            id: "d1".into(),
            at: now() - 60,
            artist: "Air".into(),
            title: "Talisman".into(),
            album: "Moon Safari".into(),
            album_artist: None,
            duration_secs: Some(256),
            mbid: None,
        };
        assert_eq!(serve.userdata.hand_over(&AccountId::from_raw("me"), &[named], now()).unwrap().queued, 1);
        pass(&serve, cratarr_outside::app::outside::By::for_tests()).await.unwrap();
        assert_eq!(serve.userdata.scrobble_targets(&AccountId::from_raw("me")).unwrap()[0].broken.as_deref(), Some("ListenBrainz has no token"));
    }

    #[tokio::test]
    async fn a_song_gone_from_a_library_that_has_songs_still_leaves_the_queue() {
        let serve = served_with_a_service(r#"{"token":"t"}"#);
        let tags = [("title", "One"), ("artist", "Air"), ("album", "Moon Safari"), ("tracknumber", "1")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let row = cratarr_store::catalogue::ServedRow { rel: "Air/01.flac".into(), track: Some(1), size: 1, mtime: 1, tags, ..Default::default() };
        serve.library.refresh(&[cratarr_store::serve::library::FolderRows { folder: cratarr_domain::ids::FolderKey::of_row(0), root: "/music".into(), rows: vec![row] }], &Default::default()).unwrap();
        played(&serve, "tr-gone");
        pass(&serve, cratarr_outside::app::outside::By::for_tests()).await.unwrap();
        assert!(serve.userdata.due_scrobbles(now(), 500).unwrap().is_empty(), "there is nothing to name it by");
    }

    /// SCENARIOS-MN MN.5 (decision 0110): a scrobble says the song's shown title, for every track, by the one way a play is made of
    /// a library song (the pass's and "now playing"'s alike).
    #[test]
    fn a_scrobble_says_the_shown_title() {
        let serve = served_with_a_service("{}");
        let part = "Concerto for Piano and Orchestra no. 2 in B-flat major, op. 83: III. Andante – Più adagio";
        let tags = [("title", "Piano Concerto no. 2 in B-flat major, op. 83: III. Andante"), ("artist", "Emil Gilels"), ("album", "Piano Concertos"), ("tracknumber", "3")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let row = cratarr_store::catalogue::ServedRow { rel: "Gilels/03.flac".into(), track: Some(1), size: 1, mtime: 1, tags, ..Default::default() };
        serve.library.set_work_titles([("tr-1".to_string(), part.to_string())].into());
        serve.library.refresh(&[cratarr_store::serve::library::FolderRows { folder: cratarr_domain::ids::FolderKey::of_row(0), root: "/music".into(), rows: vec![row] }], &Default::default()).unwrap();
        let song = serve.library.songs_by_id(&["tr-1".to_string()]).unwrap().remove(0);
        assert_eq!(Play::of_song(7, &song).title, part);
        let own = cratarr_test_utils::code::production(include_str!("scrobble.rs"));
        assert_eq!(own.matches(["Play::of", "_song("].concat().as_str()).count(), 2, "the pass and now playing");
    }

    /// 0.19.3 (the repository audit, 2026-12-10): ListenBrainz refuses a whole batch (400) for one listen it will never take. That
    /// listen goes, alone; the others are taken, never dropped with it. A batch it cannot take now still waits whole.
    #[tokio::test]
    async fn one_listen_listenbrainz_refuses_never_drops_its_batch() {
        let play = |at, title: &str| Play { at, artist: "Air".into(), title: title.into(), album: String::new(), length_secs: 0, album_artist: None, mbid: None };
        let plays = [play(1, "One"), play(2, ""), play(3, "Three")];
        let taken = std::sync::Mutex::new(Vec::new());
        let post = |batch: &[Play]| {
            let bad = batch.iter().any(|p| p.title.is_empty());
            if !bad {
                taken.lock().unwrap().extend(batch.iter().map(|p| p.at));
            }
            std::future::ready(Ok::<_, Failed>(if bad { Lb::Refused("track_name is empty".into()) } else { Lb::Taken }))
        };
        assert!(listenbrainz_each(&plays, post).await.is_ok());
        assert_eq!(*taken.lock().unwrap(), [1, 3], "the two it takes are taken; only the one it refuses goes");

        let down = |batch: &[Play]| std::future::ready(if batch.len() > 1 { Ok(Lb::Refused("one is bad".into())) } else { Err(Failed::Later("ListenBrainz answered 503".into())) });
        assert!(matches!(listenbrainz_each(&plays, down).await, Err(Failed::Later(_))), "not taken now: the batch waits");
    }

    #[test]
    fn a_failed_send_waits_longer_each_time_and_at_most_six_hours() {
        assert_eq!(later(0), 60);
        assert_eq!(later(3), 480);
        assert_eq!(later(30), 6 * 3600);
    }
}
