//! A filter's builds, bounded per account (0.19's changes FB1-FB3; production's memory: a filter built beside another added 50-75 MB,
//! and nothing bounded how many ran). The owner's rule, "one at a time, typing cancels": an account's builds run one at a time, in
//! the order asked (Cratarr's own work is one account); a newer ask from the same place (the page's name for where it asks: a list,
//! the Filter sheet) stops the older one, waiting or building, at its next stage, and the older answers that it was superseded. A
//! build gives back its turn and its place when dropped, however it ends; dropped, it stops too, so work an ask that went away left
//! on the blocking pool ends at its next stage.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Why a build stopped: a newer ask from its place, or its own ask went away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Superseded;

/// Every account's builds: the server's one (`App::builds`).
#[derive(Default)]
pub struct Builds {
    inner: Arc<Inner>,
}

#[derive(Default)]
struct Inner {
    /// Each account's, by its id; Cratarr's own under none. Kept for the server's life: a small entry per account that filtered.
    accounts: Mutex<HashMap<Option<String>, Arc<Account>>>,
    #[cfg(any(test, feature = "test-utils"))]
    seam: Seam,
}

/// An account's turn and its places.
struct Account {
    /// One build at a time; the semaphore is fair, so in the order asked.
    turn: Arc<tokio::sync::Semaphore>,
    /// Each place's newest ask, by its stop's flag.
    places: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl Default for Account {
    fn default() -> Self {
        Self { turn: Arc::new(tokio::sync::Semaphore::new(1)), places: Mutex::default() }
    }
}

/// A build's stop: what its stages read (`reached` on the async workers, `at` on the blocking pool), cloned into its blocking work.
#[derive(Clone)]
pub struct Stop {
    flag: Arc<AtomicBool>,
    /// Tests: the builds' seam and this build's number.
    #[cfg(any(test, feature = "test-utils"))]
    seen: (Arc<Inner>, usize),
}

impl Stop {
    /// A stage on the blocking pool: on, unless a newer ask from its place stopped the build.
    pub fn at(&self, stage: &'static str) -> Result<(), Superseded> {
        #[cfg(any(test, feature = "test-utils"))]
        if let Some(hold) = self.seen.0.seam.hold_of(stage) {
            tokio::runtime::Handle::current().block_on(hold.wait());
        }
        self.goes_on(stage)
    }

    /// A stage on the async workers: as `at`.
    pub async fn reached(&self, stage: &'static str) -> Result<(), Superseded> {
        #[cfg(any(test, feature = "test-utils"))]
        if let Some(hold) = self.seen.0.seam.hold_of(stage) {
            hold.wait().await;
        }
        self.goes_on(stage)
    }

    fn goes_on(&self, stage: &'static str) -> Result<(), Superseded> {
        let on = !self.flag.load(Ordering::Acquire);
        #[cfg(any(test, feature = "test-utils"))]
        self.seen.0.seam.log(self.seen.1, stage, on);
        let _ = stage;
        if on { Ok(()) } else { Err(Superseded) }
    }
}

/// A build let in: its account's turn held, its place its own, until dropped.
pub struct Build {
    stop: Stop,
    account: Arc<Account>,
    place: Option<String>,
    _turn: Option<tokio::sync::OwnedSemaphorePermit>,
}

impl Build {
    /// What its stages read.
    pub fn stop(&self) -> &Stop {
        &self.stop
    }
}

impl Drop for Build {
    fn drop(&mut self) {
        // Its work left on the blocking pool, if its ask went away, ends at its next stage: nobody waits for its answer.
        self.stop.flag.store(true, Ordering::Release);
        if let Some(place) = &self.place {
            let mut places = lock(&self.account.places);
            if places.get(place).is_some_and(|f| Arc::ptr_eq(f, &self.stop.flag)) {
                places.remove(place);
            }
        }
    }
}

impl Builds {
    /// A build for `account`'s ask from `place` (none: Cratarr's own work; no place: it stops none, and none stops it). It stops the
    /// older ask from its place, then waits for the account's turn; stopped meanwhile, it answers superseded once it has the turn.
    pub async fn begin(&self, account: Option<&str>, place: Option<&str>) -> Result<Build, Superseded> {
        let account = Arc::clone(lock(&self.inner.accounts).entry(account.map(str::to_owned)).or_default());
        let flag = Arc::new(AtomicBool::new(false));
        if let Some(place) = place
            && let Some(older) = lock(&account.places).insert(place.to_owned(), Arc::clone(&flag))
        {
            older.store(true, Ordering::Release);
        }
        #[cfg(any(test, feature = "test-utils"))]
        let stop = Stop { flag, seen: (Arc::clone(&self.inner), self.inner.seam.begun()) };
        #[cfg(not(any(test, feature = "test-utils")))]
        let stop = Stop { flag };
        // The build before the wait, so an ask that goes away while it waits gives its place back.
        let mut build = Build { stop, account, place: place.map(str::to_owned), _turn: None };
        build._turn = Some(Arc::clone(&build.account.turn).acquire_owned().await.map_err(|_| Superseded)?);
        build.stop.reached("turn").await?;
        Ok(build)
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Tests: the builds' stages as they were reached, and a hold on one.
#[cfg(any(test, feature = "test-utils"))]
#[derive(Default)]
struct Seam {
    begun: std::sync::atomic::AtomicUsize,
    stages: Mutex<Vec<Stage>>,
    hold: Mutex<Option<Arc<Hold>>>,
}

#[cfg(any(test, feature = "test-utils"))]
impl Seam {
    /// A build's number, from 0 in the order they began (taken once its place is its own: an older from its place is stopped).
    fn begun(&self) -> usize {
        self.begun.fetch_add(1, Ordering::SeqCst)
    }

    /// The hold at `stage`, for the first build to reach it: once.
    fn hold_of(&self, stage: &str) -> Option<Arc<Hold>> {
        let mut hold = lock(&self.hold);
        if hold.as_ref().is_some_and(|h| h.at == stage) { hold.take() } else { None }
    }

    fn log(&self, build: usize, at: &'static str, went_on: bool) {
        lock(&self.stages).push(Stage { build, at, went_on });
    }
}

/// Tests: a stage a build reached (its number, from 0 in the order they began) and whether it went on.
#[cfg(any(test, feature = "test-utils"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage {
    pub build: usize,
    pub at: &'static str,
    pub went_on: bool,
}

/// Tests: the first build to reach a stage waits there until released, so a newer ask comes meanwhile (FB1-FB3).
#[cfg(any(test, feature = "test-utils"))]
pub struct Hold {
    at: &'static str,
    reached: tokio::sync::Notify,
    go: tokio::sync::watch::Sender<bool>,
}

#[cfg(any(test, feature = "test-utils"))]
impl Hold {
    /// Until a build waits here.
    pub async fn reached(&self) {
        self.reached.notified().await;
    }

