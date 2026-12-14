//! One spawn for every task (the owner's decision 1, 2026-11-18; lane 3's REPORT: about a quarter of the crate's mono items
//! were tokio's task machinery, built once per future type and call site, and twice in tests). The future or closure is
//! boxed here, so that machinery is built once per output type.
//!
//! Tests (SCENARIOS-LOOKUPS LK.0's harness 2, R-N2): a route's scope, carried into every task its work spawns; a blocking closure
//! enters it with `sync_scope`. A test-utils build only.

use std::future::Future;
use std::pin::Pin;

use tokio::task::JoinHandle;

pub mod builds;
pub mod job;
pub mod join;
pub mod whole;
pub mod pace;

/// The server's runtime (SCENARIOS-ST1, Q-ST1-1): its async workers by `store::workers`, at least two whatever the CPU cap (a lone
/// worker waiting on a lock held up every answer, health included); and that count, for the start's log line.
pub fn runtime() -> std::io::Result<(tokio::runtime::Runtime, usize)> {
    let seen = std::thread::available_parallelism().map_or(0, std::num::NonZeroUsize::get);
    let workers = cratarr_domain::store::workers(seen);
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(workers).max_blocking_threads(cratarr_domain::store::BLOCKING_MOST).enable_all().build()?;
    Ok((runtime, workers))
}

/// `tokio::spawn`, its future boxed; in a test, in the scope it was spawned from.
#[track_caller]
pub fn spawn<T: Send + 'static>(fut: impl Future<Output = T> + Send + 'static) -> JoinHandle<T> {
    #[cfg(any(test, feature = "test-utils"))]
    if let Some(s) = scope::current() {
        let live = scope::Live::of(&s);
        return tokio::spawn(Box::pin(async move {
            let _live = live;
            scope::within(s, fut).await
        }) as Pin<Box<dyn Future<Output = T> + Send>>);
    }
    tokio::spawn(Box::pin(fut) as Pin<Box<dyn Future<Output = T> + Send>>)
}

/// `tokio::task::spawn_blocking`, its closure boxed; in a test, in the scope it was spawned from.
#[track_caller]
pub fn spawn_blocking<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> JoinHandle<R> {
    // The request's cost (S0), if this is a request's work: its wait for a thread and its run counted.
    let (cost, asked) = (cost::current(), std::time::Instant::now());
    // A test may ask where its work ran (S4.3, `on_pool`).
    #[cfg(any(test, feature = "test-utils"))]
    let f = move || {
        ON_POOL.set(true);
        let out = f();
        ON_POOL.set(false);
        out
    };
    #[cfg(any(test, feature = "test-utils"))]
    if let Some(s) = scope::current() {
        let live = scope::Live::of(&s);
        return tokio::task::spawn_blocking(Box::new(move || {
            let _live = live;
            cost::pooled(cost, asked, || scope::within_blocking(s, f))
        }) as Box<dyn FnOnce() -> R + Send>);
    }
    tokio::task::spawn_blocking(Box::new(move || cost::pooled(cost, asked, f)) as Box<dyn FnOnce() -> R + Send>)
}

#[cfg(any(test, feature = "test-utils"))]
thread_local! {
    static ON_POOL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Tests (SCENARIOS-S4 S4.3): whether this runs on the blocking pool, as `spawn_blocking` handed it, not on an async worker.
#[cfg(any(test, feature = "test-utils"))]
pub fn on_pool() -> bool {
    ON_POOL.get()
}

/// Where a request's heavy work ran (SCENARIOS-S4 S4.3, S3 (b) to (d)): each site's word and whether it ran on the blocking pool
/// (`on_pool`), kept for the tests; nothing anywhere else. Here, below every crate that has such a site.
#[cfg(any(test, feature = "test-utils"))]
static ON_POOL_AT: std::sync::Mutex<Vec<(&'static str, bool)>> = std::sync::Mutex::new(Vec::new());

/// A request's heavy work at `site` runs now: where, for the tests (S4.3: none of it on an async worker).
pub fn noted(site: &'static str) {
    #[cfg(any(test, feature = "test-utils"))]
    ON_POOL_AT.lock().unwrap_or_else(|p| p.into_inner()).push((site, on_pool()));
    let _ = site;
}

/// Tests: whether each run at `site` so far was on the blocking pool, in order.
#[cfg(any(test, feature = "test-utils"))]
pub fn noted_at(site: &str) -> Vec<bool> {
    ON_POOL_AT.lock().unwrap_or_else(|p| p.into_inner()).iter().filter(|(s, _)| *s == site).map(|(_, on)| *on).collect()
}

/// A store's call kept off the async workers (SCENARIOS-ST1.6): `f` on the blocking pool, given what this `Arc` holds (cloned in),
/// and its answer back. As `serve.userdata.blocking(move |ud| ud.tags(&account)).await?`: the ratchet counts nothing inside it.
pub trait Blocking<T: ?Sized> {
    fn blocking<R: Send + 'static>(
        &self,
        f: impl FnOnce(&T) -> anyhow::Result<R> + Send + 'static,
    ) -> impl Future<Output = anyhow::Result<R>> + Send + 'static;
}

impl<T: Send + Sync + ?Sized + 'static> Blocking<T> for std::sync::Arc<T> {
    #[track_caller]
    fn blocking<R: Send + 'static>(
        &self,
        f: impl FnOnce(&T) -> anyhow::Result<R> + Send + 'static,
    ) -> impl Future<Output = anyhow::Result<R>> + Send + 'static {
        let it = self.clone();
        let task = spawn_blocking(move || f(&it));
        async move { task.await? }
    }
}

