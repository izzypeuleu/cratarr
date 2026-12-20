//! One store type (SCENARIOS-ST1.1; the owner, 2026-11-26: "health and the light routes never wait on a store lock"): one writer,
//! a `Mutex<Connection>` as before, and a few read-only connections beside it (SQLite WAL), opened once and kept. Long reads (the
//! filter, the health report, file-facts) take a reader, never the writer, so a write and the light routes never wait behind them.
//!
//! Two calls, each run on the blocking pool, never on a runtime worker: [`Store::write`] (on the writer, one transaction) and
//! [`Store::read`] (on a reader). Their blocking forms are for the store's own methods, which are themselves called from the
//! blocking pool. A read that must see a write's own rows makes it inside that write's transaction (H1: no read on the writer).
//!
//! A read's turn is `store::turn`'s (ST1.2): a free reader is taken; none free, it waits; past its patience it goes on waiting and
//! the log says so once ("store late"). It never falls back to the writer. A store in memory (tests) has no readers: the writer
//! reads.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use cratarr_domain::store::{self, StoreName, Turn};
use rusqlite::{Connection, Transaction};

use super::{Held, writer};

std::thread_local! {
    /// The stores this thread holds now (each by its address, once per writer or reader held): a read asked while its thread holds
    /// the store never waits for a reader (`Turn::Extra`).
    static HOLDING: std::cell::RefCell<Vec<(usize, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// This thread holds a store (its writer, or a reader), for as long as the mark lives; never sent to another thread.
pub(crate) struct Mark((usize, bool), std::marker::PhantomData<*const ()>);

impl Mark {
    fn of(store: &Store) -> Self {
        Self::held(store, false)
    }

    fn writer(store: &Store) -> Self {
        Self::held(store, true)
    }

    fn held(store: &Store, writer: bool) -> Self {
        let id = (store as *const Store as usize, writer);
        HOLDING.with(|h| h.borrow_mut().push(id));
        // K3: the statements this thread runs while it holds the store are its fence's runs.
        #[cfg(any(test, feature = "test-utils"))]
        super::fence::hold(id, &store.fence, store.name);
        Mark(id, std::marker::PhantomData)
    }
}

impl Drop for Mark {
    fn drop(&mut self) {
        #[cfg(any(test, feature = "test-utils"))]
        super::fence::let_go(self.0);
        HOLDING.with(|h| {
            let mut h = h.borrow_mut();
            if let Some(i) = h.iter().rposition(|x| *x == self.0) {
                h.remove(i);
            }
        });
    }
}

fn holding(store: &Store) -> bool {
    let id = store as *const Store as usize;
    HOLDING.with(|h| h.borrow().iter().any(|(x, _)| *x == id))
}

/// Whether this thread holds the store's writer: asked for again, it would wait on itself.
fn holding_writer(store: &Store) -> bool {
    let id = (store as *const Store as usize, true);
    HOLDING.with(|h| h.borrow().contains(&id))
}

/// A reader's wait on a locked page before SQLite says busy (a checkpoint's moment, a WAL being recovered): as the catalogue's
/// readers had it.
const READER_BUSY: Duration = Duration::from_secs(10);

// SE1's fault hook (tests): which write statement fails, how many this thread has run since it was set, and whether the next
// VM step is to be interrupted. Per thread: a store's write runs on the thread that asks it, and tests run side by side.
#[cfg(any(test, feature = "test-utils"))]
std::thread_local! {
    static FAIL_AT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    static WRITES_SEEN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static FAILING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// Tests: whether this thread's readers are refused, as one that cannot open, or waits out its busy time, is. Per thread, as the
// fault hook is.
#[cfg(any(test, feature = "test-utils"))]
std::thread_local! {
    static READS_REFUSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Tests: every reader this thread asks of any store refused from now (`true`), as one that cannot open or waits out its busy
/// time is; `false` lifts it. Of any store, for what a store's own opening reads before a test holds it (the catalogue's notes).
#[cfg(any(test, feature = "test-utils"))]
pub fn refuse_reads_for_tests(on: bool) {
    READS_REFUSED.with(|r| r.set(on));
}

/// Every connection's trace (tests): a statement beginning counts as a run of its store's fence (K3), and, for the fault hook, one
/// that writes counts, the one asked for marked to be interrupted at its first step. A trigger's statements come as
/// "-- TRIGGER …" and count for neither.
#[cfg(any(test, feature = "test-utils"))]
fn traced(e: rusqlite::trace::TraceEvent<'_>) {
    if let rusqlite::trace::TraceEvent::Stmt(_, sql) = e {
        if sql.trim_start().starts_with("--") {
            return;
        }
        super::fence::ran();
        let head = sql.trim_start().chars().take(7).collect::<String>().to_ascii_uppercase();
        if ["INSERT", "UPDATE", "DELETE", "REPLACE"].iter().any(|w| head.starts_with(w)) {
            let seen = WRITES_SEEN.with(|s| {
                s.set(s.get() + 1);
                s.get()
            });
            if FAIL_AT.with(std::cell::Cell::get) == Some(seen) {
                FAILING.with(|f| f.set(true));
            }
        }
    }
}

/// Every store's receipts of the steps it wrote (SE1b's `write_step`): a step's change and its place, while the change is not done.
const RECEIPTS: &str = "CREATE TABLE IF NOT EXISTS step_receipts (change INTEGER NOT NULL, place INTEGER NOT NULL, PRIMARY KEY (change, place)) WITHOUT ROWID;";

/// One SQLite file: its writer and its kept readers.
///
/// SE1 (SCENARIOS-S3): a write is made only inside `write(|tx| …)`, one transaction committed or rolled back whole; the bare
/// writer is the store's own. Taken from outside `db::Store`, it doesn't compile (RED until SE1 makes `writer_blocking` and
/// `try_writer_blocking` the store's own):
///
/// ```compile_fail
/// fn bare(s: &cratarr_core::db::Store) {
///     let _w = s.writer_blocking();
/// }
/// ```
///
/// ```compile_fail
/// fn bare_if_free(s: &cratarr_core::db::Store) {
///     let _w = s.try_writer_blocking();
/// }
/// ```
///
/// H1 (SRV-1): a read goes through a reader, never the writer, so a read never waits out a job's write. A read on the writer
/// doesn't compile (the store has no such call):
///
/// ```compile_fail
/// fn on_the_writer(s: &cratarr_core::db::Store) -> i64 {
///     s.read_own_blocking(|c| Ok(c.query_row("SELECT count(*) FROM t", [], |r| r.get(0))?)).unwrap()
/// }
/// ```
///
/// ```compile_fail
/// fn on_the_writer_as_it_is(s: &cratarr_core::db::Store) -> Option<i64> {
///     s.read_own_with(|c| c.query_row("SELECT count(*) FROM t", [], |r| r.get(0)).ok())
/// }
/// ```
///
/// A write in its transaction and a read on a reader compile, today and after: their twin says the path above is right, so a
/// `compile_fail` above fails for the writer, never for a misspelled name.
///
/// ```no_run
/// fn written(s: &cratarr_core::db::Store) -> usize {
///     s.write_blocking(|tx| Ok(tx.execute("INSERT INTO t VALUES (1)", [])?)).unwrap()
/// }
/// fn read(s: &cratarr_core::db::Store) -> i64 {
///     s.read_blocking("a read", |c| Ok(c.query_row("SELECT count(*) FROM t", [], |r| r.get(0))?)).unwrap()
/// }
/// ```
pub struct Store {
    name: StoreName,
    file: Option<PathBuf>,
    writer: Mutex<Connection>,
    pool: Mutex<Pool>,
    freed: Condvar,
    max: usize,
    patience_ms: u64,
    /// What each reader is given as it opens, as the writer was (S4.5: the library's SQL functions).
    reader_setup: Option<fn(&Connection) -> Result<()>>,
    /// The rows its writer has changed since it opened, as its last committed write left them (`changes_made`).
    changed: AtomicU64,
    /// The writers waiting for the writer now, and how many times it was taken: a turn of a long write gives it to one waiting
    /// before taking it again (`hand_over`, H3).
    waiting: AtomicUsize,
    taken: AtomicU64,
    /// A test's fence on its statements, while one is up (K3, `fence_for_tests`).
    #[cfg(any(test, feature = "test-utils"))]
    fence: super::fence::Slot,
}

/// How a write in turns went (`write_in_turns`): its parts, and the turns they took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turns {
    pub parts: u64,
    pub turns: u64,
}

/// The readers: those free, how many are open in all (free or lent), and how many were ever opened.
struct Pool {
    free: Vec<Connection>,
    opened: usize,
    made: usize,
}

fn ms(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

impl Store {
    /// `writer`: the store's connection as it opened and set it up (WAL, its tables), on `file` (`None`: in memory). Every store
    /// on a file cuts its write-ahead log back to `store::JOURNAL_LIMIT` after a checkpoint (Q-ST1-3).
    pub fn new(name: StoreName, file: Option<&Path>, writer: Connection) -> Result<Self> {
        if file.is_some() {
            writer.pragma_update(None, "journal_size_limit", i64::try_from(store::JOURNAL_LIMIT)?)?;
        }
        // SE2: its statements asked of the owners' claims as they are prepared, and of a fence while one is up (K3; tests).
        #[cfg(any(test, feature = "test-utils"))]
        let fence = super::fence::Slot::default();
        // rusqlite 0.41: a connection's hooks are set through `&mut` (its trace and authorizer).
        #[cfg(any(test, feature = "test-utils"))]
        let mut writer = writer;
        #[cfg(any(test, feature = "test-utils"))]
        {
            super::owned::check(&mut writer, name, fence.clone())?;
            writer.trace_v2(rusqlite::trace::TraceEventCodes::SQLITE_TRACE_STMT, Some(traced))?;
        }
        // SE1b: the receipts of the steps written here (`write_step`), every store's.
        writer.execute_batch(RECEIPTS)?;
        // Where its writer stands as it opened (its setup's rows included), as `committed` notes it after each write.
        let changed: i64 = writer.query_row("SELECT total_changes()", [], |r| r.get(0))?;
        Ok(Self {
            name,
            file: file.map(Path::to_path_buf),
            writer: Mutex::new(writer),
            pool: Mutex::new(Pool { free: Vec::new(), opened: 0, made: 0 }),
            freed: Condvar::new(),
            max: store::readers(name, file.is_none()),
            patience_ms: store::PATIENCE_MS,
            reader_setup: None,
            changed: AtomicU64::new(u64::try_from(changed).unwrap_or(0)),
            waiting: AtomicUsize::new(0),
            taken: AtomicU64::new(0),
            #[cfg(any(test, feature = "test-utils"))]
            fence,
        })
    }

    /// Each reader given `setup` as it opens (S4.5): what the writer was given for reading, such as the store's SQL functions.
    pub fn with_reader_setup(mut self, setup: fn(&Connection) -> Result<()>) -> Self {
        self.reader_setup = Some(setup);
        self
    }

    /// Which store this is.
    pub fn name(&self) -> StoreName {
        self.name
    }

    /// The writer, taken here (blocking: from the blocking pool only). The store's own: every write outside goes through
    /// `write_blocking` (SE1: by type), every read through a reader (H1); a test holds it through `writer_for_tests`.
    #[track_caller]
    fn writer_blocking(&self) -> Writing<'_> {
        // Said, not waited on for ever: a thread holding the writer (or a read on it, in memory) never gets it twice.
        assert!(
            !holding_writer(self),
            "{}: the writer asked for at {} by the thread that holds it",
            self.name.as_str(),
            std::panic::Location::caller()
        );
        let asked = Instant::now();
        self.waiting.fetch_add(1, Ordering::SeqCst);
        let held = writer(&self.writer, self.name);
        self.waiting.fetch_sub(1, Ordering::SeqCst);
        self.taken.fetch_add(1, Ordering::SeqCst);
        // A request's wait for it, in its cost (S0).
        crate::run::cost::store_waited(asked.elapsed());
        Writing {
            held,
            _mark: Mark::writer(self),
            #[cfg(any(test, feature = "test-utils"))]
            _planting: None,
        }
    }

    /// The writer if it is free now; `None` while another holds it (a mark that may be skipped, as a record's page opened).
    #[track_caller]
    fn try_writer_blocking(&self) -> Option<Writing<'_>> {
        let conn = match self.writer.try_lock() {
            Ok(g) => g,
            Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return None,
        };
        self.taken.fetch_add(1, Ordering::SeqCst);
        let held = Held { conn, store: self.name, lock: "writer", at: std::panic::Location::caller(), since: Instant::now() };
        Some(Writing {
            held,
            _mark: Mark::writer(self),
            #[cfg(any(test, feature = "test-utils"))]
            _planting: None,
        })
    }

    /// A reader for `what` (its name in the log), taken or waited for by `store::turn` (blocking: from the blocking pool only).
    /// A request's wait for it goes into its cost (S0).
    #[track_caller]
    pub fn reader_blocking(&self, what: &'static str) -> Result<Reading<'_>> {
        let asked = Instant::now();
        let r = self.reader_turn(what);
        crate::run::cost::store_waited(asked.elapsed());
        r
    }

    #[track_caller]
    fn reader_turn(&self, what: &'static str) -> Result<Reading<'_>> {
        #[cfg(any(test, feature = "test-utils"))]
        {
            if READS_REFUSED.with(std::cell::Cell::get) {
                anyhow::bail!("{what}'s reader refused (a test's)");
            }
        }
        let at = std::panic::Location::caller();
        let asked = Instant::now();
        let mut said = false;
        let mut pool = self.pool.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            let waited_ms = ms(asked);
            match store::turn(pool.opened - pool.free.len(), self.max, waited_ms, self.patience_ms, holding(self)) {
                Turn::Writer => {
                    drop(pool);
                    let conn = Lent::Writer(self.writer_blocking());
                    return Ok(Reading { conn, store: self, what, at, since: Instant::now(), _mark: Mark::of(self) });
                }
                Turn::Extra => {
                    drop(pool);
                    let conn = Lent::Extra(Some(self.open_reader()?));
                    return Ok(Reading { conn, store: self, what, at, since: Instant::now(), _mark: Mark::of(self) });
                }
                Turn::Take => {
                    let conn = match pool.free.pop() {
                        Some(c) => c,
                        None => {
                            pool.opened += 1;
                            pool.made += 1;
                            drop(pool);
                            match self.open_reader() {
                                Ok(c) => c,
                                Err(e) => {
                                    self.pool.lock().unwrap_or_else(PoisonError::into_inner).opened -= 1;
                                    self.freed.notify_one();
                                    return Err(e);
                                }
                            }
                        }
                    };
                    return Ok(Reading { conn: Lent::Reader(Some(conn)), store: self, what, at, since: Instant::now(), _mark: Mark::of(self) });
                }
                Turn::Wait => {
                    let left = Duration::from_millis(self.patience_ms.saturating_sub(waited_ms).max(1));
                    pool = self.freed.wait_timeout(pool, left).unwrap_or_else(PoisonError::into_inner).0;
                }
                Turn::Late => {
                    if !said {
                        said = true;
                        tracing::info!(target: "store", store = self.name.as_str(), what, at = %at, waited_ms, "store late");
                    }
                    pool = self.freed.wait(pool).unwrap_or_else(PoisonError::into_inner);
                }
            }
        }
    }

    /// Its readers opened now, up to its most, and kept (blocking): opened while its folder is certainly there, as its writer is,
    /// not later by the path. SE0's seven, whose one connection opened with them before. (Reads don't outlive a folder deleted
    /// under them: a WAL reader then fails, I/O error. Stores shared by several Apps in one process are G3's to end.) None in
    /// memory.
    pub fn open_readers_now(&self) -> Result<()> {
        if self.file.is_none() {
            return Ok(());
        }
        loop {
            {
                let mut pool = self.pool.lock().unwrap_or_else(PoisonError::into_inner);
                if pool.opened >= self.max {
                    return Ok(());
                }
                pool.opened += 1;
                pool.made += 1;
            }
            match self.open_reader() {
                Ok(c) => {
                    self.pool.lock().unwrap_or_else(PoisonError::into_inner).free.push(c);
                    self.freed.notify_one();
                }
                Err(e) => {
                    self.pool.lock().unwrap_or_else(PoisonError::into_inner).opened -= 1;
                    self.freed.notify_one();
                    return Err(e);
                }
            }
        }
    }

    fn open_reader(&self) -> Result<Connection> {
        let file = self.file.as_deref().context("a store in memory has no readers")?;
        let conn = super::open_read_only(file)?;
        conn.busy_timeout(READER_BUSY)?;
        #[cfg(any(test, feature = "test-utils"))]
        let mut conn = conn;
        #[cfg(any(test, feature = "test-utils"))]
        {
            super::owned::check(&mut conn, self.name, self.fence.clone())?;
            conn.trace_v2(rusqlite::trace::TraceEventCodes::SQLITE_TRACE_STMT, Some(traced))?;
        }
        if let Some(setup) = self.reader_setup {
            setup(&conn)?;
        }
        Ok(conn)
    }

    /// Its writer held bare, for the tests alone (a job holding it, SQL a test plants): never a store's own writes (SE1). What it
    /// writes is planted, whoever owns the table (SE2's check lets it through while it is held).
    #[cfg(any(test, feature = "test-utils"))]
    #[track_caller]
    pub fn writer_for_tests(&self) -> Writing<'_> {
        let mut w = self.writer_blocking();
        w._planting = Some(super::owned::Planting::now());
        w
    }

    /// [`Store::write_blocking`] only if the writer is free now; none while another holds it, and nothing written (a mark that
    /// may be skipped, as a record's page opened: Z11).
    #[track_caller]
    pub fn try_write_blocking<R>(&self, f: impl FnOnce(&Transaction) -> Result<R>) -> Option<Result<R>> {
        let mut w = self.try_writer_blocking()?;
        Some((|| {
            let tx = w.transaction()?;
            let out = f(&tx)?;
            tx.commit()?;
            self.committed(&w);
            Ok(out)
        })())
    }

    /// One step of a change that crosses a boundary (SE1b, SCENARIOS-S3: a store step exactly once, by its receipt in its own
    /// transaction): `f` and the step's receipt (`step_receipts`: its change and its place) in one transaction. Run again (its
    /// done mark lost in a stop), its receipt is found and nothing is written: none. A step that fails leaves no receipt, and runs
    /// again.
    #[track_caller]
    pub fn write_step<R>(&self, change: i64, place: i64, f: impl FnOnce(&Transaction) -> Result<R>) -> Result<Option<R>> {
        self.write_blocking(|tx| {
            let fresh = {
                // SE2: the receipt made as the core; `f` is its caller's, as its caller marks it.
                let _core = crate::db::owned::acting::<crate::db::marks::Core>();
                tx.execute("INSERT OR IGNORE INTO step_receipts (change, place) VALUES (?1, ?2)", rusqlite::params![change, place])? > 0
            };
            if !fresh {
                return Ok(None);
            }
            f(tx).map(Some)
        })
    }

    /// A done change's receipts cleared (SE1b): kept only while its steps may run again.
    pub fn clear_receipts(&self, change: i64) -> Result<()> {
        // SE2: the core's receipts written here, made as the core.
        let _core = crate::db::owned::acting::<crate::db::marks::Core>();
        self.write_blocking(|tx| {
            tx.execute("DELETE FROM step_receipts WHERE change = ?1", [change])?;
            Ok(())
        })
    }

    /// `f` on the writer, in one transaction, committed when it returns `Ok` (blocking).
    #[track_caller]
    pub fn write_blocking<R>(&self, f: impl FnOnce(&Transaction) -> Result<R>) -> Result<R> {
        let mut w = self.writer_blocking();
        let tx = w.transaction()?;
        let out = f(&tx)?;
        tx.commit()?;
        self.committed(&w);
        Ok(out)
    }

    /// A job's long write in bounded turns (SCENARIOS-S3 H3): `unit` does one small part of it in the turn's transaction and says
    /// whether more is left; once a turn has held the writer `store::TURN_MS`, what it wrote is committed and the writer given
    /// back, so a request's write waits one turn at most. Each part must stand alone (a part committed stays when a later one
    /// fails). A turn that ran past its own is said in the log, with its caller. How many parts and turns it took (blocking).
    #[track_caller]
    pub fn write_in_turns(&self, _job: &crate::run::job::Job, mut unit: impl FnMut(&Transaction) -> Result<bool>) -> Result<Turns> {
        let at = std::panic::Location::caller();
        let mut done = Turns::default();
        loop {
            let mut w = self.writer_blocking();
            let began = Instant::now();
            let mine = self.taken.load(Ordering::SeqCst);
            let tx = w.transaction()?;
            let mut more = true;
            while more {
                more = unit(&tx)?;
                done.parts += 1;
                if store::turn_over(ms(began)) {
                    break;
                }
            }
            tx.commit()?;
            self.committed(&w);
            drop(w);
            self.hand_over(mine);
            done.turns += 1;
            let held_ms = ms(began);
            if store::turn_long(held_ms) {
                tracing::info!(target: "store", store = self.name.as_str(), at = %at, held_ms, "store turn long");
            }
            if !more {
                return Ok(done);
            }
        }
    }

    /// A turn's writer given back reaches a write waiting for it before the turn takes it again (H3): std's `Mutex` is not fair,
    /// and the thread that unlocks it takes it straight back, so the waiting write would wait out every turn. Waits until another
    /// has taken it (`taken` past the turn's `mine`), none waits, or a turn's length has passed (a waiter that never comes).
    fn hand_over(&self, mine: u64) {
        let since = Instant::now();
        while self.waiting.load(Ordering::SeqCst) > 0 && self.taken.load(Ordering::SeqCst) == mine && !store::turn_over(ms(since)) {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Where its writer stands, noted after a commit: SQLite's `total_changes()`, which only the writer's own connection counts
    /// (H1: read by `changes_made` without the writer).
    fn committed(&self, w: &Connection) {
        if let Ok(n) = w.query_row("SELECT total_changes()", [], |r| r.get::<_, i64>(0)) {
            self.changed.store(u64::try_from(n).unwrap_or(0), Ordering::Relaxed);
        }
    }

    /// The rows its writer has changed since it opened, as its last committed write left them: moved by every write, read
    /// without the writer (H1). A stamp of where the store stands (PIC.2: what a device's index reads of the pictures).
    pub fn changes_made(&self) -> u64 {
        self.changed.load(Ordering::Relaxed)
    }

    /// `f` on the writer in a transaction rolled back whatever it returns (blocking): what a write would do, asked without
    /// doing it (SE1: every write in a transaction, and this one keeps nothing).
    pub fn dry_run_blocking<R>(&self, f: impl FnOnce(&Transaction) -> Result<R>) -> Result<R> {
        let mut w = self.writer_blocking();
        let tx = w.transaction()?;
        let out = f(&tx);
        tx.rollback()?;
        out
    }

    /// `f` on a reader (blocking): the store as it was when the read began, writes committed before it included.
    #[track_caller]
    pub fn read_blocking<R>(&self, what: &'static str, f: impl FnOnce(&Connection) -> Result<R>) -> Result<R> {
        let reading = self.reader_blocking(what)?;
        f(&reading)
    }

    /// [`Store::read_blocking`] for a read that answers its own failures (an `Option`, a default): `f` on a reader (blocking). A
    /// reader it can't have is said in the log and answers the default, as a failed read does.
    #[track_caller]
    pub fn read_or_default<R: Default>(&self, what: &'static str, f: impl FnOnce(&Connection) -> R) -> R {
        match self.reader_blocking(what) {
            Ok(reading) => f(&reading),
            Err(e) => {
                tracing::error!(target: "store", store = self.name.as_str(), what, reason = %format!("{e:#}"), "no reader for a read");
                R::default()
            }
        }
    }

    /// [`Store::write_blocking`], on the blocking pool.
    pub async fn write<R: Send + 'static>(self: &Arc<Self>, f: impl FnOnce(&Transaction) -> Result<R> + Send + 'static) -> Result<R> {
        let s = self.clone();
        crate::run::spawn_blocking(move || s.write_blocking(f)).await?
    }

    /// [`Store::read_blocking`], on the blocking pool.
    pub async fn read<R: Send + 'static>(self: &Arc<Self>, what: &'static str, f: impl FnOnce(&Connection) -> Result<R> + Send + 'static) -> Result<R> {
        let s = self.clone();
        crate::run::spawn_blocking(move || s.read_blocking(what, f)).await?
    }

    /// Tests (SE1's fault hook, SCENARIOS-S3): the `n`th write statement this thread runs on the store's writer from now (an
    /// INSERT, UPDATE, DELETE or REPLACE, counted from 1; a trigger's own statements not counted) is interrupted before it changes
    /// anything, as a stop part-way would be. What came before it stands unless a transaction holds it; that is what SE1's reds
    /// read. Once only: the interrupt clears itself, so the rollback after it runs. `None` lifts it.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn fail_write_at_for_tests(&self, n: Option<usize>) {
        FAIL_AT.with(|f| f.set(n));
        WRITES_SEEN.with(|s| s.set(0));
        FAILING.with(|f| f.set(false));
        let mut w = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        match n {
            Some(_) => {
                w.trace_v2(rusqlite::trace::TraceEventCodes::SQLITE_TRACE_STMT, Some(traced)).expect("the fault hook's trace");
                w.progress_handler(1, Some(|| FAILING.with(|f| f.replace(false)))).expect("the fault hook's progress handler");
            }
            None => {
                w.progress_handler(0, None::<fn() -> bool>).expect("the fault hook lifted");
            }
        }
    }

    /// Tests (K3): the store's fence slot, and its cached statements dropped (the writer's and the free readers'; a reader lent now
    /// keeps its own until it is given back and asked again).
    #[cfg(any(test, feature = "test-utils"))]
    pub(crate) fn fence_slot(&self) -> &super::fence::Slot {
        &self.fence
    }

    #[cfg(any(test, feature = "test-utils"))]
    pub(crate) fn flush_cached_for_tests(&self) {
        self.writer.lock().unwrap_or_else(PoisonError::into_inner).flush_prepared_statement_cache();
        for reader in &self.pool.lock().unwrap_or_else(PoisonError::into_inner).free {
            reader.flush_prepared_statement_cache();
        }
    }

    /// Tests: the readers ever opened.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn readers_opened(&self) -> usize {
        self.pool.lock().unwrap_or_else(PoisonError::into_inner).made
    }
}

