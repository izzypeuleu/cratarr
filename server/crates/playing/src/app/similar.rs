//! Lists like a list, of its own kind (the owner, 2026-10-23: "any list that has a profile at the top gets a similarity
//! set at the bottom"). An album's albums are `radio::similar_albums`; a playlist's playlists and a crate's crates are
//! here: the asking account's crates, each by the tracks it holds (its first page, newest first), through the one
//! similarity (`radio::similar_lists`). A crate made from a seed (a genre, Sounds like) has none: it is no crate of one's
//! own. Here in playing, beside radio, whose index the one similarity reads (SP3-U: `similar_playlists` was the playlist
//! service's).
//!
//! #5 (the owner, 2026-12-14, by question: "keep each crate's similar list until the crates or the library change"): every
//! crate's tracks are read once for the account and kept, with each crate's answer, until the change log's rev (a crate made,
//! changed or gone among its changes) or the catalogue's facts stamp (an album's arrival among them) moves. The asks in flight
//! share the one read, inside them: one whose page went away is taken over by one still waiting, and with none waiting it stops.

use std::sync::{Arc, Mutex, PoisonError, Weak};

use cratarr_crates::{app::crates::CrateLook, app::crates::CrateService};
use cratarr_served::serve::Serve;
use cratarr_playlists::app::playlists::PlaylistService;
use cratarr_store::app::error::ToggleError;
use cratarr_rules::{crates::GENRE, crates::LIKE};

/// How many of a crate's tracks stand for it: one page.
const SAMPLE: usize = 500;

fn seeded(id: &str) -> bool {
    id.starts_with(GENRE) || id.starts_with(LIKE)
}

/// Tests: the crates read for crates alike so far, by server (#5): its `Serve`, held weakly so a server gone is never taken for a
/// new one made where it was.
#[cfg(any(test, feature = "test-utils"))]
static READ: std::sync::Mutex<Vec<(std::sync::Weak<cratarr_served::serve::Serve>, usize)>> = std::sync::Mutex::new(Vec::new());

/// Tests: how many crates' tracks were read for crates alike on `served`'s server (#5).
#[cfg(any(test, feature = "test-utils"))]
pub fn crates_read(served: &std::sync::Arc<cratarr_served::serve::Serve>) -> usize {
    let read = READ.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    read.iter().find(|(s, _)| std::ptr::eq(s.as_ptr(), std::sync::Arc::as_ptr(served))).map_or(0, |(_, n)| *n)
}

/// Tests: one crate read on `crates`' server.
#[cfg(any(test, feature = "test-utils"))]
fn count_read(crates: &CrateService) {
    let Some(served) = crates.playlists().served() else { return };
    let mut read = READ.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    read.retain(|(s, _)| s.strong_count() > 0);
    match read.iter_mut().find(|(s, _)| std::ptr::eq(s.as_ptr(), std::sync::Arc::as_ptr(&served))) {
        Some((_, n)) => *n += 1,
        None => read.push((std::sync::Arc::downgrade(&served), 1)),
    }
}

