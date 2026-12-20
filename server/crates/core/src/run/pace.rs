//! The one pace of background reads of the music volume (SCENARIOS-AN1 AN1.3, AN1.4, AN1.8; Q-AN1-7, the answer: "one
//! pace, one byte budget, shared"). The library's tag reads, the analysis pass, Soulseek's checks and the intake's each take their next
//! item's turn here: one item at a time, whoever reads, started only when the pure core says so (`cratarr_domain::pace::next`) on the
//! last item's bytes and time and the machine's state now (a request waiting, the item's room). The gate sleeps for what the rule says
//! and no more, and says why it holds an item back, so Activity shows it. A person's own request (Play, an analysis asked for) never
//! comes here.
//!
//! The process has one gate, `BACKGROUND`; a test makes its own (`Gate::new`), on its own clock.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use cratarr_domain::pace::{Go, Last, Machine, Pace, Why};
use tokio::time::Instant;

/// What the gate says while it holds an item back: why, and until when (epoch s) where the rule gives a time (its pace).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Held {
    pub why: Why,
    pub until: Option<i64>,
}

/// An item whose work never fits in this container (`pace::Let::Never`): nothing waits for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Never;

/// Who takes turns here with no job of its own to show it (the library's tag reads), as Activity shows it: its kind and what it does,
/// and what holds it now (none: it reads).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub kind: &'static str,
    pub what: &'static str,
    pub held: Option<Held>,
}

/// Who hears a seen row as it changes (SCENARIOS-AN1 AN1.8, AN1b: told on the live channel as other Activity rows are): its id, its row
/// now, and whether it is gone.
pub type Told = fn(u64, &Seen, bool);

/// The pace's gate.
pub struct Gate {
    pace: Mutex<Pace>,
    one: tokio::sync::Semaphore,
    /// The last item: its bytes, its time, and when it ended.
    last: Mutex<Option<(u64, Duration, Instant)>>,
    seen: Mutex<Vec<(u64, Seen)>>,
    ids: AtomicU64,
    /// Who hears its seen rows change (the runner's live channel); none: nobody listens.
    told: std::sync::OnceLock<Told>,
    /// Tests: each item's start, on the runtime's clock, and each ended item's bytes.
    #[cfg(any(test, feature = "test-utils"))]
    starts: Mutex<Vec<Instant>>,
    #[cfg(any(test, feature = "test-utils"))]
    bytes: Mutex<Vec<u64>>,
}

/// The process's one gate, at the owner's pace.
#[cfg(not(any(test, feature = "test-utils")))]
pub static BACKGROUND: Gate = Gate::new(cratarr_domain::pace::BACKGROUND);

/// Tests: the process's one gate keeps one item at a time and its holds, with a pace of no length (no byte budget, no rest, no gap), so
/// the tests of what reads in the background (Soulseek's checks, the intake's) run as before; the tests of the pace make gates of
/// their own, at the owner's. No length at all: the last item's end is an instant of whichever test's runtime ended it, and a pause
/// read on another test's paused clock never ends (AN1b: a budget of `u64::MAX / 1_000` still gave a millisecond's pause to any
/// item that read, and Soulseek's TN.5 waited 26,000 of them behind the intake's checks).
#[cfg(any(test, feature = "test-utils"))]
pub static BACKGROUND: Gate = Gate::new(Pace { budget: 0, rest: 0, gap_ms: 0, ..cratarr_domain::pace::BACKGROUND });

tokio::task_local! {
    /// The bytes read for the item a task's work is part of (`Item::counting`).
    static COUNTED: std::sync::Arc<AtomicU64>;
}

/// `bytes` read, as a reader counted them (`analysis::reads::counted`), for the background item the running task's work is part of;
/// nothing where it is part of none (a person's own request).
pub fn read(bytes: u64) {
    let _ = COUNTED.try_with(|c| c.fetch_add(bytes, Ordering::Relaxed));
}

/// A background item under way, holding the one turn: the bytes it read told as it goes (`read`), its end noted as it is dropped.
pub struct Item {
    gate: &'static Gate,
    _turn: tokio::sync::SemaphorePermit<'static>,
    /// Its place in memory, held until it ends (issue #12: past the reserve, the one place there).
    _place: Option<crate::memwatch::Place>,
    started: Instant,
    bytes: u64,
    seen: Option<u64>,
}

impl Item {
    /// It read `bytes` more, as its reader counted them.
    pub fn read(&mut self, bytes: u64) {
        self.bytes += bytes;
    }