/// A store's writer, held by this thread (blocking callers): the connection, and the mark that its thread holds the store.
pub struct Writing<'a> {
    held: Held<MutexGuard<'a, Connection>>,
    _mark: Mark,
    /// A test's rows planted while it is held (`Store::writer_for_tests`, SE2).
    #[cfg(any(test, feature = "test-utils"))]
    _planting: Option<super::owned::Planting>,
}

impl std::ops::Deref for Writing<'_> {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        &self.held
    }
}

impl std::ops::DerefMut for Writing<'_> {
    fn deref_mut(&mut self) -> &mut Connection {
        &mut self.held
    }
}

/// What a read was lent: one of the kept readers, one more opened for a thread holding the store (closed when given back), or
/// the writer (a store in memory).
enum Lent<'a> {
    Reader(Option<Connection>),
    Extra(Option<Connection>),
    Writer(Writing<'a>),
}

/// A reader lent to one read, given back to the store when dropped; said in the log when held long (Q-ST1-4).
pub struct Reading<'a> {
    conn: Lent<'a>,
    store: &'a Store,
    what: &'static str,
    at: &'static std::panic::Location<'static>,
    since: Instant,
    _mark: Mark,
}

impl std::ops::Deref for Reading<'_> {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        match &self.conn {
            Lent::Reader(c) | Lent::Extra(c) => c.as_ref().expect("lent until dropped"),
            Lent::Writer(w) => w,
        }
    }
}

