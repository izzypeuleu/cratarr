//! Spotify as a Library source (decision 0073, 0.9.9): each account's saved albums and tracks, its playlists and the
//! artists it follows, from a live connection with the account's own Spotify app (`web`) or from Spotify's data export
//! (`export`), kept per account (`store`); what Cratarr has of each item (`marks`), and asking for the rest through the
//! requests (0070). Nothing plays on Spotify, and Spotify's sound never plays through Cratarr.

pub mod export;
pub mod marks;
pub mod store;
pub mod web;

use cratarr_domain::ids::AccountId;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};

use marks::{AlbumView, Answers, ArtistView, Library, Marks, PlaylistView, TrackView};
use store::{IMPORT, LIVE, Store};

/// The live lists are read again after this long.
const AGAIN: Duration = Duration::from_secs(6 * 3600);
/// How often the background looks for lists to read and questions for MusicBrainz.
pub const LOOK: Duration = Duration::from_secs(10 * 60);
/// Between two questions to MusicBrainz: the turn keeps its one a second (`musicbrainz::get`), and the lists' questions in
/// the background leave turns between for the pages.
const MB_PACE: Duration = Duration::from_millis(1500);
/// Matching reads the library again after this long.
const LIBRARY_FOR: Duration = Duration::from_secs(60);

/// An album as kept: Spotify's, or as an export names it (no year, cover, UPC nor tracks then).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Album {
    pub id: String,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub year: Option<i32>,
    /// Spotify's picture of it.
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub added_at: Option<i64>,
    #[serde(default)]
    pub upc: Option<String>,
    #[serde(default)]
    pub tracks: Vec<AlbumTrack>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AlbumTrack {
    pub title: String,
    #[serde(default)]
    pub length_ms: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    #[serde(default)]
    pub album_artist: Option<String>,
    #[serde(default)]
    pub album_id: Option<String>,
    #[serde(default)]
    pub length_ms: Option<u64>,
    #[serde(default)]
    pub added_at: Option<i64>,
    #[serde(default)]
    pub isrc: Option<String>,
    /// Its album's picture.
    #[serde(default)]
    pub cover: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub collaborative: bool,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Artist {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub photo: Option<String>,
}

/// An account's four lists, as one way brought them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Lists {
    pub albums: Vec<Album>,
    pub tracks: Vec<Track>,
    pub playlists: Vec<Playlist>,
    pub artists: Vec<Artist>,
}

impl Lists {
    fn counts(&self) -> Counts {
        Counts { albums: self.albums.len(), tracks: self.tracks.len(), playlists: self.playlists.len(), artists: self.artists.len() }
    }
}

/// Spotify for one Cratarr, its App's (G3 (d) brought forward for this store, SE0's full suites: one store for the process, set by
/// the first App to open, had a later App read through another's after that one's folder went): its store in the data folder,
/// the folder, the library its matching reads, the accounts whose live lists are being read, and MusicBrainz's one pass.
pub struct Spotify {
    store: Arc<Store>,
    data: PathBuf,
    /// The accounts whose live lists are being read now.
    reading: Mutex<HashSet<String>>,
    /// MusicBrainz is being asked (one pass at a time).
    asking: Mutex<bool>,
    /// The library as matching reads it, and when it was read (`library`).
    library: Mutex<Option<(std::time::Instant, Arc<Library>)>>,
    /// Cratarr's own server, as App opened it (G2.2: handed, never looked up): its requests and records beside the lists.
    served: Option<Arc<cratarr_served::serve::Serve>>,
    /// Its server's outside services (G4's seam): its questions go by them.
    outside: Arc<cratarr_outside::app::outside::Outside>,
}

impl Spotify {
    /// Opens the store in Cratarr's data folder: the boot's setup, no loop (LOOKUPS R-N3). Without a data folder there is no
    /// Spotify.
    pub fn open(data_dir: Option<&str>, served: Option<&Arc<cratarr_served::serve::Serve>>) -> Option<Arc<Self>> {
        let dir = PathBuf::from(data_dir?);
        match Store::open(Some(&dir.join("spotify.sqlite"))) {
            Ok(s) => Some(Arc::new(Self { store: Arc::new(s), data: dir, reading: Mutex::default(), asking: Mutex::default(), library: Mutex::default(), served: served.cloned(), outside: served.map_or_else(cratarr_outside::app::outside::Outside::new, |s| s.outside()) })),
            Err(e) => {
                tracing::warn!("spotify: the store could not be opened: {e:#}");
                None
            }
        }
    }

