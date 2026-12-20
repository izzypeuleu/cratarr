//! Single-track replacement (0.9.8, the owner): a track an album lacks, or one to replace, fetched on its own when the
//! whole album cannot be had. One track at a time, never bulk (the March 2026 lesson):
//! 1. the album's release from MusicBrainz, each of its tracks with the file that holds it, or none (`release`);
//! 2. one slskd search for one of them, from MusicBrainz's artist, title and length (`search`); the admin picks a file;
//! 3. the file fetched into its own folder under slskd's, moved out to Cratarr's staging at once, and gated (`fetch`):
//!    decoded whole without a damaged frame, within [`cratarr_assign::LENGTH_SLACK_MS`] of the recording, its sound
//!    without flaws (`analysis::flaws`, 0.10: lossless or of its bitrate by where its highs stop, no clicks, no pop at
//!    the end, not clipped), and named that recording by AcoustID at [`cratarr_outside::acoustid::SURE`] or more;
//! 4. "Add to album" (`add`): tagged from MusicBrainz and the album's own tags, named as its neighbours are, the cover
//!    inside, into the album's folder; a track it replaces goes to the trash. Undo (the run's, `undo_at`) puts it all back.
//!
//! A track can come from a file already on the server instead of a search (0.9.19, the owner: tracks found on old
//! drives): one in Cratarr's own folder under slskd's (`files`), copied into staging with the original left where it is
//! (`fetch_file`), then the same gate, the same Add to album, the same Undo. Its place on the album is the recording's
//! on the release, never its own tags'.
//!
//! The searches and fetches are kept on rows in the journal's file (DI-Q3 (a), RN's DQ5; `rows`): a restart answers a search made
//! before it, follows a fetch under way again by its batch, and keeps a staged file a fetch names; the percent stays in memory.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use cratarr_fetchers::{slskd::Candidate, slskd::Slskd};

use cratarr_outside::{app::track_fetch_turn::NotAsked, app::track_fetch_turn::Unfit};
use cratarr_records::{app::track_fetch_records::Have, app::track_fetch_records::ReleaseTrack, app::track_fetch_records::ReleaseView};
use super::requests_host::RequestsHost;
use cratarr_domain::twin::{self, Judgement};
use cratarr_records::app::track_fetch_records::release_of;

mod rows;
#[cfg(any(test, feature = "test-utils"))]
pub use rows::restarted;

/// Where the connection's choices are kept (user data's server choices, as Discogs' key).
pub const SLSKD_URL: &str = "slskd:url";
pub const SLSKD_KEY: &str = "slskd:key";
pub const SLSKD_FOLDER: &str = "slskd:folder";
/// A file's length within this of the release's track places it there (s), as `incomplete` places them.
const PLACE_SECS: i64 = 5;
/// How long a search is waited for at most.
const SEARCH_FOR: Duration = Duration::from_secs(60);
/// Reads of slskd that may fail in a row before a fetch is given up.
const READS: u32 = 15;
/// Between two looks at a search's state, at a transfer, and after a read that failed.
const SEARCHED_AGAIN: Duration = Duration::from_millis(if cfg!(any(test, feature = "test-utils")) { 10 } else { 1_000 });
const TRANSFER_AGAIN: Duration = Duration::from_millis(if cfg!(any(test, feature = "test-utils")) { 10 } else { 2_000 });
const READ_AGAIN: Duration = Duration::from_millis(if cfg!(any(test, feature = "test-utils")) { 0 } else { 4_000 });
/// How long a fetch may wait in an uploader's queue before it is given up.
const QUEUED_FOR: Duration = Duration::from_secs(30 * 60);
/// Staged files left from before (a restart, a fetch never added) go after this long.
const STAGED_FOR: Duration = Duration::from_secs(86_400);

// ---- Settings

/// slskd as set in Settings › Server: its address, key and completed-downloads folder (as Cratarr sees it).
#[derive(Clone)]
pub struct SlskdSet {
    pub url: String,
    pub key: String,
    pub folder: PathBuf,
}

fn choice(ud: &cratarr_store::userdata::UserData, k: &str) -> Result<Option<String>> {
    Ok(ud.import_choice(k)?.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
}

/// slskd's settings, where address, key and folder are all set.
pub fn slskd_set(ud: &cratarr_store::userdata::UserData) -> Result<Option<SlskdSet>> {
    Ok(match (choice(ud, SLSKD_URL)?, choice(ud, SLSKD_KEY)?, choice(ud, SLSKD_FOLDER)?) {
        (Some(url), Some(key), Some(folder)) => Some(SlskdSet { url, key, folder: PathBuf::from(folder) }),
        _ => None,
    })
}

fn served(sk: &crate::app::soulseek::Soulseek) -> Result<Arc<cratarr_served::serve::Serve>> {
    sk.served().context("Cratarr's own library is not open")
}

async fn slskd(sk: &crate::app::soulseek::Soulseek) -> Result<(Slskd, PathBuf)> {
    slskd_on()?;
    let ud = served(sk)?.userdata.clone();
    let set = cratarr_core::run::spawn_blocking(move || slskd_set(&ud)).await??.context("Soulseek is not set up: Settings › Server")?;
    Ok((Slskd::new(&set.url, &set.key)?, set.folder))
}

/// Whether slskd is switched on (Settings › Server). Off, it is away with no deadline (`SwitchedOff`, TN.12): no pause.
pub(crate) fn slskd_on() -> Result<()> {
    if cratarr_store::app::switches::is_on(cratarr_store::app::switches::SLSKD) { Ok(()) } else { Err(cratarr_outside::app::references_turn::SwitchedOff("Soulseek").into()) }
}

// ---- 1. The release

/// Each file at the release's track of its title with the closest length (within `PLACE_SECS`), each track once.
fn place(view: &mut ReleaseView, files: &[cratarr_base::app::renumber_base::Track]) {
    for f in files {
        let best = view
            .tracks
            .iter_mut()
            .filter(|t| t.have.is_none() && cratarr_domain::identity::same_title(&f.title, &t.title))
            .filter(|t| t.length_ms.is_none_or(|l| (l / 1000 - i64::from(f.secs)).abs() <= PLACE_SECS))
            .min_by_key(|t| t.length_ms.map_or(i64::MAX, |l| (l / 1000 - i64::from(f.secs)).abs()));
        if let Some(t) = best {
            t.have = Some(Have { source: cratarr_base::source::cratarr::KIND.id.to_string(), id: f.id.clone() });
            t.path = Some(f.path.clone());
        }
    }
}

/// The release an album's missing tracks are on: the one `incomplete` found holding it, else its files' own, else its
/// match's.
fn release_id_of(served: &cratarr_served::serve::Serve, album: &str) -> Result<Option<String>> {
    // Its row where it still fits the album (A3.4).
    let found = cratarr_base::app::incomplete_base::still_short(served)?.into_iter().find(|(a, _)| a == album).map(|(_, i)| i);
    if let Some(id) = found.and_then(|i| i.release_id) {
        return Ok(Some(id));
    }
    if let Some(own) = served.library.album_names(album)?.and_then(|p| p.0).filter(|m| cratarr_store::userdata::is_mbid(m)) {
        return Ok(Some(own));
    }
    Ok(served
        .userdata
        .album_matches(&[album.to_string()])?
        .remove(album)
        .and_then(|(_, j)| j)
        .and_then(|j| serde_json::from_str::<cratarr_domain::release_match::Match>(&j).ok())
        .map(|m| m.release))
}

/// The album's release, each track with the file that holds it, as its job kept it (LK.B2, LOOKUPS LK.0b: MusicBrainz is asked
/// only inside the release's job, never by a handler). None kept: its job begun (or the one running joined) and the asker told the
/// release isn't read yet; the page opens it and follows its task, as Replace does.
pub async fn release(sk: &Arc<crate::app::soulseek::Soulseek>, album: &str) -> Result<ReleaseView> {
    let s = served(sk)?;
    if let Some(view) = kept_release(sk, &s, album).await? {
        return Ok(view);
    }
    begin_release(sk, &s, album).await?;
    bail!(cratarr_domain::words::RELEASE_NOT_READ)
}

/// The album's release for the work that runs behind the pages (the bulk queue's searches): kept, else its job begun or joined and
/// waited for (bounded), then as it kept it. The read itself is the job's.
pub async fn release_read(sk: &Arc<crate::app::soulseek::Soulseek>, album: &str) -> Result<ReleaseView> {
    let s = served(sk)?;
    if let Some(view) = kept_release(sk, &s, album).await? {
        return Ok(view);
    }
    begin_release(sk, &s, album).await?;
    for _ in 0..(RELEASE_WAIT_SECS * 5) {
        if let Some(view) = kept_release(sk, &s, album).await? {
            return Ok(view);
        }
        if !cratarr_runner::runner().rows().iter().any(|r| r.kind == RELEASE_KIND) && kept_releases(sk).get(album).is_none() {
            // Its job ended without keeping it: its error is its task's.
            let failed = cratarr_runner::runner().follow(RELEASE_KIND, album, "").and_then(|t| t.error);
            bail!(failed.unwrap_or_else(|| cratarr_domain::words::RELEASE_NOT_READ.to_string()));
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    bail!(cratarr_domain::words::RELEASE_NOT_READ)
}

/// How long the work behind the pages waits for a release's job.
const RELEASE_WAIT_SECS: u64 = 600;

/// `then` with the album's release once its job has kept it (the bulk queue's add, LK.0b: answered at once, its tracks queued when
/// the read ends): kept already, at once. The read is the job's; the wait behind it asks nothing.
pub async fn when_read(sk: &Arc<crate::app::soulseek::Soulseek>, album: &str, then: impl FnOnce(ReleaseView) + Send + 'static) -> Result<()> {
    let s = served(sk)?;
    if let Some(view) = kept_release(sk, &s, album).await? {
        then(view);
        return Ok(());
    }
    begin_release(sk, &s, album).await?;
    let (album, sk) = (album.to_string(), sk.clone());
    cratarr_core::run::spawn(async move {
        match release_read(&sk, &album).await {
            Ok(view) => then(view),
            Err(e) => tracing::info!(target: "track_fetch", album = %album, "its release not read: {e:#}"),
        }
    });
    Ok(())
}

/// The album's release read by its job, Cratarr's own and keyed by the album (LK.B2's), begun where none runs; MusicBrainz switched
/// off refuses it in F1's words, asking nothing.
async fn begin_release(sk: &Arc<crate::app::soulseek::Soulseek>, served: &Arc<cratarr_served::serve::Serve>, album: &str) -> Result<()> {
    if !cratarr_store::app::switches::is_on(cratarr_store::app::switches::MUSICBRAINZ) {
        return Err(cratarr_outside::app::references_turn::SwitchedOff("MusicBrainz").into());
    }
    let (s, a) = (served.clone(), album.to_string());
    let id = cratarr_core::run::spawn_blocking(move || release_id_of(&s, &a)).await??.context("This album has no MusicBrainz release yet")?;
    match cratarr_runner::runner().begin_keyed(RELEASE_KIND, album, None) {
        Ok(handle) => {
            let (key, sk) = (album.to_string(), sk.clone());
            let outside = served.outside();
            cratarr_runner::jobs::run(Arc::new(handle), move |running| async move {
                // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
                let by = cratarr_outside::app::outside::By::job(&outside, running.job());
                let view = release_of(&read_release(id, by).await?);
                let tracks = view.tracks.len();
                kept_releases(&sk).insert(key, (cratarr_store::app::moment::now_secs(), view));
                Ok(serde_json::json!({ "tracks": tracks }))
            })
            .map_err(anyhow::Error::msg)?;
            Ok(())
        }
        // One read of this album runs already: joined, not doubled.
        Err(Ok(_)) => Ok(()),
        Err(Err(words)) => bail!(words),
    }
}

/// A release read for a Replace, Cratarr's own job on the runner (SCENARIOS-LOOKUPS LK.B2): begun by an administrator's open,
/// keyed by the album (another album's read is another key, never refused), followed by its openers (N8).
pub const RELEASE_KIND: &str = "release";
/// How long a release read stays kept (LK.B2, the builder's): an hour, longer than a Replace's searches, fetches and adds take,
/// and as long as the runner keeps its job's end for the pages that follow it.
pub const RELEASE_KEPT_SECS: i64 = 3600;

/// The releases read by their jobs, by album: when, and the release as MusicBrainz gave it (its tracks placed at each read).
fn kept_releases(sk: &Arc<crate::app::soulseek::Soulseek>) -> std::sync::MutexGuard<'_, HashMap<String, (i64, ReleaseView)>> {
    sk.releases.lock().unwrap_or_else(|e| e.into_inner())
}

/// The release kept for `album` within its time, each track with the file that holds it now (LK.B2: a GET reads only what is
/// kept, and asks nothing). None: not read yet, or read too long ago.
pub async fn kept_release(sk: &Arc<crate::app::soulseek::Soulseek>, served: &Arc<cratarr_served::serve::Serve>, album: &str) -> Result<Option<ReleaseView>> {
    let now = cratarr_store::app::moment::now_secs();
    let kept = kept_releases(sk).get(album).filter(|(at, _)| now - at < RELEASE_KEPT_SECS).map(|(_, v)| v.clone());
    let Some(mut view) = kept else { return Ok(None) };
    let (s, a) = (served.clone(), album.to_string());
    let files = cratarr_core::run::spawn_blocking(move || cratarr_base::app::renumber_base::tracks_of_in(&s, &a)).await??.0;
    place(&mut view, &files);
    Ok(Some(view))
}

/// What an open of a release answers (LK.B2, R-M2): the release kept, at once; or the task of its job, begun or joined.
pub enum ReleaseOpened {
    Kept(ReleaseView),
    Reading(cratarr_runner::jobs::Task),
}

/// An administrator's open of the album's release (LK.B2): the kept release answers at once; else its job, Cratarr's own and
/// keyed by the album, is begun (or one running joined) and followed by `account`, reading MusicBrainz on its turn. MusicBrainz
/// switched off refuses it in F1's words, asking nothing. The handler never waits on MusicBrainz.
pub async fn open_release(sk: &Arc<crate::app::soulseek::Soulseek>, served: &Arc<cratarr_served::serve::Serve>, album: &str, account: &str) -> Result<ReleaseOpened> {
    if let Some(view) = kept_release(sk, served, album).await? {
        return Ok(ReleaseOpened::Kept(view));
    }
    // Begun, or one running joined (another administrator's open): followed, not doubled.
    begin_release(sk, served, album).await?;
    cratarr_runner::runner().follow(RELEASE_KIND, album, account).map(ReleaseOpened::Reading).context("The task went missing.")
}

/// A release as MusicBrainz gives it, with its recordings and their credits, and its release group, which MusicBrainz gives only
/// when asked (#2): on MusicBrainz's turn, at its web service (a test's App's fake where it has one, G4).
async fn read_release(id: String, by: cratarr_outside::app::outside::By) -> Result<Value> {
    Ok(cratarr_outside::app::musicbrainz::get(format!("{}/release/{id}?inc=recordings+artist-credits+release-groups&fmt=json", cratarr_records::app::discover::mb_ws(&by)), by).await?.error_for_status()?.json().await?)
}

/// Tests: the releases kept so far forgotten (an open reads its release again).
#[cfg(any(test, feature = "test-utils"))]
pub fn forget_kept_releases(sk: &Arc<crate::app::soulseek::Soulseek>) {
    kept_releases(sk).clear();
}

// ---- 2. Searching

/// What a search is for.
#[derive(Debug, Clone)]
struct Wanted {
    album: String,
    track: ReleaseTrack,
    /// The track it replaces.
    replace: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Searching {
    Searching,
    Done,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "TrackSearch"))]
pub struct SearchView {
    #[cfg_attr(any(test, feature = "test-utils"), ts(inline))]
    pub state: Searching,
    pub candidates: Vec<Candidate>,
    pub bandcamp: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub why: Option<String>,
    /// Failed: what its failure comes to (TN.1), so the bulk intake holds a track whose source could not answer for it.
    #[serde(skip)]
    pub failure: Option<cratarr_domain::failures::Failure>,
}

struct SearchJob {
    wanted: Wanted,
    view: SearchView,
    /// The account that started it (A4), its row's asker through every update; none, Cratarr's own.
    asked_by: Option<String>,
}

// ---- 3. Fetching

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Fetching {
    Queued,
    Downloading,
    Checking,
    Passed,
    Refused,
    Added,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "TrackFetch"))]
pub struct FetchView {
    #[cfg_attr(any(test, feature = "test-utils"), ts(inline))]
    pub state: Fetching,
    pub percent: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub why: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub score: Option<f32>,
    /// Refused: what its refusal comes to (TN.1). For want of an answer (away, or paused: [`NotAsked`], slskd's) nothing is known
    /// of the file or its user: the page reads it as any refusal, with its why; the bulk intake holds its track and blames no one.
    #[serde(skip)]
    pub failure: Option<cratarr_domain::failures::Failure>,
}

struct FetchJob {
    wanted: Wanted,
    view: FetchView,
    staged: Option<PathBuf>,
    /// The candidate fetched, and slskd's batch it is fetched under (what a start follows it again by).
    candidate: Option<(Candidate, String)>,
    /// The account that started it (A4), its row's asker through every update; none, Cratarr's own.
    asked_by: Option<String>,
}

#[derive(Default)]
pub(crate) struct Jobs {
    searches: HashMap<String, SearchJob>,
    fetches: HashMap<String, FetchJob>,
}

/// The searches and fetches of `sk`, changed by `f` (read from its journal's rows at first use).
fn jobs<T>(sk: &Arc<crate::app::soulseek::Soulseek>, f: impl FnOnce(&mut Jobs) -> T) -> T {
    f(sk.jobs.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| rows::load(sk)))
}

