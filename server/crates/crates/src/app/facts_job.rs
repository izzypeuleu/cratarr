//! The crate facts built by a job, never by a request (SCENARIOS-S3.1, S3.2; DD1's rule). The catalogue keeps the last complete version
//! and says when it is due again (`Catalogue::facts_due`, the domain's `facts_due` rule); this watcher builds it as the runner's job
//! (`crate:facts`, shown in Activity), one at a time: woken by a reader that finds the facts due, and every few seconds besides, so a
//! stream of writes is built once it goes quiet. A request takes the last version at once (`facts_for_request`), or, before any is
//! built (the first start), answers that it is being prepared.

use std::sync::Arc;
use std::time::Duration;

use cratarr_domain::facts_due::Why;

use cratarr_store::catalogue::Catalogue;
use cratarr_store::app::error::ToggleError;

/// The job's kind (Activity: "Building the crate facts").
pub const KIND: &str = "crate:facts";

/// How often the watcher looks besides being woken: what lets a stream of writes go quiet and be built (S3.2).
const LOOK_EVERY: Duration = Duration::from_secs(5);

/// How the job builds the facts: the catalogue's own build (`Catalogue::build_crate_facts`); a test's stand-in.
pub type Build = Arc<dyn Fn(&Catalogue, &cratarr_core::run::job::Job, Why) -> anyhow::Result<usize> + Send + Sync>;

/// The catalogue's own build: the facts built, how many files they hold.
pub fn own_build() -> Build {
    Arc::new(|cat: &Catalogue, job: &cratarr_core::run::job::Job, why: Why| cat.build_crate_facts(job, why).map(|f| f.len()))
}

/// What wakes the schedule at once: a reader that found the facts due (the catalogue's hook), and the start.
static WAKE: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Never held: requests wait on the facts, so Pause background work does not hold their build.
fn never_paused() -> bool {
    false
}

/// Started once, by the server's start: the catalogue's hook set (so no reader builds the facts from now on) and the runner's
/// schedule begun (RN2.1), woken at once for the first start's build (none is kept yet). The runner runs one of its jobs at a time; a
/// trigger while one builds is the next round's (one running, at most one waiting: the next round finds them due again).
pub fn watch(cat: Arc<Catalogue>) {
    cat.set_facts_hook(Box::new(|| WAKE.notify_one()));
    // The alike layers over a version gone let go as each new one is swapped in.
    cat.on_facts_swapped("alike layers", Box::new(super::crates::let_go_of_gone_layers));
    let (c, build) = (cat.clone(), own_build());
    let begun = cratarr_runner::runner().every_with(
        KIND,
        cratarr_runner::When::every(LOOK_EVERY).paused(never_paused).woken(&WAKE),
        move || {
            let c = c.clone();
            async move {
                // The runner's question answers an Option: a catalogue with no server (`CATALOGUE_UNSERVED`) is nothing due here,
                // said once at warn; a request for the facts answers that error itself (`crate_facts`).
                match due_at(&c, now()).await {
                    Ok(why) => why.map(|why| (String::new(), why)),
                    Err(e) => {
                        static SAID: std::sync::Once = std::sync::Once::new();
                        SAID.call_once(|| tracing::warn!(target: "library", "the crate facts are not looked at: {e:#}"));
                        None
                    }
                }
            }
        },
        move |why: Why, running: Arc<cratarr_runner::Running>| {
            let (c, b) = (cat.clone(), build.clone());
            async move { built(&c, running.job(), why, &b, now).await }
        },
    );
    if let Err(e) = begun {
        tracing::warn!(target: "library", "the crate facts' schedule not begun: {e}");
    }
    WAKE.notify_one();
}

/// Why the facts are due at `now`, where they are (the catalogue's stamps and the domain's rule); a catalogue with no server
/// answers `CATALOGUE_UNSERVED`.
pub async fn due_at(cat: &Arc<Catalogue>, now: i64) -> anyhow::Result<Option<Why>> {
    let c = cat.clone();
    cratarr_core::run::spawn_blocking(move || c.facts_due(now)).await?
}

