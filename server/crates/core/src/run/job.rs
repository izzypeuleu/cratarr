//! A request's work and background work, apart by type (SCENARIOS-S3 H2, SRV-1: a request never waits on background work).
//!
//! What waits on background work takes a [`Job`]: the whole-library turn, the crate facts' build and the library's build under its
//! lock. A `Job` is Cratarr's own background work's: the runner lends one to a job's work (`Running::job`), and [`background`]
//! hands one to a task that nothing awaits. So a request may begin background work, never wait on it. A hand edit that rebuilds the
//! library before it answers (the owner 2026-12-03, until J2 moves it to a job) holds a [`ByHand`] instead, and builds without
//! the whole turn, as it did. A source test pins where each is made (`tests/job_makers.rs`).
//!
//! A request's code can't reach a job's wait (the request holds no `Job`):
//!
//! ```compile_fail
//! fn a_request() {
//!     let _job = cratarr_core::run::job::Job { _only_background: () };
//! }
//! ```
//!
//! ```compile_fail
//! async fn a_request_takes_the_whole_turn() {
//!     let _turn = cratarr_core::run::whole::turn().await;
//! }
//! ```

/// Cratarr's own background work: what may wait on a build, a build's lock or the whole-library turn. Made by the runner for a
/// job's work and by [`background`]; never by a request. Copied freely by work that holds one (into a blocking closure): a copy
/// is had only by who had one.
#[derive(Clone, Copy, Debug)]
pub struct Job {
    _only_background: (),
}

impl Job {
    /// The runner's, for a job's work (`Running::job`) and its schedule's rounds. Only the runner and [`background`] call it (pinned
    /// by `tests/job_makers.rs`).
    #[doc(hidden)]
    pub fn of_the_runner() -> Self {
        Self { _only_background: () }
    }

    /// Tests: a job's handle for a test that plays background work.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn for_tests() -> Self {
        Self { _only_background: () }
    }
}

/// A hand edit's own build of the library (the owner 2026-12-03: kept in the request until J2): rebuilt before it answers, so its
/// answer shows the change, without the whole turn (a whole-library read may hold it and wait on the edit). Made only in the hand
/// edits (pinned by `tests/job_makers.rs`).
#[derive(Clone, Copy, Debug)]
pub struct ByHand {
    _only_hand_edits: (),
}

impl ByHand {
    /// A hand edit's: only the hand edits call it (pinned by `tests/job_makers.rs`).
    #[doc(hidden)]
    pub fn hand_edit() -> Self {
        Self { _only_hand_edits: () }
    }

    /// Tests: a hand edit's build.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn for_tests() -> Self {
        Self { _only_hand_edits: () }
    }
}

/// Who builds the library: a job (waits for the whole-library turn) or a hand edit (builds at once).
#[derive(Clone, Copy, Debug)]
pub enum Builder {
    Job(Job),
    ByHand(ByHand),
}

impl From<&Job> for Builder {
    fn from(job: &Job) -> Self {
        Self::Job(*job)
    }
}

impl From<ByHand> for Builder {
    fn from(by_hand: ByHand) -> Self {
        Self::ByHand(by_hand)
    }
}

/// `work` as background work, handed its [`Job`]: begun, never awaited (nothing comes back), so the request that begins it
/// answers without it.
#[track_caller]
pub fn background<F: std::future::Future<Output = ()> + Send + 'static>(work: impl FnOnce(Job) -> F) {
    drop(super::spawn(work(Job::of_the_runner())));
}

/// [`background`] for blocking work, on the blocking pool.
#[track_caller]
pub fn background_blocking(work: impl FnOnce(&Job) + Send + 'static) {
    drop(super::spawn_blocking(move || work(&Job::of_the_runner())));
}