fn new_id() -> String {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).expect("the operating system's random source");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// What Soulseek is asked: the artist and title as words (its search matches words; punctuation only hinders).
fn query(artist: &str, title: &str) -> String {
    let words = |s: &str| s.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>();
    format!("{} {}", words(artist), words(title)).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The release's track of `recording`: its place (disc, number) and tags are the release's, whatever a file says.
fn track_of(view: ReleaseView, recording: &str, replacing: bool) -> Result<ReleaseTrack> {
    let track = view.tracks.into_iter().find(|t| t.recording == recording).context("That recording is not on the album's release")?;
    if !replacing && track.have.is_some() {
        bail!("The album has that track already");
    }
    Ok(track)
}

/// What a search or a file is for: the album's track of `recording`, on its release as kept (a handler's: none kept, refused while
/// its job reads it).
async fn want(sk: &Arc<crate::app::soulseek::Soulseek>, album: &str, recording: &str, replace: Option<String>) -> Result<Wanted> {
    let track = track_of(release(sk, album).await?, recording, replace.is_some())?;
    Ok(Wanted { album: album.to_string(), track, replace })
}

/// Starts a search for the album's track of `recording`; its id. Its release is the one kept (LK.0b: the handler asks MusicBrainz
/// nothing).
pub async fn search(sk: &Arc<crate::app::soulseek::Soulseek>, album: &str, recording: &str, replace: Option<String>, acting: &cratarr_core::serve::who::Acting) -> Result<String> {
    let wanted = want(sk, album, recording, replace).await?;
    let (slskd, _) = slskd(sk).await?;
    Ok(searching(sk, wanted, slskd, acting))
}

/// [`search`] for the work behind the pages (the bulk queue's worker): its release kept, else read by its job and waited for.
pub async fn search_reading(sk: &Arc<crate::app::soulseek::Soulseek>, album: &str, recording: &str, acting: &cratarr_core::serve::who::Acting) -> Result<String> {
    let track = track_of(release_read(sk, album).await?, recording, false)?;
    let (slskd, _) = slskd(sk).await?;
    Ok(searching(sk, Wanted { album: album.to_string(), track, replace: None }, slskd, acting))
}

/// Tests: a search for the album's `track` started through this slskd, as [`search`] starts one (its release and slskd as the test
/// has them); its id.
#[cfg(any(test, feature = "test-utils"))]
pub fn search_through(sk: &Arc<crate::app::soulseek::Soulseek>, album: &str, track: ReleaseTrack, slskd: Slskd, acting: &cratarr_core::serve::who::Acting) -> String {
    searching(sk, Wanted { album: album.to_string(), track, replace: None }, slskd, acting)
}

/// The search for `wanted` started through this slskd, its answers kept as they come; its id.
fn searching(sk: &Arc<crate::app::soulseek::Soulseek>, wanted: Wanted, slskd: Slskd, acting: &cratarr_core::serve::who::Acting) -> String {
    let text = query(&wanted.track.artist, &wanted.track.title);
    let bandcamp = format!("https://bandcamp.com/search?q={}&item_type=t", text.replace(' ', "+"));
    let id = new_id();
    let length_ms = wanted.track.length_ms;
    jobs(sk, |j| {
        let s = SearchJob { wanted, view: SearchView { state: Searching::Searching, candidates: Vec::new(), bandcamp, why: None, failure: None }, asked_by: acting.account().map(ToString::to_string) };
        rows::keep_search(sk, &id, &s);
        j.searches.insert(id.clone(), s);
    });
    let (job, sk) = (id.clone(), sk.clone());
    cratarr_core::run::spawn(async move {
        let found = searched_through(&slskd, &text, length_ms).await;
        jobs(&sk, |j| {
            if let Some(s) = j.searches.get_mut(&job) {
                match found {
                    Ok(c) => (s.view.state, s.view.candidates) = (Searching::Done, c),
                    Err(e) => (s.view.state, s.view.why, s.view.failure) = (Searching::Failed, Some(cratarr_outside::app::turn::said(&e)), Some(cratarr_outside::app::turn::class(&e))),
                }
                rows::keep_search(&sk, &job, s);
            }
        });
    });
    id
}

/// A single track's search through this slskd: its candidates, FLAC and MP3 only (the library's formats, which Cratarr writes tags
/// into).
async fn searched_through(slskd: &Slskd, text: &str, length_ms: Option<i64>) -> Result<Vec<Candidate>> {
    let sid = slskd.search(text).await?;
    let started = std::time::Instant::now();
    while !slskd.searched(&sid).await? && started.elapsed() < SEARCH_FOR {
        tokio::time::sleep(SEARCHED_AGAIN).await;
    }
    let answers = slskd.answers(&sid).await;
    slskd.forget(&sid).await;
    Ok(cratarr_fetchers::slskd::candidates(answers?, length_ms).into_iter().filter(|c| matches!(c.format.as_str(), "flac" | "mp3")).enumerate().map(|(i, c)| Candidate { id: i, ..c }).collect())
}

pub fn search_view(sk: &Arc<crate::app::soulseek::Soulseek>, id: &str) -> Option<SearchView> {
    jobs(sk, |j| j.searches.get(id).map(|s| s.view.clone()))
}

/// Fetches one of a search's candidates; the fetch's id.
pub async fn fetch(sk: &Arc<crate::app::soulseek::Soulseek>, search: &str, candidate: usize, acting: &cratarr_core::serve::who::Acting, by: cratarr_outside::app::outside::By) -> Result<String> {
    let (wanted, c) = chosen(sk, search, candidate)?;
    let (slskd, folder) = slskd(sk).await?;
    let s = served(sk)?;
    let staging = Path::new(s.data_dir.as_deref().context("Cratarr's data folder is needed")?).join("track-fetch");
    let gated = {
        let sk = sk.clone();
        move |file: PathBuf, track: ReleaseTrack| async move { gate(&sk, &file, &track, by).await }
    };
    fetching(sk, wanted, c, slskd, folder, staging, gated, acting).await
}

/// Tests elsewhere: a single file of `user`'s fetched as [`fetch`] fetches one (single-track fetch, and the bulk queue through it),
/// through this slskd; the fetch's id.
#[cfg(any(test, feature = "test-utils"))]
pub async fn fetch_through_for_tests(sk: &Arc<crate::app::soulseek::Soulseek>, slskd: &Slskd, folder: PathBuf, staging: PathBuf, user: &str, file: cratarr_fetchers::slskd::Offered, acting: &cratarr_core::serve::who::Acting, by: cratarr_outside::app::outside::By) -> Result<String> {
    let wanted = Wanted { album: "al-1".into(), track: track_for(1, 1, "Slack Water", "Glass Harbour", None, ""), replace: None };
    let c = Candidate { id: 0, user: user.into(), file: file.filename.clone(), format: "flac".into(), lossless: true, bitrate: None, sample_rate: None, bit_depth: None, size: file.size, length_ms: None, free_slot: true, queue: 0, speed: 1, offered: file };
    let gated = {
        let sk = sk.clone();
        move |file: PathBuf, track: ReleaseTrack| async move { gate(&sk, &file, &track, by).await }
    };
    fetching(sk, wanted, c, slskd.clone(), folder, staging, gated, acting).await
}

/// Tests: [`fetch`] through this slskd, its completed-downloads folder and this staging, the file gated by `gate`.
#[cfg(any(test, feature = "test-utils"))]
pub async fn fetch_through<G, Fut>(sk: &Arc<crate::app::soulseek::Soulseek>, search: &str, candidate: usize, slskd: Slskd, folder: PathBuf, staging: PathBuf, gate: G, acting: &cratarr_core::serve::who::Acting) -> Result<String>
where
    G: FnOnce(PathBuf, ReleaseTrack) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<f32>> + Send + 'static,
{
    let (wanted, c) = chosen(sk, search, candidate)?;
    fetching(sk, wanted, c, slskd, folder, staging, gate, acting).await
}

/// Tests elsewhere: a fetch of `track` for `album` (in place of the track `replace` where it is a better copy) that passed its check,
/// its file staged at `staged`, as a finished fetch leaves one to Add; its id.
#[cfg(any(test, feature = "test-utils"))]
pub fn passed_for_tests(sk: &Arc<crate::app::soulseek::Soulseek>, album: &str, track: ReleaseTrack, replace: Option<String>, staged: PathBuf) -> String {
    let id = new_id();
    let wanted = Wanted { album: album.into(), track, replace };
    let view = FetchView { state: Fetching::Passed, percent: 100.0, why: None, score: Some(1.0), failure: None };
    jobs(sk, |j| j.fetches.insert(id.clone(), FetchJob { wanted, view, staged: Some(staged), candidate: None, asked_by: None }));
    id
}

/// A search's candidate, and what the search was for.
fn chosen(sk: &Arc<crate::app::soulseek::Soulseek>, search: &str, candidate: usize) -> Result<(Wanted, Candidate)> {
    jobs(sk, |j| {
        let s = j.searches.get(search)?;
        Some((s.wanted.clone(), s.view.candidates.iter().find(|c| c.id == candidate)?.clone()))
    })
    .context("That search is gone; search again")
}

/// The candidate `c` fetched through this slskd (its POST in slskd's lane) into its completed-downloads `folder`, moved into `staging`
/// as it completes, then gated by `gate`; the fetch's id.
async fn fetching<G, Fut>(sk: &Arc<crate::app::soulseek::Soulseek>, wanted: Wanted, c: Candidate, slskd: Slskd, folder: PathBuf, staging: PathBuf, gate: G, acting: &cratarr_core::serve::who::Acting) -> Result<String>
where
    G: FnOnce(PathBuf, ReleaseTrack) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<f32>> + Send + 'static,
{
    tidy(sk, &staging);
    let batch = slskd.fetch(&c.user, &c.offered).await?;
    let id = new_id();
    jobs(sk, |j| {
        let f = FetchJob { wanted: wanted.clone(), view: FetchView { state: Fetching::Queued, percent: 0.0, why: None, score: None, failure: None }, staged: None, candidate: Some((c.clone(), batch.clone())) , asked_by: acting.account().map(ToString::to_string) };
        rows::keep_fetch(sk, &id, &f);
        j.fetches.insert(id.clone(), f);
    });
    cratarr_core::run::spawn(followed(sk.clone(), id.clone(), wanted.track, c, batch, slskd, folder, staging, gate));
    Ok(id)
}

/// A fetch followed by its batch until slskd has it whole, moved into its staging and gated: its state kept on its row as it changes
/// (never its percent: R7), told to whoever listens.
#[allow(clippy::too_many_arguments)]
async fn followed<G, Fut>(
    sk: Arc<crate::app::soulseek::Soulseek>,
    job: String,
    track: ReleaseTrack,
    c: Candidate,
    batch: String,
    slskd: Slskd,
    folder: PathBuf,
    staging: PathBuf,
    gate: G,
) where
    G: FnOnce(PathBuf, ReleaseTrack) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<f32>> + Send + 'static,
{
    let sk = &sk;
    let set = |f: &dyn Fn(&mut FetchJob)| {
        let changed = jobs(sk, |j| {
            j.fetches.get_mut(&job).map(|x| {
                let before = (x.view.state.clone(), x.view.percent.round());
                f(x);
                if before.0 != x.view.state {
                    rows::keep_fetch(sk, &job, x);
                }
                before != (x.view.state.clone(), x.view.percent.round())
            })
        });
        if changed == Some(true) {
            tell(sk, &job);
        }
    };
    let got = follow(&slskd, &c, &batch, &folder, &staging.join(&job), &|p| {
        set(&|f| (f.view.state, f.view.percent) = (if p > 0.0 { Fetching::Downloading } else { Fetching::Queued }, p));
    })
    .await;
    let staged = match got {
        Ok(p) => p,
        Err(e) => {
            set(&|f| (f.view.state, f.view.why, f.view.failure) = (Fetching::Refused, Some(cratarr_outside::app::turn::said(&e)), Some(cratarr_outside::app::turn::class(&e))));
            return;
        }
    };
    set(&|f| (f.view.state, f.view.percent, f.staged) = (Fetching::Checking, 100.0, Some(staged.clone())));
    checked(sk, &job, gate(staged, track).await);
}

/// At a start (RN's DQ3, DQ5): every fetch kept under way followed again by its batch (no new POST), one being checked heard again on
/// its staged file. Through the server's slskd and staging.
pub async fn resume(sk: &Arc<crate::app::soulseek::Soulseek>, job: cratarr_core::run::job::Job) {
    // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
    let by = cratarr_outside::app::outside::By::job(sk.outside(), &job);
    if jobs(sk, |j| rows::under_way(j)).is_empty() {
        return;
    }
    let (Ok((slskd, folder)), Ok(s)) = (slskd(sk).await, served(sk)) else {
        tracing::warn!(target: "library", "the single fetches under way wait: slskd is not set up");
        return;
    };
    let Some(staging) = s.data_dir.as_deref().map(|d| Path::new(d).join("track-fetch")) else { return };
    let gated = {
        let sk = sk.clone();
        move |file: PathBuf, track: ReleaseTrack| {
            let (sk, by) = (sk.clone(), by.clone());
            async move { gate(&sk, &file, &track, by).await }
        }
    };
    resume_through(sk, slskd, folder, staging, gated);
}

/// [`resume`] through this slskd, its folder and this staging, each file gated by `gate` (the tests' stands in).
pub fn resume_through<G, Fut>(sk: &Arc<crate::app::soulseek::Soulseek>, slskd: Slskd, folder: PathBuf, staging: PathBuf, gate: G)
where
    G: Fn(PathBuf, ReleaseTrack) -> Fut + Clone + Send + 'static,
    Fut: std::future::Future<Output = Result<f32>> + Send + 'static,
{
    for (id, c, batch, track, staged, state) in jobs(sk, |j| rows::under_way(j)) {
        match (state, staged.filter(|p| p.exists())) {
            (Fetching::Checking, Some(file)) => {
                let (gate, sk) = (gate.clone(), sk.clone());
                cratarr_core::run::spawn(async move { checked(&sk, &id, gate(file, track).await) });
            }
            _ => {
                tracing::info!(target: "library", fetch = %id, batch = %batch, "a single fetch under way followed again by its batch");
                cratarr_core::run::spawn(followed(sk.clone(), id, track, c, batch, slskd.clone(), folder.clone(), staging.clone(), gate.clone()));
            }
        }
    }
}

/// A fetch's check heard: passed with its score, or refused with why and what that comes to (TN.1). Told to whoever listens.
fn checked(sk: &Arc<crate::app::soulseek::Soulseek>, id: &str, verdict: Result<f32>) {
    jobs(sk, |j| {
        if let Some(f) = j.fetches.get_mut(id) {
            match &verdict {
                Ok(score) => (f.view.state, f.view.score) = (Fetching::Passed, Some(*score)),
                Err(e) => (f.view.state, f.view.why, f.view.failure) = (Fetching::Refused, Some(cratarr_outside::app::turn::said(e)), Some(cratarr_outside::app::turn::class(e))),
            }
            rows::keep_fetch(sk, id, f);
        }
    });
    tell(sk, id);
}

/// A fetch whose check could not be asked (AcoustID away, or paused: no verdict) checked again on its staged file, nothing fetched
/// again (TN.7: the bulk intake's track held at its check). Whether there was one to check.
pub fn check_again(sk: &Arc<crate::app::soulseek::Soulseek>, id: &str, by: cratarr_outside::app::outside::By) -> bool {
    let gated = {
        let sk = sk.clone();
        move |file: PathBuf, track: ReleaseTrack| async move { gate(&sk, &file, &track, by).await }
    };
    check_again_with(sk, id, gated)
}

/// [`check_again`], the file gated by `gate` (the tests' stands in).
pub fn check_again_with<G, Fut>(sk: &Arc<crate::app::soulseek::Soulseek>, id: &str, gate: G) -> bool
where
    G: FnOnce(PathBuf, ReleaseTrack) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<f32>> + Send + 'static,
{
    use cratarr_domain::failures::Failure;
    let unanswered = |f: &FetchJob| f.view.state == Fetching::Refused && matches!(f.view.failure, Some(Failure::Away(_) | Failure::Paused { .. }));
    let again = jobs(sk, |j| {
        let f = j.fetches.get_mut(id).filter(|f| unanswered(f))?;
        let staged = f.staged.clone().filter(|p| p.exists())?;
        (f.view.state, f.view.why, f.view.failure) = (Fetching::Checking, None, None);
        rows::keep_fetch(sk, id, f);
        Some((staged, f.wanted.track.clone()))
    });
    let Some((staged, track)) = again else { return false };
    tell(sk, id);
    let (job, sk) = (id.to_string(), sk.clone());
    cratarr_core::run::spawn(async move { checked(&sk, &job, gate(staged, track).await) });
    true
}

/// Whether a fetch's file is staged: fetched whole and moved out of slskd's folder, its check begun.
pub fn staged(sk: &Arc<crate::app::soulseek::Soulseek>, id: &str) -> bool {
    jobs(sk, |j| j.fetches.get(id).and_then(|f| f.staged.as_deref()).is_some_and(Path::exists))
}

/// A fetch's state as it changes, for the live channel (`fetch`: its id with its state).
#[derive(Debug, Clone, Serialize)]
pub struct Told {
    pub id: String,
    #[serde(flatten)]
    pub view: FetchView,
}

pub fn subscribe(sk: &Arc<crate::app::soulseek::Soulseek>) -> tokio::sync::broadcast::Receiver<Told> {
    sk.told.subscribe()
}

/// The fetch changed: told to whoever listens.
fn tell(sk: &Arc<crate::app::soulseek::Soulseek>, id: &str) {
    if let Some(view) = fetch_view(sk, id) {
        let _ = sk.told.send(Told { id: id.to_string(), view });
    }
}

pub fn fetch_view(sk: &Arc<crate::app::soulseek::Soulseek>, id: &str) -> Option<FetchView> {
    jobs(sk, |j| j.fetches.get(id).map(|f| f.view.clone()))
}

/// A refused fetch's staged file set aside with why (0.15), in the data folder's `track-intake-set-aside`: the file and
/// a note beside it (`<name>.why.txt`). Where it went; none without a staged file.
pub fn set_aside(sk: &Arc<crate::app::soulseek::Soulseek>, id: &str, why: &str) -> Option<String> {
    let staged = jobs(sk, |j| j.fetches.get(id).and_then(|f| f.staged.clone()))?;
    let data = served(sk).ok()?.data_dir.clone()?;
    let to = data.join("track-intake-set-aside").join(id);
    std::fs::create_dir_all(&to).ok()?;
    let name = staged.file_name()?.to_owned();
    if std::fs::rename(&staged, to.join(&name)).is_err() {
        std::fs::copy(&staged, to.join(&name)).ok()?;
    }
    std::fs::write(to.join(format!("{}.why.txt", name.to_string_lossy())), why).ok()?;
    Some(to.join(name).display().to_string())
}

/// The file staged and the fetch forgotten (a refused one dropped, or one the admin does not want).
pub fn drop_fetch(sk: &Arc<crate::app::soulseek::Soulseek>, id: &str) {
    rows::forget(sk, rows::FETCHES, id);
    if let Some(f) = jobs(sk, |j| j.fetches.remove(id))
        && let Some(dir) = f.staged.as_deref().and_then(Path::parent)
    {
        std::fs::remove_dir_all(dir).ok();
    }
}

/// Follows the transfer until it is done; the file moved to `stage`, and slskd's record of it taken away.
async fn follow(slskd: &Slskd, c: &Candidate, batch: &str, folder: &Path, stage: &Path, told: &(dyn Fn(f64) + Sync)) -> Result<PathBuf> {
    let started = std::time::Instant::now();
    let mut failed_reads = 0;
    let t = loop {
        // A read of slskd that fails once is not the end of the fetch (0.15): only `READS` in a row.
        let t = match slskd.transfer(batch).await {
            Ok(t) => {
                failed_reads = 0;
                t
            }
            // slskd busy (a 429 from a proxy before it): read again, and no failed read (M2).
            Err(e) if e.is::<cratarr_domain::failures::Busy>() => {
                tokio::time::sleep(READ_AGAIN).await;
                continue;
            }
            Err(e) => {
                failed_reads += 1;
                if failed_reads >= READS {
                    return Err(e);
                }
                tokio::time::sleep(READ_AGAIN).await;
                continue;
            }
        };
        if t.done() {
            break t;
        }
        if t.percent_complete <= 0.0 && started.elapsed() > QUEUED_FOR {
            slskd.drop_transfer(&c.user, &t.id).await;
            bail!("{} did not send it", c.user);
        }
        told(t.percent_complete);
        tokio::time::sleep(TRANSFER_AGAIN).await;
    };
    if !t.succeeded() {
        slskd.drop_transfer(&c.user, &t.id).await;
        bail!("The download failed{}", t.exception.map(|e| format!(": {e}")).unwrap_or_default());
    }
    let dir = folder.join(cratarr_fetchers::slskd::FOLDER).join(batch);
    let name = cratarr_fetchers::slskd::base_name(&c.file).to_string();
    let (dir2, stage2) = (dir.clone(), stage.to_path_buf());
    let staged = cratarr_core::run::spawn_blocking(move || -> Result<PathBuf> {
        let from = std::fs::read_dir(&dir2)
            .with_context(|| format!("Soulseek's folder {} cannot be read", dir2.display()))?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.is_file())
            .with_context(|| format!("{name} is not in Soulseek's folder"))?;
        std::fs::create_dir_all(&stage2)?;
        let to = stage2.join(from.file_name().context("no file name")?);
        if std::fs::rename(&from, &to).is_err() {
            std::fs::copy(&from, &to).context("moving it out of Soulseek's folder")?;
            std::fs::remove_file(&from).ok();
        }
        std::fs::remove_dir(&dir2).ok();
        Ok(to)
    })
    .await??;
    slskd.drop_transfer(&c.user, &t.id).await;
    Ok(staged)
}

/// Staged files of fetches gone (a restart) or never added, taken away after a day.
fn tidy(sk: &Arc<crate::app::soulseek::Soulseek>, staging: &Path) {
    let Ok(entries) = std::fs::read_dir(staging) else { return };
    for e in entries.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > STAGED_FOR);
        let known = jobs(sk, |j| rows::named(j, &e.file_name().to_string_lossy()));
        if old && !known {
            std::fs::remove_dir_all(e.path()).ok();
        }
    }
}

/// The gate: decoded whole, of the recording's length, its sound without flaws, and the recording by AcoustID; its
/// score.
async fn gate(sk: &Arc<crate::app::soulseek::Soulseek>, file: &Path, track: &ReleaseTrack, by: cratarr_outside::app::outside::By) -> Result<f32> {
    gate_with(file, track, |print| looked_up(sk, print, by.clone()), |recording| asked_prints(sk, recording, by.clone())).await
}

/// A release's track as a record fetched whole knows it (0.15): no file holds it yet.
pub fn track_for(disc: u32, position: u32, title: &str, artist: &str, length_ms: Option<i64>, recording: &str) -> ReleaseTrack {
    ReleaseTrack {
        disc,
        position,
        title: title.to_string(),
        artist: artist.to_string(),
        length_ms,
        recording: recording.to_string(),
        have: None,
        track_id: String::new(),
        artist_id: None,
        path: None,
        groups: Vec::new(),
        prints: Default::default(),
    }
}