/// Tests: a route's scope (LK.0's harness 2). Every outside ask counts against the scope it is made in, whenever it lands; a job's
/// work is marked so (LK.0b: an ask inside a runner job's work is the job's, any other is inline). Each scope counts its live tasks.
#[cfg(any(test, feature = "test-utils"))]
pub mod scope {
    use std::future::Future;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A route's scope: its number, its tasks alive, and whether the work running is a runner job's.
    #[derive(Debug, Clone)]
    pub struct Scope {
        pub id: u64,
        pub live: Arc<AtomicUsize>,
        pub job: bool,
    }

    impl Scope {
        pub fn new(id: u64) -> Scope {
            Scope { id, live: Arc::new(AtomicUsize::new(0)), job: false }
        }

        /// Its tasks still alive.
        pub fn alive(&self) -> usize {
            self.live.load(Ordering::SeqCst)
        }
    }

    tokio::task_local! {
        static SCOPE: Scope;
    }

    /// The scope the running code is in, where it is in one.
    pub fn current() -> Option<Scope> {
        SCOPE.try_with(Clone::clone).ok()
    }

    /// `f` in scope `s`.
    pub async fn within<F: Future>(s: Scope, f: F) -> F::Output {
        SCOPE.scope(s, f).await
    }

    /// `f`, on a thread of its own, in scope `s` (a `block_on` inside it sees it too).
    pub fn within_blocking<R>(s: Scope, f: impl FnOnce() -> R) -> R {
        SCOPE.sync_scope(s, f)
    }

    /// A runner job's work: in its scope, marked a job's (the runner's `run`).
    pub async fn as_job<F: Future>(f: F) -> F::Output {
        match current() {
            Some(mut s) => {
                s.job = true;
                SCOPE.scope(s, f).await
            }
            None => f.await,
        }
    }

    /// One task alive in its scope, until dropped.
    pub struct Live(Arc<AtomicUsize>);

    impl Live {
        pub fn of(s: &Scope) -> Live {
            s.live.fetch_add(1, Ordering::SeqCst);
            Live(s.live.clone())
        }
    }

    impl Drop for Live {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// What a request's time went on (the owner, 2026-11-27: "all the slowness needs to be taken out", in 0.18; S0, the measurement
/// first): its own work on an async worker, its wait for a blocking thread, its work on one, and within that its waits for a
/// store's lock. A slow answer's line says each (api's `request_ids`); the rest of its time was spent waiting on something else
/// (an outside source, another task). Counted only inside a request ([measured]); elsewhere every call here does nothing.
pub mod cost {
    use std::future::Future;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    /// A request's time, in microseconds, by where it went.
    #[derive(Debug, Default)]
    pub struct Cost {
        /// Polled on an async worker: its own work there, a blocking call made there included.
        pub async_us: AtomicU64,
        /// Waiting for a blocking thread to take its work.
        pub pool_wait_us: AtomicU64,
        /// Its work on a blocking thread (its store waits included).
        pub pool_us: AtomicU64,
        /// Waiting for a store's reader or writer.
        pub store_wait_us: AtomicU64,
        /// Waiting for a limit's permit of its own (S4.17: a cover's resize), past the store's and the whole-library turn's.
        pub permit_wait_us: AtomicU64,
    }

    impl Cost {
        /// Each in whole milliseconds, for the log.
        pub fn ms(&self) -> (u64, u64, u64, u64) {
            let m = |a: &AtomicU64| a.load(Ordering::Relaxed) / 1000;
            (m(&self.async_us), m(&self.pool_wait_us), m(&self.pool_us), m(&self.store_wait_us))
        }

        /// The waits for a limit's own permit, in whole milliseconds (S4.17).
        pub fn permit_ms(&self) -> u64 {
            self.permit_wait_us.load(Ordering::Relaxed) / 1000
        }
    }

