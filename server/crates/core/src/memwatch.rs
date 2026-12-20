//! Cratarr's memory, watched (2026-10-24: eighteen restarts in a day at the NAS's 768 MB, each a moment of "cannot
//! reach", and nothing in the log said what had run): four times a second its resident memory is read, and when it
//! jumps the log says by how much and what was running then: the requests not yet answered (the path's first three
//! parts, and for how long) and the analysis' file decode (`app::analysis_pass`). Once a jump; again only after it
//! has come down.
//!
//! The budget (the audit, 2026-10-29; SCENARIOS-AN1 AN1.1): a work starts only while there is room for its own peak under the
//! container's limit (`room_for`): memwatch reads what the container counts (resident memory, and the cgroup's own count less its
//! inactive file pages) and the pure core decides (`cratarr_domain::pace::room`). The analysis pass waits for it; a decode asked for
//! now is not made without it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use cratarr_domain::pace::{FILL_PCT, Let, Memory, RESERVE_MB, Room};
use tokio::time::Instant;

/// A jump this large (MB) over the lowest of the last while is written down.
const JUMP_MB: u64 = 150;
/// How long the lowest is remembered.
const LOW_FOR: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_millis(250);
/// How often a wait for room looks again.
const ROOM_EVERY: Duration = Duration::from_secs(5);
/// Where the container's cgroup is read: v2's unified folder, else v1's memory controller.
const CGROUPS: [&str; 2] = ["/sys/fs/cgroup", "/sys/fs/cgroup/memory"];

static NEXT: AtomicU64 = AtomicU64::new(0);
/// The requests not yet answered, each from its start until its answer starts (AN1.4: what holds the background's next item). The
/// runtime's clock, so a test's paused time ages them.
static REQUESTS: Mutex<Option<HashMap<u64, (String, Instant)>>> = Mutex::new(None);
static JOB: Mutex<Option<(String, Instant)>> = Mutex::new(None);

/// A request being answered, until dropped.
pub struct Request(u64);

pub fn request(path: &str) -> Request {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    REQUESTS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(id, (path.to_string(), Instant::now()));
    Request(id)
}

impl Drop for Request {
    fn drop(&mut self) {
        if let Some(m) = REQUESTS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            m.remove(&self.0);
        }
    }
}

/// The analysis' decode under way, until dropped.
pub struct Job;

pub fn job(what: String) -> Job {
    *JOB.lock().unwrap_or_else(|e| e.into_inner()) = Some((what, Instant::now()));
    Job
}

impl Drop for Job {
    fn drop(&mut self) {
        *JOB.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Resident memory in MB (Linux; none elsewhere).
fn resident_mb() -> Option<u64> {
    status_mb(&std::fs::read_to_string("/proc/self/status").ok()?, "VmRSS:")
}

/// A `/proc/<pid>/status` field's kB (`VmRSS:`, `VmHWM:`), in MB.
fn status_mb(status: &str, field: &str) -> Option<u64> {
    let kb: u64 = status.lines().find(|l| l.starts_with(field))?.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024)
}

/// The process's peak resident memory since it was last reset (the kernel's high-water mark), in MB.
fn peak_mb() -> Option<u64> {
    status_mb(&std::fs::read_to_string("/proc/self/status").ok()?, "VmHWM:")
}

/// The high-water mark brought down to what is resident now (Linux 4.0's `clear_refs` 5), so the next peak is the next step's.
fn reset_peak() {
    let _ = std::fs::write("/proc/self/clear_refs", "5");
}

/// The allocator's way to hand freed memory back to the system, set once by the binary that chose it (S4.0: mimalloc keeps what a
/// build let go until told); none in tests and tools.
static GIVE_BACK: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// The binary's allocator's give-back, set once at the start.
pub fn give_back_with(give_back: fn()) {
    let _ = GIVE_BACK.set(give_back);
}

/// Freed memory handed back to the system where the allocator can be told to (after a large build); nothing otherwise.
pub fn give_back() {
    if let Some(give_back) = GIVE_BACK.get() {
        give_back();
    }
}

/// A long build's memory step by step (SCENARIOS-S4 S4.0, measured by phase, the owner 2026-11-29): at each step what is resident,
/// the peak during it and what the cgroup charges, said as one line at its end. The peak is the process's, the work beside included.
pub struct Steps {
    said: Vec<String>,
    start_mb: Option<u64>,
    top_mb: u64,
}

impl Steps {
    pub fn begin() -> Self {
        reset_peak();
        let start_mb = resident_mb();
        Steps { said: vec![format!("start {}", step_mb(start_mb, None, memory().charged_mb))], start_mb, top_mb: start_mb.unwrap_or(0) }
    }