impl std::ops::DerefMut for Reading<'_> {
    fn deref_mut(&mut self) -> &mut Connection {
        match &mut self.conn {
            Lent::Reader(c) | Lent::Extra(c) => c.as_mut().expect("lent until dropped"),
            Lent::Writer(w) => w,
        }
    }
}

impl Drop for Reading<'_> {
    fn drop(&mut self) {
        if let Lent::Reader(_) | Lent::Extra(_) = &self.conn {
            let held_ms = ms(self.since);
            if store::long(held_ms) {
                tracing::info!(target: "store", store = self.store.name.as_str(), lock = "reader", what = self.what, at = %self.at, held_ms, "store held");
            }
        }
        if let Lent::Reader(c) = &mut self.conn {
            if let Some(c) = c.take() {
                self.store.pool.lock().unwrap_or_else(PoisonError::into_inner).free.push(c);
                self.store.freed.notify_one();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// SE1b (SCENARIOS-S3: a store step exactly once, by its receipt in its own transaction): a step run again (its done mark lost
    /// in a stop) writes nothing the second time; a step that fails leaves no receipt, so it runs again; a done change's receipts
    /// go. RED before the receipts: the second run writes its row again.
    #[test]
    fn se1b_a_step_run_twice_writes_once() {
        let w = super::super::open(None).unwrap();
        w.execute_batch("CREATE TABLE t (v INTEGER);").unwrap();
        let s = Store::new(StoreName::Journal, None, w).unwrap();
        let step = |s: &Store| s.write_step(7, 0, |tx| Ok(tx.execute("INSERT INTO t VALUES (1)", [])?));
        assert_eq!(step(&s).unwrap(), Some(1), "the first run writes");
        assert_eq!(step(&s).unwrap(), None, "run again, its receipt found: nothing written");
        let failed: Result<Option<()>> = s.write_step(7, 1, |tx| {
            tx.execute("INSERT INTO t VALUES (2)", [])?;
            anyhow::bail!("its outside call failed")
        });
        assert!(failed.is_err());
        assert_eq!(s.write_step(7, 1, |tx| Ok(tx.execute("INSERT INTO t VALUES (2)", [])?)).unwrap(), Some(1), "a failed step left no receipt");
        let rows: i64 = s.read_blocking("rows", |c| Ok(c.query_row("SELECT count(*) FROM t", [], |r| r.get(0))?)).unwrap();
        assert_eq!(rows, 2, "one row a step");
        s.clear_receipts(7).unwrap();
        let left: i64 = s.read_blocking("receipts", |c| Ok(c.query_row("SELECT count(*) FROM step_receipts", [], |r| r.get(0))?)).unwrap();
        assert_eq!(left, 0, "a done change's receipts cleared");
    }

    use super::*;
    use std::sync::mpsc;

    /// A store on a file of its own, WAL, with a table `t (v)`.
    fn on_file(name: StoreName, test: &str) -> (Arc<Store>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("cratarr-st1-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.sqlite");
        let w = super::super::open(Some(&file)).unwrap();
        w.execute_batch("PRAGMA journal_mode = WAL; CREATE TABLE t (v BLOB);").unwrap();
        (Arc::new(Store::new(name, Some(&file), w).unwrap()), dir)
    }

    fn count(c: &Connection) -> i64 {
        c.query_row("SELECT count(*) FROM t", [], |r| r.get(0)).unwrap()
    }

    /// ST1.1: a reader holding a read for a long time never holds the writer: a write on another thread commits at once.
    #[test]
    fn a_long_read_never_holds_the_writer() {
        let (s, dir) = on_file(StoreName::Catalogue, "long");
        let (began, go) = mpsc::channel();
        let reader = {
            let s = s.clone();
            std::thread::spawn(move || {
                s.read_blocking("a long read", |c| {
                    c.execute_batch("BEGIN")?;
                    count(c);
                    began.send(()).unwrap();
                    std::thread::sleep(Duration::from_millis(1_500));
                    c.execute_batch("COMMIT")?;
                    Ok(())
                })
                .unwrap();
            })
        };
        go.recv().unwrap();
        let t = Instant::now();
        s.write_blocking(|tx| Ok(tx.execute("INSERT INTO t VALUES (1)", [])?)).unwrap();
        assert!(t.elapsed() < Duration::from_millis(100), "the write waited {:?}", t.elapsed());
        reader.join().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// ST1.1: readers are kept, not opened per call: a hundred reads open at most the store's set.
    #[test]
    fn readers_are_kept_not_opened_per_call() {
        let (s, dir) = on_file(StoreName::Catalogue, "kept");
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let s = s.clone();
                std::thread::spawn(move || {
                    for _ in 0..25 {
                        s.read_blocking("a short read", |c| Ok(count(c))).unwrap();
                    }
                })
            })
            .collect();
        threads.into_iter().for_each(|t| t.join().unwrap());
        let set = store::readers(StoreName::Catalogue, false);
        assert!(s.readers_opened() <= set, "{} opened, the set {set}", s.readers_opened());
        let (one, dir1) = on_file(StoreName::Sessions, "kept-one");
        for _ in 0..10 {
            one.read_blocking("a short read", |c| Ok(count(c))).unwrap();
        }
        assert_eq!(one.readers_opened(), 1);
        let _ = (std::fs::remove_dir_all(dir), std::fs::remove_dir_all(dir1));
    }

    /// ST1.2: with every reader lent, a read waits for one to come back, never for the writer (held here all along).
    #[test]
    fn a_read_waits_for_a_reader_never_the_writer() {
        let (s, dir) = on_file(StoreName::Sessions, "wait");
        // The writer held on another thread: this one holds nothing, so it waits its turn.
        let (taken, writer_held) = mpsc::channel();
        let (free, release) = mpsc::channel::<()>();
        let writer = {
            let s = s.clone();
            std::thread::spawn(move || {
                let _held = s.writer_blocking();
                taken.send(()).unwrap();
                release.recv().ok();
            })
        };
        writer_held.recv().unwrap();
        let (lent, go) = mpsc::channel();
        let first = {
            let s = s.clone();
            std::thread::spawn(move || {
                s.read_blocking("the first", |_| {
                    lent.send(()).unwrap();
                    std::thread::sleep(Duration::from_millis(300));
                    Ok(())
                })
                .unwrap();
            })
        };
        go.recv().unwrap();
        let t = Instant::now();
        let n = s.read_blocking("the second", |c| Ok(count(c))).unwrap();
        assert_eq!(n, 0);
        assert!(t.elapsed() >= Duration::from_millis(200), "it waited for the reader: {:?}", t.elapsed());
        first.join().unwrap();
        free.send(()).unwrap();
        writer.join().unwrap();
        assert_eq!(s.readers_opened(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// ST1c1: a read asked while its thread holds the store never waits for a reader: with both kept readers lent elsewhere, a
    /// read under the writer (and a read inside a read) gets one more, closed again when given back.
    #[test]
    fn a_read_holding_the_store_never_waits_on_itself() {
        let (s, dir) = on_file(StoreName::Catalogue, "holding");
        let (lent, go) = mpsc::channel();
        let (done, end) = mpsc::channel::<()>();
        let end = Arc::new(Mutex::new(end));
        let others: Vec<_> = (0..2)
            .map(|_| {
                let (s, lent, end) = (s.clone(), lent.clone(), end.clone());
                std::thread::spawn(move || {
                    let _r = s.reader_blocking("elsewhere").unwrap();
                    lent.send(()).unwrap();
                    end.lock().unwrap().recv().ok();
                })
            })
            .collect::<Vec<_>>();
        let _ = &others;
        go.recv().unwrap();
        go.recv().unwrap();
        let t = Instant::now();
        let w = s.writer_blocking();
        let n = s.read_blocking("under the writer", |c| Ok(count(c))).unwrap();
        let nested = s.read_blocking("a read", |_| s.read_blocking("inside it", |c| Ok(count(c)))).unwrap();
        drop(w);
        assert_eq!((n, nested), (0, 0));
        assert!(t.elapsed() < Duration::from_millis(500), "it waited: {:?}", t.elapsed());
        drop(done);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// ST1.4: a read sees the store as its read began; the next read sees what was committed meanwhile.
    #[test]
    fn a_reader_sees_the_store_as_its_read_began() {
        let (s, dir) = on_file(StoreName::Userdata, "snapshot");
        s.write_blocking(|tx| Ok(tx.execute("INSERT INTO t VALUES (0)", [])?)).unwrap();
        s.read_blocking("a long read", |c| {
            c.execute_batch("BEGIN")?;
            assert_eq!(count(c), 1);
            s.write_blocking(|tx| {
                for i in 0..10 {
                    tx.execute("INSERT INTO t VALUES (?1)", [i])?;
                }
                Ok(())
            })?;
            assert_eq!(count(c), 1, "the same read: none of the write");
            c.execute_batch("COMMIT")?;
            Ok(())
        })
        .unwrap();
        assert_eq!(s.read_blocking("the next read", |c| Ok(count(c))).unwrap(), 11, "the next read: all of it");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// ST1.4: while a long read holds its snapshot the WAL grows past the limit; once it ends, the next checkpoints cut it back.
    #[test]
    fn the_wal_shrinks_back_after_a_long_read() {
        let (s, dir) = on_file(StoreName::Library, "wal");
        let wal = dir.join("s.sqlite-wal");
        let blob = vec![7u8; 4_000];
        s.read_blocking("a long read", |c| {
            c.execute_batch("BEGIN")?;
            count(c);
            for _ in 0..5_000 {
                s.write_blocking(|tx| Ok(tx.execute("INSERT INTO t VALUES (?1)", [&blob])?))?;
            }
            assert!(std::fs::metadata(&wal)?.len() > store::JOURNAL_LIMIT, "the WAL held past its limit by the read");
            c.execute_batch("COMMIT")?;
            Ok(())
        })
        .unwrap();
        for _ in 0..3 {
            s.write_blocking(|tx| Ok(tx.execute("INSERT INTO t VALUES (1)", [])?)).unwrap();
        }
        let len = std::fs::metadata(&wal).unwrap().len();
        assert!(len <= store::JOURNAL_LIMIT, "the WAL kept {len} bytes");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Q-ST1-3: a store on a file cuts its WAL back to 8 MB, whatever its own setup said; in memory there is no WAL to cut.
    #[test]
    fn every_store_on_a_file_keeps_the_limit() {
        let (s, dir) = on_file(StoreName::Sessions, "limit");
        // The writer's own setting: a pragma of its connection.
        let limit: i64 = s.writer_for_tests().query_row("PRAGMA journal_size_limit", [], |r| r.get(0)).unwrap();
        assert_eq!(limit, 8_388_608);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// SE1 (b) (green before SE1 and after): a write that fails halfway leaves nothing written: `write_blocking`'s transaction is
    /// rolled back whole, never committed in part.
    #[test]
    fn a_write_that_fails_halfway_leaves_nothing_written() {
        let w = super::super::open(None).unwrap();
        w.execute_batch("CREATE TABLE t (v BLOB);").unwrap();
        let s = Store::new(StoreName::Catalogue, None, w).unwrap();
        let failed: Result<()> = s.write_blocking(|tx| {
            tx.execute("INSERT INTO t VALUES (1)", [])?;
            anyhow::bail!("halfway")
        });
        assert!(failed.is_err(), "the write said it failed");
        assert_eq!(s.read_blocking("after it", |c| Ok(count(c))).unwrap(), 0, "its first insert was rolled back");
    }

    /// SE1's fault hook: it fails the write statement asked for, and no other. Two INSERTs with the second failed: on the bare
    /// writer the first stands (what SE1's reds find in a write that isn't atomic); in `write_blocking` neither does. Lifted,
    /// writes go on.
    #[test]
    fn the_fault_hook_fails_the_nth_write_and_no_other() {
        let w = super::super::open(None).unwrap();
        w.execute_batch("CREATE TABLE t (v BLOB);").unwrap();
        let s = Store::new(StoreName::Catalogue, None, w).unwrap();
        s.fail_write_at_for_tests(Some(2));
        {
            let w = s.writer_blocking();
            w.execute("INSERT INTO t VALUES (1)", []).unwrap();
            assert!(w.execute("INSERT INTO t VALUES (2)", []).is_err(), "the second write is failed");
            assert_eq!(count(&w), 1, "the first stands: no transaction held it");
        }
        s.fail_write_at_for_tests(Some(2));
        let failed: Result<()> = s.write_blocking(|tx| {
            tx.execute("INSERT INTO t VALUES (3)", [])?;
            tx.execute("INSERT INTO t VALUES (4)", [])?;
            Ok(())
        });
        assert!(failed.is_err(), "the transaction's second write is failed");
        s.fail_write_at_for_tests(None);
        assert_eq!(s.read_blocking("after", |c| Ok(count(c))).unwrap(), 1, "the transaction's first insert went with it");
        s.write_blocking(|tx| Ok(tx.execute("INSERT INTO t VALUES (5)", [])?)).unwrap();
        assert_eq!(s.read_blocking("lifted", |c| Ok(count(c))).unwrap(), 2, "lifted, writes go on");
    }

    /// H3 (red first: no write in turns before it): a job's long write gives the writer back every turn, so a request's write
    /// waits one turn at most (300 ms here against the job's 1.2 s), and the job's parts are all written.
    #[test]
    fn a_requests_write_waits_one_turn_of_a_long_write_at_most() {
        let (s, dir) = on_file(StoreName::Userdata, "turns");
        let began = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut n = 0;
                let mut first = true;
                let turns = s
                    .write_in_turns(&crate::run::job::Job::for_tests(), |tx| {
                        tx.execute("INSERT INTO t VALUES (1)", [])?;
                        if std::mem::take(&mut first) {
                            began.wait();
                        }
                        std::thread::sleep(Duration::from_millis(20));
                        n += 1;
                        Ok(n < 60)
                    })
                    .unwrap();
                assert_eq!(turns.parts, 60);
                assert!(turns.turns >= 6, "a turn every 100 ms: {turns:?}");
            });
            began.wait();
            let t = Instant::now();
            s.write_blocking(|tx| Ok(tx.execute("INSERT INTO t VALUES (2)", [])?)).unwrap();
            assert!(t.elapsed() < Duration::from_millis(300), "the request's write waited {:?}", t.elapsed());
        });
        assert_eq!(s.read_blocking("after", |c| Ok(count(c))).unwrap(), 61, "every part and the request's row");
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// H3: a turn's parts are committed with it; a part that fails leaves the turns before it written, its own turn rolled back.
    #[test]
    fn a_failed_part_keeps_the_turns_before_it() {
        let (s, dir) = on_file(StoreName::Userdata, "turns-failed");
        let mut n = 0;
        let failed = s.write_in_turns(&crate::run::job::Job::for_tests(), |tx| {
            n += 1;
            if n == 8 {
                anyhow::bail!("the eighth part failed");
            }
            tx.execute("INSERT INTO t VALUES (1)", [])?;
            std::thread::sleep(Duration::from_millis(30));
            Ok(true)
        });
        assert!(failed.is_err());
        let kept = s.read_blocking("after", |c| Ok(count(c))).unwrap();
        assert!((1..7).contains(&kept), "the turns before the failed part kept, its own not: {kept}");
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// T7: a store in memory has no readers: the writer reads, and the async calls run. H1: what its writer changed is counted,
    /// and read without it.
    #[tokio::test]
    async fn a_store_in_memory_reads_on_the_writer() {
        let w = super::super::open(None).unwrap();
        w.execute_batch("CREATE TABLE t (v BLOB);").unwrap();
        let s = Arc::new(Store::new(StoreName::Userdata, None, w).unwrap());
        s.write(|tx| Ok(tx.execute("INSERT INTO t VALUES (1)", [])?)).await.unwrap();
        assert_eq!(s.read("a read", |c| Ok(count(c))).await.unwrap(), 1);
        assert_eq!(s.readers_opened(), 0);
        let before = s.changes_made();
        s.write(|tx| Ok(tx.execute("INSERT INTO t VALUES (2)", [])?)).await.unwrap();
        assert_eq!(s.changes_made(), before + 1, "one row changed");
        assert_eq!(s.try_write_blocking(|tx| Ok(tx.execute("INSERT INTO t VALUES (3)", [])?)).unwrap().unwrap(), 1);
        assert_eq!(s.changes_made(), before + 2, "a write if free counts too");
    }

    /// ST1c1: a read kept on the writer (a store in memory) while the same thread asks to write is said at once, never left
    /// waiting on itself (a library build kept one across its catalogue writes, and its tests hung).
    #[test]
    #[should_panic(expected = "by the thread that holds it")]
    fn the_writer_asked_twice_by_one_thread_is_said_not_waited_on() {
        let w = super::super::open(None).unwrap();
        let s = Store::new(StoreName::Catalogue, None, w).unwrap();
        let _read = s.reader_blocking("kept across a write").unwrap();
        let _write = s.writer_blocking();
    }

    /// A store on a file: a reader kept while the same thread writes is no wait at all.
    #[test]
    fn a_reader_kept_while_its_thread_writes_waits_on_nothing() {
        // Its own folder: "kept" is the kept-readers test's, and both ran at once on one file.
        let (s, dir) = on_file(StoreName::Catalogue, "kept-writes");
        let read = s.reader_blocking("kept across a write").unwrap();
        s.write_blocking(|tx| Ok(tx.execute("INSERT INTO t VALUES (1)", [])?)).unwrap();
        assert_eq!(count(&read), 1);
        drop(read);
        let _ = std::fs::remove_dir_all(dir);
    }
}