/// A crate's tracks (Cratarr's own song ids), as saved, from every library: its first `SAMPLE`.
async fn songs_of(crates: &CrateService, id: &str, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<String>, ToggleError> {
    #[cfg(any(test, feature = "test-utils"))]
    count_read(crates);
    let page = crates.crate_rows(&cratarr_domain::ids::CrateId::from_raw(id), Some(cratarr_base::source::cratarr::KIND.id), 0, SAMPLE, &CrateLook::default(), acting).await?;
    Ok(page.rows.into_iter().filter_map(|r| r.id).collect())
}

/// Playlists like a playlist (one's own or a shared one; the owner, 2026-10-23: same kind under each list), among
/// those the asking account sees, the closest first, with how alike (0 to 100): radio::similar_lists.
/// The same ask in flight is worked out once (SCENARIOS-0181.5): an ask that comes while it works waits for its answer, said in the
/// log; an ask after it answered works it out anew.
pub async fn similar_playlists(playlists: &PlaylistService, id: &str, count: usize, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<(String, f64)>, ToggleError> {
    static SIMILAR: std::sync::LazyLock<cratarr_core::run::join::Joining<Vec<(String, f64)>, ToggleError>> = std::sync::LazyLock::new(Default::default);
    let key = cratarr_core::run::join::ask_key(playlists.asking_account(acting).as_deref(), "playlist similar", &(id, count));
    let (answer, joined) = SIMILAR.join(&key, similar_playlists_once(playlists, id, count, acting)).await;
    if let Some(waiting) = joined {
        tracing::info!(target: "crates", id, waiting, "similar ask joined");
    }
    answer.map(|found| (*found).clone()).map_err(|e| e.again())
}

async fn similar_playlists_once(playlists: &PlaylistService, id: &str, count: usize, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<(String, f64)>, ToggleError> {
    let Some(serve) = playlists.served() else { return Ok(Vec::new()) };
    let lists = playlists.visible_lines(acting).await?;
    let (id, own) = (id.to_string(), id.to_string());
    let (seed, candidates) = cratarr_core::run::spawn_blocking(move || {
        let cat = serve.catalogue();
        let songs = |lines: &[String]| lines.iter().filter_map(|l| cratarr_served::serve::playlists::song_of_line(cat, l)).collect::<Vec<_>>();
        let mut seed = Vec::new();
        let mut candidates = Vec::new();
        for (list, _, lines) in &lists {
            if *list == id {
                seed = songs(lines);
            } else {
                candidates.push((list.clone(), songs(lines)));
            }
        }
        (seed, candidates)
    })
    .await
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    super::radio::similar_lists(&playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?, seed, Some(own), candidates, count, acting).await
}

/// Each crate's id and tracks, in the crates' order.
type Tracks = Vec<(String, Vec<String>)>;

/// An answer asked: of which crate, how many, by which Similar by (the listener's, as `radio` weighs it).
type Asked = (String, usize, String);

/// What crates alike are worked out from for one account on one server, at the revisions read (#5): every crate's tracks, and
/// each answer given.
struct Kept {
    /// Its server, held weakly: one gone is never taken for a new one made where it was.
    served: Weak<Serve>,
    account: Option<String>,
    /// The change log's rev and the catalogue's facts stamp.
    revs: (i64, u64),
    tracks: Arc<Tracks>,
    answers: Vec<(Asked, Vec<(String, f64)>)>,
}

impl Kept {
    fn is(&self, served: &Arc<Serve>, account: Option<&str>, revs: (i64, u64)) -> bool {
        std::ptr::eq(self.served.as_ptr(), Arc::as_ptr(served)) && self.account.as_deref() == account && self.revs == revs
    }
}

/// The kept, one per server and account, the oldest let go past `KEEP`. Held only to look one up or keep one, never across a
/// read (H5, as Insights' kept reports).
static KEPT: Mutex<Vec<Kept>> = Mutex::new(Vec::new());

/// How many accounts' are kept.
const KEEP: usize = 8;

/// What `of` finds in the kept for `served`, `account` at `revs`, if any is.
fn kept<T>(served: &Arc<Serve>, account: Option<&str>, revs: (i64, u64), of: impl FnOnce(&Kept) -> Option<T>) -> Option<T> {
    let kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    kept.iter().find(|k| k.is(served, account, revs)).and_then(of)
}

/// Every crate's tracks kept for `served`, `account` at `revs`, in place of any kept at other revisions (once: the asks that
/// joined the read keep it too), the oldest let go past `KEEP`.
fn keep_tracks(served: &Arc<Serve>, account: Option<&str>, revs: (i64, u64), tracks: Arc<Tracks>) {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if kept.iter().any(|k| k.is(served, account, revs)) {
        return;
    }
    kept.retain(|k| k.served.strong_count() > 0 && !(std::ptr::eq(k.served.as_ptr(), Arc::as_ptr(served)) && k.account.as_deref() == account));
    if kept.len() >= KEEP {
        kept.remove(0);
    }
    kept.push(Kept { served: Arc::downgrade(served), account: account.map(str::to_string), revs, tracks, answers: Vec::new() });
}

/// An answer kept beside the tracks it was worked out from (none where they were let go meanwhile).
fn keep_answer(served: &Arc<Serve>, account: Option<&str>, revs: (i64, u64), asked: Asked, found: Vec<(String, f64)>) {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(k) = kept.iter_mut().find(|k| k.is(served, account, revs))
        && !k.answers.iter().any(|(a, _)| *a == asked)
    {
        k.answers.push((asked, found));
    }
}

/// The revisions what crates alike are worked out from is kept at: the change log's rev (read off the async workers, ST1.5) and
/// the catalogue's facts stamp.
async fn revs_of(served: &Arc<Serve>) -> (i64, u64) {
    let userdata = served.userdata.clone();
    let rev = cratarr_core::run::spawn_blocking(move || userdata.change_rev().unwrap_or(0)).await.unwrap_or(0);
    (rev, served.catalogue().facts_stamp())
}

/// Every crate's tracks for the asking account at `revs`: kept, else read, an ask at the same revisions already reading joining
/// that read.
async fn every_crates_tracks(crates: &CrateService, served: &Arc<Serve>, account: Option<&str>, revs: (i64, u64), acting: &cratarr_core::serve::who::Acting) -> Result<Arc<Tracks>, ToggleError> {
    static READING: std::sync::LazyLock<cratarr_core::run::join::Joining<Tracks, ToggleError>> = std::sync::LazyLock::new(Default::default);
    if let Some(tracks) = kept(served, account, revs, |k| Some(k.tracks.clone())) {
        return Ok(tracks);
    }
    // By this server too: two servers in one process are two sets of crates.
    let key = cratarr_core::run::join::ask_key(account, "crates' tracks", &(Arc::as_ptr(served), revs));
    // On the heap: every crate's read nests each crate's rows, too deep a future for a request's stack.
    let (answer, joined) = READING.join(&key, Box::pin(read_every_crate(crates, acting))).await;
    if let Some(waiting) = joined {
        tracing::info!(target: "crates", waiting, "crates alike joined a read of every crate");
    }
    let tracks = answer.map_err(|e| e.again())?;
    keep_tracks(served, account, revs, tracks.clone());
    Ok(tracks)
}

/// Every crate of the asking account's, with its tracks; one that cannot be read now (its favourites' server away) left out.
async fn read_every_crate(crates: &CrateService, acting: &cratarr_core::serve::who::Acting) -> Result<Tracks, ToggleError> {
    let mut tracks = Vec::new();
    for c in crates.crates(Some(cratarr_base::source::cratarr::KIND.id), &[], acting).await? {
        if seeded(&c.id) {
            continue;
        }
        if let Ok(songs) = songs_of(crates, &c.id, acting).await {
            tracks.push((c.id, songs));
        }
    }
    Ok(tracks)
}

/// Crates like a crate, among the asking account's, the closest first, with how alike (0 to 100): kept, else worked out from
/// every crate's tracks, kept (#5).
pub async fn crates_like(crates: &CrateService, id: &str, count: usize, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<(String, f64)>, ToggleError> {
    if seeded(id) {
        return Ok(Vec::new());
    }
    let served = crates.playlists().served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
    let account = crates.playlists().asking_account(acting);
    let account = account.as_deref();
    let revs = revs_of(&served).await;
    let asked: Asked = (id.to_string(), count, format!("{:?}", super::radio::similar_by_of_listener(&served, acting)));
    if let Some(found) = kept(&served, account, revs, |k| k.answers.iter().find(|(a, _)| *a == asked).map(|(_, found)| found.clone())) {
        return Ok(found);
    }
    let tracks = every_crates_tracks(crates, &served, account, revs, acting).await?;
    let seed = match tracks.iter().find(|(c, _)| c == id) {
        Some((_, songs)) => songs.clone(),
        None => songs_of(crates, id, acting).await?,
    };
    let candidates = tracks.iter().filter(|(c, _)| c != id).cloned().collect();
    let found = super::radio::similar_lists(&served, seed, None, candidates, count, acting).await?;
    keep_answer(&served, account, revs, asked, found.clone());
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seeded_crate_is_none_of_ones_own() {
        assert!(seeded("genre:Ambient") && seeded("like:tr-1@50"));
        assert!(!seeded("c-1"));
    }
}