    /// The step just done, by name.
    pub fn at(&mut self, step: &str) {
        let peak = peak_mb();
        self.top_mb = self.top_mb.max(peak.unwrap_or(0));
        self.said.push(format!("{step} {}", step_mb(resident_mb(), peak, memory().charged_mb)));
        reset_peak();
    }

    /// Every step, in order ("start 412 MB (charged 440), read 530 MB (peak 545, charged 560), ...").
    pub fn line(&self) -> String {
        self.said.join(", ")
    }

    /// How far above its start the work's peak went, in MB: what the next one like it needs room for (none known: 0).
    pub fn grew_mb(&self) -> u64 {
        self.start_mb.map_or(0, |start| self.top_mb.saturating_sub(start))
    }
}

/// One step's numbers as said: resident, then the peak and the charge where known.
fn step_mb(resident: Option<u64>, peak: Option<u64>, charged: Option<u64>) -> String {
    let said = |n: Option<u64>| n.map_or_else(|| "?".to_string(), |n| n.to_string());
    let rest: Vec<String> = [peak.map(|p| format!("peak {p}")), charged.map(|c| format!("charged {c}"))].into_iter().flatten().collect();
    if rest.is_empty() { format!("{} MB", said(resident)) } else { format!("{} MB ({})", said(resident), rest.join(", ")) }
}

/// A cgroup file's number of bytes; none where it is not there, or says no limit (`max`, or v1's huge number).
fn bytes_in(dir: &Path, file: &str) -> Option<u64> {
    std::fs::read_to_string(dir.join(file)).ok()?.trim().parse::<u64>().ok().filter(|b| *b < 1 << 50)
}

/// A cgroup file's number of bytes, in MB.
fn mb_in(dir: &Path, file: &str) -> Option<u64> {
    bytes_in(dir, file).map(|b| b / (1024 * 1024))
}

/// One line's number of `memory.stat` in `dir` (`inactive_file 41943040`).
fn stat_in(dir: &Path, name: &str) -> Option<u64> {
    std::fs::read_to_string(dir.join("memory.stat")).ok()?.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(' ')?.trim().parse().ok())
}

/// The container's memory limit in MB, read from its cgroup folder `dir` (v2's `memory.max`, else v1's `memory.limit_in_bytes`).
fn limit_in(dir: &Path) -> Option<u64> {
    mb_in(dir, "memory.max").or_else(|| mb_in(dir, "memory.limit_in_bytes"))
}

/// What the container's cgroup counts against its limit less its file pages, active and inactive, read from `dir`, in MB: what the
/// kernel cannot take back by itself (speed-12, the owner 2026-12-01, amending AN1.1, which left the active file pages in: in
/// speed-11's 768 MB gate the server's own memory peaked at 638 MB while the file cache put the count at 752, and reads were
/// refused for cache the kernel would have freed).
fn charged_in(dir: &Path) -> Option<u64> {
    let (count, inactive, active) = match bytes_in(dir, "memory.current") {
        Some(current) => (current, stat_in(dir, "inactive_file"), stat_in(dir, "active_file")),
        None => (bytes_in(dir, "memory.usage_in_bytes")?, stat_in(dir, "total_inactive_file"), stat_in(dir, "total_active_file")),
    };
    Some(count.saturating_sub(inactive.unwrap_or(0)).saturating_sub(active.unwrap_or(0)) / (1024 * 1024))
}

/// Where the container's memory sits (speed-12's figures, the owner 2026-12-01: "better instrumentation"), in MB from `memory.stat`:
/// the anonymous memory mapped (`anon`), the part of it in transparent huge pages (`anon_thp`), the anonymous memory on the kernel's
/// lists (`active_anon` + `inactive_anon`: above `anon` by what huge pages partly freed still hold, until the kernel splits them), and
/// the file pages (`file`). None where the cgroup says none of it (v1, or no cgroup).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Split {
    pub anon_mb: u64,
    pub huge_mb: u64,
    pub listed_anon_mb: u64,
    pub file_mb: u64,
}