    /// `work` as part of this item: what it reads (told with `pace::read`, wherever its blocking part counts it) is this item's.
    pub async fn counting<F: std::future::Future>(&mut self, work: F) -> F::Output {
        let counted = std::sync::Arc::new(AtomicU64::new(0));
        let out = COUNTED.scope(counted.clone(), work).await;
        self.bytes += counted.load(Ordering::Relaxed);
        out
    }
}

impl Drop for Item {
    fn drop(&mut self) {
        *self.gate.last.lock().unwrap_or_else(|e| e.into_inner()) = Some((self.bytes, self.started.elapsed(), Instant::now()));
        #[cfg(any(test, feature = "test-utils"))]
        self.gate.bytes.lock().unwrap_or_else(|e| e.into_inner()).push(self.bytes);
        if let Some(id) = self.seen {
            self.gate.unseen(id);
        }
    }
}

/// Now, as epoch seconds.
fn epoch() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl Gate {
    pub const fn new(pace: Pace) -> Gate {
        Gate {
            pace: Mutex::new(pace),
            one: tokio::sync::Semaphore::const_new(1),
            last: Mutex::new(None),
            seen: Mutex::new(Vec::new()),
            ids: AtomicU64::new(0),
            told: std::sync::OnceLock::new(),
            #[cfg(any(test, feature = "test-utils"))]
            starts: Mutex::new(Vec::new()),
            #[cfg(any(test, feature = "test-utils"))]
            bytes: Mutex::new(Vec::new()),
        }
    }

    /// Tests: a gate of the test's own, living as long as the tests.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn leaked(pace: Pace) -> &'static Gate {
        Box::leak(Box::new(Gate::new(pace)))
    }

    /// Tests: each ended item's bytes, as its reader counted them.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn bytes(&self) -> Vec<u64> {
        self.bytes.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Tests: the first item's start, on the runtime's clock.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn first_start(&self) -> Option<Instant> {
        self.starts.lock().unwrap_or_else(|e| e.into_inner()).first().copied()
    }

    /// Tests: each item's start so far, from the first (ms on the runtime's clock).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn starts(&self) -> Vec<u64> {
        let s = self.starts.lock().unwrap_or_else(|e| e.into_inner());
        s.iter().map(|t| t.duration_since(s[0]).as_millis() as u64).collect()
    }

    /// Its pace now.
    pub fn pace(&self) -> Pace {
        *self.pace.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn seen(&self) -> std::sync::MutexGuard<'_, Vec<(u64, Seen)>> {
        self.seen.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Those taking turns with no job of their own, as Activity shows them, each by its id.
    pub fn rows(&self) -> Vec<(u64, Seen)> {
        self.seen().clone()
    }

    /// `told` hears each seen row as it changes, from now on (the runner's live channel, once).
    pub fn tell_with(&self, told: Told) {
        let _ = self.told.set(told);
    }

    /// The seen row `id` told as it is now, or as gone (`was`: its row as it was), to whoever listens.
    fn tell(&self, id: u64, was: Option<&Seen>) {
        let Some(told) = self.told.get() else { return };
        match was {
            Some(s) => told(id, s, true),
            None => {
                let now = self.seen().iter().find(|(i, _)| *i == id).map(|(_, s)| s.clone());
                if let Some(s) = now {
                    told(id, &s, false);
                }
            }
        }
    }

    /// The seen row `id` gone: taken from the rows, and told so.
    fn unseen(&self, id: u64) {
        let was = {
            let mut seen = self.seen();
            let was = seen.iter().find(|(i, _)| *i == id).map(|(_, s)| s.clone());
            seen.retain(|(i, _)| *i != id);
            was
        };
        if let Some(s) = was {
            self.tell(id, Some(&s));
        }
    }

    /// The machine now for an item whose wait for memory is `waiting` (none: it decodes nothing, so it always has room), by the one
    /// rule for every waiting job (issue #12), with its place where it has one.
    fn machine(&self, waiting: Option<&mut crate::memwatch::Waiting>) -> Result<(Machine, Option<crate::memwatch::Place>), Never> {
        let (room, place) = match waiting.map(crate::memwatch::Waiting::look) {
            None => (true, None),
            Some(Ok(place)) => (place.is_some(), place),
            Some(Err(crate::memwatch::NeverFits)) => return Err(Never),
        };
        Ok((Machine { waiting_ms: crate::memwatch::oldest_request().map(|d| d.as_millis() as u64), room }, place))
    }

    /// The next item's start now, by the rule.
    fn go(&self, waiting: Option<&mut crate::memwatch::Waiting>) -> Result<(Go, Option<crate::memwatch::Place>), Never> {
        let (machine, place) = self.machine(waiting)?;
        let last = *self.last.lock().unwrap_or_else(|e| e.into_inner());
        let (last, now_ms) = match last {
            Some((bytes, took, ended)) => (Some(Last { bytes, took_ms: took.as_millis() as u64, ended_ms: 0 }), ended.elapsed().as_millis() as u64),
            None => (None, 0),
        };
        Ok((cratarr_domain::pace::next(&self.pace(), last.as_ref(), now_ms, &machine), place))
    }

    /// Waits until the pace lets the next background item start, and takes its turn: one item at a time, whoever reads. `held` hears
    /// what holds it each time that changes (none: it goes on). The work's room is looked at with `need_mb` (none: it decodes
    /// nothing). `Err(Never)`: its work never fits in this container, and nothing waits for it.
    pub async fn turn(&'static self, need_mb: Option<u64>, held: &(dyn Fn(Option<Held>) + Sync)) -> Result<Item, Never> {
        self.taken(need_mb, held, None).await
    }

    /// `turn`, seen in Activity as `kind`'s `what` while it waits and while it reads (no job of its own shows it).
    pub async fn turn_seen(&'static self, kind: &'static str, what: &'static str, need_mb: Option<u64>) -> Result<Item, Never> {
        let id = self.ids.fetch_add(1, Ordering::Relaxed) + 1;
        self.seen().push((id, Seen { kind, what, held: None }));
        let tell = move |h: Option<Held>| {
            if let Some(s) = self.seen().iter_mut().find(|(i, _)| *i == id) {
                s.1.held = h;
            }
            self.tell(id, None);
        };
        let item = self.taken(need_mb, &tell, Some(id)).await;
        if item.is_err() {
            self.unseen(id);
        }
        item
    }

    async fn taken(&'static self, need_mb: Option<u64>, held: &(dyn Fn(Option<Held>) + Sync), seen: Option<u64>) -> Result<Item, Never> {
        let mut said: Option<Held> = None;
        // Its wait for memory begun with its first look, kept across them (issue #12: past its most it may go without the reserve).
        let mut waiting = need_mb.map(crate::memwatch::Waiting::begun);
        loop {
            let turn = self.one.acquire().await.expect("the gate is never closed");
            match self.go(waiting.as_mut())? {
                (Go::Now, place) => {
                    if said.is_some() {
                        held(None);
                    } else if let Some(id) = seen {
                        // Seen, reading at once: told as it reads.
                        self.tell(id, None);
                    }
                    #[cfg(any(test, feature = "test-utils"))]
                    self.starts.lock().unwrap_or_else(|e| e.into_inner()).push(Instant::now());
                    return Ok(Item { gate: self, _turn: turn, _place: place, started: Instant::now(), bytes: 0, seen });
                }
                (Go::After { ms, why }, _) => {
                    drop(turn);
                    let until = (why == Why::Pace).then(|| epoch() + ms.div_ceil(1_000) as i64);
                    let h = Held { why, until };
                    if said != Some(h) {
                        held(Some(h));
                        said = Some(h);
                    }
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                }
            }
        }
    }
}