    /// Its store.
    pub fn store(&self) -> Arc<Store> {
        self.store.clone()
    }

    fn reading(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.reading.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// The look's job kind (a schedule on the runner, LK.S1), and an account's own read's (its Sync, LK.E1).
pub const LOOK_KIND: &str = "spotify:look";
pub const SYNC_KIND: &str = "spotify:sync";

/// Tells the look to come at once (an export taken: MusicBrainz asked about its lists).
pub static LOOK_NOW: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Spotify's look (LK.S1, LK.E1): a schedule on the runner every `LOOK`, its tick a job only where an account's lists are due (read
/// 6 hours ago or never) or MusicBrainz has questions not asked, and never while background reading is paused (O5). Started once,
/// by the server's start, with its App's Spotify.
pub fn start(sp: &Arc<Spotify>) {
    let (d, w) = (sp.clone(), sp.clone());
    let due_of = move || {
        let d = d.clone();
        async move { due(&d).await.map(|x| ("look".to_string(), x)) }
    };
    let work = move |due: Due, running: std::sync::Arc<cratarr_runner::Running>| {
        let w = w.clone();
        // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
        let by = cratarr_outside::app::outside::By::job(&w.outside, running.job());
        async move {
            look(&w, due, by).await;
            anyhow::Ok(())
        }
    };
    if let Err(e) = cratarr_runner::runner().every_with(LOOK_KIND, cratarr_runner::When::every(LOOK).spread().paused(cratarr_store::app::switches::background_paused).woken(&LOOK_NOW), due_of, work) {
        tracing::warn!("spotify: {e}");
    }
}

/// What a look is due to do: the accounts whose lists are due, and whether MusicBrainz has questions not asked.
#[derive(Debug, Clone, Default)]
pub struct Due {
    pub accounts: Vec<String>,
    pub questions: bool,
}

/// The look's work due now, none where there is none (an idle tick writes no job).
async fn due(sp: &Spotify) -> Option<Due> {
    let s = sp.store();
    let now = cratarr_store::app::moment::now_secs();
    cratarr_core::run::spawn_blocking(move || -> Result<Option<Due>> {
        let accounts: Vec<String> = s.connected()?.into_iter().filter(|(_, at)| at.is_none_or(|at| now - at >= AGAIN.as_secs() as i64)).map(|(a, _)| a).collect();
        let (lists, kept) = (s.all_lists()?, s.all_mb()?);
        let questions = lists.iter().flat_map(marks::questions).any(|q| !kept.contains_key(&q));
        Ok((!accounts.is_empty() || questions).then_some(Due { accounts, questions }))
    })
    .await
    .ok()?
    .ok()?
}

/// One look, the schedule's job: the live lists due read again, then MusicBrainz asked what it has not been.
async fn look(sp: &Spotify, due: Due, by: cratarr_outside::app::outside::By) {
    for account in due.accounts {
        read_live(sp, account, by.clone()).await;
    }
    ask_musicbrainz(sp, by).await;
}

/// An account's Sync (LK.E1, OQ-LK-2 (a): the Spotify settings opened connected and never read, or its Sync): its lists read and
/// MusicBrainz asked about them, as the account's own job. One running already: that one's task, nothing new asked.
pub fn sync(sp: &Arc<Spotify>, account: &str) -> Option<cratarr_runner::Task> {
    let (sp, a) = (sp.clone(), account.to_string());
    match cratarr_runner::spawn(SYNC_KIND, account, false, move |h| async move {
        // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
        let by = cratarr_outside::app::outside::By::job(&sp.outside, h.job());
        h.step("Reading your Spotify lists", 0, None);
        read_live(&sp, a, by).await;
        anyhow::Ok(())
    }) {
        Ok(task) => Some(task),
        Err(_) => cratarr_runner::runner().of(account).into_iter().find(|t| t.kind == SYNC_KIND && t.finished.is_none()),
    }
}

/// Reads the account's live lists now (none while a read of them runs), then asks MusicBrainz about them.
pub async fn read_live(sp: &Spotify, account: String, by: cratarr_outside::app::outside::By) {
    if !sp.reading().insert(account.clone()) {
        return;
    }
    let result = read_live_inner(sp, &account, by.clone()).await;
    let now = cratarr_store::app::moment::now_secs();
    if let Err(e) = &result {
        tracing::warn!(target: "spotify", account = %account, "reading the lists: {e:#}");
    }
    let _ = sp.store.synced(&account, now, result.err().map(|e| format!("{e:#}")).as_deref());
    sp.reading().remove(&account);
    // Inside the job that read them (LK.E1: the sync's and the schedule's, never a bare task).
    ask_musicbrainz(sp, by).await;
}

async fn read_live_inner(sp: &Spotify, account: &str, by: cratarr_outside::app::outside::By) -> Result<()> {
    let s = sp.store();
    let a = s.account(account)?;
    let (Some(client), Some(refresh)) = (a.client_id, a.refresh) else { return Ok(()) };
    let tokens = web::refresh(&client, &refresh, by.clone()).await?;
    if tokens.refresh != refresh {
        s.refreshed(account, &tokens.refresh)?;
    }
    let (me, _) = web::me(&tokens.access, by.clone()).await?;
    let lists = web::read(&tokens.access, &me, by).await?;
    // Disconnected meanwhile: not kept.
    if s.account(account)?.refresh.is_none() {
        return Ok(());
    }
    let (s2, a2) = (s.clone(), account.to_string());
    cratarr_core::run::spawn_blocking(move || s2.put_lists(&a2, LIVE, cratarr_store::app::moment::now_secs(), None, &lists)).await??;
    Ok(())
}

/// Asks MusicBrainz, a question at a time, what it has not been asked about the lists (every account's), keeping each
/// answer: the ISRCs' recordings, the UPCs' releases, the release groups of albums by name.
pub async fn ask_musicbrainz(sp: &Spotify, by: cratarr_outside::app::outside::By) {
    {
        let mut asking = sp.asking.lock().unwrap_or_else(|p| p.into_inner());
        if *asking {
            return;
        }
        *asking = true;
    }
    if let Err(e) = ask_musicbrainz_inner(sp, by).await {
        tracing::warn!("spotify: asking MusicBrainz: {e:#}");
    }
    *sp.asking.lock().unwrap_or_else(|p| p.into_inner()) = false;
}

async fn ask_musicbrainz_inner(sp: &Spotify, by: cratarr_outside::app::outside::By) -> Result<()> {
    let s = sp.store();
    let s2 = s.clone();
    let (lists, kept) = cratarr_core::run::spawn_blocking(move || -> Result<_> { Ok((s2.all_lists()?, s2.all_mb()?)) }).await??;
    let mut ask: Vec<String> = lists.iter().flat_map(marks::questions).filter(|q| !kept.contains_key(q)).collect();
    ask.sort();
    ask.dedup();
    if ask.is_empty() {
        return Ok(());
    }
    for q in ask {
        if !cratarr_store::app::switches::is_on(cratarr_store::app::switches::MUSICBRAINZ) {
            break;
        }
        let answer = match ask_one(&q, by.clone()).await {
            Ok(a) => a,
            Err(e) => {
                // MusicBrainz away or busy: the rest next time.
                tracing::info!("spotify: MusicBrainz: {e:#}");
                break;
            }
        };
        let (s2, q2) = (s.clone(), q.clone());
        cratarr_core::run::spawn_blocking(move || s2.put_mb(&q2, &answer, cratarr_store::app::moment::now_secs())).await??;
        tokio::time::sleep(MB_PACE).await;
    }
    Ok(())
}

/// One question's answer as kept: recordings (a JSON list), a release (`marks::Release`), or a release group (a
/// JSON string, or null).
async fn ask_one(q: &str, by: cratarr_outside::app::outside::By) -> Result<String> {
    let get = |url: reqwest::Url| async move {
        let r = cratarr_outside::app::musicbrainz::get(url, by).await?;
        if r.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(serde_json::Value::Null);
        }
        Ok::<_, anyhow::Error>(r.error_for_status()?.json::<serde_json::Value>().await?)
    };
    if let Some(isrc) = q.strip_prefix("isrc:") {
        let v = get(reqwest::Url::parse(&format!("https://musicbrainz.org/ws/2/isrc/{isrc}?fmt=json"))?).await?;
        let ids: Vec<&str> = v["recordings"].as_array().into_iter().flatten().filter_map(|r| r["id"].as_str()).collect();
        return Ok(serde_json::to_string(&ids)?);
    }
    if let Some(upc) = q.strip_prefix("upc:") {
        let mut url = reqwest::Url::parse("https://musicbrainz.org/ws/2/release")?;
        url.query_pairs_mut().append_pair("query", &format!("barcode:{upc} OR barcode:0{upc}")).append_pair("fmt", "json").append_pair("limit", "10");
        let v = get(url).await?;
        let found: Vec<&serde_json::Value> = v["releases"].as_array().into_iter().flatten().filter(|r| r["score"].as_i64().unwrap_or(0) >= 100).collect();
        let release = marks::Release {
            releases: found.iter().filter_map(|r| r["id"].as_str().map(str::to_string)).collect(),
            release_group: found.first().and_then(|r| r["release-group"]["id"].as_str()).map(str::to_string),
        };
        return Ok(serde_json::to_string(&release)?);
    }
    let (artist, album) = q.strip_prefix("name:").and_then(|n| n.split_once('|')).ok_or_else(|| anyhow!("an unknown question: {q}"))?;
    // The keys are lower case, without punctuation: as a search, that is what MusicBrainz compares too.
    let mut url = reqwest::Url::parse("https://musicbrainz.org/ws/2/release-group")?;
    url.query_pairs_mut()
        .append_pair("query", &format!("releasegroup:\"{}\" AND artist:\"{}\"", lucene(album), lucene(artist)))
        .append_pair("fmt", "json")
        .append_pair("limit", "1");
    let v = get(url).await?;
    let best = v["release-groups"].as_array().and_then(|a| a.first()).filter(|g| g["score"].as_i64().unwrap_or(0) >= 90);
    Ok(serde_json::to_string(&best.and_then(|g| g["id"].as_str()))?)
}

/// A name inside a quoted Lucene phrase.
fn lucene(s: &str) -> String {
    s.chars().filter(|c| *c != '"' && *c != '\\').collect()
}

// ---- What the pages read ----

#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "SpotifyState"))]
pub struct State {
    pub client_id: Option<String>,
    #[cfg_attr(any(test, feature = "test-utils"), ts(inline))]
    pub live: Option<Live>,
    #[cfg_attr(any(test, feature = "test-utils"), ts(inline))]
    pub imported: Option<Imported>,
    /// Which lists the Library shows: the live ones once read, else the export's.
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "\"live\" | \"imported\" | null"))]
    pub shown: Option<&'static str>,
    #[cfg_attr(any(test, feature = "test-utils"), ts(inline))]
    pub counts: Counts,
}