/// The container's `Split`, read from `dir`.
pub fn split_in(dir: &Path) -> Option<Split> {
    let stat = std::fs::read_to_string(dir.join("memory.stat")).ok()?;
    let get = |name: &str| stat.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(' ')?.trim().parse::<u64>().ok()).map(|b| b >> 20);
    Some(Split {
        anon_mb: get("anon")?,
        huge_mb: get("anon_thp").unwrap_or(0),
        listed_anon_mb: get("active_anon").unwrap_or(0) + get("inactive_anon").unwrap_or(0),
        file_mb: get("file").unwrap_or(0),
    })
}

/// The container's `Split` now (its cgroup's v2 folder).
fn split() -> Option<Split> {
    #[cfg(any(test, feature = "test-utils"))]
    if let Some(dir) = CGROUP.with_borrow(Clone::clone) {
        return split_in(&dir);
    }
    CGROUPS.iter().find_map(|d| split_in(Path::new(d)))
}

/// Whether transparent huge pages are on for this process (`/proc/self/status`'s `THP_enabled`): none where the kernel does not say.
fn thp_enabled() -> Option<bool> {
    std::fs::read_to_string("/proc/self/status").ok()?.lines().find_map(|l| l.strip_prefix("THP_enabled:")).map(|v| v.trim() == "1")
}

/// Memory as the container counts it, its cgroup read from `dir`: this process's resident memory, and the cgroup's own count and limit.
pub fn memory_in(dir: &Path) -> Memory {
    Memory { resident_mb: resident_mb(), charged_mb: charged_in(dir), limit_mb: limit_in(dir) }
}

/// Memory as the container counts it now: its cgroup's v2 folder, else v1's.
pub fn memory() -> Memory {
    #[cfg(any(test, feature = "test-utils"))]
    if let Some(dir) = CGROUP.with_borrow(Clone::clone) {
        return memory_in(&dir);
    }
    CGROUPS.iter().map(|d| memory_in(Path::new(d))).find(|m| m.limit_mb.is_some()).unwrap_or(Memory { resident_mb: resident_mb(), ..Memory::default() })
}