/// The gate for a release's track (a record fetched whole, 0.15: Soulseek's check): as [`gate`], but AcoustID is not asked while
/// background reading is paused (Y7): the file is not judged (`NotAsked`), and its record holds at its check. And what its sound
/// was heard to have refuses it only when it is a fault (SK5, the owner 2026-11-19: `refused_for_soulseek`): clipping, clicks and a
/// pop at the very end are notes, which its arrival's card in Incoming shows.
#[cfg(any(test, feature = "test-utils"))]
pub async fn gate_track(sk: &Arc<crate::app::soulseek::Soulseek>, file: &Path, track: &ReleaseTrack, by: cratarr_outside::app::outside::By) -> Result<f32> {
    gate_track_with(file, track, |print| looked_up(sk, print, by.clone()), |recording| asked_prints(sk, recording, by.clone())).await
}

/// Soulseek's gate for a file, as [`gate_track_with`], with the notes its sound was heard to have (`Findings::notes()`: clipping,
/// clicks, a pop at the very end), which pass it and show on its arrival (SK6.3), `lookup` asked what AcoustID knows of it. Read
/// inside the check's turn at the background pace, which gave it room for a check (`check_while_as`): no second wait for room (one
/// place past the reserve, issue #12; 2026-12-20's stall, where the second wait never ended and held the pace's one turn).
pub(super) async fn gate_track_noted<F, Fut, A, AF>(file: &Path, track: &ReleaseTrack, lookup: F, ask: A) -> Result<(f32, Option<String>)>
where
    F: FnOnce(cratarr_outside::acoustid::Print) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<cratarr_outside::acoustid::Found>>>,
    A: FnOnce(String) -> AF,
    AF: std::future::Future<Output = Result<bool>>,
{
    let print = heard(file).await?;
    let heard = print.flaws.notes();
    // What its sound was heard to have, and how AcoustID's word was taken (a twin, a recording with no fingerprints: SKR1.3, SKR1.5).
    let (score, judged_as) = judged(print, track, refused_for_soulseek, lookup, ask).await?;
    let notes = [heard, judged_as].into_iter().flatten().collect::<Vec<_>>();
    Ok((score, (!notes.is_empty()).then(|| notes.join("; "))))
}

/// [`gate_track`], with the notes its sound was heard to have (`gate_track_noted`).
pub(super) async fn gate_track_and_notes(sk: &Arc<crate::app::soulseek::Soulseek>, file: &Path, track: &ReleaseTrack, by: cratarr_outside::app::outside::By) -> Result<(f32, Option<String>)> {
    gate_track_noted(file, track, |print| unless_paused(|p| looked_up(sk, p, by.clone()), print), |recording| asked_prints(sk, recording, by.clone())).await
}

/// Whether AcoustID has fingerprints of a requested recording (SKR1.5), asked through the door as installed, as AcoustID's lookup is.
fn asked_prints(sk: &crate::app::soulseek::Soulseek, recording: String, by: cratarr_outside::app::outside::By) -> impl std::future::Future<Output = Result<bool>> + Send + 'static {
    cratarr_records::app::references_door::prints(sk.served().as_deref(), recording, by)
}

/// Tests: the fingerprints asked of the door as installed (their stand-in), as `looked_up` asks it for a server-less Soulseek.
#[cfg(any(test, feature = "test-utils"))]
pub fn door_prints(recording: String) -> impl std::future::Future<Output = Result<bool>> + Send + 'static {
    cratarr_records::app::references_door::prints(None, recording, cratarr_outside::app::outside::By::for_tests())
}

/// [`gate_track`], asking `lookup` what AcoustID knows of the file, background reading's switch with it (the tests' stand in for
/// AcoustID).
#[cfg(any(test, feature = "test-utils"))]
pub(crate) async fn gate_track_with<F, Fut, A, AF>(file: &Path, track: &ReleaseTrack, lookup: F, ask: A) -> Result<f32>
where
    F: FnOnce(cratarr_outside::acoustid::Print) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<cratarr_outside::acoustid::Found>>>,
    A: FnOnce(String) -> AF,
    AF: std::future::Future<Output = Result<bool>>,
{
    judge_track(printed(file).await?, track, |print| unless_paused(lookup, print), ask).await
}

/// [`gate_track`]'s verdict on a file already heard (`print`): Soulseek's tests script what their files were heard to have.
pub(super) async fn judge_track<F, Fut, A, AF>(print: cratarr_outside::acoustid::Print, track: &ReleaseTrack, lookup: F, ask: A) -> Result<f32>
where
    F: FnOnce(cratarr_outside::acoustid::Print) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<cratarr_outside::acoustid::Found>>>,
    A: FnOnce(String) -> AF,
    AF: std::future::Future<Output = Result<bool>>,
{
    Ok(judged(print, track, refused_for_soulseek, lookup, ask).await?.0)
}

/// AcoustID asked through `lookup`, unless background reading is paused (Y7): then asked nothing, saying so.
async fn unless_paused<F, Fut>(lookup: F, print: cratarr_outside::acoustid::Print) -> Result<Vec<cratarr_outside::acoustid::Found>>
where
    F: FnOnce(cratarr_outside::acoustid::Print) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<cratarr_outside::acoustid::Found>>>,
{
    if cratarr_store::app::switches::background_paused() {
        bail!(cratarr_store::app::switches::PAUSED);
    }
    lookup(print).await
}

/// slskd as set, switched on: its client and its completed-downloads folder (as Cratarr sees it).
pub async fn slskd_ready(sk: &crate::app::soulseek::Soulseek) -> Result<(Slskd, PathBuf)> {
    slskd(sk).await
}

/// What AcoustID knows of a file, asked through the door as installed (CU15: `references_door`, with the server's key).
fn looked_up(sk: &crate::app::soulseek::Soulseek, print: cratarr_outside::acoustid::Print, by: cratarr_outside::app::outside::By) -> impl std::future::Future<Output = Result<Vec<cratarr_outside::acoustid::Found>>> + Send + 'static {
    cratarr_records::app::references_door::recordings(sk.served().as_deref(), print, by)
}

/// [`gate`], asking `lookup` what AcoustID knows of the file (the tests' stands in for AcoustID). The intake's check (a single fetch's,
/// the bulk queue's): its file read at the one pace of background reads (`paced_print`), AcoustID asked after its turn.
pub async fn gate_with<F, Fut, A, AF>(file: &Path, track: &ReleaseTrack, lookup: F, ask: A) -> Result<f32>
where
    F: FnOnce(cratarr_outside::acoustid::Print) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<cratarr_outside::acoustid::Found>>>,
    A: FnOnce(String) -> AF,
    AF: std::future::Future<Output = Result<bool>>,
{
    gate_at(&cratarr_core::run::pace::BACKGROUND, file, track, lookup, ask).await
}

/// [`gate_with`], its file read at `gate`'s pace (the process's, or a test's own); AcoustID asked nothing while background
/// reading is paused (SRC-3), as Soulseek's check.
async fn gate_at<F, Fut, A, AF>(gate: &'static cratarr_core::run::pace::Gate, file: &Path, track: &ReleaseTrack, lookup: F, ask: A) -> Result<f32>
where
    F: FnOnce(cratarr_outside::acoustid::Print) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<cratarr_outside::acoustid::Found>>>,
    A: FnOnce(String) -> AF,
    AF: std::future::Future<Output = Result<bool>>,
{
    let (score, judged_as) = judged(paced_print(gate, file).await?, track, refused_for, |print| unless_paused(lookup, print), ask).await?;
    if let Some(note) = judged_as {
        tracing::info!(target: "library", file = %file.display(), recording = %track.recording, "{note}");
    }
    Ok(score)
}

/// The intake's read of its file (SCENARIOS-AN1 Q-AN1-7: every background read of the music volume shares one pace, Soulseek's checks
/// and the intake's too): an item at `gate`'s pace, with room for the check's own peak, its bytes counted at the reader.
async fn paced_print(gate: &'static cratarr_core::run::pace::Gate, file: &Path) -> Result<cratarr_outside::acoustid::Print> {
    let need = cratarr_domain::pace::need_mb(cratarr_domain::pace::Work::Check, 3_600, 44_100);
    let Ok(mut item) = gate.turn(need, &|_| {}).await else {
        let why = "Its check never fits in this container's memory";
        tracing::warn!(target: "library", file = %file.display(), "{why}");
        bail!(why);
    };
    // The gate's turn gave it room for the check's figure: no second wait (one place past the reserve, issue #12).
    item.counting(heard(file)).await
}

/// The file decoded whole and heard (`acoustid::print`), off the runtime's threads, once there is room for a decode
/// (`memwatch::room`, CU15.1). A file that cannot be heard (gone, unreadable, not sound) is the file's fault (`Unfit`: TN.1's File).
/// The tests' gate's (`gate_track_with`): Soulseek's check reads inside a turn that holds its room (`gate_track_noted`).
#[cfg(any(test, feature = "test-utils"))]
async fn printed(file: &Path) -> Result<cratarr_outside::acoustid::Print> {
    // Room by the check's own figure (SCENARIOS-AN1 AN1.2), for an hour of sound: a check's file is not in the catalogue yet. By the
    // one rule for every waiting job (issue #12); its place held until it is heard.
    let need = cratarr_domain::pace::need_mb(cratarr_domain::pace::Work::Check, 3_600, 44_100).unwrap_or(0);
    let Ok(_place) = cratarr_core::memwatch::wait_for_room_of(need).await else {
        let why = "Its check never fits in this container's memory";
        tracing::warn!(target: "library", file = %file.display(), "{why}");
        bail!(why);
    };
    heard(file).await
}

/// The file decoded whole and heard, with its room already had (`printed`, or a paced item's turn).
async fn heard(file: &Path) -> Result<cratarr_outside::acoustid::Print> {
    let f = file.to_path_buf();
    // Its bytes counted at the reader, for the background item it is part of, where it is one (a Soulseek check: SCENARIOS-AN1).
    let (print, bytes) = cratarr_core::run::spawn_blocking(move || cratarr_media::analysis::reads::counted(|| cratarr_outside::acoustid::print(&f))).await?;
    cratarr_core::run::pace::read(bytes);
    print.map_err(|e| Unfit(format!("{e:#}")).into())
}

/// A heard file judged: refused by `refused` before AcoustID is asked (single-track fetch's rule, or Soulseek's), else held against
/// its track's recording by what `lookup` says AcoustID knows of it; its score.
async fn judged<F, Fut, A, AF>(
    print: cratarr_outside::acoustid::Print,
    track: &ReleaseTrack,
    refused: fn(&cratarr_outside::acoustid::Print, Option<i64>) -> Result<()>,
    lookup: F,
    ask: A,
) -> Result<(f32, Option<String>)>
where
    F: FnOnce(cratarr_outside::acoustid::Print) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<cratarr_outside::acoustid::Found>>>,
    A: FnOnce(String) -> AF,
    AF: std::future::Future<Output = Result<bool>>,
{
    refused(&print, track.length_ms)?;
    // A list with no recordings (Discogs', Bandcamp's, C51b): no recording to hold the file against, so AcoustID's check is
    // skipped and the file passes on its sound and length, as its folder was judged by titles and lengths (OQ9 (a), Q29).
    if track.recording.is_empty() {
        return Ok((1.0, None));
    }
    let found = lookup(print).await.map_err(NotAsked::of)?;
    // The one twin rule (SKR1): AcoustID knowing nothing of the file (X3) is judged by its titles and lengths, which its folder was
    // found by; a twin passes; a requested recording with no fingerprints is asked about once, its answer kept with the request.
    let mut judgement = twin_judgement(&found, track, track.prints.get());
    if judgement == Judgement::AskPrints {
        if cratarr_store::app::switches::background_paused() {
            return Err(NotAsked::of(anyhow::anyhow!(cratarr_store::app::switches::PAUSED)).into());
        }
        let has = ask(track.recording.clone()).await.map_err(NotAsked::of)?;
        track.prints.set(has);
        judgement = twin_judgement(&found, track, Some(has));
    }
    Ok((known_as(&judgement)?, judgement.note()))
}

/// The twin rule's word on a file's answers against `track` (SKR1.7: every gate's one rule), `prints` what its request keeps of
/// its recording's fingerprints.
pub(crate) fn twin_judgement(found: &[cratarr_outside::acoustid::Found], track: &ReleaseTrack, prints: Option<bool>) -> Judgement {
    let named = cratarr_outside::acoustid::named(found);
    let groups: Vec<Vec<String>> = named.iter().map(|(_, r)| r.groups()).collect();
    let names: Vec<twin::Named> =
        named.iter().zip(&groups).map(|((score, r), groups)| twin::Named { score: *score, id: &r.id, title: r.title.as_deref(), length_ms: r.length_ms(), groups }).collect();
    let wanted = twin::Wanted { recording: &track.recording, title: &track.title, length_ms: track.length_ms, groups: &track.groups };
    let prints = match prints {
        None => twin::Prints::Unasked,
        Some(true) => twin::Prints::Some,
        Some(false) => twin::Prints::None,
    };
    twin::judge(&names, &wanted, prints)
}

/// The score a judgement passes at; a refusal is the file's (`Unfit`), in the rule's words.
pub(crate) fn known_as(judgement: &Judgement) -> Result<f32> {
    judgement.passes().ok_or_else(|| Unfit(judgement.refusal().unwrap_or_else(|| "AcoustID does not know this file as that recording".into())).into())
}

/// Why single-track fetch's gate refuses a file before AcoustID is asked, and so the bulk queue's (OQ-SK5: both add into an album
/// in Music with no review, the bulk queue by itself): a fault (`refused_for_soulseek`), or a note its sound was heard to have
/// (clicks, a pop at the very end, clipping).
pub(crate) fn refused_for(print: &cratarr_outside::acoustid::Print, length_ms: Option<i64>) -> Result<()> {
    refused_for_soulseek(print, length_ms)?;
    if let Some(why) = print.flaws.notes() {
        return Err(Unfit(why).into());
    }
    Ok(())
}

/// Why Soulseek's check refuses a file before AcoustID is asked (SK5, the owner 2026-11-19): a fault alone. A damaged frame, a
/// length not the recording's, highs that stop at a lossy encoder's wall. Clipping, clicks and a pop at the very end are notes:
/// its arrival is reviewed in Incoming, whose card shows them.
fn refused_for_soulseek(print: &cratarr_outside::acoustid::Print, length_ms: Option<i64>) -> Result<()> {
    if print.damaged > 0 {
        return Err(Unfit(format!("{} frames would not decode", print.damaged)).into());
    }
    if let Some(want) = length_ms {
        // In whole seconds, as slskd lists a length, by the one rule the search and the pairing judged it by (SKR4.1): never a
        // file found and paired, then refused here for a fraction of a second slskd's listing did not show.
        let heard = cratarr_assign::ms_of_secs(print.duration_secs.floor() as i64);
        if cratarr_assign::fit(Some(want), heard) == cratarr_assign::Fit::No {
            let off = heard.unwrap_or(0) - want;
            return Err(Unfit(format!("It is {:.0} s {} than the recording", off.abs() as f64 / 1000.0, if off > 0 { "longer" } else { "shorter" })).into());
        }
    }
    if let Some(why) = print.flaws.fault() {
        return Err(Unfit(why).into());
    }
    Ok(())
}

// ---- 3b. A file already on the server

/// The formats a file is taken in: the library's, which Cratarr writes tags into (as a search keeps).
const FORMATS: [&str; 2] = ["flac", "mp3"];
/// The most files listed, and how many folders deep they are looked for.
const FILES_AT_MOST: usize = 1000;
const FILES_DEEP: usize = 6;

/// A file in Cratarr's Soulseek folder, as the page offers them to pick from (its tags as the file has them).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "DownloadsFile"))]
pub struct TrackFile {
    /// Relative to the folder, with `/`.
    pub path: String,
    pub name: String,
    pub bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub duration_secs: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub track_no: Option<u32>,
}

/// Where files already on the server are taken from: Cratarr's own folder under slskd's completed downloads
/// (`<folder>/cratarr`, `/slskd/cratarr` in the container), and the folders the owner makes in it; canonical.
fn files_folder(ud: &cratarr_store::userdata::UserData) -> Result<PathBuf> {
    let folder = choice(ud, SLSKD_FOLDER)?.context("Soulseek's folder is not set: Settings › Server")?;
    let own = Path::new(&folder).join(cratarr_fetchers::slskd::FOLDER);
    std::fs::canonicalize(&own).with_context(|| format!("{} is not a folder Cratarr can see", own.display()))
}

fn is_taken(path: &Path) -> bool {
    path.extension().and_then(|x| x.to_str()).is_some_and(|x| FORMATS.contains(&x.to_ascii_lowercase().as_str()))
}

/// The file `rel` names inside `root` (canonical), when it is one Cratarr takes: named relative to it with no `..`,
/// not through a link leading out, not in one of Cratarr's own downloads' folders, FLAC or MP3. Its canonical path.
fn file_in(root: &Path, rel: &str) -> Result<PathBuf> {
    let p = Path::new(rel);
    let plain = p.components().next().is_some() && p.components().all(|c| matches!(c, std::path::Component::Normal(_)));
    if !plain {
        bail!("Not a file in Cratarr's Soulseek folder");
    }
    let full = std::fs::canonicalize(root.join(p)).context("No such file in Cratarr's Soulseek folder")?;
    let inner = full.strip_prefix(root).ok().context("Not a file in Cratarr's Soulseek folder")?;
    if inner.components().next().and_then(|c| c.as_os_str().to_str()).is_some_and(cratarr_fetchers::slskd::is_batch) {
        bail!("That file is one of Cratarr's own downloads");
    }
    if !full.is_file() {
        bail!("Not a file in Cratarr's Soulseek folder");
    }
    if !is_taken(&full) {
        bail!("Only FLAC and MP3 files are taken in");
    }
    Ok(full)
}

/// The FLAC and MP3 files in `root` (canonical) and the folders under it, in path order, at most [`FILES_AT_MOST`];
/// hidden ones, Cratarr's own downloads' folders and links leading out left out. Blocking.
fn files_in(root: &Path) -> Vec<TrackFile> {
    fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            if out.len() >= FILES_AT_MOST {
                return;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || (depth == 0 && cratarr_fetchers::slskd::is_batch(&name)) {
                continue;
            }
            let Ok(kind) = e.file_type() else { continue };
            let path = e.path();
            if kind.is_dir() {
                if depth < FILES_DEEP {
                    walk(root, &path, depth + 1, out);
                }
            } else if is_taken(&path) && (kind.is_file() || std::fs::canonicalize(&path).is_ok_and(|t| t.starts_with(root) && t.is_file())) {
                out.push(path);
            }
        }
    }
    let mut paths = Vec::new();
    walk(root, root, 0, &mut paths);
    paths.iter().filter_map(|p| listed(root, p)).collect()
}