#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct Live {
    pub user: Option<String>,
    pub name: Option<String>,
    pub since: Option<i64>,
    #[cfg_attr(any(test, feature = "test-utils"), ts(inline))]
    pub sync: Sync,
}

#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct Sync {
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "\"idle\" | \"running\" | \"failed\""))]
    pub state: &'static str,
    pub at: Option<i64>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct Imported {
    pub at: i64,
    pub file: Option<String>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct Counts {
    pub albums: usize,
    pub tracks: usize,
    pub playlists: usize,
    pub artists: usize,
}

/// The lists the account's Library shows, and which way they came.
pub fn shown(s: &Store, account: &str) -> Result<Option<(&'static str, Lists)>> {
    if s.account(account)?.refresh.is_some()
        && let Some(l) = s.lists(account, LIVE)?
    {
        return Ok(Some((LIVE, l)));
    }
    Ok(s.lists(account, IMPORT)?.map(|l| (IMPORT, l)))
}

pub fn state(sp: &Spotify, account: &str) -> Result<State> {
    let s = sp.store();
    let a = s.account(account)?;
    let running = sp.reading().contains(account);
    let live = a.refresh.is_some().then(|| Live {
        user: a.user.clone(),
        name: a.name.clone(),
        since: a.since,
        sync: Sync { state: if running { "running" } else if a.sync_error.is_some() { "failed" } else { "idle" }, at: a.sync_at, error: a.sync_error.clone() },
    });
    let imported = s.lists_at(account, IMPORT)?.map(|(at, file)| Imported { at, file });
    let shown = shown(&s, account)?;
    Ok(State { client_id: a.client_id, live, imported, shown: shown.as_ref().map(|(w, _)| *w), counts: shown.map(|(_, l)| l.counts()).unwrap_or_default() })
}

/// The library as matching reads it, read again once a minute old. Blocking.
fn library(sp: &Spotify) -> Result<Arc<Library>> {
    let mut kept = sp.library.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((at, l)) = kept.as_ref()
        && at.elapsed() < LIBRARY_FOR
    {
        return Ok(l.clone());
    }
    // What Cratarr's own library's tracks play by, as an import's playlist names them.
    let l = Arc::new(Library::read(&sp.data.join("library.sqlite"), cratarr_base::source::cratarr::KIND.id)?);
    *kept = Some((std::time::Instant::now(), l.clone()));
    Ok(l)
}

/// Matching an account's lists: the library, MusicBrainz's answers, the account's requests. Blocking.
fn with_marks<T>(sp: &Spotify, account: &str, f: impl FnOnce(&Marks, &Lists) -> T) -> Result<Option<T>> {
    let s = sp.store();
    let Some((_, lists)) = shown(&s, account)? else { return Ok(None) };
    let library = library(sp)?;
    let answers = Answers(s.all_mb()?);
    let serve = sp.served.clone().context("Cratarr's own library is not open")?;
    let all = serve.userdata.requests(Some(&AccountId::from_raw(account) /* I2: requests next */), None, 10_000)?;
    let of = crate::app::requests::records_of_in(&serve, &all)?;
    let requests = marks::requests_by_key(all, &of);
    let m = Marks { library: &library, answers: &answers, requests, catalogue: Some(serve.catalogue().as_ref()) };
    Ok(Some(f(&m, &lists)))
}

/// Whether a view's status passes `?status=` and the switches on (`on`: Spotify's leave-outs), and its names `?q=`.
fn wanted(status: Option<&str>, on: &[String], q: Option<&str>, item: &str, names: &[&str]) -> bool {
    // Spotify's leave-outs, the one engine's (LK4); the switches came through `door_switches`, so none is refused here.
    let spotify = cratarr_rules::lists::kind("spotify").expect("Spotify's kind is in the one table");
    let left_out = cratarr_rules::lists::leaves_out(spotify, on, |k| cratarr_rules::lists::spotify_is(k, item)).unwrap_or(false);
    let by_status = status.is_none_or(|s| s.is_empty() || s.split(',').any(|s| s == item));
    let q = q.map(|q| cratarr_rules::names::loose(q)).filter(|q| !q.is_empty());
    !left_out && by_status && q.is_none_or(|q| names.iter().any(|n| cratarr_rules::names::loose(n).contains(&q)))
}

pub fn albums(sp: &Spotify, account: &str, status: Option<&str>, on: &[String], q: Option<&str>) -> Result<Vec<AlbumView>> {
    Ok(with_marks(sp, account, |m, l| {
        l.albums
            .iter()
            .map(|a| m.album(a, Some(cover("album", &a.id))))
            .filter(|v| wanted(status, on, q, v.status.as_str(), &[&v.title, &v.artist]))
            .collect()
    })?
    .unwrap_or_default())
}

pub fn tracks(sp: &Spotify, account: &str, status: Option<&str>, on: &[String], q: Option<&str>) -> Result<Vec<TrackView>> {
    Ok(with_marks(sp, account, |m, l| l.tracks.iter().map(|t| m.track(t)).filter(|v| wanted(status, on, q, v.status.as_str(), &[&v.title, &v.artist, &v.album])).collect())?
        .unwrap_or_default())
}

pub fn playlists(sp: &Spotify, account: &str) -> Result<Vec<PlaylistView>> {
    Ok(with_marks(sp, account, |m, l| l.playlists.iter().map(|p| m.playlist(p, p.cover.as_ref().map(|_| cover("playlist", &p.id)), false)).collect())?
        .unwrap_or_default())
}

pub fn playlist(sp: &Spotify, account: &str, id: &str) -> Result<Option<PlaylistView>> {
    Ok(with_marks(sp, account, |m, l| l.playlists.iter().find(|p| p.id == id).map(|p| m.playlist(p, p.cover.as_ref().map(|_| cover("playlist", &p.id)), true)))?
        .flatten())
}

pub fn artists(sp: &Spotify, account: &str, status: Option<&str>, on: &[String]) -> Result<Vec<ArtistView>> {
    Ok(with_marks(sp, account, |m, l| {
        l.artists.iter().map(|a| m.artist(a, a.photo.as_ref().map(|_| cover("artist", &a.id)))).filter(|v| wanted(status, on, None, v.status.as_str(), &[])).collect()
    })?
    .unwrap_or_default())
}

/// A picture's address on Cratarr (`/api/spotify/cover/{kind}/{id}`).
fn cover(kind: &str, id: &str) -> String {
    format!("/api/spotify/cover/{kind}/{}", url_part(id))
}

fn url_part(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// Where a picture comes from: Spotify's own, Cratarr's cover of the album it matched (its source and id), or Cover Art
/// Archive's by the release group MusicBrainz found.
pub enum Picture {
    Remote(String),
    Own(String, String),
}

/// The picture of an item of the account's lists. Blocking.
pub fn picture(sp: &Spotify, account: &str, kind: &str, id: &str) -> Result<Option<Picture>> {
    let s = sp.store();
    let Some((_, lists)) = shown(&s, account)? else { return Ok(None) };
    let remote = match kind {
        "album" => lists.albums.iter().find(|a| a.id == id).and_then(|a| a.cover.clone()).or_else(|| lists.tracks.iter().find(|t| t.album_id.as_deref() == Some(id)).and_then(|t| t.cover.clone())),
        "playlist" => lists.playlists.iter().find(|p| p.id == id).and_then(|p| p.cover.clone()),
        "artist" => lists.artists.iter().find(|a| a.id == id).and_then(|a| a.photo.clone()),
        _ => None,
    };
    if let Some(url) = remote {
        return Ok(Some(Picture::Remote(url)));
    }
    if kind != "album" {
        return Ok(None);
    }
    // An export's album: the library's cover where it is here, else Cover Art Archive's.
    let Some(a) = lists.albums.iter().find(|a| a.id == id) else { return Ok(None) };
    let view = with_marks(sp, account, |m, _| m.album(a, None))?;
    Ok(view.and_then(|v| match (v.album, v.release_group) {
        (Some(own), _) => Some(Picture::Own(own.source, own.id)),
        (None, Some(rg)) => Some(Picture::Remote(format!("https://coverartarchive.org/release-group/{rg}/front-250"))),
        _ => None,
    }))
}

/// Whether a picture's address is one Cratarr relays: Spotify's image hosts and Cover Art Archive only.
pub fn relayable(url: &str) -> bool {
    reqwest::Url::parse(url).ok().is_some_and(|u| {
        let host = u.host_str().unwrap_or_default();
        u.scheme() == "https" && (host.ends_with(".scdn.co") || host.ends_with(".spotifycdn.com") || host == "coverartarchive.org")
    })
}

// ---- Connecting ----

pub fn set_client(sp: &Spotify, account: &str, client_id: &str) -> Result<()> {
    let id = client_id.trim();
    if !id.is_empty() && !(id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit())) {
        anyhow::bail!("That is not a Spotify Client ID: 32 letters and digits, from the app's page in Spotify's dashboard.");
    }
    sp.store.set_client(account, Some(id).filter(|i| !i.is_empty()))
}

/// Where to send the browser to sign in to Spotify with the account's own app.
pub fn connect(sp: &Spotify, account: &str, callback: &str, app: bool) -> Result<String> {
    let a = sp.store.account(account)?;
    let client = a.client_id.context("Enter your Spotify app's Client ID first.")?;
    let callback = callback.trim();
    let is_https = callback.starts_with("https://") || callback.starts_with("http://127.0.0.1") || callback.starts_with("http://[::1]");
    if !is_https || !callback.ends_with("/api/spotify/callback") {
        anyhow::bail!("Spotify comes back only to an https address: open Cratarr by its https address to connect.");
    }
    web::sign_in(account, &client, callback, app)
}

/// Spotify's way back: its code traded for the sign-in, kept for the account that began it, its lists read. Answers
/// the account and whether it began in the app (to send the browser back to the right place) and what went wrong.
pub async fn come_back(sp: &Spotify, state: &str, code: Option<&str>, error: Option<&str>, by: cratarr_outside::app::outside::By) -> (bool, Option<String>) {
    let Some(p) = web::take_pending(state) else { return (false, Some("That sign-in has expired: connect again".into())) };
    let app = p.app;
    if let Some(e) = error {
        return (app, Some(if e == "access_denied" { "Not allowed on Spotify".into() } else { format!("Spotify said: {e}") }));
    }
    let Some(code) = code else { return (app, Some("Spotify gave no code".into())) };
    let result = async {
        let tokens = web::trade(&p, code, by.clone()).await?;
        let (user, name) = web::me(&tokens.access, by).await?;
        sp.store.signed_in(&p.account, &tokens.refresh, &user, &name, cratarr_store::app::moment::now_secs())?;
        Ok::<_, anyhow::Error>(())
    }
    .await;
    // The sign-in alone (LK.E1, T-LK-3): its lists are read by the Sync the settings send once they open connected (OQ-LK-2 (a)).
    match result {
        Ok(()) => (app, None),
        Err(e) => (app, Some(format!("{e:#}"))),
    }
}

pub fn disconnect(sp: &Spotify, account: &str) -> Result<()> {
    sp.store.disconnect(account)
}

// ---- The export ----

/// What an export brought to the lists (or would): how many of each, and how many items are in, partly or missing.
#[derive(Debug, Default, Serialize, PartialEq)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "SpotifyBrought"))]
pub struct Brought {
    pub albums: usize,
    pub tracks: usize,
    pub playlists: usize,
    pub artists: usize,
    #[serde(rename = "in")]
    pub here: usize,
    pub partly: usize,
    pub missing: usize,
}

/// An export's lists matched (a preview) or kept as the account's, replacing the export before; MusicBrainz asked
/// about them afterwards. Blocking but for the questions' start.
pub fn take_export(sp: &Spotify, account: &str, file: &str, lists: Lists, preview: bool) -> Result<Brought> {
    let s = sp.store();
    let library = library(sp)?;
    let answers = Answers(s.all_mb()?);
    let m = Marks { library: &library, answers: &answers, requests: Default::default(), catalogue: None };
    let mut b = Brought { albums: lists.albums.len(), tracks: lists.tracks.len(), playlists: lists.playlists.len(), artists: lists.artists.len(), ..Default::default() };
    let statuses = lists
        .albums
        .iter()
        .map(|a| m.album(a, None).status)
        .chain(lists.tracks.iter().map(|t| m.track(t).status))
        .chain(lists.playlists.iter().map(|p| m.playlist(p, None, false).status))
        .chain(lists.artists.iter().map(|a| m.artist(a, None).status));
    for st in statuses {
        match st {
            marks::IN => b.here += 1,
            marks::PARTLY => b.partly += 1,
            _ => b.missing += 1,
        }
    }
    if !preview {
        s.put_lists(account, IMPORT, cratarr_store::app::moment::now_secs(), Some(file), &lists)?;
        // MusicBrainz asked about them by the look, woken now (LK.E1: the schedule's, never a bare task).
        LOOK_NOW.notify_one();
    }
    Ok(b)
}

pub fn forget_export(sp: &Spotify, account: &str) -> Result<bool> {
    sp.store.forget_lists(account, IMPORT)
}

#[cfg(test)]
mod tests_tp16 {
    use super::wanted;

    /// LK4, Spotify's door: its lists leave out by the one engine what the page left out alone (L/spotify.svelte.ts:29-34): "In your
    /// library" an item here, "Partly there" one partly here, "Requested" one asked for; none on, every status; `?status=` and `?q=` as
    /// before. Red first: the switches pass over (the page left them out alone).
    #[test]
    fn spotifys_lists_leave_out_by_the_engine() {
        let on = |keys: &[&str]| keys.iter().map(|k| k.to_string()).collect::<Vec<String>>();
        for status in ["in", "partly", "requested", "missing"] {
            assert!(wanted(None, &[], None, status, &[]), "none on: {status} shows");
        }
        assert!(!wanted(None, &on(&["no-in"]), None, "in", &[]), "In your library left out: an item here leaves");
        assert!(wanted(None, &on(&["no-in"]), None, "partly", &[]), "a partly-here one stays");
        assert!(!wanted(None, &on(&["no-partly"]), None, "partly", &[]), "Partly there left out");
        assert!(!wanted(None, &on(&["no-requested"]), None, "requested", &[]), "Requested left out");
        assert!(wanted(None, &on(&["no-in", "no-partly", "no-requested"]), None, "missing", &[]), "what is not here stays");
        assert!(!wanted(Some("partly"), &[], None, "in", &[]) && wanted(Some("in,partly"), &[], Some("blue"), "in", &["Blue Lines"]), "?status= and ?q= as before");
    }
}
