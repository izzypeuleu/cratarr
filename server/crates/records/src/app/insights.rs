//! Insights (decision 0011): figures about the library and the playlists, and how close the playlists are. Built by
//! the pure `crate::insights` from the catalogue and the playlist files, and kept a few minutes: it reads every track.
//! The playlists are the asking account's own (decision 0051). Collection's figures count the libraries switched on
//! (`without`, as the page's library switches keep them; the owner, 2026-10-23), the playlists the Music folder.
//!
//! H5 (SCENARIOS-S3, the owner 2026-12-01: "No lock held across slow work"): the kept reports' lock is held only to look one
//! up or to keep one, never across a build, so one account's report in the making never holds another's ask; the same ask in
//! flight is built once (`run::join`), as `/api/state` since speed-13.

use cratarr_domain::ids::FolderKey;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use anyhow::Result;

use cratarr_base::{app::library::epoch_now, app::library::Library};
use cratarr_base::app::history::Period;
use super::insights_records::InsightsPlaylists;
use cratarr_store::insights::Insights;

/// How long a built report is kept.
const KEEP_SECS: i64 = 300;
/// How many reports are kept (each account, each set of libraries): switching a library off and on again is instant.
const KEEP: usize = 4;

/// Whose report, from which server's libraries, without which of them, over which period, and at which revisions of what it counts
/// (SCENARIOS-DC1b IS2: the change log's rev, a playlist's change among them; the catalogue's facts stamp, an album's arrival among
/// them).
type Key = (Option<String>, Option<String>, Vec<String>, Period, (i64, u64));

pub struct InsightsService {
    lib: Arc<Library>,
    /// For the tracks in a crate.
    playlists: Arc<dyn InsightsPlaylists>,
    /// The last reports: when, and for what. Held only to look one up or keep one (H5).
    kept: Mutex<Vec<(i64, Key, Arc<Insights>)>>,
}

impl InsightsService {
    /// The catalogue folders the libraries switched on keep (`without`, of the server `want`, else the first connected),
    /// for every part of Insights; `None` when none is switched off.
    pub fn folders_on(&self, want: Option<&str>, without: &[String]) -> Option<std::collections::HashSet<i64>> {
        if without.is_empty() {
            return None;
        }
        let connected = self.lib.connected();
        let server = want.and_then(|w| connected.iter().find(|(a, _)| a.cfg.id == w)).or_else(|| connected.first());
        let off: Vec<std::path::PathBuf> = match server {
            Some((a, _)) => cratarr_base::app::library::folders_switched_off(a, without).into_iter().map(std::path::PathBuf::from).collect(),
            None => Vec::new(),
        };
        Some(self.lib.catalogue().folders().iter().filter(|(_, f)| !off.contains(f)).map(|(i, _)| i.number()).collect())
    }

    pub fn new(lib: Arc<Library>, playlists: Arc<dyn InsightsPlaylists>) -> Self {
        Self { lib, playlists, kept: Mutex::new(Vec::new()) }
    }

    /// The report, Collection's figures from the libraries not in `without` (`source/library` keys) of the server
    /// `want` (the one followed; else the first connected), as a crate draws from them, and of the albums that came in
    /// `period` (the map: whenever they came). A report kept for the same key answers; else it is built, an ask of the same key
    /// already building joining that build.
    pub async fn get(&self, want: Option<&str>, without: &[String], period: Period, acting: &cratarr_core::serve::who::Acting) -> Result<Arc<Insights>> {
        static BUILDING: LazyLock<cratarr_core::run::join::Joining<Insights, String>> = LazyLock::new(Default::default);
        let mut off_keys = without.to_vec();
        off_keys.sort();
        // ST1.5: the user data's change rev read off the async workers.
        let rev = match self.playlists.served() {
            Some(s) => {
                let userdata = s.userdata.clone();
                cratarr_core::run::spawn_blocking(move || userdata.change_rev().unwrap_or(0)).await.unwrap_or(0)
            }
            None => 0,
        };
        let revs = (rev, self.lib.catalogue().facts_stamp());
        let key: Key = (self.playlists.asking_account(acting), want.map(str::to_string), off_keys, period, revs);
        if let Some(report) = self.kept_for(&key) {
            return Ok(report);
        }
        // By this service too, as state's: two servers in one process are two services.
        let ask = format!("{:p} {key:?}", self);
        let account = key.0.clone();
        let (answer, _) = BUILDING.join(&ask, async { self.build(want, without, period, account, acting).await.map_err(|e| format!("{e:#}")) }).await;
        let report = answer.map_err(|e| anyhow::anyhow!("{e}"))?;
        self.keep(key, report.clone());
        Ok(report)
    }