// A test's stand-in cgroup folder: on its own thread, so the tests beside it read the container's own.
#[cfg(any(test, feature = "test-utils"))]
thread_local! {
    static CGROUP: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Tests: memory read from this stand-in cgroup folder on this thread (none: the container's own again).
#[cfg(any(test, feature = "test-utils"))]
pub fn cgroup_for_tests(dir: Option<std::path::PathBuf>) {
    CGROUP.set(dir);
}

// A test's word that there is no room: on its own thread, so the tests beside it decode as ever.
#[cfg(any(test, feature = "test-utils"))]
thread_local! {
    pub static FULL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a work of `need_mb` fits now, waits, or never fits here (AN1.1): the pure core's answer on what memwatch reads.
pub fn room_of(need_mb: u64) -> Room {
    #[cfg(any(test, feature = "test-utils"))]
    if FULL.get() {
        return Room::Wait;
    }
    cratarr_domain::pace::room(&memory(), need_mb, RESERVE_MB, FILL_PCT)
}

/// How long a read waits for room at most (speed-10): past it the read is refused as busy (speed-11), said in the log, as a request
/// never hangs for ever on a floor that does not come down.
pub const READ_ROOM_MOST: Duration = Duration::from_secs(30);

/// The needs of the reads let in and not yet done (speed-11): what they will grow is not in memory yet when the next one looks, so it
/// is counted as taken (speed-10's gate: seven reads let in at once on 438 MB, each finding room, grew it to 768 within 27 s).
static READS_IN_MB: std::sync::Mutex<u64> = std::sync::Mutex::new(0);

/// A read's room, taken (`take_room_for_read`): its need counted with the reads let in until it is dropped. As a work's room, but
/// the reserve that is kept for requests not counted against a request.
#[must_use]
pub struct ReadRoom(u64);

impl Drop for ReadRoom {
    fn drop(&mut self) {
        let mut held = READS_IN_MB.lock().unwrap_or_else(|p| p.into_inner());
        *held = held.saturating_sub(self.0);
    }
}

/// The needs of the reads let in now (the tests').
#[cfg(any(test, feature = "test-utils"))]
pub fn reads_in_mb() -> u64 {
    *READS_IN_MB.lock().unwrap_or_else(|p| p.into_inner())
}

/// Room for a read of `need_mb` beside the reads let in, taken at once when it fits (one look and one count, so two reads never
/// take the same room); none while it does not.
pub fn take_room_for_read(need_mb: u64) -> Option<ReadRoom> {
    let mut held = READS_IN_MB.lock().unwrap_or_else(|p| p.into_inner());
    #[cfg(any(test, feature = "test-utils"))]
    if FULL.get() {
        return None;
    }
    (cratarr_domain::pace::room(&memory(), need_mb, *held, FILL_PCT) == Room::Fits).then(|| {
        *held += need_mb;
        ReadRoom(need_mb)
    })
}

/// Waits until a request's read of `need_mb` fits beside the reads let in, `READ_ROOM_MOST` at most: its room, or none when it found
/// none (the read is then refused as busy, never let go on: speed-10's gate let 22 go on without room, and the container killed it).
pub async fn wait_for_room_of_read(need_mb: u64) -> Option<ReadRoom> {
    let started = tokio::time::Instant::now();
    loop {
        if let Some(room) = take_room_for_read(need_mb) {
            return Some(room);
        }
        if started.elapsed() >= READ_ROOM_MOST {
            let m = memory();
            tracing::warn!(target: "memory", mb = m.resident_mb.unwrap_or(0), charged_mb = m.charged_mb.unwrap_or(0), need_mb, reads_in_mb = *READS_IN_MB.lock().unwrap_or_else(|p| p.into_inner()), "a read refused as busy: no room");
            return None;
        }
        tokio::time::sleep(READ_ROOM_EVERY).await;
    }
}

/// How often a read waiting for room looks again: a request's wait, so shorter than a work's.
const READ_ROOM_EVERY: Duration = Duration::from_millis(250);

/// Whether a work of `need_mb` fits now.
pub fn room_for(need_mb: u64) -> bool {
    room_of(need_mb) == Room::Fits
}

/// A job's place in memory once let in (issue #12): held until its work ends, as past the reserve it holds the one place there.
#[must_use]
pub struct Place(Option<PastReserve>);

impl Place {
    /// Whether it went past the reserve.
    pub fn past_reserve(&self) -> bool {
        self.0.is_some()
    }
}

/// A work whose need alone is above the fill: no wait lets it in (`pace::Let::Never`), said at warn as its wait finds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeverFits;

impl std::fmt::Display for NeverFits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("never fits in this container's memory")
    }
}

impl std::error::Error for NeverFits {}

/// A job's wait for memory, by the one rule for every waiting job (issue #12, `pace::let_in`): begun at its first look and kept
/// across its looks, so past `RESERVE_WAIT_MOST_MS` it may go without the reserve, one job at a time.
pub struct Waiting {
    need_mb: u64,
    began: Instant,
    warned: bool,
}

impl Waiting {
    /// A wait for a work of `need_mb`, begun now.
    pub fn begun(need_mb: u64) -> Self {
        Waiting { need_mb, began: Instant::now(), warned: false }
    }

    /// One look: its place where it goes now, none while it waits, `NeverFits` where it never fits (said once, at warn: the log holds
    /// what a person is told).
    pub fn look(&mut self) -> Result<Option<Place>, NeverFits> {
        let waited = u64::try_from(self.began.elapsed().as_millis()).unwrap_or(u64::MAX);
        let m = memory();
        let past_free = !PAST_RESERVE.load(Ordering::Acquire);
        let answer = if full() { Let::Wait } else { cratarr_domain::pace::let_in(&m, self.need_mb, RESERVE_MB, FILL_PCT, waited, cratarr_domain::pace::RESERVE_WAIT_MOST_MS, past_free) };
        match answer {
            Let::Fits => Ok(Some(Place(None))),
            Let::PastReserve => Ok(take_past_reserve().map(|p| {
                tracing::info!(target: "memory", mb = m.resident_mb.unwrap_or(0), charged_mb = m.charged_mb.unwrap_or(0), need_mb = self.need_mb, waited_s = waited / 1_000, "room without the reserve: the job goes");
                Place(Some(p))
            })),
            Let::Wait => Ok(None),
            Let::Never => {
                if !self.warned {
                    let fill_mb = m.limit_mb.map_or(0, |l| l.saturating_mul(FILL_PCT) / 100);
                    tracing::warn!(target: "memory", need_mb = self.need_mb, fill_mb, "a work never fits in this container's memory: its need alone is above the fill");
                    self.warned = true;
                }
                Err(NeverFits)
            }
        }
    }

    /// Waits until it goes (its place) or is found never to fit; the wait is written down once.
    pub async fn wait(mut self) -> Result<Place, NeverFits> {
        let mut said = false;
        loop {
            if let Some(place) = self.look()? {
                return Ok(place);
            }
            if !said {
                let m = memory();
                tracing::info!(target: "memory", mb = m.resident_mb.unwrap_or(0), charged_mb = m.charged_mb.unwrap_or(0), limit_mb = m.limit_mb.unwrap_or(0), need_mb = self.need_mb, "waiting for room");
                said = true;
            }
            tokio::time::sleep(ROOM_EVERY).await;
        }
    }
}

/// Waits until a work of `need_mb` goes, by the one rule (`Waiting`): its place, held until the work ends.
pub async fn wait_for_room_of(need_mb: u64) -> Result<Place, NeverFits> {
    Waiting::begun(need_mb).wait().await
}

/// A test's word that there is no room, on this thread.
fn full() -> bool {
    #[cfg(any(test, feature = "test-utils"))]
    if FULL.get() {
        return true;
    }
    false
}

/// Whether a job holds the one place past the reserve (issue #12).
static PAST_RESERVE: AtomicBool = AtomicBool::new(false);

/// The one place past the reserve (issue #12, `pace::Let::PastReserve`): held by the job that went past it until its work ends.
#[must_use]
pub struct PastReserve(());

impl Drop for PastReserve {
    fn drop(&mut self) {
        PAST_RESERVE.store(false, Ordering::Release);
    }
}

/// The place past the reserve, taken when no other job holds it (one at a time, whatever the kind); none while one does.
pub fn take_past_reserve() -> Option<PastReserve> {
    PAST_RESERVE.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).ok().map(|_| PastReserve(()))
}