/// A file as listed: its size, and its length and tags as its headers have them (no pictures read).
fn listed(root: &Path, path: &Path) -> Option<TrackFile> {
    use lofty::config::{ParseOptions, ParsingMode};
    use lofty::prelude::*;
    let bytes = std::fs::metadata(path).ok()?.len();
    let rel = path.strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/");
    let name = path.file_name()?.to_string_lossy().into_owned();
    fn read(path: &Path) -> Option<lofty::file::TaggedFile> {
        let options = ParseOptions::new().read_cover_art(false).parsing_mode(ParsingMode::Relaxed);
        lofty::probe::Probe::open(path).ok()?.options(options).guess_file_type().ok()?.read().ok()
    }
    fn text(v: Option<std::borrow::Cow<'_, str>>) -> Option<String> {
        v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }
    let file = read(path);
    let tag = file.as_ref().and_then(|f| f.primary_tag().or_else(|| f.first_tag()));
    Some(TrackFile {
        path: rel,
        name,
        bytes,
        duration_secs: file.as_ref().map(|f| f.properties().duration().as_secs_f64()).filter(|d| *d > 0.0),
        artist: tag.and_then(|t| text(t.artist())),
        album: tag.and_then(|t| text(t.album())),
        title: tag.and_then(|t| text(t.title())),
        track_no: tag.and_then(|t| t.track()),
    })
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// Best match for `q` first: how many of its words are among a file's artist's, title's and name's (ties keep their
/// order).
fn by_words(files: &mut [TrackFile], q: &str) {
    let asked = words(q);
    if asked.is_empty() {
        return;
    }
    files.sort_by_cached_key(|f| {
        let have: std::collections::HashSet<String> = [f.artist.as_deref(), f.title.as_deref(), Some(f.name.as_str())].into_iter().flatten().flat_map(words).collect();
        std::cmp::Reverse(asked.iter().filter(|w| have.contains(*w)).count())
    });
}

/// The files in Cratarr's Soulseek folder a track can be taken from; with `q`, best match first.
pub async fn files(sk: &Arc<crate::app::soulseek::Soulseek>, q: Option<String>) -> Result<Vec<TrackFile>> {
    let ud = served(sk)?.userdata.clone();
    cratarr_core::run::spawn_blocking(move || -> Result<Vec<TrackFile>> {
        let mut files = files_in(&files_folder(&ud)?);
        if let Some(q) = q {
            by_words(&mut files, &q);
        }
        Ok(files)
    })
    .await?
}

/// Takes the album's track of `recording` from a file in Cratarr's Soulseek folder (`rel`, relative to it), as a
/// search's candidate is fetched: copied into staging, the original left where it is, then gated. The fetch's id, its
/// state checking, then passed or refused. One file at a time.
pub async fn fetch_file(sk: &Arc<crate::app::soulseek::Soulseek>, album: &str, recording: &str, replace: Option<String>, rel: &str, by: cratarr_outside::app::outside::By) -> Result<String> {
    let s = served(sk)?;
    let (ud, rel) = (s.userdata.clone(), rel.to_string());
    let from = cratarr_core::run::spawn_blocking(move || file_in(&files_folder(&ud)?, &rel)).await??;
    let wanted = want(sk, album, recording, replace).await?;
    let staging = Path::new(s.data_dir.as_deref().context("Cratarr's data folder is needed")?).join("track-fetch");
    tidy(sk, &staging);
    let id = new_id();
    let to = staging.join(&id).join(from.file_name().context("no file name")?);
    jobs(sk, |j| {
        let view = FetchView { state: Fetching::Checking, percent: 100.0, why: None, score: None, failure: None };
        j.fetches.insert(id.clone(), FetchJob { wanted: wanted.clone(), view, staged: Some(to.clone()), candidate: None, asked_by: None });
    });
    tell(sk, &id);
    let (job, sk) = (id.clone(), sk.clone());
    cratarr_core::run::spawn(async move { checked(&sk, &job, take(&from, &to, &wanted.track, |print| looked_up(&sk, print, by.clone()), |recording| asked_prints(&sk, recording, by.clone())).await) });
    Ok(id)
}

/// The file copied to `to` in staging (the original stays), then gated; its score.
#[cfg_attr(test, allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it"))]
async fn take<F, Fut, A, AF>(from: &Path, to: &Path, track: &ReleaseTrack, lookup: F, ask: A) -> Result<f32>
where
    F: FnOnce(cratarr_outside::acoustid::Print) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<cratarr_outside::acoustid::Found>>>,
    A: FnOnce(String) -> AF,
    AF: std::future::Future<Output = Result<bool>>,
{
    // The gate reads background reading's switch (SRC-3), which the paused tests move: they hold it, these wait.
    #[cfg(test)]
    let _one = cratarr_store::app::switches::TEST_STATE.read().await;
    take_held(from, to, track, lookup, ask).await
}

/// [`take`] for a test that holds the switches already (a paused one).
async fn take_held<F, Fut, A, AF>(from: &Path, to: &Path, track: &ReleaseTrack, lookup: F, ask: A) -> Result<f32>
where
    F: FnOnce(cratarr_outside::acoustid::Print) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<cratarr_outside::acoustid::Found>>>,
    A: FnOnce(String) -> AF,
    AF: std::future::Future<Output = Result<bool>>,
{
    let (f, t) = (from.to_path_buf(), to.to_path_buf());
    cratarr_core::run::spawn_blocking(move || -> Result<()> {
        std::fs::create_dir_all(t.parent().context("no folder")?)?;
        std::fs::copy(&f, &t).with_context(|| format!("copying {} into staging", f.display()))?;
        Ok(())
    })
    .await??;
    gate_with(to, track, lookup, ask).await
}

// ---- 4. Add to album

/// A new track's file name, as its neighbour's is made: the neighbour's with its number and title swapped for the new
/// one's (its number's width kept); "NN Title" where the neighbour's name has no title in it.
fn name_like(neighbour: &str, number: u32, title: &str, ext: &str) -> String {
    let safe: String = title.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c }).collect();
    let stem = neighbour.rsplit_once('.').map_or(neighbour, |(s, _)| s);
    let digits = stem.chars().take_while(char::is_ascii_digit).count();
    let width = if digits == 0 { 2 } else { digits };
    let num = format!("{number:0width$}");
    // The neighbour's own title is what follows its number and separator, whatever the separator.
    let rest = &stem[digits..];
    let lead: String = rest.chars().take_while(|c| !c.is_alphanumeric()).collect();
    let made = if digits > 0 && !rest.is_empty() {
        let rest_title = &rest[lead.len()..];
        // "Artist - Title": the part after the last " - " is the title.
        match rest_title.rsplit_once(" - ") {
            Some((before, _)) => format!("{num}{lead}{before} - {safe}"),
            None => format!("{num}{lead}{safe}"),
        }
    } else {
        format!("{num} {safe}")
    };
    format!("{made}.{ext}")
}

/// What Undo needs.
#[derive(Debug, Serialize, Deserialize)]
struct Added {
    root: PathBuf,
    /// The new track, relative to the root.
    added: String,
    /// The track it replaced, in the trash.
    trashed: Option<String>,
    /// The replaced file's track, handed to the new one and back by Undo (0101 point 11).
    #[serde(default)]
    track: Option<i64>,
    /// The new track's print as placed (`journal::print`; placed untouched, WM.23, it is the print of the file it is made from): its
    /// Undo takes out only that file (decision 0092). None in an Undo kept before the print was: that one takes out what is there,
    /// into the trash.
    #[serde(default)]
    wrote: Option<String>,
}

/// Where the Undo of the track fetch `id` placed is kept, in the server `s`'s data folder: under the fetch's own name, so that a
/// second Add of it finds what the first kept.
fn undo_file_in(s: &cratarr_served::serve::Serve, id: &str) -> Result<PathBuf> {
    let data = s.data_dir.clone().context("Cratarr's data folder is needed")?;
    Ok(Path::new(&data).join("track-fetch-undo").join(format!("{id}.json")))
}

/// Adds a passed fetch to its album as a run on the one path (decision 0092's writers' map, 0.14: the copy chosen after
/// Cratarr's check is the yes): "Missing tracks · Album", or "Better copy · Album" where it replaces one; its Undo the
/// run's (the new track to the trash, the one it replaced back).
pub async fn add<H: RequestsHost>(app: &Arc<H>, fetch: &str, acting: &cratarr_core::serve::who::Acting) -> Result<cratarr_base::app::file_runs_base::Status> {
    // A person's Add: their album built before it answers (H2: a hand edit, until J2).
    add_on(app.clone(), fetch, None, acting, cratarr_core::run::job::ByHand::hand_edit().into()).await
}

/// [`add`], `also` written in its run's own transaction, given its Undo (RN's R2: the bulk item's Added with its run).
pub async fn add_with<H: RequestsHost>(app: &Arc<H>, fetch: &str, also: Option<cratarr_store::intake::Also>, acting: &cratarr_core::serve::who::Acting, by: cratarr_core::run::job::Builder) -> Result<cratarr_base::app::file_runs_base::Status> {
    add_on(app.clone(), fetch, also, acting, by).await
}

/// [`add`], on its host. Planned first, nothing written: the run is kept with what it will write before the album changes
/// (decision 0092: "in before its first file"), then the plan placed (`TrackPlan::write`). Its Undo is kept under the fetch's own
/// name: a second Add of the fetch, as the bulk intake's next turn or a second tap makes it after a stop, takes up the run the
/// first left and writes nothing again (DS5; the owner, 2026-12-16, by question: "Adopt the run").
async fn add_on(app: Arc<dyn RequestsHost>, fetch: &str, also: Option<cratarr_store::intake::Also>, acting: &cratarr_core::serve::who::Acting, by: cratarr_core::run::job::Builder) -> Result<cratarr_base::app::file_runs_base::Status> {
    // Its own handle: the host goes to `made`, which takes it.
    let sk = &app.soulseek().clone();
    let (wanted, staged) = jobs(sk, |j| {
        let f = j.fetches.get(fetch)?;
        (f.view.state == Fetching::Passed).then(|| (f.wanted.clone(), f.staged.clone()))
    })
    .context("That track has not passed the check")?;
    let staged = staged.context("That track is not staged")?;
    let s = served(sk)?;
    let kept = undo_file_in(&s, fetch)?;
    let undo = kept.clone();
    let status = app
        .made(
            kept,
            Box::new(move |_: &cratarr_gate::turn::Turn| {
                let (_, artist, title) = s.library.album_names(&wanted.album)?.context("No such album in Cratarr's own library")?;
                let plan = plan_track(&s, &wanted, &staged, undo)?;
                let what = if wanted.replace.is_some() { "Better copy" } else { "Missing tracks" };
                let proposal = cratarr_base::app::file_runs_base::Proposal {
                    kind: "track".into(),
                    title: format!("{what} · {title}"),
                    records: vec![cratarr_store::journal::RunRecord { album: wanted.album.clone(), title, artist }],
                    files: vec![cratarr_store::journal::FileWrite {
                        album: wanted.album.clone(),
                        path: plan.dest.clone(),
                        track: Some(wanted.track.title.clone()),
                        before: vec![("track".into(), plan.replaced.iter().map(|(_, t)| t.clone()).collect())],
                        after: vec![("track".into(), vec![wanted.track.title.clone()])],
                        from: vec![("track".into(), "its check".into())],
                        undone: false,
                        whole: Some(cratarr_store::journal::Whole { op: "track".into(), ms: None, kept: Some(plan.kept.clone()), planned: String::new(), wrote: None }),
                    }],
                    failed: Vec::new(),
                };
                Ok(cratarr_base::app::file_runs_base::Planned { proposal, write: Box::new(move |turn: &cratarr_gate::turn::Turn| plan.write(turn, &s, by)) })
            }),
            also,
            acting,
        )
        .await?;
    jobs(sk, |j| {
        if let Some(f) = j.fetches.get_mut(fetch) {
            f.view.state = Fetching::Added;
        }
    });
    tell(sk, fetch);
    drop_fetch(sk, fetch);
    Ok(status)
}

/// A passed track planned into its album, nothing written yet (`plan_track`): where it goes, what it replaces, and where its Undo
/// is kept; `write` places it.
struct TrackPlan {
    /// Its library's folder, and that folder's key.
    root: PathBuf,
    folder: cratarr_domain::ids::FolderKey,
    /// Where it goes, and the file it is made from.
    dest: PathBuf,
    staged: PathBuf,
    /// The quality its lossless file is made FLAC at, above its library's limit (decision 0096's amendment).
    limit: Option<cratarr_media::convert::Limit>,
    /// The track it replaces: its file and its title.
    replaced: Option<(PathBuf, String)>,
    /// The file it replaces, relative to the root; the file its permissions are taken from.
    old: Option<String>,
    like: PathBuf,
    /// The replaced file's track, handed to the new one (0101 point 11).
    handed: Option<i64>,
    record: i64,
    place: (u32, u32),
    album: String,
    now: i64,
    /// Where what its Undo needs is kept (`undo_at`).
    kept: PathBuf,
}