/// Runs `f` on a thread of its own at nice 19 (AN1.4), lowered by the thread itself with no privilege: never on the blocking pool, as a
/// niced pooled thread could not be raised again without `CAP_SYS_NICE`, and the pool's next task may be a request's. Its result; an
/// error where the thread could not be started or ended without one (a panic).
pub async fn own_thread<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> anyhow::Result<R> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    #[cfg(any(test, feature = "test-utils"))]
    let scope = super::scope::current();
    std::thread::Builder::new().name("background read".into()).spawn(move || {
        lower();
        #[cfg(any(test, feature = "test-utils"))]
        let r = match scope {
            Some(s) => super::scope::within_blocking(s, f),
            None => f(),
        };
        #[cfg(not(any(test, feature = "test-utils")))]
        let r = f();
        let _ = tx.send(r);
    })?;
    rx.await.map_err(|_| anyhow::anyhow!("the background read's thread ended without its result"))
}

/// This thread at nice 19 (Linux; elsewhere as it is).
fn lower() {
    #[cfg(target_os = "linux")]
    // SAFETY: `setpriority` on this thread's own id, a value it may always lower itself to.
    unsafe {
        let tid = libc::syscall(libc::SYS_gettid) as libc::id_t;
        libc::setpriority(libc::PRIO_PROCESS, tid, 19);
    }
}