/// How long the oldest request not yet answered has waited (AN1.4), from its start until its answer starts; none: none waits.
pub fn oldest_request() -> Option<Duration> {
    REQUESTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.values().map(|(_, at)| at.elapsed()).max()
}

/// What was running, as one line.
fn running() -> (String, String) {
    let mut requests: Vec<(String, Duration)> = REQUESTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|m| m.values().map(|(p, at)| (p.clone(), at.elapsed())).collect())
        .unwrap_or_default();
    requests.sort_by(|a, b| b.1.cmp(&a.1));
    let requests = requests.iter().map(|(p, d)| format!("{p} {:.1}s", d.as_secs_f64())).collect::<Vec<_>>().join(", ");
    let decode = JOB.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(w, at)| format!("{w} {:.1}s", at.elapsed().as_secs_f64()));
    // The runner's jobs (S0.2): its list takes the runner's own locks, never this file's others.
    let list = JOBS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|f| f()).unwrap_or_default();
    (requests, decode.into_iter().chain(list).collect::<Vec<_>>().join(", "))
}

/// Whether `now` is a jump over `low` not yet written down; and whether it has come down again.
fn jumped(low: u64, now: u64, said: bool) -> (bool, bool) {
    let jump = now >= low + JUMP_MB;
    (jump && !said, now < low + JUMP_MB / 2)
}

/// Watches for as long as Cratarr runs.
pub fn start() {
    if resident_mb().is_none() {
        return;
    }
    std::thread::Builder::new()
        .name("memwatch".into())
        .spawn(|| {
            let mut lows: std::collections::VecDeque<(std::time::Instant, u64)> = Default::default();
            let mut said = false;
            let mut line_at = std::time::Instant::now();
            loop {
                std::thread::sleep(EVERY);
                let Some(now) = resident_mb() else { continue };
                let at = std::time::Instant::now();
                if at.duration_since(line_at) >= LINE_EVERY {
                    say_the_minute(now);
                    line_at = at;
                }
                while lows.front().is_some_and(|(t, _)| at.duration_since(*t) > LOW_FOR) {
                    lows.pop_front();
                }
                let low = lows.iter().map(|(_, m)| *m).min().unwrap_or(now);
                lows.push_back((at, now));
                let (say, down) = jumped(low, now, said);
                if say {
                    let (requests, job) = running();
                    tracing::warn!(target: "memory", mb = now, from_mb = low, requests = %requests, job = %job, "memory jumped");
                    said = true;
                } else if down {
                    said = false;
                }
            }
        })
        .ok();
}

/// The runner's jobs that run now (S0.2): the runner sits above this crate, so the start hands its list in.
type Jobs = Box<dyn Fn() -> Vec<String> + Send + Sync>;
static JOBS: Mutex<Option<Jobs>> = Mutex::new(None);
/// Each kept result's last size in bytes, by name (S0.2).
static KEPT: Mutex<std::collections::BTreeMap<&'static str, u64>> = Mutex::new(std::collections::BTreeMap::new());
/// How often the memory's line is written (S0.2: a slow climb says itself too).
const LINE_EVERY: Duration = Duration::from_secs(60);