    /// The report kept for `key`, the reports older than `KEEP_SECS` let go.
    fn kept_for(&self, key: &Key) -> Option<Arc<Insights>> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|(at, _, _)| epoch_now() - at < KEEP_SECS);
        kept.iter().find(|(_, k, _)| k == key).map(|(_, _, report)| report.clone())
    }

    /// `report` kept for `key` (once: the asks that joined its build keep it too), the oldest let go past `KEEP`.
    fn keep(&self, key: Key, report: Arc<Insights>) {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|(at, k, _)| epoch_now() - at < KEEP_SECS && *k != key);
        if kept.len() >= KEEP {
            kept.remove(0);
        }
        kept.push((epoch_now(), key, report));
    }

    /// The report for `account`, built afresh: the playlists, the catalogue's tracks, the crates' tracks, the overview.
    async fn build(&self, want: Option<&str>, without: &[String], period: Period, account: Option<String>, acting: &cratarr_core::serve::who::Acting) -> Result<Insights> {
        let playlists = match self.lib.store_for(account.as_deref()) {
            Ok(store) => store.snapshot().await?,
            Err(_) => Vec::new(),
        };
        let (catalogue, rules) = (self.lib.catalogue(), self.lib.folder_rules());
        let folders = catalogue.folders();
        let shown: Vec<i64> = match self.folders_on(want, without) {
            Some(on) => {
                let mut v: Vec<i64> = on.into_iter().collect();
                v.sort();
                v
            }
            None => folders.ids().map(|id| id.number()).collect(),
        };
        let incoming_paths = self.lib.folders().incoming;
        let incoming: std::collections::HashSet<i64> =
            folders.iter().filter(|(_, f)| incoming_paths.iter().any(|p| std::path::Path::new(p) == f.as_path())).map(|(i, _)| i.number()).collect();
        // The overview's figures from Cratarr's own library and the asking account's plays and stars, where it is open.
        let served = self.playlists.served();
        // Whose plays: who asks, handed in (the blocking task below is handed the account, never reads it).
        let user = served.as_ref().and_then(|s| s.account_for(acting));
        let since = period.since(epoch_now());
        // The account's own crates' tracks (Listed); none where they cannot be worked out.
        let crated = self.playlists.crated_lines(want, without, acting).await.unwrap_or_default();
        cratarr_core::run::spawn_blocking(move || -> Result<Insights> {
            // When each file's album came (Cratarr's own library), for the period.
            let arrivals = match &served {
                Some(s) => Some(s.library.album_arrivals()?),
                None => None,
            };
            let came: std::collections::HashMap<(i64, &str), i64> = match &arrivals {
                Some((copies, files)) => {
                    let at: std::collections::HashMap<&str, i64> = copies.iter().filter_map(|(id, _, c)| c.map(|c| (id.as_str(), c))).collect();
                    files.iter().filter_map(|(_, a, f, rel)| at.get(a.as_str()).map(|c| ((*f, rel.as_str()), *c))).collect()
                }
                None => Default::default(),
            };
            // An album with no known arrival is not in a period (nothing is made up); no library open, no period.
            let in_period = |folder: FolderKey, rel: &str| match since {
                Some(s) if arrivals.is_some() => came.get(&(folder.number(), rel)).is_some_and(|c| *c >= s),
                _ => true,
            };
            // The crates' facts by playlist line: the map's Sound (0.15), and which track a file is.
            let facts = catalogue.crate_facts_for_request()?;
            let by_line = cratarr_rules::crates::by_line(facts.iter());
            let rows = catalogue.track_rows(FolderKey::of_row(0))?;
            let (mut on_rows, mut shown_rows) = (Vec::new(), Vec::new());
            // By track: a crate names a track by the line of its row copy, whichever of its files is listed here, and a track
            // of two files is one in a crate.
            let mut in_crates: std::collections::HashSet<&str> = Default::default();
            // The libraries shown are an on-list, numbers as the rules read them: each a FolderKey here.
            for folder in shown.iter().copied().map(FolderKey::of_row) {
                let first = folder == FolderKey::of_row(0);
                let folder_rows = if first { rows.clone() } else { catalogue.track_rows(folder)? };
                for mut r in folder_rows {
                    let keep = in_period(folder, &r.rel);
                    // A crate names a track by its playlist line (an Incoming one's climbs out of Music).
                    if keep
                        && !crated.is_empty()
                        && let Some(f) = catalogue.line_of(folder, &r.rel).and_then(|l| by_line.get(l.as_str()).copied())
                        && crated.contains(&f.rel)
                    {
                        in_crates.insert(f.rel.as_str());
                    }
                    // Another folder's albums are its own, whatever their path inside it.
                    if !first {
                        r.rel = format!("{}:{}", folder.number(), r.rel);
                    }
                    if keep {
                        shown_rows.push(r.clone());
                    }
                    on_rows.push(r);
                }
            }
            let mut report = cratarr_store::insights::build(&rows, &shown_rows, &on_rows, &rules, &playlists, &by_line);
            report.playlists.library_tracks_in_crates = in_crates.len();
            if let (Some(served), Some((copies, files))) = (served, &arrivals) {
                let (plays, starred): (std::collections::HashMap<String, u32>, std::collections::HashSet<String>) = match &user {
                    Some(u) => (
                        served.userdata.song_plays(&u)?.into_iter().map(|(id, (n, _))| (id, n)).collect(),
                        served.userdata.starred(&u, cratarr_store::userdata::Kind::Song)?.into_iter().collect(),
                    ),
                    None => Default::default(),
                };
                // Months in UTC: an album that came in the night's first hour may fall in the month before.
                // Growth's steps within the period, as taste over time's.
                use cratarr_store::insights::Step;
                let growth = match period {
                    Period::Week => (Step::Day, Some(7)),
                    Period::Month => (Step::Week, Some(5)),
                    Period::Year => (Step::Month, Some(12)),
                    Period::All => (Step::Year, None),
                };
                let mut overview = cratarr_store::insights::overview(copies, files, &shown.iter().copied().collect(), &incoming, &plays, &starred, since, growth, epoch_now(), 0);
                // Most played by name, as the library has them.
                let ids: Vec<String> = overview.most_played.iter().map(|t| t.id.clone()).collect();
                let named: std::collections::HashMap<String, (String, String)> =
                    served.library.songs_by_id(&ids)?.into_iter().map(|s| (s.id, (s.title, s.artist))).collect();
                for t in &mut overview.most_played {
                    if let Some((title, artist)) = named.get(&t.id) {
                        t.title = title.clone();
                        t.artist = Some(artist.clone()).filter(|a| !a.is_empty());
                    }
                }
                overview.most_played.retain(|t| !t.title.is_empty());
                report.overview = Some(overview);
            }
            Ok(report)
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?
    }
}

#[cfg(test)]
mod tests {
    //! H5's reds (SCENARIOS-S3): one account's report in the making never holds another account's ask, and the same ask in
    //! flight is built once.
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use tokio::sync::{Notify, Semaphore};

    use cratarr_store::app::error::ToggleError;
    use cratarr_base::app::settings_base::Later;
    use super::*;

    /// The playlists' side of a report: the account the ask carries, Cratarr's own server (empty, as production wires it: the facts
    /// are its), and the crates' tracks, which the account "slow" reads only once let go (a report's long build); each build counted.
    struct Stand {
        let_go: Semaphore,
        stalled: Notify,
        built: AtomicUsize,
        served: Arc<cratarr_served::serve::Serve>,
    }

    impl InsightsPlaylists for Stand {
        fn asking_account(&self, acting: &cratarr_core::serve::who::Acting) -> Option<String> {
            acting.account().map(ToString::to_string)
        }

        fn served(&self) -> Option<Arc<cratarr_served::serve::Serve>> {
            Some(self.served.clone())
        }

        fn crated_lines<'a>(&'a self, _want: Option<&'a str>, _without: &'a [String], acting: &'a cratarr_core::serve::who::Acting) -> Later<'a, Result<HashSet<String>, ToggleError>> {
            Box::pin(async move {
                self.built.fetch_add(1, Ordering::SeqCst);
                if self.asking_account(acting).as_deref() == Some("slow") {
                    self.stalled.notify_one();
                    let _passed = self.let_go.acquire().await;
                }
                Ok(HashSet::new())
            })
        }
    }

    async fn service() -> (Arc<InsightsService>, Arc<Stand>) {
        // Cratarr's own server, as `App::new` and `main` wire it: the library's user data its, the library's catalogue attached to it
        // both ways (G3: the facts a report reads are their server's).
        let served = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        let lib = Library::new(None, None, Vec::new(), Default::default(), None, served.userdata.clone(), None, Some(&served)).await.unwrap();
        served.attach_catalogue(lib.catalogue());
        // Its library checked once, as a start checks it: the crates' facts wait for that (they would credit no one before it).
        let s = served.clone();
        tokio::task::spawn_blocking(move || s.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()))).await.unwrap().unwrap();
        let stand = Arc::new(Stand { let_go: Semaphore::new(0), stalled: Notify::new(), built: AtomicUsize::new(0), served });
        (Arc::new(InsightsService::new(lib, stand.clone())), stand)
    }

    /// `account`'s report, asked on a task of its own.
    fn ask(service: &Arc<InsightsService>, account: &str) -> tokio::task::JoinHandle<Result<()>> {
        let service = service.clone();
        let acting = cratarr_core::serve::who::Acting::Account {
            account: cratarr_domain::ids::AccountId::from_raw(account),
            admin: false,
            scope: cratarr_core::serve::who::Scope::Full,
            home: true,
        };
        tokio::spawn(async move { service.get(None, &[], Period::All, &acting).await.map(|_| ()) })
    }

    /// Before H5 one lock was held across every build, so every account's insights waited out the others' (2026-12-01's scan).
    #[tokio::test]
    async fn an_accounts_report_never_waits_for_anothers() {
        let (service, stand) = service().await;
        let slow = ask(&service, "slow");
        stand.stalled.notified().await;
        let quick = tokio::time::timeout(Duration::from_secs(5), ask(&service, "quick")).await;
        stand.let_go.add_permits(1);
        assert!(quick.is_ok(), "another account's report waited for the slow one's build");
        quick.unwrap().unwrap().unwrap();
        slow.await.unwrap().unwrap();
    }

    /// A second ask of the same account and look, while the first one's build runs, joins it: one build for both.
    #[tokio::test]
    async fn the_same_ask_in_flight_is_built_once() {
        let (service, stand) = service().await;
        let first = ask(&service, "slow");
        stand.stalled.notified().await;
        let second = ask(&service, "slow");
        tokio::time::sleep(Duration::from_millis(100)).await;
        stand.let_go.add_permits(1);
        tokio::time::timeout(Duration::from_secs(5), first).await.expect("the first ask answered").unwrap().unwrap();
        tokio::time::timeout(Duration::from_secs(5), second).await.expect("the second ask answered").unwrap().unwrap();
        assert_eq!(stand.built.load(Ordering::SeqCst), 1, "the same ask in flight was built twice");
    }
}