    /// The build waiting here goes on.
    pub fn release(&self) {
        self.go.send_replace(true);
    }

    async fn wait(&self) {
        self.reached.notify_one();
        let mut go = self.go.subscribe();
        let _ = go.wait_for(|g| *g).await;
    }
}

#[cfg(any(test, feature = "test-utils"))]
impl Builds {
    /// The first build to reach `at` waits there until the hold is released.
    pub fn hold_at_for_tests(&self, at: &'static str) -> Arc<Hold> {
        let hold = Arc::new(Hold { at, reached: tokio::sync::Notify::new(), go: tokio::sync::watch::channel(false).0 });
        *lock(&self.inner.seam.hold) = Some(Arc::clone(&hold));
        hold
    }

    /// How many builds began.
    pub fn begun_for_tests(&self) -> usize {
        self.inner.seam.begun.load(Ordering::SeqCst)
    }

    /// Every stage reached so far, in order.
    pub fn stages_for_tests(&self) -> Vec<Stage> {
        lock(&self.inner.seam.stages).clone()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// Whether `ask` is still waiting a while after it was asked.
    async fn waits<F: std::future::Future>(ask: std::pin::Pin<&mut F>) -> bool {
        tokio::time::timeout(Duration::from_millis(50), ask).await.is_err()
    }

    /// FB1.2: an account's builds take turns, in the order asked; another account's never waits; a dropped build gives its turn back.
    #[tokio::test]
    async fn an_accounts_builds_take_turns_and_a_dropped_one_gives_its_turn_back() {
        let builds = Builds::default();
        let first = builds.begin(Some("ann"), Some("list")).await.unwrap();
        let mut second = std::pin::pin!(builds.begin(Some("ann"), Some("sheet")));
        assert!(waits(second.as_mut()).await, "Ann's second waits its turn");
        let other = tokio::time::timeout(Duration::from_secs(5), builds.begin(Some("bob"), Some("sheet"))).await.expect("Bob's never waits for Ann's").unwrap();
        drop(first);
        let second = tokio::time::timeout(Duration::from_secs(5), second).await.expect("its turn once the first is dropped").unwrap();
        assert_eq!(second.stop().at("judged"), Ok(()), "an ask from another place stops none");
        assert_eq!(other.stop().at("judged"), Ok(()), "nor another account's from the same place");
    }

    /// FB1: a newer ask from the place stops the older at its next stage; the newer goes on once the older is dropped.
    #[tokio::test]
    async fn a_newer_ask_from_the_place_stops_the_older() {
        let builds = Builds::default();
        let older = builds.begin(Some("ann"), Some("list")).await.unwrap();
        let stop = older.stop().clone();
        assert_eq!(stop.at("library"), Ok(()));
        let mut newer = std::pin::pin!(builds.begin(Some("ann"), Some("list")));
        assert!(waits(newer.as_mut()).await, "the newer waits for the older's turn");
        assert_eq!(stop.at("judged"), Err(Superseded), "the older stops at its next stage");
        drop(older);
        let newer = tokio::time::timeout(Duration::from_secs(5), newer).await.expect("the newer's turn").unwrap();
        assert_eq!(newer.stop().at("judged"), Ok(()));
    }

    /// The slot released by drop: a dropped build's work left on the blocking pool stops at its next stage; its turn and place are given
    /// back.
    #[tokio::test]
    async fn a_dropped_build_stops_its_work_and_gives_its_turn_back() {
        let builds = Builds::default();
        let build = builds.begin(Some("ann"), Some("list")).await.unwrap();
        let stop = build.stop().clone();
        drop(build);
        assert_eq!(stop.at("judged"), Err(Superseded), "nobody waits for its answer");
        let next = tokio::time::timeout(Duration::from_secs(5), builds.begin(Some("ann"), Some("list"))).await.expect("its turn given back").unwrap();
        assert_eq!(next.stop().at("judged"), Ok(()), "the ended build's place stops nothing");
    }

    /// Cratarr's own work is one account: its builds take turns too.
    #[tokio::test]
    async fn cratarrs_own_builds_take_turns() {
        let builds = Builds::default();
        let first = builds.begin(None, None).await.unwrap();
        let mut second = std::pin::pin!(builds.begin(None, None));
        assert!(waits(second.as_mut()).await, "Cratarr's second waits its turn");
        drop(first);
        tokio::time::timeout(Duration::from_secs(5), second).await.expect("its turn once the first is dropped").unwrap();
    }
}