    tokio::task_local! {
        static TASK: Arc<Cost>;
    }

    thread_local! {
        static THREAD: std::cell::RefCell<Option<Arc<Cost>>> = const { std::cell::RefCell::new(None) };
    }

    /// The cost being counted where this runs: the request's, on its task or on a blocking thread doing its work.
    pub fn current() -> Option<Arc<Cost>> {
        THREAD.with(|t| t.borrow().clone()).or_else(|| TASK.try_with(Arc::clone).ok())
    }

    fn add(a: &AtomicU64, d: Duration) {
        a.fetch_add(u64::try_from(d.as_micros()).unwrap_or(u64::MAX), Ordering::Relaxed);
    }

    /// `f`, its time counted in `cost`: each poll's time on the worker, and (through [current]) its blocking work and store waits.
    pub async fn measured<F: Future>(cost: Arc<Cost>, f: F) -> F::Output {
        TASK.scope(cost.clone(), Polled { inner: Box::pin(f), cost }).await
    }

    /// A future whose every poll is timed into its cost's `async_us`.
    struct Polled<F: Future> {
        inner: std::pin::Pin<Box<F>>,
        cost: Arc<Cost>,
    }

    impl<F: Future> Future for Polled<F> {
        type Output = F::Output;
        fn poll(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<F::Output> {
            let t = std::time::Instant::now();
            let out = self.inner.as_mut().poll(cx);
            add(&self.cost.async_us, t.elapsed());
            out
        }
    }

    /// A blocking thread doing `cost`'s work: `f` with it current, then the thread as it was.
    pub fn on_thread<R>(cost: Option<Arc<Cost>>, f: impl FnOnce() -> R) -> R {
        let before = THREAD.with(|t| t.replace(cost));
        let out = f();
        THREAD.with(|t| *t.borrow_mut() = before);
        out
    }

    /// Work handed to the blocking pool at `asked`, begun now: its wait counted, then its run.
    pub fn pooled<R>(cost: Option<Arc<Cost>>, asked: std::time::Instant, f: impl FnOnce() -> R) -> R {
        let Some(c) = cost else { return f() };
        let began = std::time::Instant::now();
        add(&c.pool_wait_us, began.duration_since(asked));
        let out = on_thread(Some(c.clone()), f);
        add(&c.pool_us, began.elapsed());
        out
    }

    /// A store's lock waited for this long, counted to the current cost if there is one.
    pub fn store_waited(d: Duration) {
        if let Some(c) = current() {
            add(&c.store_wait_us, d);
        }
    }

    /// A limit's own permit waited for this long (S4.17: a cover's resize), counted to the current cost if there is one.
    pub fn permit_waited(d: Duration) {
        if let Some(c) = current() {
            add(&c.permit_wait_us, d);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::time::{Duration, Instant};

        fn spin(d: Duration) {
            let t = Instant::now();
            while t.elapsed() < d {}
        }

        #[tokio::test]
        async fn a_requests_own_work_on_its_worker_is_counted() {
            let cost = Arc::new(Cost::default());
            measured(cost.clone(), async { spin(Duration::from_millis(30)) }).await;
            assert!(cost.async_us.load(Ordering::Relaxed) >= 30_000, "{cost:?}");
        }

        #[tokio::test]
        async fn its_blocking_work_and_its_wait_for_a_store_are_counted() {
            let cost = Arc::new(Cost::default());
            measured(cost.clone(), async {
                crate::run::spawn_blocking(|| {
                    spin(Duration::from_millis(20));
                    store_waited(Duration::from_millis(7));
                })
                .await
                .unwrap()
            })
            .await;
            let (_, _, pool, store) = cost.ms();
            assert!(pool >= 20, "{cost:?}");
            assert_eq!(store, 7, "{cost:?}");
        }

        #[tokio::test]
        async fn a_blocking_threads_wait_for_its_turn_is_counted() {
            // Every blocking thread held, so the request's work waits for one.
            let rt = tokio::runtime::Builder::new_current_thread().max_blocking_threads(1).enable_all().build().unwrap();
            let cost = Arc::new(Cost::default());
            let c = cost.clone();
            std::thread::spawn(move || {
                rt.block_on(async move {
                    let hold = crate::run::spawn_blocking(|| spin(Duration::from_millis(40)));
                    measured(c, async { crate::run::spawn_blocking(|| ()).await.unwrap() }).await;
                    hold.await.unwrap();
                })
            })
            .join()
            .unwrap();
            assert!(cost.pool_wait_us.load(Ordering::Relaxed) >= 25_000, "{cost:?}");
        }

        #[test]
        fn outside_a_request_nothing_is_counted() {
            store_waited(Duration::from_millis(5));
            assert!(current().is_none());
        }
    }
}