/// A passed track planned into its album, reading only: what `TrackPlan::write` will do, so its run is kept before anything
/// changes. A missing track whose name is taken already is refused here, before a run is kept for it.
fn plan_track(s: &cratarr_served::serve::Serve, wanted: &Wanted, staged: &Path, kept: PathBuf) -> Result<TrackPlan> {
    let copy = s.library.row_copy(&wanted.album)?.context("No such album in Cratarr's own library")?;
    let (folder, dir) = (copy.folder, copy.dir);
    let root = PathBuf::from(s.library.roots().into_iter().find(|(f, _)| *f == folder).map(|(_, r)| r).context("Its library is not there")?);
    let (tracks, ..) = cratarr_base::app::renumber_base::tracks_of_in(s, &wanted.album)?;
    let t = &wanted.track;
    let replaced = wanted.replace.as_ref().map(|id| tracks.iter().find(|x| &x.id == id).context("The track to replace is gone")).transpose()?;
    // What its name is made like: a better copy the file it replaces, beside it (COU.2: never refused for want of a neighbour, nothing
    // copied from one); a missing track its neighbour, the closest track on its disc, else any other.
    let neighbour = match replaced {
        Some(r) => r,
        None => tracks
            .iter()
            .min_by_key(|x| (x.disc.unwrap_or(1) != t.disc, x.track.map_or(u32::MAX, |n| n.abs_diff(t.position))))
            .context("The album has no other track to name it like")?,
    };
    // Lossless above its library's quality limit is made FLAC at it, as a move into that library is (decision 0096's
    // amendment; before, always CD's 16 bit / 44.1 kHz).
    let saved = s.data_dir.as_ref().and_then(|d| cratarr_store::settings::load(&d.join("settings.json"), &|k: &str| std::env::var(k).ok()).ok().flatten());
    let limit = match quality_at(saved.as_ref(), &root).limit() {
        Some(limit) if cratarr_media::convert::needs_conversion(staged, limit)?.is_some() => Some(limit),
        _ => None,
    };
    let ext = if limit.is_some() { "flac".to_string() } else { staged.extension().and_then(|x| x.to_str()).unwrap_or("flac").to_ascii_lowercase() };
    let dest = match replaced {
        // A better copy: named as the file it replaces was, with its own extension, in its folder (COU.2).
        Some(r) => r.path.with_extension(&ext),
        None => root.join(&dir).join(name_like(&neighbour.file, t.position, &t.title, &ext)),
    };
    if replaced.is_none() && dest.exists() {
        bail!("{} is there already", dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    }
    // The replaced file's track, handed to the new one (0101 point 11: a better copy keeps the id, as Replace does).
    let handed = replaced.and_then(|r| s.catalogue().place_of_path(&r.path)).and_then(|(f, rel)| s.catalogue().track_of(cratarr_domain::ids::FolderKey::of_row(f), &rel));
    let old = replaced.map(|r| rel_of(&root, &r.path)).transpose()?;
    let record = cratarr_library::ids::record_number(&wanted.album).context("No such album in Cratarr's own library")?;
    Ok(TrackPlan {
        folder,
        dest,
        staged: staged.to_path_buf(),
        limit,
        replaced: replaced.map(|r| (r.path.clone(), r.title.clone())),
        old,
        like: neighbour.path.clone(),
        handed,
        record,
        place: (t.disc, t.position),
        album: wanted.album.clone(),
        now: cratarr_store::app::moment::now_secs(),
        kept,
        root,
    })
}

impl TrackPlan {
    /// The track placed as planned. What its Undo needs is kept first, its trash token known before the old track goes
    /// (`trash::token`): a stop after that finds it (`reached`), and the run kept before this names it.
    fn write(self, turn: &cratarr_gate::turn::Turn, s: &cratarr_served::serve::Serve, by: cratarr_core::run::job::Builder) -> Result<()> {
        let source = self.source()?;
        // Its placement said to the catalogue before it appears under its name (WM.23, COU.18 (d), T-COU-17): its record, the track it
        // replaces where it has one, and its place on the record's list; it joins by it, whatever its tags say. Placed untouched: no tag
        // written, no cover put inside (writing is quiet in 0.18; covers live in the database, C-WM-7).
        s.catalogue().place_file(self.folder, &rel_of(&self.root, &self.dest)?, self.record, self.handed, self.place)?;
        self.keep_old_picture(s);
        self.keep_undo(&source)?;
        if let Err(e) = swap_in(turn, &self.root, &source, &self.dest, self.old.as_deref(), &self.like, self.now, |_| Ok(())) {
            // The album as it was (`swap_in`): nothing to undo.
            std::fs::remove_file(&self.kept).ok();
            return Err(e);
        }
        self.told(s, by);
        Ok(())
    }

    /// The file placed: the staged one, or made FLAC at its library's limit beside it.
    fn source(&self) -> Result<PathBuf> {
        let Some(limit) = self.limit else {
            return Ok(self.staged.clone());
        };
        let converted = self.staged.with_extension("converted.flac");
        cratarr_media::convert::to_flac_told(&self.staged, &converted, limit, |_| {})?;
        Ok(converted)
    }

    /// The replaced file's picture, where it gives the record's, kept in Cratarr's store before the file goes to the trash (T-COU-15).
    fn keep_old_picture(&self, s: &cratarr_served::serve::Serve) {
        let Some(old) = self.old.as_deref() else {
            return;
        };
        let by = format!("files@{}", self.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        if let Err(e) = s.keep_picture_of(&self.album, self.folder, old, &by) {
            tracing::warn!("track fetch: the replaced file's picture not kept: {e:#}");
        }
    }

    /// What its Undo needs, kept at `kept` before the album changes: the trash token the replaced track will get, and the print the
    /// new one will have (`source`'s: placed untouched, WM.23).
    fn keep_undo(&self, source: &Path) -> Result<()> {
        let undo = Added {
            root: self.root.clone(),
            added: rel_of(&self.root, &self.dest)?,
            trashed: self.old.as_deref().map(|o| cratarr_gate::trash::token(self.now, o)),
            track: self.handed,
            wrote: Some(cratarr_store::journal::print(source)?),
        };
        std::fs::create_dir_all(self.kept.parent().context("no folder")?)?;
        Ok(cratarr_store::data_file::write_whole(&self.kept, &serde_json::to_vec(&undo)?)?)
    }

    /// The catalogue told: the replaced file's track handed to the new one (0101 point 11), both read again.
    fn told(self, s: &cratarr_served::serve::Serve, by: cratarr_core::run::job::Builder) {
        if let (Some(track), Some((r, _))) = (self.handed, &self.replaced)
            && let Err(e) = s.catalogue().hand_over(&self.dest, r, track)
        {
            tracing::warn!("track fetch: {} not handed its track: {e:#}", self.dest.display());
        }
        let mut changed = vec![self.dest];
        changed.extend(self.replaced.map(|(r, _)| r));
        s.reread(by, &changed);
        s.catalogue().poke();
    }
}

/// Places a passed track in its album at once, its Undo kept as `test` (the tests of placing): where it went, and its Undo.
#[cfg(test)]
fn place_track(turn: &cratarr_gate::turn::Turn, s: &cratarr_served::serve::Serve, wanted: &Wanted, staged: &Path, by: cratarr_core::run::job::Builder) -> Result<(PathBuf, PathBuf)> {
    let plan = plan_track(s, wanted, staged, undo_file_in(s, "test")?)?;
    let (dest, kept) = (plan.dest.clone(), plan.kept.clone());
    plan.write(turn, s, by)?;
    Ok((dest, kept))
}

/// Whether an Add a stop cut off reached its album, by what its Undo keeps (`kept`), written before anything changed: none kept,
/// nothing changed; the track it replaces in the trash, or the new one in its place where it replaces none, it did. Its run keeps
/// it then, and its Undo puts the album back.
pub fn reached(kept: &Path) -> Result<bool> {
    let a: Added = match std::fs::read(kept) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    Ok(match &a.trashed {
        Some(token) => cratarr_gate::trash::holds_file(&a.root, token),
        None => a.root.join(&a.added).is_file(),
    })
}

/// A new track into its album at `dest`, the one it replaces (`old`, relative to `root`) to the trash: its token. Made whole
/// first, copied in under a hidden name and tagged there, so no walk sees it half-written and a stop in this long part
/// leaves the album as it was; only then the two renames. The hidden name keeps its extension: the tag writer goes by it.
#[allow(clippy::too_many_arguments)]
fn swap_in(turn: &cratarr_gate::turn::Turn, root: &Path, source: &Path, dest: &Path, old: Option<&str>, like: &Path, now: i64, tag: impl FnOnce(&Path) -> Result<()>) -> Result<Option<String>> {
    let name = dest.file_name().context("no file name")?.to_string_lossy().into_owned();
    let part = dest.with_file_name(format!(".cratarr-part-{name}"));
    let swapped = (|| -> Result<Option<String>> {
        std::fs::copy(source, &part).with_context(|| format!("copying into {}", dest.display()))?;
        if let Ok(m) = std::fs::metadata(like) {
            std::fs::set_permissions(&part, m.permissions()).ok();
        }
        tag(&part)?;
        // The replaced track out first: the new one may take its name.
        let trashed = old.map(|rel| cratarr_gate::trash::trash_file(turn, root, rel, now)).transpose()?;
        let placed = if dest.exists() { Err(anyhow::anyhow!("{name} is there already")) } else { std::fs::rename(&part, dest).map_err(anyhow::Error::from) };
        if let Err(e) = placed {
            if let Some(tok) = &trashed {
                cratarr_gate::trash::restore_file(turn, root, tok).ok();
            }
            return Err(e);
        }
        Ok(trashed)
    })();
    if swapped.is_err() {
        std::fs::remove_file(&part).ok();
    }
    swapped
}

/// The quality limit of the library whose folder is `root`: as Cratarr's own source has it (its libraries are its
/// folders); CD format, a main library's by its kind, while none is found there (as a move's `quality_in`).
fn quality_at(saved: Option<&cratarr_store::settings::Saved>, root: &Path) -> cratarr_store::settings::Quality {
    saved
        .and_then(|s| s.sources.iter().find(|c| c.enabled && c.kind == cratarr_base::source::cratarr::KIND.id))
        .and_then(|c| c.libraries.0.iter().find(|l| l.path.as_deref().is_some_and(|p| Path::new(p.trim_end_matches('/')) == root)).map(|l| c.libraries.quality_of(&l.id)))
        .unwrap_or(cratarr_store::settings::Quality::Cd)
}

fn rel_of(root: &Path, p: &Path) -> Result<String> {
    Ok(p.strip_prefix(root).context("not inside its library")?.to_string_lossy().replace('\\', "/"))
}

/// An added track's Undo from what its add kept (`file`), where the added track is now (`added`, as the Undo loop finds it: CU17,
/// a Change folder since): the new track to the trash, the one it replaced back. Only the track it placed: one at its place that
/// changed since is left as it is (decision 0092, "changed since it was written"). Blocking.
pub fn undo_at(turn: &cratarr_gate::turn::Turn, served: Option<&cratarr_served::serve::Serve>, file: &Path, added: &Path) -> Result<()> {
    {
        let mut a: Added = serde_json::from_slice(&std::fs::read(file).context("That can no longer be undone")?)?;
        a.root = root_now(&a, added);
        if changed_since(&a)? {
            bail!("changed since it was written");
        }
        // Asked first: a run stays listed after the trash let the old track go, and the album must not lose both.
        if let Some(tok) = &a.trashed {
            cratarr_gate::trash::can_restore_file(&a.root, tok, &a.added)?;
        }
        let taken = taken_out(turn, &a)?;
        let mut changed = vec![a.root.join(&a.added)];
        if let Some(tok) = &a.trashed {
            changed.push(put_back(turn, served, &a, tok, taken.as_deref())?);
        }
        std::fs::remove_file(file).ok();
        if let Some(s) = served {
            // An Undo is a person's (H2: a hand edit, until J2).
            s.reread(cratarr_core::run::job::ByHand::hand_edit().into(), &changed);
            s.catalogue().poke();
        }
        Ok(())
    }
}

/// Its library's folder where the added track is now (`added`: CU17, a Change folder since moved it with the trash in it); where
/// it was, where `added` is not the added track's place under one.
fn root_now(a: &Added, added: &Path) -> PathBuf {
    match added.ancestors().nth(Path::new(&a.added).components().count()) {
        Some(root) if added.ends_with(&a.added) => root.to_path_buf(),
        _ => a.root.clone(),
    }
}

/// Whether the file at the added track's place is no longer the one it placed (its print as placed, `Added::wrote`): a person's
/// own since, a later Better copy's. One not there is no change: a stop between a better copy's renames left it out (`taken_out`).
fn changed_since(a: &Added) -> Result<bool> {
    let at = a.root.join(&a.added);
    match &a.wrote {
        Some(wrote) if at.is_file() => Ok(cratarr_store::journal::print(&at)? != *wrote),
        _ => Ok(false),
    }
}

/// An added track out of its album, to the trash: its token. A stop between a better copy's two renames left it out of its place,
/// the old one in the trash: nothing to take out.
fn taken_out(turn: &cratarr_gate::turn::Turn, a: &Added) -> Result<Option<String>> {
    if a.trashed.is_some() && !a.root.join(&a.added).exists() {
        return Ok(None);
    }
    cratarr_gate::trash::trash_file(turn, &a.root, &a.added, cratarr_store::app::moment::now_secs()).map(Some)
}

/// The track a better copy replaced back from the trash (`tok`), handed its track again: where it is. Where it cannot come
/// back, the added track taken out (`taken`) goes back in its place.
fn put_back(turn: &cratarr_gate::turn::Turn, served: Option<&cratarr_served::serve::Serve>, a: &Added, tok: &str, taken: Option<&str>) -> Result<PathBuf> {
    let back = a.root.join(cratarr_gate::trash::restore_file(turn, &a.root, tok).inspect_err(|_| taken_back(turn, a, taken))?);
    handed_back(served, a, &back);
    Ok(back)
}

/// The added track taken out (`taken`) back in its place, where the one it replaced cannot come back.
fn taken_back(turn: &cratarr_gate::turn::Turn, a: &Added, taken: Option<&str>) {
    if let Some(taken) = taken
        && let Err(again) = cratarr_gate::trash::restore_file(turn, &a.root, taken)
    {
        tracing::error!("track fetch undo: {} left in the trash: {again:#}", a.added);
    }
}

/// The track back to the file it was (0101 point 11).
fn handed_back(served: Option<&cratarr_served::serve::Serve>, a: &Added, back: &Path) {
    if let (Some(s), Some(track)) = (served, a.track)
        && let Err(e) = s.catalogue().hand_over(back, &a.root.join(&a.added), track)
    {
        tracing::warn!("track fetch undo: {} not handed its track back: {e:#}", back.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The review of round 1.3's part 2, M2 (SK2.2 (d)): single-track fetch's reads meeting slskd busy (a 429, a proxy before it)
    /// are read again: never a failed search, never a failed read of its transfer, never "429" in its why.
    #[tokio::test]
    async fn single_track_reads_meeting_a_busy_slskd_go_on() {
        let sk = &Arc::new(crate::app::soulseek::Soulseek::without_server());
        let answers = serde_json::json!([{ "username": "peer-s", "hasFreeUploadSlot": true, "queueLength": 0, "uploadSpeed": 100,
            "files": [{ "filename": r"x\Glass Harbour\01 Slack Water.flac", "size": 1000, "length": 100 }] }]);
        let slskd = cratarr_fetchers::slskd::scripted::Scripted::new().read_busy(2).answers(answers.as_array().unwrap().clone()).responses_busy(1);
        let found = searched_through(&slskd.client(), "Glass Harbour Slack Water", None).await.expect("no failed search for slskd busy");
        assert_eq!(found.len(), 1);
        let d = std::env::temp_dir().join(format!("cratarr-single-busy-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        let slskd = cratarr_fetchers::slskd::scripted::Scripted::new().read_busy(READS + 5).writes_to(&d, None);
        let file = cratarr_fetchers::slskd::Offered { filename: r"x\01 Slack Water.flac".into(), size: 1, extension: None, bit_rate: None, bit_depth: None, sample_rate: None, length: None, is_locked: false };
        let id = fetch_through_for_tests(sk, &slskd.client(), d.clone(), d.join("staging"), "peer-s", file, &cratarr_core::serve::who::Acting::Cratarr, cratarr_outside::app::outside::By::for_tests()).await.unwrap();
        let started = std::time::Instant::now();
        while fetch_view(sk, &id).is_some_and(|v| matches!(v.state, Fetching::Queued | Fetching::Downloading | Fetching::Checking)) && started.elapsed() < Duration::from_secs(10) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let v = fetch_view(sk, &id).unwrap();
        let why = v.why.clone().unwrap_or_default();
        assert!(!why.contains("429") && !why.contains("slskd"), "followed to its end, then judged by the gate alone: {v:?}");
        assert!(matches!(v.state, Fetching::Passed | Fetching::Refused), "{v:?}");
        std::fs::remove_dir_all(&d).ok();
    }

    /// What a Better copy leaves: `added` in its album, the replaced track `old` named for the trash (paths relative to
    /// the library), and what its Undo reads.
    fn better_copy(tag: &str, added: &str, old: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("cratarr-better-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("A")).unwrap();
        std::fs::write(root.join(added), b"new").unwrap();
        let undo = root.join("undo.json");
        let a = Added { root: root.clone(), added: added.into(), trashed: Some(format!("100/{old}")), track: None, wrote: None };
        std::fs::write(&undo, serde_json::to_vec(&a).unwrap()).unwrap();
        (root, undo)
    }

    /// WM.23's placing half (COU.18 (d), T-COU-17; C-WM-7): a fetched track is placed untouched, its bytes the staged file's
    /// (sha256 before and after), beside its neighbours under their naming, through a hidden name; the placement (its record, the
    /// track's place on the list) said to the catalogue before it appears; no cover written in or beside. Never a tag cleared, copied
    /// or set; never a file but the track written. Red first: the track was retagged from a neighbour and the cover put inside.
    #[tokio::test]
    async fn a_fetched_track_is_placed_untouched() {
        use sha2::Digest;
        let d = std::env::temp_dir().join(format!("cratarr-wm23-place-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        let (music, data) = (d.join("music"), d.join("data"));
        std::fs::create_dir_all(&data).unwrap();
        let cat = std::sync::Arc::new(cratarr_store::catalogue::Catalogue::open(None, vec![music.clone()]).unwrap());
        let serve = cratarr_served::serve::Serve::open(Some(&data), cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        serve.library.set_kinds(vec![(0, cratarr_store::serve::copies::Kind::Main)]);
        serve.attach_catalogue(cat.clone());
        cratarr_served::serve::testing::add(&cat, &music, 0, &[("Glass Harbour/Deep Water/01 Breakwater.flac", "Breakwater"), ("Glass Harbour/Deep Water/02 Sea Wall.flac", "Sea Wall"), ("Glass Harbour/Deep Water/04 Undertow.flac", "Undertow")]);
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let album = serve.library.album_in(cratarr_domain::ids::FolderKey::of_row(0), "Glass Harbour/Deep Water").unwrap().expect("built");
        let record = cratarr_library::ids::record_number(&album).unwrap();
        let staged = d.join("a1b2c3.mp3");
        std::fs::write(&staged, b"the staged bytes, tags and all").unwrap();
        let before = sha2::Sha256::digest(std::fs::read(&staged).unwrap());
        let track = ReleaseTrack { disc: 1, position: 3, title: "Night Pier".into(), artist: "Glass Harbour".into(), length_ms: Some(200_000), recording: "rec-3".into(), have: None, track_id: "t-3".into(), artist_id: None, path: None, ..track_for(0, 0, "", "", None, "") };
        let wanted = Wanted { album: album.clone(), track, replace: None };
        let (dest, _undo) = place_track(&cratarr_gate::turn::Turn::for_tests(), &serve, &wanted, &staged, cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).expect("placed");
        assert_eq!(dest, music.join("Glass Harbour/Deep Water/03 Night Pier.mp3"), "named as its neighbours are");
        assert_eq!(sha2::Sha256::digest(std::fs::read(&dest).unwrap()), before, "its bytes the staged file's: no tag written, no cover inside");
        let mut names: Vec<String> = std::fs::read_dir(music.join("Glass Harbour/Deep Water")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["01 Breakwater.flac", "02 Sea Wall.flac", "03 Night Pier.mp3", "04 Undertow.flac"], "nothing written beside it, no hidden name left");
        let placed: Option<(i64, u32, u32)> = cat
            .db_for_tests()
            .query_row("SELECT record, disc, number FROM placements WHERE folder = 0 AND path = ?1", ["Glass Harbour/Deep Water/03 Night Pier.mp3"], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .ok();
        assert_eq!(placed, Some((record, 1, 3)), "said to the catalogue as placed, at its place");
        std::fs::remove_dir_all(&d).ok();
    }

    /// COU.2's fetch half (T-COU-15): "Pier" `al-302`, a one-track single, its picture P302 inside its one file and no cover file
    /// beside. A better copy of its track is never refused for want of a neighbour: placed in the single's folder, named as the file it
    /// replaces was with its own extension, its bytes the staged file's; the replaced file to the trash; and before it goes, P302, the
    /// record's picture's source, kept in Cratarr's store as the record's (`kept`). Red first: "The album has no other track to take
    /// its tags from".
    #[tokio::test]
    async fn a_better_copy_of_a_one_track_record_is_placed_and_keeps_its_picture() {
        let d = std::env::temp_dir().join(format!("cratarr-cou2-place-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        let (music, data) = (d.join("music"), d.join("data"));
        std::fs::create_dir_all(&data).unwrap();
        let single = music.join("Glass Harbour/Pier (2018)");
        std::fs::create_dir_all(&single).unwrap();
        let old = cratarr_catalogue::tags::fixtures::flac(&single, "01 Pier");
        let p302: Vec<u8> = b"\x89PNG\r\n\x1a\nP302-picture".to_vec();
        assert!(cratarr_gate::covers_inside::replace(&cratarr_gate::turn::Turn::for_tests(), std::slice::from_ref(&old), Some((&p302, "image/png"))).is_empty(), "P302 inside");
        let cat = std::sync::Arc::new(cratarr_store::catalogue::Catalogue::open(None, vec![music.clone()]).unwrap());
        let serve = cratarr_served::serve::Serve::open(Some(&data), cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        serve.library.set_kinds(vec![(0, cratarr_store::serve::copies::Kind::Main)]);
        serve.attach_catalogue(cat.clone());
        cat.walk_all();
        cat.pretend_read_for_tests();
        cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(0), "Glass Harbour/Pier (2018)/01 Pier.flac", &[("album", "Pier"), ("albumartist", "Glass Harbour"), ("title", "Pier"), ("tracknumber", "1")]);
        cat.identify().unwrap();
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let album = serve.library.album_in(cratarr_domain::ids::FolderKey::of_row(0), "Glass Harbour/Pier (2018)").unwrap().expect("built");
        let record = cratarr_library::ids::record_number(&album).unwrap();
        let (tracks, ..) = cratarr_base::app::renumber_base::tracks_of_in(&serve, &album).unwrap();
        assert_eq!(tracks.len(), 1, "a one-track single");
        let staged = d.join("a1b2c3.mp3");
        std::fs::write(&staged, b"the better copy's bytes").unwrap();
        let track = ReleaseTrack { disc: 1, position: 1, title: "Pier".into(), artist: "Glass Harbour".into(), length_ms: Some(200_000), recording: "rec-1".into(), have: None, track_id: "t-1".into(), artist_id: None, path: None, ..track_for(0, 0, "", "", None, "") };
        let wanted = Wanted { album: album.clone(), track, replace: Some(tracks[0].id.clone()) };
        let (dest, _undo) = place_track(&cratarr_gate::turn::Turn::for_tests(), &serve, &wanted, &staged, cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).expect("never refused for want of a neighbour");
        assert_eq!(dest, single.join("01 Pier.mp3"), "named as the file it replaces was, its own extension, in its folder");
        assert_eq!(std::fs::read(&dest).unwrap(), b"the better copy's bytes", "untouched");
        assert!(!old.exists(), "the replaced file to the trash");
        let kept = cat.kept_cover(record).unwrap().expect("its picture kept before the file went");
        assert_eq!((kept.bytes.as_slice(), kept.how.as_str()), (p302.as_slice(), cratarr_store::catalogue::covers::KEPT), "P302, kept as the record's");
        std::fs::remove_dir_all(&d).ok();
    }

    fn album(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("cratarr-swap-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("A")).unwrap();
        std::fs::write(root.join("staged.flac"), b"new").unwrap();
        std::fs::write(root.join("A/one.flac"), b"old").unwrap();
        root
    }

    fn names_in(d: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    #[test]
    fn a_better_copy_is_whole_and_tagged_before_the_old_track_leaves() {
        let root = album("order");
        let dest = root.join("A/one.flac");
        let tagged = |part: &Path| -> Result<()> {
            assert_eq!(std::fs::read(root.join("A/one.flac")).unwrap(), b"old", "the old track still in its place");
            assert_eq!(part.extension().and_then(|x| x.to_str()), Some("flac"), "the tag writer goes by it");
            std::fs::write(part, b"new, tagged")?;
            Ok(())
        };
        let token = swap_in(&cratarr_gate::turn::Turn::for_tests(), &root, &root.join("staged.flac"), &dest, Some("A/one.flac"), &root.join("A/one.flac"), 100, tagged).unwrap();
        assert_eq!(token.as_deref(), Some("100/A/one.flac"));
        assert_eq!(std::fs::read(&dest).unwrap(), b"new, tagged");
        assert_eq!(std::fs::read(root.join(cratarr_store::catalogue::TRASH_DIR).join("100/A/one.flac")).unwrap(), b"old");
        assert_eq!(names_in(&root.join("A")), ["one.flac"], "no part left");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_better_copy_that_cannot_be_made_leaves_the_album_as_it_was() {
        let root = album("fails");
        let dest = root.join("A/one.flac");
        let refused = |_: &Path| -> Result<()> { bail!("its tags did not read back as written") };
        swap_in(&cratarr_gate::turn::Turn::for_tests(), &root, &root.join("staged.flac"), &dest, Some("A/one.flac"), &dest, 100, refused).unwrap_err();
        assert_eq!(std::fs::read(&dest).unwrap(), b"old");
        assert_eq!(names_in(&root.join("A")), ["one.flac"]);
        assert!(!root.join(cratarr_store::catalogue::TRASH_DIR).exists(), "the old track never left");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_missing_track_refused_for_its_name_being_taken_leaves_no_part_and_a_better_copy_puts_the_old_one_back() {
        let root = album("taken");
        std::fs::write(root.join("A/two.flac"), b"in the way").unwrap();
        let dest = root.join("A/two.flac");
        let tagged = |_: &Path| -> Result<()> { Ok(()) };
        assert!(swap_in(&cratarr_gate::turn::Turn::for_tests(), &root, &root.join("staged.flac"), &dest, None, &dest, 100, tagged).unwrap_err().to_string().contains("there already"));
        swap_in(&cratarr_gate::turn::Turn::for_tests(), &root, &root.join("staged.flac"), &dest, Some("A/one.flac"), &dest, 100, tagged).unwrap_err();
        assert_eq!(names_in(&root.join("A")), ["one.flac", "two.flac"]);
        assert_eq!(std::fs::read(root.join("A/one.flac")).unwrap(), b"old");
        std::fs::remove_dir_all(&root).ok();
    }

    fn in_trash(root: &Path, old: &str) {
        let at = root.join(cratarr_store::catalogue::TRASH_DIR).join("100").join(old);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, b"old").unwrap();
    }

    #[test]
    fn undo_of_a_better_copy_takes_the_new_track_out_and_puts_the_old_one_back() {
        let (root, undo) = better_copy("plain", "A/new.flac", "A/old.flac");
        in_trash(&root, "A/old.flac");
        undo_at(&cratarr_gate::turn::Turn::for_tests(), None, &undo, &root.join("A/new.flac")).unwrap();
        assert_eq!(std::fs::read(root.join("A/old.flac")).unwrap(), b"old");
        assert!(!root.join("A/new.flac").exists());
        assert!(!undo.exists(), "done once");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_new_track_with_the_old_ones_name_does_not_stand_in_the_way_of_its_undo() {
        let (root, undo) = better_copy("same-name", "A/one.flac", "A/one.flac");
        in_trash(&root, "A/one.flac");
        undo_at(&cratarr_gate::turn::Turn::for_tests(), None, &undo, &root.join("A/one.flac")).unwrap();
        assert_eq!(std::fs::read(root.join("A/one.flac")).unwrap(), b"old");
        std::fs::remove_dir_all(&root).ok();
    }

    /// Server outside 2 (the audit of 2026-12-10): a better copy's Add a stop cut off between its two renames, the track it
    /// replaces in the trash and the new one not in its place yet; its run keeps it, its Undo kept first. The Undo puts the old
    /// track back, there being nothing to take out. Never an album left a track short by its Undo. Red first: the Undo stopped on
    /// the new track not being there, and the old one stayed in the trash.
    #[test]
    fn undo_of_a_better_copy_cut_off_between_its_renames_puts_the_old_one_back() {
        for (tag, added) in [("between", "A/new.flac"), ("between-same-name", "A/old.flac")] {
            let (root, undo) = better_copy(tag, added, "A/old.flac");
            // Not in its place yet.
            std::fs::remove_file(root.join(added)).unwrap();
            in_trash(&root, "A/old.flac");
            undo_at(&cratarr_gate::turn::Turn::for_tests(), None, &undo, &root.join(added)).unwrap();
            assert_eq!(std::fs::read(root.join("A/old.flac")).unwrap(), b"old", "{tag}");
            assert!(!undo.exists(), "done once");
            std::fs::remove_dir_all(&root).ok();
        }
    }

    #[test]
    fn undo_of_a_better_copy_leaves_the_new_track_when_the_trash_has_let_the_old_one_go() {
        for (tag, added) in [("purged", "A/new.flac"), ("purged-same-name", "A/old.flac")] {
            let (root, undo) = better_copy(tag, added, "A/old.flac");
            assert!(undo_at(&cratarr_gate::turn::Turn::for_tests(), None, &undo, &root.join(added)).unwrap_err().to_string().contains("no longer in the trash"), "{tag}");
            assert_eq!(std::fs::read(root.join(added)).unwrap(), b"new", "{tag}");
            assert!(undo.exists(), "{tag}: still its Undo, to say why again");
            std::fs::remove_dir_all(&root).ok();
        }
    }

    #[test]
    fn undo_of_a_better_copy_leaves_the_new_track_when_a_file_is_back_at_the_old_name() {
        let (root, undo) = better_copy("taken", "A/new.flac", "A/old.flac");
        in_trash(&root, "A/old.flac");
        std::fs::write(root.join("A/old.flac"), b"someone else's").unwrap();
        assert!(undo_at(&cratarr_gate::turn::Turn::for_tests(), None, &undo, &root.join("A/new.flac")).unwrap_err().to_string().contains("exists again"));
        assert_eq!(std::fs::read(root.join("A/new.flac")).unwrap(), b"new");
        assert_eq!(std::fs::read(root.join("A/old.flac")).unwrap(), b"someone else's");
        std::fs::remove_dir_all(&root).ok();
    }

    /// A file where its folder was passes the look first: only the restore itself finds out.
    #[test]
    fn the_new_track_goes_back_where_the_old_ones_restore_fails_after_all() {
        let (root, undo) = better_copy("late", "A/new.flac", "B/old.flac");
        in_trash(&root, "B/old.flac");
        std::fs::write(root.join("B"), b"a file where its folder was").unwrap();
        undo_at(&cratarr_gate::turn::Turn::for_tests(), None, &undo, &root.join("A/new.flac")).unwrap_err();
        assert_eq!(std::fs::read(root.join("A/new.flac")).unwrap(), b"new", "back in its album");
        assert!(root.join(cratarr_store::catalogue::TRASH_DIR).join("100/B/old.flac").is_file(), "the old one where it was");
        std::fs::remove_dir_all(&root).ok();
    }

    /// 0092's Undo for an added track: it takes out only the file it placed. A file at its place
    /// that is not that one any more (a person's own, a later Better copy's) is left as it is, and said. Red first: whatever lay at
    /// the added track's place went to the trash.
    #[tokio::test]
    async fn an_added_tracks_undo_leaves_a_file_changed_since_as_it_is() {
        let d = std::env::temp_dir().join(format!("cratarr-added-since-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        let (music, data) = (d.join("music"), d.join("data"));
        std::fs::create_dir_all(&data).unwrap();
        let cat = std::sync::Arc::new(cratarr_store::catalogue::Catalogue::open(None, vec![music.clone()]).unwrap());
        let serve = cratarr_served::serve::Serve::open(Some(&data), cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        serve.library.set_kinds(vec![(0, cratarr_store::serve::copies::Kind::Main)]);
        serve.attach_catalogue(cat.clone());
        cratarr_served::serve::testing::add(&cat, &music, 0, &[("Glass Harbour/Deep Water/01 Breakwater.flac", "Breakwater"), ("Glass Harbour/Deep Water/02 Sea Wall.flac", "Sea Wall")]);
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let album = serve.library.album_in(cratarr_domain::ids::FolderKey::of_row(0), "Glass Harbour/Deep Water").unwrap().expect("built");
        let staged = d.join("a1b2c3.mp3");
        std::fs::write(&staged, b"the staged bytes").unwrap();
        let track = ReleaseTrack { disc: 1, position: 3, title: "Night Pier".into(), artist: "Glass Harbour".into(), length_ms: Some(200_000), recording: "rec-3".into(), have: None, track_id: "t-3".into(), artist_id: None, path: None, ..track_for(0, 0, "", "", None, "") };
        let (dest, undo) = place_track(&cratarr_gate::turn::Turn::for_tests(), &serve, &Wanted { album, track, replace: None }, &staged, cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).expect("placed");
        std::fs::write(&dest, b"their own since").unwrap();

        let undone = undo_at(&cratarr_gate::turn::Turn::for_tests(), Some(&serve), &undo, &dest);
        assert_eq!(std::fs::read(&dest).ok().as_deref(), Some(&b"their own since"[..]), "never taken");
        assert!(undone.is_err_and(|e| e.to_string().contains("changed since it was written")), "and said");
        std::fs::remove_dir_all(&d).ok();
    }

    /// An added track's Undo where its library's folder is now (CU17: a Change folder since, the trash in it moved with it, as the
    /// Undo loop finds the track): the new one out and the old one back there. Red first: it acted at the folder's old path.
    #[test]
    fn an_added_tracks_undo_acts_where_its_library_is_now() {
        let (root, _) = better_copy("moved", "A/new.flac", "A/old.flac");
        in_trash(&root, "A/old.flac");
        let now = root.with_file_name(format!("cratarr-better-moved-now-{}", std::process::id()));
        std::fs::remove_dir_all(&now).ok();
        std::fs::rename(&root, &now).unwrap();

        let undone = undo_at(&cratarr_gate::turn::Turn::for_tests(), None, &now.join("undo.json"), &now.join("A/new.flac"));
        assert_eq!(std::fs::read(now.join("A/old.flac")).ok().as_deref(), Some(&b"old"[..]), "{undone:?}");
        assert!(!now.join("A/new.flac").exists(), "the new one out");
        std::fs::remove_dir_all(&now).ok();
    }

    /// An added track's Undo with its print as placed takes out that track, still as placed, and puts the old one back.
    #[test]
    fn an_added_tracks_undo_takes_out_the_one_it_placed() {
        let (root, undo) = better_copy("as-placed", "A/new.flac", "A/old.flac");
        in_trash(&root, "A/old.flac");
        let mut a: Added = serde_json::from_slice(&std::fs::read(&undo).unwrap()).unwrap();
        a.wrote = Some(cratarr_store::journal::print(&root.join("A/new.flac")).unwrap());
        std::fs::write(&undo, serde_json::to_vec(&a).unwrap()).unwrap();
        undo_at(&cratarr_gate::turn::Turn::for_tests(), None, &undo, &root.join("A/new.flac")).unwrap();
        assert_eq!(std::fs::read(root.join("A/old.flac")).unwrap(), b"old");
        assert!(!root.join("A/new.flac").exists(), "the one it placed out");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_track_is_converted_to_its_librarys_limit() {
        use cratarr_store::{
            settings::Libraries, settings::LibraryKind, settings::LibrarySetting, settings::Quality, settings::Saved,
            settings::SourceConfig,
        };
        // Each library by its folder's id, at its path (CU17): the library whose path is the root, never one whose id reads as it.
        let at = |id: &str, path: &str, kind| LibrarySetting { path: Some(path.into()), ..LibrarySetting::new(id, kind) };
        let libraries = Libraries(vec![
            at("0", "/music", LibraryKind::Main),
            at("1", "/incoming/", LibraryKind::Incoming),
            LibrarySetting { quality: Some(Quality::Hr96), ..at("2", "/hires", LibraryKind::Incoming) },
        ]);
        let saved = Saved {
            sources: vec![SourceConfig { id: "cratarr".into(), kind: cratarr_base::source::cratarr::KIND.id.into(), enabled: true, libraries, values: Default::default() }],
            ..Default::default()
        };
        assert_eq!(quality_at(Some(&saved), Path::new("/music")), Quality::Cd, "a main library's by its kind");
        assert_eq!(quality_at(Some(&saved), Path::new("/incoming")), Quality::None, "Incoming's by its kind: as it is");
        assert_eq!(quality_at(Some(&saved), Path::new("/hires")), Quality::Hr96);
        assert_eq!(quality_at(Some(&saved), Path::new("/elsewhere")), Quality::Cd);
        assert_eq!(quality_at(Some(&saved), Path::new("1")), Quality::Cd, "an id is no folder");
        assert_eq!(quality_at(None, Path::new("/incoming")), Quality::Cd, "nothing saved: CD format");
    }

    #[test]
    fn a_new_track_is_named_as_its_neighbour_is() {
        assert_eq!(name_like("05 Euphoria.flac", 6, "Bloom", "flac"), "06 Bloom.flac");
        assert_eq!(name_like("05 - Euphoria.flac", 6, "Bloom", "mp3"), "06 - Bloom.mp3");
        assert_eq!(name_like("05 Arushi Jain - Euphoria.flac", 6, "Bloom: Part 1", "flac"), "06 Arushi Jain - Bloom_ Part 1.flac");
        assert_eq!(name_like("Euphoria.flac", 6, "Bloom", "flac"), "06 Bloom.flac");
        assert_eq!(name_like("005 Euphoria.flac", 12, "Bloom", "flac"), "012 Bloom.flac");
    }

    #[test]
    fn soulseek_is_asked_for_words() {
        assert_eq!(query("Arushi Jain", "Delight (Reprise) — Part 2"), "Arushi Jain Delight Reprise Part 2");
    }

    #[test]
    fn a_file_off_the_recordings_length_or_damaged_is_refused_before_acoustid() {
        let p = |secs: f64, damaged: u32| cratarr_outside::acoustid::Print { fingerprint: String::new(), duration_secs: secs, damaged, flaws: Default::default() };
        assert!(refused_for(&p(240.0, 0), Some(241_500)).is_ok());
        assert_eq!(refused_for(&p(236.0, 0), Some(240_000)).unwrap_err().to_string(), "It is 4 s shorter than the recording");
        assert_eq!(refused_for(&p(240.0, 3), Some(240_000)).unwrap_err().to_string(), "3 frames would not decode");
        assert!(refused_for(&p(240.0, 0), None).is_ok());
    }

    /// SKR4.2: the census's case. A recording of 179.8 s; a file slskd lists as 181 s that decodes to 181.9 s. The pairing fits it
    /// and the check passes it, both by 181 s: never found and paired, then refused by the check.
    #[test]
    fn skr42_the_census_file_passes_the_check_as_it_passed_the_search() {
        let p = |secs: f64| cratarr_outside::acoustid::Print { fingerprint: String::new(), duration_secs: secs, damaged: 0, flaws: Default::default() };
        assert_eq!(cratarr_assign::fit(Some(179_800), cratarr_assign::ms_of_secs(181)), cratarr_assign::Fit::Within(1_200), "the pairing");
        assert!(refused_for_soulseek(&p(181.9), Some(179_800)).is_ok(), "the check, as the pairing");
        assert!(refused_for(&p(181.9), Some(179_800)).is_ok(), "single-track fetch's gate, the same rule");
    }

    /// SKR4.3: a length truly off is still refused, in whole seconds, whatever slskd listed.
    #[test]
    fn skr43_a_truly_wrong_length_is_still_refused() {
        let p = |secs: f64| cratarr_outside::acoustid::Print { fingerprint: String::new(), duration_secs: secs, damaged: 0, flaws: Default::default() };
        assert_eq!(refused_for_soulseek(&p(190.0), Some(180_000)).unwrap_err().to_string(), "It is 10 s longer than the recording");
        assert_eq!(refused_for_soulseek(&p(190.9), Some(180_000)).unwrap_err().to_string(), "It is 10 s longer than the recording");
        assert_eq!(refused_for_soulseek(&p(177.0), Some(180_000)).unwrap_err().to_string(), "It is 3 s shorter than the recording");
    }

    #[test]
    fn the_release_lists_every_track_with_the_file_that_holds_it() {
        let v = serde_json::json!({
            "id": "rel", "title": "Delight", "date": "2023-03-10",
            "artist-credit": [{ "name": "Arushi Jain", "joinphrase": "", "artist": { "id": "art" } }],
            "media": [{ "position": 1, "tracks": [
                { "id": "t1", "position": 1, "title": "Euphoria", "length": 300_000, "recording": { "id": "r1" }, "artist-credit": [{ "name": "Arushi Jain", "artist": { "id": "art" } }] },
                { "id": "t2", "position": 2, "title": "Bloom", "length": 250_000, "recording": { "id": "r2" }, "artist-credit": [{ "name": "Arushi Jain", "artist": { "id": "art" } }] }
            ]}]
        });
        let mut view = release_of(&v);
        assert_eq!((view.year, view.artist.as_str(), view.tracks.len()), (Some(2023), "Arushi Jain", 2));
        let files = vec![cratarr_base::app::renumber_base::Track { id: "f1".into(), path: PathBuf::from("/m/a/01 Euphoria.flac"), place: (0, "a/01 Euphoria.flac".into()), file: "01 Euphoria.flac".into(), title: "Euphoria".into(), secs: 301, disc: Some(1), track: Some(1) }];
        place(&mut view, &files);
        assert_eq!(view.tracks[0].have.as_ref().map(|h| h.id.as_str()), Some("f1"));
        assert!(view.tracks[1].have.is_none(), "Bloom is missing");
        assert_eq!((view.tracks[1].recording.as_str(), view.tracks[1].track_id.as_str()), ("r2", "t2"));
    }

    // ---- A file already on the server

    use cratarr_catalogue::tags::fixtures::dir;
    use lofty::tag::ItemKey;

    fn tags(path: &Path, items: &[(ItemKey, &str)]) {
        use lofty::tag::{ItemValue, TagItem};
        cratarr_gate::retag::rewrite(&cratarr_gate::turn::Turn::for_tests(),
            path,
            |tag| {
                for (k, v) in items {
                    tag.insert(TagItem::new(k.clone(), ItemValue::Text(v.to_string())));
                }
            },
            |_| Ok(()),
        )
        .unwrap();
    }

    /// Ten seconds of a tone as FLAC at `path`, tagged as the old drive's file is: its own number 06.
    fn old_flac(path: &Path, name: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let w = cratarr_media::analysis::tests::wav(name, 10.0, |t| 0.2 * (t * (440.0 + 200.0 * (t * 0.7).sin()) * std::f64::consts::TAU).sin() as f32);
        cratarr_media::convert::to_cd_flac(&w, path).unwrap();
        std::fs::remove_file(&w).ok();
        tags(path, &[(ItemKey::TrackArtist, "Arushi Jain"), (ItemKey::AlbumTitle, "Delight"), (ItemKey::TrackTitle, "Bloom"), (ItemKey::TrackNumber, "06")]);
    }

    /// The release: Bloom (r7) is its seventh track, ten seconds long.
    fn delight() -> ReleaseView {
        let credit = serde_json::json!([{ "name": "Arushi Jain", "joinphrase": "", "artist": { "id": "art" } }]);
        release_of(&serde_json::json!({
            "id": "rel", "title": "Delight", "artist-credit": credit,
            "media": [{ "position": 1, "tracks": [
                { "id": "t6", "position": 6, "title": "Euphoria", "length": 300_000, "recording": { "id": "r6" }, "artist-credit": credit },
                { "id": "t7", "position": 7, "title": "Bloom", "length": 10_000, "recording": { "id": "r7" }, "artist-credit": credit }
            ]}]
        }))
    }

    fn acoustid_says(score: f32, recording: &str) -> impl FnOnce(cratarr_outside::acoustid::Print) -> std::future::Ready<Result<Vec<cratarr_outside::acoustid::Found>>> {
        let found = vec![cratarr_outside::acoustid::Found { score, recordings: vec![cratarr_outside::acoustid::Recording::of(recording)] }];
        move |_| std::future::ready(Ok(found))
    }

    async fn never_asked(_: cratarr_outside::acoustid::Print) -> Result<Vec<cratarr_outside::acoustid::Found>> {
        panic!("AcoustID is not asked about a file refused before it")
    }

    #[test]
    fn only_a_file_inside_cratarrs_slskd_folder_is_taken() {
        let d = dir("trackfile-paths");
        let root = d.join("cratarr");
        std::fs::create_dir_all(root.join("Old drive")).unwrap();
        std::fs::write(root.join("Old drive/06 Bloom.flac"), b"x").unwrap();
        std::fs::write(root.join("Old drive/notes.txt"), b"x").unwrap();
        std::fs::write(d.join("outside.flac"), b"x").unwrap();
        let batch = "0b6f4bd4-2f0c-4b7e-9a51-6c1c0d8f7a11";
        std::fs::create_dir_all(root.join(batch)).unwrap();
        std::fs::write(root.join(batch).join("x.flac"), b"x").unwrap();
        let root = std::fs::canonicalize(&root).unwrap();
        assert_eq!(file_in(&root, "Old drive/06 Bloom.flac").unwrap(), root.join("Old drive").join("06 Bloom.flac"));
        assert!(file_in(&root, "../outside.flac").is_err(), "..");
        assert!(file_in(&root, "Old drive/../../outside.flac").is_err(), ".. further in");
        assert!(file_in(&root, "Old drive/../Old drive/06 Bloom.flac").is_err(), ".. even when it comes back in");
        assert!(file_in(&root, d.join("outside.flac").to_str().unwrap()).is_err(), "absolute, outside");
        assert!(file_in(&root, root.join("Old drive/06 Bloom.flac").to_str().unwrap()).is_err(), "absolute, even inside");
        assert!(file_in(&root, "Old drive/notes.txt").is_err(), "not FLAC or MP3");
        assert!(file_in(&root, "Old drive").is_err(), "a folder");
        assert!(file_in(&root, "").is_err());
        assert_eq!(file_in(&root, &format!("{batch}/x.flac")).unwrap_err().to_string(), "That file is one of Cratarr's own downloads");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(d.join("outside.flac"), root.join("Old drive/link out.flac")).unwrap();
            assert!(file_in(&root, "Old drive/link out.flac").is_err(), "a link leading out");
            std::os::unix::fs::symlink(root.join("Old drive/06 Bloom.flac"), root.join("link in.flac")).unwrap();
            assert!(file_in(&root, "link in.flac").is_ok(), "a link inside");
            assert!(files_in(&root).iter().all(|f| f.name != "link out.flac"), "nor listed");
        }
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn the_listing_reads_tags_and_leaves_out_what_is_not_audio() {
        let d = dir("trackfile-list");
        let file = d.join("Old drive/06 Bloom.flac");
        old_flac(&file, "trackfile-list");
        std::fs::write(d.join("Old drive/notes.txt"), b"x").unwrap();
        std::fs::write(d.join("Old drive/cover.jpg"), b"x").unwrap();
        std::fs::write(d.join("Old drive/.hidden.flac"), b"x").unwrap();
        let batch = d.join("0b6f4bd4-2f0c-4b7e-9a51-6c1c0d8f7a11");
        std::fs::create_dir_all(&batch).unwrap();
        std::fs::copy(&file, batch.join("mid-fetch.flac")).unwrap();
        let files = files_in(&std::fs::canonicalize(&d).unwrap());
        assert_eq!(files.len(), 1, "{files:?}");
        let f = &files[0];
        assert_eq!((f.path.as_str(), f.name.as_str(), f.bytes), ("Old drive/06 Bloom.flac", "06 Bloom.flac", std::fs::metadata(&file).unwrap().len()));
        assert_eq!((f.artist.as_deref(), f.album.as_deref(), f.title.as_deref(), f.track_no), (Some("Arushi Jain"), Some("Delight"), Some("Bloom"), Some(6)));
        assert!(f.duration_secs.is_some_and(|s| (s - 10.0).abs() < 0.1), "{:?}", f.duration_secs);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn asked_words_put_the_best_match_first() {
        let f = |name: &str, artist: Option<&str>, title: Option<&str>| TrackFile {
            path: name.into(),
            name: name.into(),
            bytes: 1,
            duration_secs: None,
            artist: artist.map(Into::into),
            album: None,
            title: title.map(Into::into),
            track_no: None,
        };
        let mut files = vec![f("01 Euphoria.flac", Some("Arushi Jain"), Some("Euphoria")), f("x.mp3", None, None), f("07.flac", Some("Arushi Jain"), Some("Bloom"))];
        by_words(&mut files, "arushi jain - Bloom");
        let order = |files: &[TrackFile]| files.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
        assert_eq!(order(&files), ["07.flac", "01 Euphoria.flac", "x.mp3"]);
        by_words(&mut files, " – ");
        assert_eq!(order(&files), ["07.flac", "01 Euphoria.flac", "x.mp3"], "no words: the order kept");
    }

    #[test]
    fn the_recording_places_the_track_never_the_files_own_number() {
        let t = track_of(delight(), "r7", false).unwrap();
        assert_eq!((t.disc, t.position, t.title.as_str()), (1, 7, "Bloom"));
        assert!(track_of(delight(), "r9", false).is_err(), "not on the release");
        // The file says 06; taken into the album beside 05, it is named 07, its name padded as its neighbours'. Changed by the plan
        // (WM.23, C-WM-7): it is no longer tagged 07; placed untouched, it is track 7 by its placement.
        assert_eq!(name_like("05 Euphoria.flac", t.position, &t.title, "flac"), "07 Bloom.flac");
    }

    /// X3: AcoustID knowing nothing of a file (no print, or a print it holds no recording for) is judged by titles and lengths, as
    /// with no recording: a small release with no fingerprints is no wrong file.
    #[tokio::test]
    async fn acoustid_knowing_nothing_is_judged_by_titles_and_lengths() {
        let d = dir("trackfile-unknown");
        let from = d.join("cratarr/Old drive/06 Bloom.flac");
        old_flac(&from, "trackfile-unknown");
        let track = track_of(delight(), "r7", false).unwrap();
        let nothing = |_| std::future::ready(Ok::<Vec<cratarr_outside::acoustid::Found>, anyhow::Error>(Vec::new()));
        assert_eq!(take(&from, &d.join("staging/f1/06 Bloom.flac"), &track, nothing, door_prints).await.unwrap(), 1.0);
        let unlinked = |_| std::future::ready(Ok::<Vec<cratarr_outside::acoustid::Found>, anyhow::Error>(vec![cratarr_outside::acoustid::Found { score: 0.9, recordings: Vec::new() }]));
        assert_eq!(take(&from, &d.join("staging/f2/06 Bloom.flac"), &track, unlinked, door_prints).await.unwrap(), 1.0, "a print it holds no recording for");
        std::fs::remove_dir_all(&d).ok();
    }

    #[tokio::test]
    async fn a_file_on_the_server_is_copied_and_gated_its_original_left() {
        let d = dir("trackfile-take");
        let from = d.join("cratarr/Old drive/06 Bloom.flac");
        old_flac(&from, "trackfile-take");
        let before = std::fs::read(&from).unwrap();
        let track = track_of(delight(), "r7", false).unwrap();
        let to = d.join("staging/f1/06 Bloom.flac");
        assert_eq!(take(&from, &to, &track, acoustid_says(0.97, "r7"), door_prints).await.unwrap(), 0.97);
        assert_eq!(std::fs::read(&from).unwrap(), before, "the original stays as it was");
        assert_eq!(std::fs::read(&to).unwrap(), before, "a copy staged");
        // AcoustID names another recording (no twin, the requested one having fingerprints, as its request keeps it), or is not
        // sure: refused.
        track.prints.set(true);
        let err = take(&from, &d.join("staging/f2/06 Bloom.flac"), &track, acoustid_says(0.99, "r6"), door_prints).await.unwrap_err();
        assert_eq!(err.to_string(), "AcoustID knows this file as another recording (r6)");
        assert!(take(&from, &d.join("staging/f3/06 Bloom.flac"), &track, acoustid_says(0.8, "r7"), door_prints).await.is_err());
        // Off the recording's length: refused before AcoustID is asked.
        let longer = ReleaseTrack { length_ms: Some(30_000), ..track.clone() };
        let err = take(&from, &d.join("staging/f4/06 Bloom.flac"), &longer, never_asked, door_prints).await.unwrap_err();
        assert_eq!(err.to_string(), "It is 20 s shorter than the recording");
        assert_eq!(std::fs::read(&from).unwrap(), before, "and the original still there");
        std::fs::remove_dir_all(&d).ok();
    }

    /// C51b, OQ9 (a), Q29: a track whose list gives no recording (Discogs', Bandcamp's) passes the gate on its sound and length,
    /// AcoustID not asked; off its length it is still refused.
    #[tokio::test]
    async fn the_gate_with_no_recording_judges_by_sound_and_length() {
        let d = dir("trackfile-norecording");
        let from = d.join("cratarr/Old drive/06 Bloom.flac");
        old_flac(&from, "trackfile-norecording");
        let track = ReleaseTrack { recording: String::new(), ..track_of(delight(), "r7", false).unwrap() };
        assert_eq!(take(&from, &d.join("staging/f1/06 Bloom.flac"), &track, never_asked, door_prints).await.unwrap(), 1.0, "AcoustID never asked");
        let longer = ReleaseTrack { length_ms: Some(30_000), ..track.clone() };
        let err = take(&from, &d.join("staging/f2/06 Bloom.flac"), &longer, never_asked, door_prints).await.unwrap_err();
        assert_eq!(err.to_string(), "It is 20 s shorter than the recording");
        std::fs::remove_dir_all(&d).ok();
    }

    #[tokio::test]
    async fn acoustid_that_could_not_be_asked_is_no_refusal_of_the_file() {
        let d = dir("trackfile-notasked");
        let from = d.join("cratarr/Old drive/06 Bloom.flac");
        old_flac(&from, "trackfile-notasked");
        let track = track_of(delight(), "r7", false).unwrap();
        let away = |_| std::future::ready(Err(anyhow::anyhow!("AcoustID could not be reached")));
        let err = take(&from, &d.join("staging/f1/06 Bloom.flac"), &track, away, door_prints).await.unwrap_err();
        assert!(err.is::<NotAsked>());
        assert_eq!(format!("{err:#}"), "AcoustID could not be reached", "said as it failed");
        // Its own verdict (the requested recording having fingerprints), and one made before it is asked, are refusals.
        track.prints.set(true);
        let err = take(&from, &d.join("staging/f2/06 Bloom.flac"), &track, acoustid_says(0.99, "r6"), door_prints).await.unwrap_err();
        assert!(!err.is::<NotAsked>());
        let longer = ReleaseTrack { length_ms: Some(30_000), ..track.clone() };
        let err = take(&from, &d.join("staging/f3/06 Bloom.flac"), &longer, never_asked, door_prints).await.unwrap_err();
        assert!(!err.is::<NotAsked>());
        std::fs::remove_dir_all(&d).ok();
    }

    /// Y7: while background reading is paused, Soulseek's gate asks AcoustID nothing: the file is not judged (`NotAsked`), so its
    /// record holds at its check. Unpaused, AcoustID is asked again.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn acoustid_is_not_asked_while_background_reading_is_paused() {
        use cratarr_store::{
            app::switches::BACKGROUND, app::switches::PAUSED, app::switches::set_for_tests, app::switches::TEST_STATE,
        };
        let _one = TEST_STATE.write().await;
        let d = dir("trackfile-paused");
        let from = d.join("cratarr/Old drive/06 Bloom.flac");
        old_flac(&from, "trackfile-paused");
        let track = track_of(delight(), "r7", false).unwrap();
        let was = set_for_tests(BACKGROUND, false);
        let paused = take_held(&from, &d.join("staging/f1/06 Bloom.flac"), &track, |p| unless_paused(never_asked, p), door_prints).await;
        set_for_tests(BACKGROUND, true);
        let says = acoustid_says(0.97, "r7");
        let unpaused = take_held(&from, &d.join("staging/f2/06 Bloom.flac"), &track, |p| unless_paused(says, p), door_prints).await;
        set_for_tests(BACKGROUND, was);
        let err = paused.unwrap_err();
        assert!(err.is::<NotAsked>(), "{err:#}");
        assert_eq!(format!("{err:#}"), PAUSED);
        assert_eq!(unpaused.unwrap(), 0.97);
        std::fs::remove_dir_all(&d).ok();
    }

    /// SRC-3 (the audit of 0.18.8, H1): a single fetch's and the bulk queue's check (`gate_with`) asked AcoustID through a pause;
    /// only Soulseek's whole-record check held. Paused, the intake's check asks nothing and says why (`NotAsked`).
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn the_intakes_check_asks_acoustid_nothing_while_paused() {
        use cratarr_store::{
            app::switches::BACKGROUND, app::switches::PAUSED, app::switches::set_for_tests, app::switches::TEST_STATE,
        };
        let _one = TEST_STATE.write().await;
        let d = dir("trackfile-intake-paused");
        let from = d.join("cratarr/Old drive/06 Bloom.flac");
        old_flac(&from, "trackfile-intake-paused");
        let track = track_of(delight(), "r7", false).unwrap();
        let was = set_for_tests(BACKGROUND, false);
        let paused = tokio::spawn({
            let (from, to, track) = (from.clone(), d.join("staging/f1/06 Bloom.flac"), track.clone());
            async move { take_held(&from, &to, &track, never_asked, door_prints).await }
        })
        .await;
        set_for_tests(BACKGROUND, was);
        let err = paused.expect("AcoustID was asked while paused").unwrap_err();
        assert!(err.is::<NotAsked>(), "{err:#}");
        assert_eq!(format!("{err:#}"), PAUSED);
        std::fs::remove_dir_all(&d).ok();
    }

    // ---- What the gate hears (0.10): synthetic sound, a few seconds at 44.1 kHz

    use std::f64::consts::TAU;
            use cratarr_outside::app::track_fetch_turn::NotAsked;
            use cratarr_records::{app::track_fetch_records::ReleaseTrack, app::track_fetch_records::ReleaseView};

    /// Noise, -1..1, the same for the same sample (a hash of its index, so `wav`'s `Fn` can make it).
    fn noise(t: f64) -> f64 {
        let mut z = ((t * 44_100.0).round() as u64).wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }

    /// A sine sweeping from 100 Hz up to `top` over `secs`.
    fn sweep(t: f64, secs: f64, top: f64) -> f64 {
        (TAU * (100.0 * t + (top - 100.0) * t * t / (2.0 * secs))).sin()
    }

    /// Tones every 100 Hz from 100 Hz to `top`, each at `level(hz)` and in a phase of its own: noise of that band.
    fn tones(top: f64, level: impl Fn(f64) -> f64) -> impl Fn(f64) -> f64 {
        let tones: Vec<(f64, f64, f64)> =
            (1u32..).map(|i| f64::from(i) * 100.0).take_while(|&hz| hz <= top).map(|hz| (hz, level(hz), std::f64::consts::PI * noise(hz / 44_100.0))).collect();
        move |t: f64| tones.iter().map(|&(hz, a, phase)| a * (TAU * hz * t + phase).sin()).sum::<f64>()
    }

    fn wav(name: &str, secs: f64, f: impl Fn(f64) -> f32) -> PathBuf {
        cratarr_media::analysis::tests::wav(name, secs, f)
    }

    /// The same sound as a FLAC.
    fn flac(name: &str, secs: f64, f: impl Fn(f64) -> f32) -> PathBuf {
        let w = wav(name, secs, f);
        let out = w.with_extension("flac");
        cratarr_media::convert::to_cd_flac(&w, &out).unwrap();
        std::fs::remove_file(&w).ok();
        out
    }

    /// The gate on a file's sound alone (no recording's length to meet); the file taken away after.
    fn heard(path: &Path) -> Result<()> {
        let print = cratarr_outside::acoustid::print(path).unwrap();
        std::fs::remove_file(path).ok();
        refused_for(&print, None)
    }

    /// SCENARIOS-AN1 Q-AN1-7 (AN1b): the intake's check (a single fetch's, the bulk queue's) reads its file at the one pace of background
    /// reads, as Soulseek's does: it waits while the gate's turn is held, then reads as an item of its own, its bytes counted at the
    /// reader. A gate of the test's own (its pace of no length), so no other test waits on the process's.
    #[tokio::test]
    async fn the_intakes_check_reads_at_the_one_pace() {
        use cratarr_domain::pace::{BACKGROUND, Pace};
        let file = wav("gate-paced", 2.0, |t| (0.3 * (TAU * 440.0 * t).sin()) as f32);
        let len = std::fs::metadata(&file).unwrap().len();
        let gate = cratarr_core::run::pace::Gate::leaked(Pace { budget: u64::MAX / 1_000, rest: 0, gap_ms: 0, ..BACKGROUND });
        let held = gate.turn(None, &|_| {}).await.expect("a turn");
        let track = track_for(1, 1, "Paced", "Glass Harbour", None, "");
        let f = file.clone();
        let check = tokio::spawn(async move { gate_at(gate, &f, &track, |_| async { Ok(Vec::new()) }, door_prints).await.map(drop) });
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert!(!check.is_finished(), "the check waits while the gate's turn is held");
        drop(held);
        let _ = check.await.unwrap();
        let told = gate.bytes();
        assert_eq!(told.len(), 2, "the held turn, then the check an item of its own: {told:?}");
        assert!(told[1] >= len * 9 / 10 && told[1] <= len + 256 * 1024, "the check's {len} bytes counted: {told:?}");
        std::fs::remove_file(&file).ok();
    }

    #[test]
    fn a_full_band_file_passes_and_the_same_walled_at_16_khz_in_a_flac_is_not_lossless() {
        let secs = 3.0;
        let clean = wav("gate-clean", secs, move |t| (0.3 * sweep(t, secs, 21_000.0) + 0.05 * noise(t)) as f32);
        heard(&clean).unwrap();
        let band = tones(15_900.0, |_| 0.004);
        let walled = flac("gate-walled", secs, move |t| (0.3 * sweep(t, secs, 16_000.0) + band(t)) as f32);
        assert_eq!(heard(&walled).unwrap_err().to_string(), "Not lossless: it stops at 16 kHz");
    }

    #[test]
    fn a_gently_rolled_off_band_limited_master_passes() {
        // Falling 12 dB an octave from 2 kHz, as an old recording's highs do: -34 dB at 14 kHz, -40 at 20.
        let soft = tones(22_000.0, |hz| 0.02 / (1.0 + (hz / 2_000.0).powi(2)));
        heard(&flac("gate-soft", 3.0, move |t| soft(t) as f32)).unwrap();
    }

    /// Whether `t` is the sample at `when` (s).
    fn at(t: f64, when: f64) -> bool {
        (t * 44_100.0).round() == (when * 44_100.0).round()
    }

    #[test]
    fn a_click_out_of_silence_is_refused_with_its_time_but_not_in_the_first_second() {
        let tone = |t: f64| (0.3 * (TAU * 440.0 * t).sin()) as f32;
        // Music, then silence with one sample's spike in it at 1.5 s, then the music starting again out of it.
        let click = wav("gate-click", 6.0, move |t| if at(t, 1.5) { 0.8 } else if t < 1.0 || t >= 2.5 { tone(t) } else { 0.0 });
        assert_eq!(heard(&click).unwrap_err().to_string(), "A click at 0:01");
        // The same spike in the first second: a track starting after silence looks just like it.
        heard(&wav("gate-early", 4.0, |t| if at(t, 0.5) { 0.8 } else { 0.0 })).unwrap();
    }

    #[test]
    fn a_burst_in_the_last_moment_after_near_silence_is_a_pop_at_the_very_end() {
        // Music, then near-silence (about -90 dB) to the last 50 ms, which burst out loud: Cri D'Amour's ending.
        let path = wav("gate-tail", 4.0, |t| {
            let v = if t < 1.0 { 0.3 * (TAU * 440.0 * t).sin() } else if t >= 3.95 { 0.9 * noise(t) } else { 0.000_04 * noise(t) };
            v as f32
        });
        assert_eq!(heard(&path).unwrap_err().to_string(), "A pop at the very end");
    }

    #[test]
    fn loud_music_with_transients_and_the_odd_full_scale_sample_passes() {
        // A chord, a drum's hit every quarter second (a sudden spike, decaying), and once a second one sample at full
        // scale.
        let path = wav("gate-loud", 4.0, |t| {
            let chord = 0.15 * [220.0, 330.0, 440.0].iter().map(|hz| (TAU * hz * t).sin()).sum::<f64>();
            let hit = 0.45 * noise(t) * (-(t % 0.25) / 0.01).exp();
            if at(t, t.floor() + 0.6) { 1.0 } else { (chord + hit) as f32 }
        });
        heard(&path).unwrap();
    }

    #[test]
    fn a_clipped_stretch_is_refused_with_when_it_starts() {
        // A tone driven past full scale from 1.5 s to 2.5 s (`wav` cuts it flat at full scale).
        let path = wav("gate-clipped", 4.0, |t| {
            let gain = if (1.5..2.5).contains(&t) { 1.6 } else { 0.5 };
            (gain * (TAU * 220.0 * t).sin()) as f32
        });
        assert_eq!(heard(&path).unwrap_err().to_string(), "Clipped at 0:01");
    }

    // ---- Soulseek's gate (SK5, the owner 2026-11-19): clipping, a pop at the very end and clicks are notes, not refusals

    /// A tone driven past full scale from 1.5 s to 2.5 s, as `a_clipped_stretch_is_refused_with_when_it_starts` has it.
    fn clipped(name: &str) -> PathBuf {
        wav(name, 4.0, |t| {
            let gain = if (1.5..2.5).contains(&t) { 1.6 } else { 0.5 };
            (gain * (TAU * 220.0 * t).sin()) as f32
        })
    }

    /// Music; a click out of the silence after it at 1.5 s; music again; then near-silence to a burst in its last 50 ms: a click
    /// mid-track and a pop at the very end.
    fn clicked_and_popped(name: &str) -> PathBuf {
        let tone = |t: f64| 0.3 * (TAU * 440.0 * t).sin();
        wav(name, 7.0, move |t| {
            let v = if at(t, 1.5) {
                0.8
            } else if t < 1.0 || (2.5..4.0).contains(&t) {
                tone(t)
            } else if t >= 6.95 {
                0.9 * noise(t)
            } else if t >= 4.0 {
                0.000_04 * noise(t)
            } else {
                0.0
            };
            v as f32
        })
    }

    /// SK5.1, the gate's half (OQ-SK4): through Soulseek's gate a clipped file, and one with a click mid-track and a pop at the very
    /// end, each pass, AcoustID asked about each, their bytes as they came. Single-track fetch's gate refuses both, AcoustID not
    /// asked, in the words their arrival's card shows them in (SK5.3).
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn clipping_a_pop_and_clicks_are_notes_not_refusals() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        let _one = cratarr_store::app::switches::TEST_STATE.read().await; // the gate reads background reading's switch, which TN's tests move
        let asked = AtomicUsize::new(0);
        let asked = &asked;
        let knows = |recording: &'static str| {
            let says = acoustid_says(0.97, recording);
            move |p| {
                asked.fetch_add(1, SeqCst);
                says(p)
            }
        };
        let track = |n: u32, title: &str, secs: i64| track_for(1, n, title, "Glass Harbour", Some(secs * 1000), &format!("rec-{n}"));
        let (neap, spring) = (clipped("gate-notes-neap"), clicked_and_popped("gate-notes-spring"));
        let before = (std::fs::read(&neap).unwrap(), std::fs::read(&spring).unwrap());
        let passed = (gate_track_with(&neap, &track(2, "Neap", 4), knows("rec-2"), door_prints).await, gate_track_with(&spring, &track(3, "Spring Tide", 7), knows("rec-3"), door_prints).await);
        let refused = (gate_with(&neap, &track(2, "Neap", 4), never_asked, door_prints).await, gate_with(&spring, &track(3, "Spring Tide", 7), never_asked, door_prints).await);
        let after = (std::fs::read(&neap).unwrap(), std::fs::read(&spring).unwrap());
        std::fs::remove_file(&neap).ok();
        std::fs::remove_file(&spring).ok();
        assert_eq!((passed.0.unwrap(), passed.1.unwrap()), (0.97, 0.97), "both pass Soulseek's gate");
        assert_eq!(asked.load(SeqCst), 2, "AcoustID asked about both");
        assert_eq!(refused.0.unwrap_err().to_string(), "Clipped at 0:01");
        assert_eq!(refused.1.unwrap_err().to_string(), "A click at 0:01; a pop at the very end");
        assert!(before == after, "nothing written into the files");
    }

    /// CU15.1: the gate asks through the door. A stand-in door expecting the recordings of one print, answering 0.97 for recording
    /// `rec-r1`; a staged FLAC of a release track `rec-r1` of its length. Soulseek's gate (`gate_track`) and the single fetch's (`gate`)
    /// each ask the door once, with the file's print, and pass at 0.97; a track with no recording (Discogs' or Bandcamp's list) asks
    /// nothing (OQ9 (a)); the file deleted before the gate runs is refused as the file's, the door never asked. Never AcoustID asked
    /// but through the door; never a decode while there is no room (`memwatch::room`).
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn the_gate_asks_through_the_door() {
        // A Soulseek of a server of its own, which the test hands its stand-in door (G4).
        let served = cratarr_served::serve::Serve::with_catalogue_for_tests(Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
        let sk = &Arc::new(crate::app::soulseek::Soulseek::of(&served));
        use cratarr_records::{app::references_door::Asked, app::references_door::StandIn};
        use cratarr_outside::app::turn::class;
        use cratarr_domain::failures::Failure;
        let _one = cratarr_store::app::switches::TEST_STATE.read().await; // the gate reads background reading's switch, which TN's tests move
        let d = cratarr_catalogue::tags::fixtures::dir("gate-door");
        let tide = crate::fixtures::gate::TIDE_TABLES;
        let file = d.join("02 Neap.flac");
        std::fs::copy(crate::fixtures::gate::gate_cases_once().join(crate::fixtures::gate::CLEAN).join(tide.folder()).join(tide.file(2)), &file).unwrap();
        let print = cratarr_outside::acoustid::print(&file).unwrap();
        let track = track_for(1, 2, "Neap", "Glass Harbour", Some(4_000), "rec-r1");
        let door = StandIn::new().recordings(vec![cratarr_outside::acoustid::Found { score: 0.97, recordings: vec![cratarr_outside::acoustid::Recording::of("rec-r1")] }]).hand(&served);
        let soulseeks = gate_track(sk, &file, &track, cratarr_outside::app::outside::By::for_tests()).await;
        let single = gate(sk, &file, &track, cratarr_outside::app::outside::By::for_tests()).await;
        assert_eq!((soulseeks.unwrap(), single.unwrap()), (0.97, 0.97), "both pass at the door's 0.97");
        let asked = Asked::Recordings { fingerprint: print.fingerprint.clone(), duration_secs: print.duration_secs };
        assert_eq!(door.asked(), [asked.clone(), asked.clone()], "once a file, with its print");
        assert_eq!(gate(sk, &file, &track_for(1, 2, "Neap", "Glass Harbour", Some(4_000), ""), cratarr_outside::app::outside::By::for_tests()).await.unwrap(), 1.0, "no recording: judged by sound and length");
        assert_eq!(door.asked().len(), 2, "no recording, nothing asked");
        // No room: nothing decoded, nothing asked, while there is none.
        cratarr_core::memwatch::FULL.set(true);
        let waited = tokio::time::timeout(std::time::Duration::from_millis(300), gate(sk, &file, &track, cratarr_outside::app::outside::By::for_tests())).await;
        cratarr_core::memwatch::FULL.set(false);
        assert!(waited.is_err(), "it waits for room");
        assert_eq!(door.asked().len(), 2, "no decode while there is no room");
        // The variant: the staged file deleted before the gate runs.
        std::fs::remove_file(&file).unwrap();
        let gone = gate(sk, &file, &track, cratarr_outside::app::outside::By::for_tests()).await.unwrap_err();
        assert_eq!(class(&gone), Failure::File, "refused as the file's: {gone:#}");
        assert_eq!(door.asked().len(), 2, "the door never asked");
        assert!(door.violations().is_empty(), "{:?}", door.violations());
        std::fs::remove_dir_all(&d).ok();
    }

    /// SKR1.7 (SKR1.3, SKR1.5, SKR1.6): Soulseek's check and single-track fetch's gate judge by the one twin rule, AcoustID asked
    /// through the door. A twin by title and length passes both, Soulseek's saying so beside its notes. Another recording that is no
    /// twin: the requested recording's fingerprints asked once, the answer kept with the request (its track), never asked again; it
    /// has some, so the file is refused naming the other. A requested recording with none: judged as unknown, passing, saying why.
    /// 0.19.8 production, 2026-12-20 06:51–07:22 Amsterdam: Soulseek's check reads each file inside the background pace's turn, which
    /// took its room (the one place past the reserve, after its wait); its read waited for room again and, with memory above the
    /// reserve, never had it. The gate's one turn stayed held, and the folder pass's tag reads waited behind it ("Cratarr has stopped
    /// processing changes"). The check's read takes no second wait: with no room at all now, it still reads.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn the_checks_read_waits_for_no_room_its_turn_gave() {
        let served = cratarr_served::serve::Serve::with_catalogue_for_tests(Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
        let (sk, by) = (&Arc::new(crate::app::soulseek::Soulseek::of(&served)), cratarr_outside::app::outside::By::for_tests());
        let _one = cratarr_store::app::switches::TEST_STATE.read().await;
        let d = cratarr_catalogue::tags::fixtures::dir("gate-no-second-wait");
        let tide = crate::fixtures::gate::TIDE_TABLES;
        let file = d.join("02 Neap.flac");
        std::fs::copy(crate::fixtures::gate::gate_cases_once().join(crate::fixtures::gate::CLEAN).join(tide.folder()).join(tide.file(2)), &file).unwrap();
        let track = track_for(1, 2, "Neap", "Glass Harbour", Some(4_000), "rec-none");
        let door = cratarr_records::app::references_door::StandIn::new().prints_of("rec-none", false).hand(&served);
        cratarr_core::memwatch::FULL.set(true);
        let read = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            gate_track_noted(&file, &track, |p| looked_up(sk, p, by.clone()), |r| super::asked_prints(sk, r, by.clone())),
        )
        .await;
        cratarr_core::memwatch::FULL.set(false);
        assert!(read.is_ok(), "the check's read waited for room its turn had given");
        drop(door);
        std::fs::remove_dir_all(&d).ok();
    }

    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn every_gate_judges_by_the_one_twin_rule() {
        // A Soulseek of a server of its own, which the test hands its stand-in doors (G4).
        let served = cratarr_served::serve::Serve::with_catalogue_for_tests(Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
        let (sk, by) = (&Arc::new(crate::app::soulseek::Soulseek::of(&served)), cratarr_outside::app::outside::By::for_tests());
        use cratarr_records::app::references_door::{Asked, StandIn};
        use cratarr_outside::app::turn::class;
        use cratarr_domain::failures::Failure;
        let _one = cratarr_store::app::switches::TEST_STATE.read().await; // the gate reads background reading's switch, which TN's tests move
        let d = cratarr_catalogue::tags::fixtures::dir("gate-twin");
        let tide = crate::fixtures::gate::TIDE_TABLES;
        let file = d.join("02 Neap.flac");
        std::fs::copy(crate::fixtures::gate::gate_cases_once().join(crate::fixtures::gate::CLEAN).join(tide.folder()).join(tide.file(2)), &file).unwrap();
        let named = |score: f32, id: &str, title: &str, secs: f64| cratarr_outside::acoustid::Found {
            score,
            recordings: vec![cratarr_outside::acoustid::Recording { id: id.into(), title: Some(title.into()), duration: Some(secs), releasegroups: Vec::new() }],
        };
        let asked_prints = |door: &Arc<cratarr_records::app::references_door::StandIn>| door.asked().iter().filter(|a| matches!(a, Asked::Prints(_))).count();

        // A twin by title and length: both gates pass it at its score; Soulseek's says it was taken as a twin.
        let track = track_for(1, 2, "Neap", "Glass Harbour", Some(4_000), "rec-asked");
        let door = StandIn::new().recordings(vec![named(0.95, "rec-twin", "Neap", 4.0)]).hand(&served);
        assert_eq!(gate(sk, &file, &track, by.clone()).await.unwrap(), 0.95, "single-track fetch's gate passes the twin");
        let (score, notes) = gate_track_noted(&file, &track, |p| looked_up(sk, p, by.clone()), |r| super::asked_prints(sk, r, by.clone())).await.unwrap();
        assert_eq!(score, 0.95, "Soulseek's check passes the twin");
        assert!(notes.as_deref().is_some_and(|n| n.contains("twin") && n.contains("rec-twin")), "its judgement says so: {notes:?}");
        assert_eq!(asked_prints(&door), 0, "a twin asks nothing more");
        assert!(door.violations().is_empty(), "{:?}", door.violations());
        drop(door);

        // Another recording, no twin; the requested one has fingerprints: asked once, kept with the request, refused naming it.
        let door = StandIn::new().recordings(vec![named(0.97, "rec-other", "Spring Tide", 4.0)]).prints_of("rec-asked", true).hand(&served);
        let refused = gate_track(sk, &file, &track, by.clone()).await.unwrap_err();
        assert_eq!(class(&refused), Failure::File, "the file's: {refused:#}");
        assert!(format!("{refused:#}").contains("Spring Tide"), "named: {refused:#}");
        assert_eq!(track.prints.get(), Some(true), "kept with the request");
        let again = track.clone();
        assert!(gate(sk, &file, &again, by.clone()).await.is_err(), "refused by the other gate alike");
        assert_eq!(asked_prints(&door), 1, "asked once for the request, never again");
        assert!(door.violations().is_empty(), "{:?}", door.violations());
        drop(door);

        // A requested recording with no fingerprints: judged as unknown, passing at 1.0 on both gates, saying why.
        let track = track_for(1, 2, "Neap", "Glass Harbour", Some(4_000), "rec-none");
        let door = StandIn::new().recordings(vec![named(0.97, "rec-other", "Spring Tide", 4.0)]).prints_of("rec-none", false).hand(&served);
        let (score, notes) = gate_track_noted(&file, &track, |p| looked_up(sk, p, by.clone()), |r| super::asked_prints(sk, r, by.clone())).await.unwrap();
        assert_eq!(score, 1.0);
        assert!(notes.as_deref().is_some_and(|n| n.contains("no fingerprints")), "{notes:?}");
        assert_eq!(gate(sk, &file, &track, by).await.unwrap(), 1.0);
        assert_eq!(asked_prints(&door), 1, "once");
        assert!(door.violations().is_empty(), "{:?}", door.violations());
        drop(door);
        std::fs::remove_dir_all(&d).ok();
    }

    /// SK5.5 (OQ-SK5): single-track fetch's gate, which the bulk queue fetches through too (`fetch` → `gate`), keeps refusing a
    /// file for its notes: both add into an album in Music with no review, the bulk queue by itself. Soulseek's rule passes it.
    #[tokio::test]
    async fn the_other_gates_keep_refusing_notes() {
        let sk = &Arc::new(crate::app::soulseek::Soulseek::without_server());
        use cratarr_media::analysis::flaws::Findings;
        let print_of = |flaws: Findings| cratarr_outside::acoustid::Print { fingerprint: String::new(), duration_secs: 240.0, damaged: 0, flaws };
        let notes = [
            (print_of(Findings { clips: 5, first_clip: Some(106.0), ..Default::default() }), "Clipped at 1:46"),
            (print_of(Findings { clicks: vec![130.0], ..Default::default() }), "A click at 2:10"),
            (print_of(Findings { pop_at_end: true, ..Default::default() }), "A pop at the very end"),
        ];
        for (print, words) in &notes {
            assert_eq!(refused_for(print, Some(240_000)).unwrap_err().to_string(), *words);
            assert!(refused_for_soulseek(print, Some(240_000)).is_ok(), "{words}: Soulseek's check lets it through");
        }
        // The gate itself, as the bulk queue's fetch calls it: refused before AcoustID, which it never reaches.
        let path = clipped("gate-other-gates");
        let err = gate(sk, &path, &track_for(1, 2, "Neap", "Glass Harbour", Some(4_000), "rec-2"), cratarr_outside::app::outside::By::for_tests()).await.unwrap_err();
        std::fs::remove_file(&path).ok();
        assert_eq!(err.to_string(), "Clipped at 0:01");
        assert!(!err.is::<NotAsked>(), "a refusal, not a check stopped short");
    }

    /// DQ5 (DI-Q3 (a)): root's single search for a track of `al-42`, five candidates; root's fetch of candidate 2 under way, slskd
    /// holding it at 40 %; a staged file of an earlier fetch that passed its gate, not yet added. After a restart: the search answers the
    /// same; the fetch reads 0 % until slskd is read, is followed by its batch (no second POST) and passes; the staged file still offers
    /// Add to album and the tidy leaves it. Never a 404 for a search made before the restart, a staged file a row names tidied away, nor
    /// the fetch asked twice.
    /// A4: a search keeps the account that started it on its row through its own task's updates (that task has no request: it
    /// wrote the row as Cratarr's, its asker lost).
    #[tokio::test]
    async fn a_search_keeps_its_asker_through_its_own_tasks_updates() {
        let d = std::env::temp_dir().join(format!("cratarr-asker-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        let journal = Arc::new(cratarr_store::journal::Journal::open(Some(&d.join("journal.sqlite"))).unwrap());
        let served = cratarr_served::serve::Serve::with_catalogue_for_tests(Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
        served.attach_journal(journal.clone());
        let sk = &Arc::new(crate::app::soulseek::Soulseek::of(&served));
        let answer = serde_json::json!({ "username": "peer-a", "hasFreeUploadSlot": true, "queueLength": 0, "uploadSpeed": 100,
            "files": [{ "filename": r"x\Glass Harbour\04 Ferry Bell.flac", "size": 1000, "length": 100 }] });
        let slskd = cratarr_fetchers::slskd::scripted::Scripted::new().answers(vec![answer]).writes_to(&d, None);
        let track = track_for(1, 4, "Ferry Bell", "Glass Harbour", Some(100_000), "rec-4");
        let bob = cratarr_core::serve::who::Acting::Account { account: cratarr_domain::ids::AccountId::from_raw("bob"), admin: false, scope: cratarr_core::serve::who::Scope::Full, home: true };
        let sid = search_through(sk, "al-42", track, slskd.client(), &bob);
        for _ in 0..500 {
            if search_view(sk, &sid).is_some_and(|v| v.state != Searching::Searching) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(search_view(sk, &sid).unwrap().state, Searching::Done);
        let (row, _) = journal.intake_item(&sid).unwrap().unwrap();
        assert_eq!(row.asked_by.as_deref(), Some("bob"), "its row once its search answered");
        std::fs::remove_dir_all(&d).ok();
    }

    #[tokio::test]
    async fn a_single_search_and_fetch_survive_a_restart() {
        let d = std::env::temp_dir().join(format!("cratarr-dq5-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        let journal = Arc::new(cratarr_store::journal::Journal::open(Some(&d.join("journal.sqlite"))).unwrap());
        let served = cratarr_served::serve::Serve::with_catalogue_for_tests(Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
        served.attach_journal(journal.clone());
        let sk = &Arc::new(crate::app::soulseek::Soulseek::of(&served));
        let answer = |user: &str| serde_json::json!({ "username": user, "hasFreeUploadSlot": true, "queueLength": 0, "uploadSpeed": 100,
            "files": [{ "filename": r"x\Glass Harbour\04 Ferry Bell.flac", "size": 1000, "length": 100 }] });
        let answers: Vec<serde_json::Value> = ["peer-a", "peer-b", "peer-c", "peer-d", "peer-e"].iter().map(|u| answer(u)).collect();
        // slskd holds root's fetch of candidate 2 from before the restart, its batch b-16 at 40 %.
        let slskd = cratarr_fetchers::slskd::scripted::Scripted::new().answers(answers).knows("b-16", "peer-c", &[r"x\Glass Harbour\04 Ferry Bell.flac".to_string()], 40.0).writes_to(&d, None);
        let track = track_for(1, 4, "Ferry Bell", "Glass Harbour", Some(100_000), "rec-4");
        let sid = search_through(sk, "al-42", track.clone(), slskd.client(), &cratarr_core::serve::who::Acting::Cratarr);
        for _ in 0..500 {
            if search_view(sk, &sid).is_some_and(|v| v.state != Searching::Searching) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let found = search_view(sk, &sid).unwrap();
        assert_eq!((found.state.clone(), found.candidates.len()), (Searching::Done, 5));
        let passing = |_: PathBuf, _: ReleaseTrack| async { Ok::<f32, anyhow::Error>(0.97) };
        // Root's fetch of candidate 2, under way in slskd as b-16, kept as its row was written when it began.
        let fid = "f-16".to_string();
        jobs(sk, |j| {
            let f = FetchJob { wanted: Wanted { album: "al-42".into(), track: track.clone(), replace: None }, view: FetchView { state: Fetching::Downloading, percent: 40.0, why: None, score: None, failure: None }, staged: None, candidate: Some((found.candidates[2].clone(), "b-16".into())) , asked_by: None };
            rows::keep_fetch(sk, &fid, &f);
            j.fetches.insert(fid.clone(), f);
        });
        // An earlier fetch that passed its gate, staged, not added.
        let earlier = d.join("staging").join("f-earlier").join("04 Ferry Bell.flac");
        std::fs::create_dir_all(earlier.parent().unwrap()).unwrap();
        std::fs::write(&earlier, b"flac").unwrap();
        let candidate = found.candidates[0].clone();
        jobs(sk, |j| {
            let f = FetchJob { wanted: Wanted { album: "al-42".into(), track: track.clone(), replace: None }, view: FetchView { state: Fetching::Passed, percent: 100.0, why: None, score: Some(0.98), failure: None }, staged: Some(earlier.clone()), candidate: Some((candidate, "b-earlier".into())) , asked_by: None };
            rows::keep_fetch(sk, "f-earlier", &f);
            j.fetches.insert("f-earlier".into(), f);
        });
        let posts = slskd.posts().len();

        // The restart: the memory gone, the rows read back.
        restarted(sk, &[&sid, &fid, "f-earlier"]);
        let back = search_view(sk, &sid).expect("no 404 for a search made before the restart");
        assert_eq!((back.state, back.candidates.iter().map(|c| c.user.clone()).collect::<Vec<_>>()), (Searching::Done, found.candidates.iter().map(|c| c.user.clone()).collect::<Vec<_>>()));
        assert_eq!(back.candidates[2].offered.filename, found.candidates[2].offered.filename, "each candidate's file to ask for");
        assert_eq!(fetch_view(sk, &fid).map(|v| (v.state, v.percent)), Some((Fetching::Downloading, 0.0)), "0 % until slskd is read again");
        assert!(staged(sk, "f-earlier"), "the staged file still offers Add to album");
        tidy(sk, &d.join("staging"));
        assert!(earlier.exists(), "the tidy leaves what a row names");
        resume_through(sk, slskd.client(), d.clone(), d.join("staging"), passing);
        for b in slskd.going() {
            slskd.release(&b);
        }
        for _ in 0..1000 {
            if fetch_view(sk, &fid).is_some_and(|v| v.state == Fetching::Passed) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(fetch_view(sk, &fid).map(|v| v.state), Some(Fetching::Passed), "followed by its batch to its end");
        assert_eq!(slskd.posts().len(), posts, "no second POST");
        std::fs::remove_dir_all(&d).ok();
    }

    /// #2: a release read for a fetch knows its release group, the twin rule's second route (SKR1.4: AcoustID knows a file as
    /// another recording of the same release group). MusicBrainz's web service as its API page has it: a release's lookup gives
    /// its "release-group" only when its `inc` names release-groups.
    #[tokio::test]
    async fn a_release_read_for_a_fetch_knows_its_release_group() {
        const RELEASE: &str = "5b0c1a2e-3d4f-4a5b-8c6d-7e8f9a0b1c2d";
        const GROUP: &str = "9e8d7c6b-5a4f-4e3d-8c2b-1a0f9e8d7c6b";
        const ARTIST: &str = "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d";
        let fake = cratarr_outside::app::fake::Fake::new(Arc::new(|a: &cratarr_outside::app::fake::Asked| {
            Some(if a.path == format!("/ws/2/release/{RELEASE}") {
                let credit = serde_json::json!([{ "name": "Low Harbour", "joinphrase": "", "artist": { "id": ARTIST, "name": "Low Harbour" } }]);
                let mut release = serde_json::json!({ "id": RELEASE, "title": "Tidal Charts", "artist-credit": credit,
                    "media": [{ "position": 1, "format": "CD", "tracks": [{ "id": "2c3d4e5f-6a7b-4c8d-9e0f-1a2b3c4d5e6f", "position": 1,
                        "title": "Slack Water", "length": 201000, "artist-credit": credit,
                        "recording": { "id": "3d4e5f6a-7b8c-4d9e-8f0a-1b2c3d4e5f6a", "title": "Slack Water", "length": 201000 } }] }] });
                let inc = a.query.split('&').find_map(|p| p.strip_prefix("inc=")).unwrap_or_default();
                if inc.split('+').any(|i| i == "release-groups") {
                    release["release-group"] = serde_json::json!({ "id": GROUP, "title": "Tidal Charts", "primary-type": "Album" });
                }
                (200, release.to_string())
            } else {
                (404, String::new())
            })
        }));
        let read = read_release(RELEASE.to_string(), cratarr_outside::app::outside::By::faked_alone(&fake)).await.expect("the release read");
        let view = release_of(&read);
        let groups: Vec<Vec<String>> = view.tracks.iter().map(|t| t.groups.clone()).collect();
        assert_eq!((view.group.as_deref(), groups), (Some(GROUP), vec![vec![GROUP.to_string()]]), "the release's group, and each track's");
    }
}