/// The facts built, for `why`, off the async threads (the schedule's job's work): the catalogue builds their core with them (a2). A
/// failure (an error or a panic) is kept, at `clock`'s time as it ends, so the next build waits its backoff (SCENARIOS-FB); a
/// success ends the run of them.
pub async fn built(cat: &Arc<Catalogue>, job: &cratarr_core::run::job::Job, why: Why, build: &Build, clock: impl Fn() -> i64) -> anyhow::Result<()> {
    // The whole job's time spaces the next build (issue #12): its waits below are counted with the build's own.
    let began = tokio::time::Instant::now();
    // Room for it first, as the last build needed (the owner 2026-11-29, "one big build at a time"; speed-7p died with it beside the
    // library build): asked before the turn, so a wait never holds up the requests behind it. By the one rule for every waiting job
    // (issue #12): past its most it goes without the reserve, one job at a time; its place held until the build ends.
    let place = cratarr_core::memwatch::wait_for_room_of(cat.facts_need_mb()).await;
    // The whole-library turn (SCENARIOS-S4 S4.6): never beside the index, Home, insights or crates building.
    let _turn = cratarr_core::run::whole::turn(job).await;
    // What it is tried with, apart from the build: a panic in the build still leaves them kept beside its failure (FB3).
    let c = cat.clone();
    let stamps = cratarr_core::run::spawn_blocking(move || c.facts_stamps()).await.ok().and_then(Result::ok);
    let waited = i64::try_from(began.elapsed().as_secs()).unwrap_or(i64::MAX);
    let (c, b, job) = (cat.clone(), build.clone(), *job);
    // One that never fits is a failure as any other: kept, said, tried again after its backoff.
    let done = match &place {
        Ok(_) => cratarr_core::run::spawn_blocking(move || b(&c, &job, why)).await.map_err(|e| anyhow::anyhow!("{e}")).and_then(|r| r),
        Err(e) => Err(anyhow::anyhow!("{e}")),
    };
    match &done {
        Err(e) => {
            let c = cat.clone();
            let (error, at) = (format!("{e:#}"), clock());
            let failed = cratarr_core::run::spawn_blocking(move || c.facts_failed(stamps, &error, at)).await?;
            let next_try_s = cratarr_domain::facts_due::backoff(failed.failures);
            tracing::warn!(target: "library", why = why.word(), failures = failed.failures, next_try_s, "the crate facts not built: {e:#}");
        }
        Ok(_) => {
            cat.facts_waited(waited);
            cat.facts_succeeded();
        }
    }
    done.map(|_| ())
}

/// One round at `now`, as the schedule runs it (its due, then its job's work, as a job of its kind): the tests' clock-free way.
#[cfg(test)]
async fn look(cat: &Arc<Catalogue>, now: i64, build: &Build) -> Option<Why> {
    let why = due_at(cat, now).await.ok()??;
    let handle = cratarr_runner::runner().begin_keyed(KIND, "", None).ok()?;
    handle.finish(built(cat, &cratarr_core::run::job::Job::for_tests(), why, build, move || now).await);
    Some(why)
}