/// The runner's jobs that run now, each as "kind 3.2s" (S0.2: the jump names them; the start hands the runner's list in).
pub fn jobs_from(list: impl Fn() -> Vec<String> + Send + Sync + 'static) {
    *JOBS.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(list));
}

/// A kept result's size, its owner's word on each build (S0.2: "crate facts", the Alike); the minute's line says each.
pub fn kept(name: &'static str, bytes: u64) {
    KEPT.lock().unwrap_or_else(|e| e.into_inner()).insert(name, bytes);
}

/// What holds memory with no build to say it (S4.18), each asked at the minute's line: its name and how many bytes it holds now.
type Gauge = (&'static str, fn() -> u64);
static GAUGES: Mutex<Vec<Gauge>> = Mutex::new(Vec::new());

/// A live gauge, said in the minute's line beside what is kept (`kept`); the same name again replaces it.
pub fn gauge(name: &'static str, bytes: fn() -> u64) {
    let mut gauges = GAUGES.lock().unwrap_or_else(|e| e.into_inner());
    gauges.retain(|(n, _)| *n != name);
    gauges.push((name, bytes));
}

/// The process's threads now (`/proc/self/status`'s `Threads:`; 0 where it cannot be read): speed-9's gate's floor climbed after each
/// burst of reads, and each blocking thread holds an allocator heap of its own.
fn threads() -> u64 {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find_map(|l| l.strip_prefix("Threads:").and_then(|n| n.trim().parse().ok()))).unwrap_or(0)
}

/// SQLite's own heap, every connection's caches and in-memory sorts together (its `sqlite3_memory_used`).
fn sqlite_bytes() -> u64 {
    // SAFETY: sqlite3_memory_used reads a counter, takes no pointers and may be called from any thread (SQLite's API).
    u64::try_from(unsafe { rusqlite::ffi::sqlite3_memory_used() }).unwrap_or(0)
}

/// The kept results' sizes, then SQLite's heap and each gauge's, as one line ("alike 12 MB, crate facts 40 MB, sqlite 31 MB").
fn kept_line() -> String {
    let mut parts: Vec<(&str, u64)> = KEPT.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(n, b)| (*n, *b)).collect();
    parts.push(("sqlite", sqlite_bytes()));
    let gauges: Vec<Gauge> = GAUGES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    parts.extend(gauges.into_iter().map(|(n, f)| (n, f())));
    parts.iter().map(|(n, b)| format!("{n} {} MB", b >> 20)).collect::<Vec<_>>().join(", ")
}

/// How many of the oldest requests the minute's line names.
const NAMED: usize = 5;

/// The `n` oldest requests not yet answered, oldest first, as one line ("/api/index 2502s, /api/home/moment 1900s").
fn oldest_named(n: usize) -> String {
    let mut requests: Vec<(String, Duration)> = REQUESTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|m| m.values().map(|(p, at)| (p.clone(), at.elapsed())).collect())
        .unwrap_or_default();
    requests.sort_by(|a, b| b.1.cmp(&a.1));
    requests.iter().take(n).map(|(p, d)| format!("{p} {}s", d.as_secs())).collect::<Vec<_>>().join(", ")
}

/// The minute's line (S0.2): memory as the container counts it, what waits (the oldest named: the speed gate, 2026-11-28, saw four
/// held for 40 minutes at the cap and could not say which), what runs, and what is kept.
fn say_the_minute(now_mb: u64) {
    let m = memory();
    let (requests, oldest) = {
        let r = REQUESTS.lock().unwrap_or_else(|e| e.into_inner());
        let n = r.as_ref().map_or(0, HashMap::len);
        (n, r.as_ref().and_then(|m| m.values().map(|(_, at)| at.elapsed()).max()).map_or(0, |d| d.as_secs()))
    };
    let (_, jobs) = running();
    let waiting = oldest_named(NAMED);
    let s = split().unwrap_or_default();
    let thp = match thp_enabled() {
        Some(true) => "on",
        Some(false) => "off",
        None => "unknown",
    };
    tracing::info!(target: "memory", mb = now_mb, charged_mb = m.charged_mb.unwrap_or(0), limit_mb = m.limit_mb.unwrap_or(0), anon_mb = s.anon_mb, listed_anon_mb = s.listed_anon_mb, huge_mb = s.huge_mb, file_mb = s.file_mb, thp, threads = threads(), requests, oldest_s = oldest, waiting = %waiting, jobs = %jobs, kept = %kept_line(), "memory");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// S0.2: a jump names the runner's jobs that run then, beside the requests.
    #[test]
    fn a_jump_names_the_jobs_that_run() {
        jobs_from(|| vec!["crate:facts 3.0s".into()]);
        let (_, job) = running();
        assert!(job.contains("crate:facts 3.0s"), "the job named: {job:?}");
    }

    /// S4.0 by phase: a status field read in MB; a step said with what is known of it.
    #[test]
    fn a_step_says_its_resident_peak_and_charge() {
        let status = "Name:\tcratarr\nVmHWM:\t  560128 kB\nVmRSS:\t  431104 kB\n";
        assert_eq!(status_mb(status, "VmRSS:"), Some(421));
        assert_eq!(status_mb(status, "VmHWM:"), Some(547));
        assert_eq!(status_mb(status, "VmSwap:"), None);
        assert_eq!(step_mb(Some(421), Some(547), Some(600)), "421 MB (peak 547, charged 600)");
        assert_eq!(step_mb(Some(421), None, None), "421 MB");
        assert_eq!(step_mb(None, None, Some(600)), "? MB (charged 600)");
    }

    /// The room the next build like it waits for: its peak above its start; with no start known, none.
    #[test]
    fn a_work_grew_by_its_peak_above_its_start() {
        assert_eq!(Steps { said: vec![], start_mb: Some(400), top_mb: 650 }.grew_mb(), 250);
        assert_eq!(Steps { said: vec![], start_mb: Some(400), top_mb: 380 }.grew_mb(), 0);
        assert_eq!(Steps { said: vec![], start_mb: None, top_mb: 650 }.grew_mb(), 0);
    }

    /// S0.2: the minute's line says each kept result's last size.
    #[test]
    fn the_minute_line_says_each_kept_size() {
        kept("test facts", 42 << 20);
        kept("test facts", 40 << 20);
        kept("test alike", 12 << 20);
        let line = kept_line();
        assert!(line.contains("test alike 12 MB") && line.contains("test facts 40 MB") && !line.contains("42 MB"), "{line:?}");
    }

    /// S4.18 (red first): the minute's line says SQLite's own heap and each live gauge as it is now, a gauge named again replaced.
    #[test]
    fn the_minute_line_says_sqlite_and_each_gauge() {
        gauge("test replay", || 9 << 20);
        gauge("test replay", || 7 << 20);
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE t (x); WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 20000) INSERT INTO t SELECT randomblob(100) FROM n;").unwrap();
        let line = kept_line();
        assert!(line.contains("test replay 7 MB") && !line.contains("test replay 9 MB"), "{line:?}");
        assert!(sqlite_bytes() > 1 << 20, "SQLite holds what it was given: {} B", sqlite_bytes());
        assert!(line.contains("sqlite "), "{line:?}");
    }

    #[test]
    fn a_jump_is_said_once_and_again_after_it_came_down() {
        assert_eq!(jumped(200, 300, false), (false, false));
        assert_eq!(jumped(200, 400, false), (true, false));
        assert_eq!(jumped(200, 600, true), (false, false), "still up: said already");
        assert_eq!(jumped(200, 250, true), (false, true), "down again");
    }

    /// AN1.1: the room reads the container's own count, from stand-in cgroup folders: v2's `memory.current` less `inactive_file`, v1's
    /// `memory.usage_in_bytes` less `total_inactive_file`, and no limit where `memory.max` says `max`. On what it read, the rule waits
    /// where the pass's file pages are charged (M3's shape), where resident memory alone would have said yes. (`a_decode_fits_under_the
    /// _limit_or_waits`, the flat 250 MB's, became the pure core's rows M1, M5 and M6: `domain/tests/pace.rs`.)
    #[test]
    fn the_room_reads_the_containers_own_count() {
        let d = std::env::temp_dir().join(format!("cratarr-cgroups-{}", std::process::id()));
        let (v2, cache, v1, none) = (d.join("v2"), d.join("cache"), d.join("v1"), d.join("none"));
        for f in [&v2, &cache, &v1, &none] {
            std::fs::create_dir_all(f).unwrap();
        }
        let bytes = |mb: u64| (mb * 1024 * 1024).to_string();
        let put = |dir: &Path, file: &str, text: String| std::fs::write(dir.join(file), text).unwrap();
        put(&v2, "memory.max", format!("{}\n", bytes(768)));
        put(&v2, "memory.current", format!("{}\n", bytes(690)));
        put(&v2, "memory.stat", format!("anon {}\nfile {}\nactive_file {}\ninactive_file {}\nslab 4096\n", bytes(600), bytes(90), bytes(50), bytes(40)));
        // speed-12: the same count, but most of it the file cache the kernel takes back by itself.
        put(&cache, "memory.max", format!("{}\n", bytes(768)));
        put(&cache, "memory.current", format!("{}\n", bytes(690)));
        put(&cache, "memory.stat", format!("anon {}\nanon_thp {}\ninactive_anon {}\nfile {}\nactive_file {}\ninactive_file {}\n", bytes(250), bytes(100), bytes(300), bytes(390), bytes(350), bytes(40)));
        put(&v1, "memory.limit_in_bytes", format!("{}\n", bytes(768)));
        put(&v1, "memory.usage_in_bytes", format!("{}\n", bytes(330)));
        put(&v1, "memory.stat", format!("cache {}\nrss {}\ninactive_file {}\ntotal_inactive_file {}\n", bytes(60), bytes(270), bytes(5), bytes(30)));
        put(&none, "memory.max", "max\n".into());
        put(&none, "memory.current", format!("{}\n", bytes(900)));
        put(&none, "memory.stat", "inactive_file 0\n".into());

        let m = memory_in(&v2);
        assert_eq!((m.limit_mb, m.charged_mb), (Some(768), Some(600)), "v2: memory.current less its file pages, active and inactive");
        let c = memory_in(&cache);
        assert_eq!(c.charged_mb, Some(300), "the file cache is not counted (speed-12): 690 less 350 active and 40 inactive");
        let m1 = memory_in(&v1);
        assert_eq!((m1.limit_mb, m1.charged_mb), (Some(768), Some(300)), "v1: memory.usage_in_bytes less total_inactive_file");
        assert_eq!(memory_in(&none).limit_mb, None, "memory.max says max: no limit");
        assert_eq!(cratarr_domain::pace::room(&m, 60, RESERVE_MB, FILL_PCT), Room::Wait, "600 charged: an analysis waits (resident alone said yes)");
        assert_eq!(cratarr_domain::pace::room(&c, 60, RESERVE_MB, FILL_PCT), Room::Fits, "the cache at 690: it fits");
        assert_eq!(cratarr_domain::pace::room(&m1, 60, RESERVE_MB, FILL_PCT), Room::Fits, "300 charged: it fits");
        // speed-12's figures: what is mapped, in huge pages, on the lists (the part freed huge pages still hold), and the files.
        assert_eq!(split_in(&cache), Some(Split { anon_mb: 250, huge_mb: 100, listed_anon_mb: 300, file_mb: 390 }));
        assert_eq!(split_in(&v1), None, "v1 says none of it");
        std::fs::remove_dir_all(&d).ok();
    }

    /// The minute's line names the oldest requests waiting, oldest first, and no more than it is asked for.
    #[tokio::test(start_paused = true)]
    async fn the_minute_line_names_the_oldest_waiting() {
        let first = request("/api/test/oldest-a");
        tokio::time::advance(Duration::from_secs(90)).await;
        let second = request("/api/test/oldest-b");
        tokio::time::advance(Duration::from_secs(30)).await;
        let line = oldest_named(usize::MAX);
        let (a, b) = (line.find("/api/test/oldest-a 120s"), line.find("/api/test/oldest-b 30s"));
        assert!(a.is_some() && b.is_some() && a < b, "oldest first: {line:?}");
        assert_eq!(oldest_named(0), "");
        drop((first, second));
        assert!(!oldest_named(usize::MAX).contains("/api/test/oldest-"));
    }

    /// Issue #12: one job at a time past the reserve, whatever its kind: the place is held until the job that took it lets it go
    /// (its work ended), memory freed or not meanwhile; then the next may take it. Red first.
    #[test]
    fn one_job_at_a_time_goes_past_the_reserve() {
        let first = take_past_reserve();
        assert!(first.is_some(), "none holds it: the first takes it");
        assert!(take_past_reserve().is_none(), "held: a second waits, however much memory freed");
        drop(first);
        let next = take_past_reserve();
        assert!(next.is_some(), "its work ended: the next takes it");
    }

    #[test]
    fn what_runs_is_named_until_it_ends() {
        let r = request("/api/test/memwatch");
        let j = job("visuals: a.flac".into());
        let (requests, job) = running();
        assert!(requests.contains("/api/test/memwatch"));
        assert!(job.starts_with("visuals: a.flac"));
        drop((r, j));
        assert!(!running().0.contains("/api/test/memwatch"));
    }
}