/// The facts as a request reads them (SCENARIOS-S3.1): with a job building them, the last complete version at once (its rebuild begun
/// behind where due), or "being prepared" before any is built; with none (a test, a tool), as the catalogue reads them. Blocking.
pub fn facts_for_request(cat: &Catalogue) -> Result<Arc<Vec<cratarr_rules::crates::Facts>>, ToggleError> {
    if cat.facts_watched() {
        return cat.crate_facts_kept().ok_or(ToggleError::Preparing);
    }
    Ok(cat.crate_facts_for_request()?)
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// The tests that run the facts job (the runner's one key, `KIND`) or take the whole-library turn, one at a time: beside each other
    /// one's job would find the key taken and skip its build (the server has one job, so a skip waits for the next look), or wait out
    /// the other's turn.
    static ONE_JOB: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// A catalogue in memory with `n` files in its one folder, its facts built once (a first version kept).
    fn catalogue(n: u32) -> Arc<Catalogue> {
        let cat = Arc::new(Catalogue::open(None, vec![std::path::PathBuf::from("/music")]).unwrap());
        cratarr_store::serve::view::StandInForTests::held_by(&cat);
        for i in 1..=n {
            add_file(&cat, i);
        }
        cat
    }

    fn add_file(cat: &Catalogue, i: u32) {
        let record = cat.record_for_tests(&format!("Record {i}"), 0);
        let track = cat.track_for_tests(record, 1);
        cat.file_for_tests(cratarr_domain::ids::FolderKey::of_row(0), &format!("Record {i}/01 Part.flac"), track, 200_000, &[("title", "Part"), ("tracknumber", "1")]);
    }

    fn watched(cat: &Catalogue) {
        cat.set_facts_hook(Box::new(|| {}));
    }

    fn now() -> i64 {
        super::now()
    }

    /// Issue #12: the facts' spacing (`facts_due`: the later of SPACED and SHARE times their took) counts the whole job, its waits
    /// for room and for the whole-library turn with its build: a job held ten minutes before it builds took ten minutes, so its next
    /// rebuild for writes or words comes no sooner than four times that. Red first.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests of a turn: one at a time by design")]
    async fn the_facts_spacing_counts_the_whole_job_its_waits_too() {
        let _one = ONE_JOB.lock().await;
        let cat = catalogue(1);
        // The whole-library turn held ten minutes by another (a library build): the job waits for it, then builds.
        let held = cratarr_core::run::whole::turn(&cratarr_core::run::job::Job::for_tests()).await;
        let c = cat.clone();
        let job = tokio::spawn(async move { built(&c, &cratarr_core::run::job::Job::for_tests(), Why::First, &own_build(), now).await });
        tokio::time::sleep(Duration::from_secs(600)).await;
        drop(held);
        job.await.unwrap().unwrap();
        let took = cat.facts_took_for_tests();
        assert!(took.is_some_and(|t| t >= 600), "the job's ten minutes' wait counted in its time: {took:?}");
    }

    /// S3.1 (red first): the facts gone stale, a request gets the last complete version at once (within 50 ms) while their job, begun
    /// behind and held on a latch, builds the next; the first request after it ends gets the new one. Before any is built, a request
    /// answers "being prepared" at once.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests of a turn: one at a time by design")]
    async fn a_stale_facts_answer_at_once_and_rebuild_behind() {
        let _one = ONE_JOB.lock().await;
        /// The request on a thread of its own, given a second: a request that waits on a build fails here rather than hangs.
        fn asked(cat: &Arc<Catalogue>) -> Result<Arc<Vec<cratarr_rules::crates::Facts>>, ToggleError> {
            let (tx, rx) = std::sync::mpsc::channel();
            let c = cat.clone();
            std::thread::spawn(move || tx.send(facts_for_request(&c)).ok());
            rx.recv_timeout(Duration::from_secs(1)).expect("answered within a second, never waiting on a build")
        }
        let fresh = catalogue(1);
        watched(&fresh);
        let t = std::time::Instant::now();
        assert!(matches!(asked(&fresh), Err(ToggleError::Preparing)), "none built yet: being prepared");
        assert!(t.elapsed() < Duration::from_millis(50), "at once: {:?}", t.elapsed());
        let cat = catalogue(2);
        let first = cat.build_crate_facts(&cratarr_core::run::job::Job::for_tests(), Why::First).unwrap();
        watched(&cat);
        add_file(&cat, 3);
        let (began, latch) = (Arc::new(std::sync::Barrier::new(2)), Arc::new(std::sync::Barrier::new(2)));
        let (b, l) = (began.clone(), latch.clone());
        let held: Build = Arc::new(move |cat: &Catalogue, job: &cratarr_core::run::job::Job, why: Why| {
            b.wait();
            l.wait();
            cat.build_crate_facts(job, why).map(|f| f.len())
        });
        let (c, h) = (cat.clone(), held.clone());
        // Quiet and spaced (S3.2): 5 min after the first version's build.
        let job = tokio::spawn(async move { look(&c, now() + 301, &h).await });
        tokio::task::spawn_blocking(move || began.wait()).await.unwrap();
        assert!(cratarr_runner::runner().running(KIND, "").is_some(), "its job begun, as Activity shows it");
        let t = std::time::Instant::now();
        let served = asked(&cat).unwrap();
        assert!(t.elapsed() < Duration::from_millis(50), "at once, never waiting on the build: {:?}", t.elapsed());
        assert!(Arc::ptr_eq(&served, &first), "the last complete version");
        tokio::task::spawn_blocking(move || latch.wait()).await.unwrap();
        assert_eq!(job.await.unwrap(), Some(Why::Writes));
        assert_eq!(facts_for_request(&cat).unwrap().len(), 3, "the next request: the new version");
    }

    /// S3 ruling 5 (red first, 11-28 ~23:20; speed-7's tests hung on it): no version kept and a job building them, a request's read
    /// of the facts answers that they are being prepared within a second, never waits for the job (which may wait for the
    /// whole-library turn that request holds); background work still waits for the first version.
    #[test]
    fn a_request_never_waits_for_the_facts() {
        let cat = catalogue(2);
        watched(&cat);
        // The request on a thread and runtime of its own, given 2 s: one that waits for the job fails here rather than hangs.
        let (tx, rx) = std::sync::mpsc::channel();
        let c = cat.clone();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let read = cratarr_core::run::cost::measured(Arc::new(cratarr_core::run::cost::Cost::default()), async move { cratarr_core::run::spawn_blocking(move || c.crate_facts_for_request().map(|f| f.len())).await });
            tx.send(rt.block_on(read)).ok();
        });
        let answer = rx.recv_timeout(Duration::from_secs(2)).expect("answered within 2 s, never waiting for the job").unwrap();
        let e = answer.expect_err("none kept: being prepared");
        assert!(e.chain().any(|c| c.is::<cratarr_store::catalogue::FactsPreparing>()), "being prepared: {e:#}");
    }

    /// S4.6 (red first; the owner, 11-28 ~22:00, "Facts build takes the turn"): the facts build takes the whole-library turn, so it
    /// never runs beside the index, Home, insights or crates building: while a request holds it the build does not begin; let go, it
    /// builds.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests of a turn: one at a time by design")]
    async fn the_facts_build_waits_for_the_whole_library_turn() {
        let _one = ONE_JOB.lock().await;
        let cat = catalogue(2);
        let builds = Arc::new(AtomicUsize::new(0));
        let counted = builds.clone();
        let build: Build = Arc::new(move |cat: &Catalogue, job: &cratarr_core::run::job::Job, why: Why| {
            counted.fetch_add(1, Ordering::SeqCst);
            cat.build_crate_facts(job, why).map(|f| f.len())
        });
        let held = cratarr_core::run::whole::turn(&cratarr_core::run::job::Job::for_tests()).await;
        let (c, b) = (cat.clone(), build.clone());
        let job = tokio::spawn(async move { built(&c, &cratarr_core::run::job::Job::for_tests(), Why::First, &b, now).await });
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(builds.load(Ordering::SeqCst), 0, "a whole-library request holds the turn: the build waits");
        drop(held);
        job.await.unwrap().unwrap();
        assert_eq!(builds.load(Ordering::SeqCst), 1, "let go: built");
    }

    /// S3.2 (red first): a stream of writes rebuilds the facts once, when they have been quiet for 30 s, not once a write; and, spaced
    /// (the owner, 11-28), no sooner than 5 min after the last build.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests of a turn: one at a time by design")]
    async fn a_stream_of_writes_rebuilds_the_facts_once() {
        let _one = ONE_JOB.lock().await;
        let cat = catalogue(2);
        cat.build_crate_facts(&cratarr_core::run::job::Job::for_tests(), Why::First).unwrap();
        watched(&cat);
        let builds = Arc::new(AtomicUsize::new(0));
        let counted = builds.clone();
        let build: Build = Arc::new(move |cat: &Catalogue, job: &cratarr_core::run::job::Job, why: Why| {
            counted.fetch_add(1, Ordering::SeqCst);
            cat.build_crate_facts(job, why).map(|f| f.len())
        });
        let at = now();
        for i in 3..8 {
            add_file(&cat, i);
        }
        let mut whys = Vec::new();
        for later in [5, 20, 31, 290, 301, 320] {
            whys.push(look(&cat, at + later, &build).await);
        }
        assert_eq!(whys, [None, None, None, None, Some(Why::Writes), None], "built once, quiet and 5 min after the last build");
        assert_eq!(builds.load(Ordering::SeqCst), 1);
    }

    /// The facts held by nothing but the version kept (a swapped one's layers let go): a new version swapped in tells what keeps
    /// results over the one before, so the alike layer made over it is let go then, not at the next ask.
    #[test]
    fn a_swap_lets_go_of_the_layers_over_the_version_before() {
        let cat = catalogue(2);
        cat.on_facts_swapped("alike layers", Box::new(super::super::crates::let_go_of_gone_layers));
        let first = cat.build_crate_facts(&cratarr_core::run::job::Job::for_tests(), Why::First).unwrap();
        let core = cat.crate_core_of(&first).expect("its core");
        let members = std::collections::HashMap::from([("line".to_string(), vec!["A list".to_string()])]);
        let layer = std::sync::Arc::downgrade(&super::super::crates::LAYERS.lock().unwrap_or_else(|p| p.into_inner()).of(&core, &first, &members));
        drop((first, core));
        add_file(&cat, 3);
        cat.build_crate_facts(&cratarr_core::run::job::Job::for_tests(), Why::Writes).unwrap();
        assert_eq!(layer.strong_count(), 0, "the layer over the version before let go at the swap");
    }

    /// A build that fails (`failing`'s first `fails` tries), then the catalogue's own.
    fn failing(fails: usize, tries: Arc<AtomicUsize>) -> Build {
        Arc::new(move |cat: &Catalogue, job: &cratarr_core::run::job::Job, why: Why| {
            if tries.fetch_add(1, Ordering::SeqCst) < fails {
                anyhow::bail!("the read failed
at its second step");
            }
            cat.build_crate_facts(job, why).map(|f| f.len())
        })
    }

    /// SCENARIOS-FB FB1, FB2 (red first): a build that fails keeps the last good version served, and is not tried again within its
    /// backoff (1 min, then 2), on the test's clock; once built, the run of failures is over.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests of a turn: one at a time by design")]
    async fn a_failed_build_keeps_the_last_and_waits_its_backoff() {
        let _one = ONE_JOB.lock().await;
        let cat = catalogue(2);
        let first = cat.build_crate_facts(&cratarr_core::run::job::Job::for_tests(), Why::First).unwrap();
        watched(&cat);
        add_file(&cat, 3);
        let tries = Arc::new(AtomicUsize::new(0));
        let build = failing(2, tries.clone());
        // Quiet and spaced (S3.2).
        let t = now() + 400;
        assert_eq!(look(&cat, t, &build).await, Some(Why::Writes), "due, tried, failed");
        assert!(Arc::ptr_eq(&facts_for_request(&cat).unwrap(), &first), "the last good version still served");
        assert_eq!(look(&cat, t + 59, &build).await, None, "not within its first minute");
        assert_eq!(look(&cat, t + 60, &build).await, Some(Why::Writes), "tried again after it: failed again");
        assert!(Arc::ptr_eq(&facts_for_request(&cat).unwrap(), &first), "still the last good one");
        assert_eq!(look(&cat, t + 60 + 119, &build).await, None, "not within two minutes");
        assert_eq!(look(&cat, t + 60 + 120, &build).await, Some(Why::Writes), "tried again: built");
        assert_eq!(tries.load(Ordering::SeqCst), 3, "three tries, none inside a backoff");
        assert_eq!(facts_for_request(&cat).unwrap().len(), 3, "the new version");
        assert_eq!(look(&cat, t + 60 + 121, &build).await, None, "nothing due once built");
    }

    /// SCENARIOS-FB FB4 (red first): from the third failure in a row the catalogue says so, with when the run began and the last
    /// error's first line, until a build succeeds.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests of a turn: one at a time by design")]
    async fn three_failures_in_a_row_are_said_until_a_success() {
        let _one = ONE_JOB.lock().await;
        let cat = catalogue(1);
        cat.build_crate_facts(&cratarr_core::run::job::Job::for_tests(), Why::First).unwrap();
        watched(&cat);
        add_file(&cat, 2);
        let build = failing(3, Arc::new(AtomicUsize::new(0)));
        let begun = now() + 400;
        let mut t = begun;
        for n in 1..=3 {
            assert!(cat.facts_failing().is_none(), "not said before the third: {n}");
            assert_eq!(look(&cat, t, &build).await, Some(Why::Writes), "try {n}");
            t += cratarr_domain::facts_due::backoff(n);
        }
        let said = cat.facts_failing().expect("said at the third");
        assert_eq!((said.failures, said.since, said.error.as_str()), (3, begun, "the read failed"));
        assert_eq!(look(&cat, t, &build).await, Some(Why::Writes), "the fourth try builds");
        assert!(cat.facts_failing().is_none(), "over at a success");
    }

    /// S3.1 (Visuals, for a1): the Alike stays a pair with its facts' version. The job swaps a longer version in; the next Alike asked
    /// is built over it, never the version before's, so a fit over the new version's last file never reads past the Alike's end (batch
    /// 7's bug: a library kept by address alone got a longer list's fits).
    #[test]
    fn a_fit_over_a_swapped_facts_version_never_reads_past_its_end() {
        let cat = catalogue(2);
        let before = cat.build_crate_facts(&cratarr_core::run::job::Job::for_tests(), Why::First).unwrap();
        let none = std::collections::HashMap::new();
        let old = super::super::crates::shared_alike(&before, cat.crate_core_of(&before).as_ref(), &none);
        assert_eq!(old.tracks().len(), 2);
        add_file(&cat, 3);
        let after = cat.build_crate_facts(&cratarr_core::run::job::Job::for_tests(), Why::Writes).unwrap();
        assert_eq!(after.len(), 3, "the longer version swapped in");
        let alike = super::super::crates::shared_alike(&after, cat.crate_core_of(&after).as_ref(), &none);
        assert!(!Arc::ptr_eq(&alike, &old), "built over the new version, not the one before's");
        assert_eq!(alike.tracks().len(), after.len(), "the pair: as many places as the version has files");
        let taste = alike.profile(&[(0, 1.0)]);
        for i in 0..after.len() {
            let _ = alike.fit(&taste, i, &cratarr_rules::similarity::Weights::EQUAL);
        }
        drop(before);
    }

    /// S3.2 (red first): a rebuild says why, with how many files, how long it took and how big the facts are (info, target `library`).
    #[test]
    fn a_facts_rebuild_says_why() {
        let cat = catalogue(3);
        let lines = cratarr_core::diagnostics::logged_lines(|| {
            cat.build_crate_facts(&cratarr_core::run::job::Job::for_tests(), Why::Rules).unwrap();
        });
        let line = lines.iter().find(|l| l.starts_with("library: crate facts built")).unwrap_or_else(|| panic!("no line: {lines:?}"));
        for field in ["files=3", "why=tag rules", "ms=", "facts_mb=", "alike_mb="] {
            assert!(line.contains(field), "{field} in {line}");
        }
    }

    /// S3.1, a2 (red first): the facts' job builds the one similarity's core with the facts and swaps both in together; the core is of
    /// that version alone, none for the version before.
    #[test]
    fn the_facts_job_builds_the_core_with_its_facts() {
        let cat = catalogue(2);
        let first = cat.build_crate_facts(&cratarr_core::run::job::Job::for_tests(), Why::First).unwrap();
        let core = cat.crate_core_of(&first).expect("its core, built with it");
        assert_eq!(core.len(), first.len());
        add_file(&cat, 3);
        let next = cat.build_crate_facts(&cratarr_core::run::job::Job::for_tests(), Why::Writes).unwrap();
        let again = cat.crate_core_of(&next).expect("the next version's core, with it");
        assert_eq!(again.len(), 3);
        assert!(!Arc::ptr_eq(&core, &again));
        assert!(cat.crate_core_of(&first).is_none(), "none for the version before: the pair is never mixed");
    }

    /// S3.1, a2 (red first; Visuals' condition 2): an account's playlists' layer is kept, asked again for the same playlists, and made
    /// anew when they change (another account's its own); each one made says its size.
    #[test]
    fn an_accounts_layer_is_kept_until_its_playlists_change() {
        let cat = catalogue(3);
        let facts = cat.build_crate_facts(&cratarr_core::run::job::Job::for_tests(), Why::First).unwrap();
        let core = cat.crate_core_of(&facts).unwrap();
        let lists = |pairs: &[(&str, &str)]| -> std::collections::HashMap<String, Vec<String>> { pairs.iter().map(|(l, p)| (l.to_string(), vec![p.to_string()])).collect() };
        let (a, b) = (lists(&[("Record 1/01 Part.flac", "Late")]), lists(&[("Record 2/01 Part.flac", "Run")]));
        let a_changed = lists(&[("Record 1/01 Part.flac", "Late"), ("Record 3/01 Part.flac", "Late")]);
        let mut layers = super::super::crates::Layers(Vec::new());
        let mut made = Vec::new();
        let lines = cratarr_core::diagnostics::logged_lines(|| {
            made.push(layers.of(&core, &facts, &a));
            made.push(layers.of(&core, &facts, &a));
            made.push(layers.of(&core, &facts, &b));
            made.push(layers.of(&core, &facts, &a_changed));
            made.push(layers.of(&core, &facts, &b));
        });
        assert!(Arc::ptr_eq(&made[0], &made[1]), "the same playlists: the layer kept");
        assert!(!Arc::ptr_eq(&made[0], &made[2]), "another account's: its own");
        assert!(!Arc::ptr_eq(&made[0], &made[3]), "its playlists changed: made anew");
        assert!(Arc::ptr_eq(&made[2], &made[4]), "the other account's kept meanwhile");
        let built: Vec<&String> = lines.iter().filter(|l| l.starts_with("library: alike layer built")).collect();
        assert_eq!(built.len(), 3, "{lines:?}");
        assert!(built.iter().all(|l| l.contains("listed=") && l.contains("mb=")), "{built:?}");
        assert_eq!(made[3].listed(), 2);
    }
}
