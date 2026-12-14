//! The runner's jobs (RN items 1, 2 and 6): the long work a person starts (what `app/tasks.rs` was: an import reading 400 pages of
//! Last.fm starts at once, runs on its own, and its account's pages follow it on the live channel, `task`, or by asking, `GET
//! /api/tasks`), and the work Cratarr does on its own (the analysis pass, Soulseek's checks, the sources' reading), in one list.
//!
//! - **A job says where it is** as a step: what it does ("Reading scrobbles"), how many done and of how many where that is known;
//!   what it waits for and until when (`Wait`) while it waits.
//! - **One of a kind runs at a time for an account** ("It is running already."); identical jobs (a kind and a key) are one, and
//!   the second asker follows the first.
//! - **Rows** in the journal's file (`jobs`): each job's kind, key, whose, state, start and end, error and result, written as it
//!   begins and as it ends; its steps stay in memory (R7). A finished job is kept an hour after it ended (R10), across a restart
//!   too, then pruned; the journal's own entries keep their own prune.
//! - **A restart** (`attach`) cuts off what ran: a kind that keeps checkpoints (`kinds::Kind::resumes`) goes on as a new job from
//!   its own (its row ends cancelled, nothing to say); the others end failed, "It stopped before it was done.", and their account's
//!   pages say so.
//! - **Activity** (`rows`, administrators' only): every job that runs or waits, from the runner alone: its own and those other
//!   parts keep on their rows (`provide`: the saved queues), each patch told on the live channel (`activity`), a step at most four
//!   times a second.

use cratarr_domain::ids::AccountId;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use cratarr_domain::waits::{Held, Shows};
use cratarr_store::intake::JobRow;
use cratarr_store::journal::Journal;
use serde::Serialize;
use tokio::sync::broadcast;

use crate::state::State;

/// A finished job is kept this long for the pages that come back to it (R10).
pub const KEPT_SECS: i64 = 3600;
/// A step told at most this often (a page of 200 scrobbles a second is plenty to follow).
const EVERY: Duration = Duration::from_millis(250);
/// A job a stop cut off, as its account's pages are told.
pub const CUT_OFF: &str = "It stopped before it was done.";
/// One of a kind already running for the account.
pub const RUNNING_ALREADY: &str = "It is running already.";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct Step {
    /// What it does now, as the page shows it ("Reading scrobbles").
    pub name: String,
    pub done: u64,
    pub total: Option<u64>,
}

/// A person's job as their pages read it (the `task` event, `GET /api/tasks`): tasks.rs' shape, unchanged.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct Task {
    pub id: u64,
    /// Which work: `import:lastfm`, `import:listenbrainz`, `import:file`, `covers:<album>`, ...
    pub kind: String,
    #[serde(skip)]
    pub account: String,
    pub preview: bool,
    pub started: i64,
    pub finished: Option<i64>,
    #[cfg_attr(any(test, feature = "test-utils"), ts(inline))]
    pub step: Option<Step>,
    pub error: Option<String>,
    /// What it brought, once finished without an error (the work's own answer); while it runs, what it has found so far where
    /// the work says (a covers look's, 0.9.6).
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "unknown"))]
    pub result: Option<serde_json::Value>,
    /// A Cratarr-owned job's followers (N8, SCENARIOS-LOOKUPS R-M1): each account that started or joined it by an open; its
    /// patches reach their pages alone.
    #[serde(skip)]
    pub followers: Vec<String>,
}

impl Task {
    /// Whether `account`'s pages are told of it (the live channel's `task`, `GET /api/tasks`): its own job, or a Cratarr-owned one
    /// it follows (N8).
    pub fn told_to(&self, account: &str) -> bool {
        !account.is_empty() && (self.account == account || self.followers.iter().any(|f| f == account))
    }
}

/// What a job waits for (its turn to decode, memory, a source's pause, the background switch), and until when where it is known.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "JobWait"))]
pub struct Wait {
    pub what: String,
    pub until: Option<i64>,
    /// The service whose turn holds it (RN2.4: "Paused for MusicBrainz until …"), by its label, where that is what it waits for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub source: Option<String>,
}

/// A job as Health › Activity shows it: its words, what it does now, how far, and whose. Its TypeScript is the page's
/// `ActivityJob` (SCENARIOS-S3 T1: the runner's own row, never one shaped after the page).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "ActivityJob"))]
pub struct Row {
    /// `job:<id>`, or the part's own (`intake:ti-5`).
    pub id: String,
    pub kind: String,
    pub state: State,
    /// What it does now ("Band waves", "Checking Glass Harbour – Tide Tables", "Reading scrobbles").
    pub what: String,
    /// What it does it to, and why (the file, "catching up").
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub done: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub of: Option<u64>,
    /// What it counts, where it counts something other than steps ("files").
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub waits: Option<Wait>,
    /// Scheduled or retrying: when.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub at: Option<i64>,
    /// A poll between its rounds (SCENARIOS-RN2 RN2.3): when it last looked.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub last: Option<i64>,
    /// Its tries so far, where its kind counts them.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub tries: Option<u32>,
    /// Whose: an account; none for Cratarr's own (decision 0051: the journal says who).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub whose: Option<String>,
    pub started: i64,
    /// Ended: it leaves the list (its patch says so once).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub finished: Option<i64>,
}

impl Row {
    /// Its words, through the one table (`words`): what it does, what to, then how far or what it waits for. `when` says a time
    /// as the page does.
    pub fn words(&self, when: &dyn Fn(i64) -> String) -> String {
        use crate::words::{number, say};
        let mut parts = vec![self.what.clone()];
        parts.extend(self.detail.clone());
        let far = match (self.done, self.of) {
            (Some(done), Some(of)) => {
                let (d, o) = (number(done), number(of));
                say(if self.unit.as_deref() == Some("files") { "files" } else { "count" }, &[("done", &d), ("of", &o)])
            }
            _ => None,
        };
        parts.extend(far);
        if let Some(w) = &self.waits {
            // A source's pause says only until when ("Paused until 14:05"); a hold of its own says its words first, and a hold of its own
            // with a time as one ("Waits for its pace until 14:05", SCENARIOS-AN1 AN1.6).
            match (w.what.is_empty(), w.until, &w.source) {
                (false, Some(u), None) => parts.extend(say("waits_until", &[("what", &w.what), ("until", &when(u))])),
                _ => {
                    if !w.what.is_empty() {
                        parts.push(w.what.clone());
                    }
                    parts.extend(w.until.and_then(|u| match &w.source {
                        Some(source) => say("paused_for", &[("source", source), ("until", &when(u))]),
                        None => say("paused_until", &[("until", &when(u))]),
                    }));
                }
            }
        }
        // What waits for a time (SCENARIOS-RN2 RN2.3): scheduled and waiting for nothing else, when it is due ("Due at 14:05"); a poll
        // between its rounds, when it last looked.
        if self.state == State::Scheduled && self.waits.is_none() {
            parts.extend(self.at.and_then(|at| say("due_at", &[("at", &when(at))])));
        }
        parts.extend(self.last.and_then(|at| say("last_looked", &[("at", &when(at))])));
        parts.join(" · ")
    }
}

/// A part that keeps its work on rows of its own (the saved queues): its jobs as Activity shows them, read when asked.
pub type Provider = Arc<dyn Fn() -> Vec<Row> + Send + Sync>;

struct Kept {
    task: Task,
    key: Option<String>,
    /// Cratarr's own: no account's pages, and none of their rules.
    own: bool,
    state: State,
    detail: Option<String>,
    unit: Option<String>,
    waits: Option<Wait>,
    /// Ended (epoch s).
    ended: Option<i64>,
    told: Instant,
    /// Asked to stop (`Runner::stop`): the work that looks at it stops before its next step.
    stop: Arc<AtomicBool>,
    /// Who began it, as the log names them (SCENARIOS-LOG LOG.3): an account, "key <name>", "schedule", or "Cratarr".
    by: String,
    /// Its error is a refusal (what was asked cannot be done as asked), not a failure: logged at INFO.
    refused: bool,
    /// A schedule's round (RN2.3): Activity shows it as its schedule's one row (`schedule:<kind>`), never a new row each round.
    round: bool,
}

/// Who began a job by its schedule, as the log names it.
const SCHEDULE: &str = "schedule";
/// Who began a job of Cratarr's own outside any request.
const CRATARR: &str = "Cratarr";

/// Whether a job's error is a refusal, its words a 4xx's: an address Cratarr does not fetch from (`reach::address::Refused`, but
/// for an address that did not answer), or a refusal of the app's (`ToggleError`, but an upstream failure). Anything else failed.
fn refusal(e: &anyhow::Error) -> bool {
    use cratarr_store::app::error::ToggleError;
    use cratarr_store::app::reach::address::Refused;
    e.chain().any(|c| {
        c.downcast_ref::<Refused>().is_some_and(|r| !matches!(r, Refused::Answered(_) | Refused::Slow | Refused::Unreached))
            || c.downcast_ref::<ToggleError>().is_some_and(|t| !matches!(t, ToggleError::Upstream(_)))
    })
}

/// A task ended with an error its account's pages show: its one line, the runner's (SCENARIOS-LOG LOG.3), with its kind, who began
/// it and its exact words (any address's query cut); a refusal at INFO, a failure at WARN. A job's own lines stay beside it.
fn ended_in_error(id: u64, kind: &str, by: &str, words: &str, refused: bool) {
    let reason = cratarr_core::diagnostics::no_query(words);
    let reason = reason.as_str();
    if refused {
        tracing::info!(target: "server", job = id, kind, by, reason, "job ended in error");
    } else {
        tracing::warn!(target: "server", job = id, kind, by, reason, "job ended in error");
    }
}

impl Kept {
    fn row(&self) -> Row {
        let step = self.task.step.as_ref();
        Row {
            id: if self.round { schedule_row_id(&self.task.kind) } else { format!("job:{}", self.task.id) },
            kind: self.task.kind.clone(),
            state: self.state,
            what: step.map_or_else(|| crate::kinds::named(&self.task.kind), |s| s.name.clone()),
            detail: self.detail.clone(),
            done: step.filter(|s| s.total.is_some()).map(|s| s.done),
            of: step.and_then(|s| s.total),
            unit: self.unit.clone(),
            waits: self.waits.clone(),
            at: None,
            last: None,
            tries: None,
            whose: (!self.own).then(|| self.task.account.clone()),
            started: self.task.started,
            finished: self.task.finished,
        }
    }

    fn job_row(&self) -> JobRow {
        JobRow {
            id: self.task.id as i64,
            kind: self.task.kind.clone(),
            key: self.key.clone(),
            account: (!self.own).then(|| self.task.account.clone()).map(AccountId::from_raw) /* I2: runner next */,
            preview: self.task.preview,
            state: self.state.as_str().into(),
            started: self.task.started,
            finished: self.task.finished,
            error: self.task.error.clone(),
            result: self.task.result.as_ref().map(serde_json::Value::to_string),
        }
    }
}

pub struct Runner {
    list: Mutex<Vec<Kept>>,
    tell: broadcast::Sender<Task>,
    activity: broadcast::Sender<Row>,
    next: AtomicU64,
    journal: Mutex<Option<Arc<Journal>>>,
    providers: Mutex<Vec<(&'static str, Provider)>>,
    /// Each schedule, with what holds it, whether its loop still lives (a test's runtime ended takes it) and what its loop last said.
    schedules: Mutex<Vec<Scheduled>>,
}

/// A schedule as the runner holds it (LK.S1; SCENARIOS-RN2 RN2.3).
struct Scheduled {
    shape: Schedule,
    /// What holds it besides background reading's pause (`When::paused`).
    paused: fn() -> bool,
    /// Background reading's pause holds it too (`When::background`).
    background: bool,
    polls: bool,
    alive: Arc<AtomicBool>,
    said: Arc<Mutex<Said>>,
}

/// What a schedule's loop last said (RN2.3): its next round, what its due set held when last asked, when it last looked, and what
/// Activity's pages were last told of it.
#[derive(Debug, Default)]
struct Said {
    /// Its next round (epoch s), the instant its loop sleeps until.
    next: i64,
    holds: Option<bool>,
    last: Option<i64>,
    told: Option<Shows>,
}

impl Scheduled {
    fn live(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// What holds it now.
    fn held(&self) -> Held {
        held_now(self.paused, self.background)
    }

    /// It as the pure core reads it, its round running or not.
    fn view(&self, running: bool, said: &Said) -> cratarr_domain::waits::Schedule {
        cratarr_domain::waits::Schedule { running, polls: self.polls, held: self.held(), holds: said.holds, next: said.next, last: said.last }
    }
}

/// What holds a schedule now: `paused`, and background reading's pause where it is one of its holds.
fn held_now(paused: fn() -> bool, background: bool) -> Held {
    cratarr_domain::waits::held(paused(), background && cratarr_store::app::switches::background_paused())
}

/// A schedule's one row in Activity, its round's while one runs and what waits between them (RN2.3).
fn schedule_row_id(kind: &str) -> String {
    format!("schedule:{kind}")
}

/// A schedule's row as Activity shows what waits between its rounds (RN2.3): due at its next round, held by background reading's
/// pause, a poll's last look. None while its round's job is its row, or nothing shows.
fn waiting_row(kind: &str, shows: Shows) -> Option<Row> {
    let row = |state, at, last, waits| schedule_row(kind, state, at, last, waits);
    match shows {
        Shows::Round | Shows::Nothing => None,
        Shows::Due { at, last } => Some(row(State::Scheduled, Some(at), last, None)),
        Shows::BackgroundOff => {
            let what = crate::words::say("background_off", &[]).unwrap_or_default();
            Some(row(State::Waiting, None, None, Some(Wait { what, until: None, source: None })))
        }
        Shows::Looked { at } => Some(row(State::Scheduled, None, Some(at), None)),
    }
}

/// A schedule's row, by its kind's words.
fn schedule_row(kind: &str, state: State, at: Option<i64>, last: Option<i64>, waits: Option<Wait>) -> Row {
    Row {
        id: schedule_row_id(kind),
        kind: kind.to_string(),
        state,
        what: crate::kinds::named(kind),
        detail: None,
        done: None,
        of: None,
        unit: None,
        waits,
        at,
        last,
        tries: None,
        whose: None,
        started: 0,
        finished: None,
    }
}

/// An instant of the runtime's clock as epoch seconds, rounded up: a schedule's next round as Activity shows it.
fn epoch_at(at: tokio::time::Instant) -> i64 {
    let left = at.saturating_duration_since(tokio::time::Instant::now());
    now() + left.as_secs() as i64 + i64::from(left.subsec_nanos() > 0)
}

/// When a schedule's rounds come (SCENARIOS-RN2 RN2.1): its first this long after it begins, then one every `period`, and one at once
/// whenever `wake` is told; none while `paused` says so, or background reading's pause where it holds it. How Activity shows it
/// between its rounds (RN2.3): a poll as its one row, when it last looked; a round whose due set is asked again as it ends at its next
/// round while something is left.
#[derive(Clone, Copy)]
pub struct When {
    pub first: Duration,
    pub period: Duration,
    pub paused: fn() -> bool,
    pub wake: Option<&'static tokio::sync::Notify>,
    /// It polls (RN2.3): every round has its look due, by its period; Activity reads it as one row for its kind.
    pub polls: bool,
    /// Background reading's pause holds it (Y7): Activity says so while its due set holds something.
    pub background: bool,
    /// Its due set asked again as each round ends (a read of the store, as each tick's), so Activity shows its next round while
    /// something is left.
    pub asks_again: bool,
    /// Its rounds a fixed offset of its kind's own on (PC4: `offset`), so the schedules that ask outside sources do not fall together.
    pub spread: bool,
}

impl When {
    /// Every `period`, the first a period after it begins, never held, woken by nothing.
    pub fn every(period: Duration) -> When {
        When { first: period, period, paused: never, wake: None, polls: false, background: false, asks_again: false, spread: false }
    }

    /// It polls (RN2.3).
    pub fn polls(self) -> When {
        When { polls: true, ..self }
    }

    /// Background reading's pause holds it (as well as whatever `paused` names).
    pub fn background(self) -> When {
        When { background: true, ..self }
    }

    /// Its due set asked again as each round ends.
    pub fn asks_again(self) -> When {
        When { asks_again: true, ..self }
    }

    /// Its rounds a fixed offset of its kind's own on (PC4).
    pub fn spread(self) -> When {
        When { spread: true, ..self }
    }

    /// Its first round this long after it begins.
    pub fn first(self, first: Duration) -> When {
        When { first, ..self }
    }

    /// Held while `paused` says so.
    pub fn paused(self, paused: fn() -> bool) -> When {
        When { paused, ..self }
    }

    /// A round at once too whenever `wake` is told.
    pub fn woken(self, wake: &'static tokio::sync::Notify) -> When {
        When { wake: Some(wake), ..self }
    }
}

/// A spread schedule's offset (PC4, AWS: jitter on every timer, a consistent one): of its kind's own, the same each run, under a
/// tenth of its `period` and a minute.
pub fn offset(kind: &str, period: Duration) -> Duration {
    use std::hash::{Hash, Hasher};
    let most = (period / 10).min(Duration::from_secs(60)).as_millis() as u64;
    if most == 0 {
        return Duration::ZERO;
    }
    let mut h = std::hash::DefaultHasher::new();
    kind.hash(&mut h);
    Duration::from_millis(h.finish() % most)
}

/// Nothing holds it.
pub fn never() -> bool {
    false
}

/// Its loop's life: told false as the loop ends, its runtime gone with it.
struct Alive(Arc<AtomicBool>);

impl Drop for Alive {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// A schedule on the runner (SCENARIOS-LOOKUPS LK.S1; RV12 (d)): a job kind asked for its work every `period_secs`, one loop a
/// kind, its lookups runner jobs that Activity shows; `paused` while what holds it says so ("Pause background reading").
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Schedule {
    pub kind: String,
    pub period_secs: u64,
    pub paused: bool,
}

/// Cratarr's runner.
pub fn runner() -> &'static Runner {
    static RUNNER: OnceLock<Runner> = OnceLock::new();
    // The background's reads with no job of their own told on its live channel as they change (SCENARIOS-AN1 AN1.8, AN1b).
    static PACED: std::sync::Once = std::sync::Once::new();
    PACED.call_once(|| cratarr_core::run::pace::BACKGROUND.tell_with(crate::resource::tell_paced));
    RUNNER.get_or_init(Runner::new)
}

fn now() -> i64 {
    cratarr_store::app::moment::now_secs()
}

impl Default for Runner {
    fn default() -> Self {
        Self::new()
    }
}

impl Runner {
    pub fn new() -> Self {
        Runner {
            list: Mutex::new(Vec::new()),
            tell: broadcast::channel(64).0,
            activity: broadcast::channel(256).0,
            next: AtomicU64::new(0),
            journal: Mutex::new(None),
            providers: Mutex::new(Vec::new()),
            schedules: Mutex::new(Vec::new()),
        }
    }

    /// A schedule (LK.S1): every `period` (the first a period after now, for as long as the server runs), unless `paused` says
    /// so, `due` is asked for the work due now, without a job; only where it names some does a job of `kind` begin (Cratarr's, no
    /// account's), keyed as `due` keys it, doing `work`. An idle or paused tick writes no job row. One job of a schedule at a time:
    /// a tick while its last still runs asks nothing; one of that kind and key already running (an open's) is followed, not
    /// doubled. One loop a kind: a second call for a kind already scheduled is refused, and nothing starts.
    pub fn every<D, DF, W, WF, T>(&'static self, kind: &str, period: Duration, paused: fn() -> bool, due: D, work: W) -> Result<(), String>
    where
        D: Fn() -> DF + Send + Sync + 'static,
        DF: std::future::Future<Output = Option<(String, T)>> + Send + 'static,
        W: Fn(T) -> WF + Send + Sync + 'static,
        WF: std::future::Future<Output = anyhow::Result<()>> + Send + 'static,
        T: Send + 'static,
    {
        self.every_with(kind, When::every(period).paused(paused), due, move |item, _| work(item))
    }

    /// [`every`], its tick also come at once when `wake` is told (Soulseek's round: a Search now, an approval, taken in at once, LK.B4).
    pub fn every_woken<D, DF, W, WF, T>(&'static self, kind: &str, period: Duration, paused: fn() -> bool, wake: &'static tokio::sync::Notify, due: D, work: W) -> Result<(), String>
    where
        D: Fn() -> DF + Send + Sync + 'static,
        DF: std::future::Future<Output = Option<(String, T)>> + Send + 'static,
        W: Fn(T) -> WF + Send + Sync + 'static,
        WF: std::future::Future<Output = anyhow::Result<()>> + Send + 'static,
        T: Send + 'static,
    {
        self.every_with(kind, When::every(period).paused(paused).woken(wake), due, move |item, _| work(item))
    }

    /// A schedule (SCENARIOS-RN2 RN2.1: every repeating lookup or background pass is one): its rounds come as `when` says; each asks
    /// `due` for the work due now, without a job, and only where it names some does a job of `kind` begin, its work given the job's
    /// handle to say where it is (a round that drains its due set at its source's pace shows its steps). `kind` must be one of
    /// `kinds::KINDS`, so Activity has its words: a schedule without one is refused. One loop a kind: a second call for a kind whose
    /// loop lives is refused, and nothing starts (a loop whose runtime ended, a test's, may be begun again).
    pub fn every_with<D, DF, W, WF, T>(&'static self, kind: &str, when: When, due: D, work: W) -> Result<(), String>
    where
        D: Fn() -> DF + Send + Sync + 'static,
        DF: std::future::Future<Output = Option<(String, T)>> + Send + 'static,
        W: Fn(T, Arc<Running>) -> WF + Send + Sync + 'static,
        WF: std::future::Future<Output = anyhow::Result<()>> + Send + 'static,
        T: Send + 'static,
    {
        if !crate::kinds::known(kind) {
            return Err(format!("{kind} is no kind the runner knows"));
        }
        let alive = Arc::new(AtomicBool::new(true));
        let late = if when.spread { offset(kind, when.period) } else { Duration::ZERO };
        let mut next = tokio::time::Instant::now() + when.first + late;
        let said = Arc::new(Mutex::new(Said { next: epoch_at(next), ..Said::default() }));
        {
            let mut schedules = self.schedules.lock().unwrap_or_else(|e| e.into_inner());
            if schedules.iter().any(|s| s.shape.kind == kind && s.live()) {
                return Err(format!("{kind} is scheduled already"));
            }
            schedules.retain(|s| s.shape.kind != kind);
            let shape = Schedule { kind: kind.to_string(), period_secs: when.period.as_secs(), paused: false };
            schedules.push(Scheduled { shape, paused: when.paused, background: when.background, polls: when.polls, alive: alive.clone(), said: said.clone() });
        }
        static NEVER: tokio::sync::Notify = tokio::sync::Notify::const_new();
        let (paused, wake) = (when.paused, when.wake.unwrap_or(&NEVER));
        let kind = kind.to_string();
        let (due, work) = (Arc::new(due), Arc::new(work));
        let busy = Arc::new(AtomicBool::new(false));
        cratarr_core::run::spawn(async move {
            let _alive = Alive(alive);
            loop {
                let ticked = tokio::select! {
                    _ = tokio::time::sleep_until(next) => true,
                    _ = wake.notified() => false,
                };
                if ticked {
                    // Its next round a period on, any missed skipped: the instant it sleeps until is the time Activity shows (RN2.3).
                    let at = tokio::time::Instant::now();
                    while next <= at {
                        next += when.period;
                    }
                    said.lock().unwrap_or_else(|e| e.into_inner()).next = epoch_at(next);
                }
                if held_now(paused, when.background) != Held::No || busy.load(Ordering::SeqCst) {
                    self.tell_schedule(&kind);
                    continue;
                }
                let Some((key, item)) = due().await else {
                    // It looked, and found nothing due.
                    let mut s = said.lock().unwrap_or_else(|e| e.into_inner());
                    (s.holds, s.last) = (Some(false), Some(now()));
                    drop(s);
                    self.tell_schedule(&kind);
                    continue;
                };
                said.lock().unwrap_or_else(|e| e.into_inner()).holds = Some(true);
                let Ok(handle) = self.begin_keyed_by(&kind, &key, None, Some(SCHEDULE)) else {
                    self.tell_schedule(&kind);
                    continue;
                };
                busy.store(true, Ordering::SeqCst);
                self.tell_schedule(&kind);
                let (work, done, due, said) = (work.clone(), busy.clone(), due.clone(), said.clone());
                if run(Arc::new(handle), move |h| async move {
                    let result = work(item, h).await;
                    // As its round ends (RN2.3): when it last looked, and, where it asks again, what its due set holds now (a read of
                    // the store, as each tick's); else nothing known until its next round asks.
                    let holds = if when.asks_again { Some(due().await.is_some()) } else { None };
                    let mut s = said.lock().unwrap_or_else(|e| e.into_inner());
                    (s.holds, s.last) = (holds, Some(now()));
                    drop(s);
                    done.store(false, Ordering::SeqCst);
                    result
                })
                .is_err()
                {
                    busy.store(false, Ordering::SeqCst);
                }
            }
        });
        Ok(())
    }

    /// Whether a round of the schedule of `kind` runs now: its job, not ended.
    fn round_runs(&self, kind: &str) -> bool {
        self.list().iter().any(|k| k.round && k.ended.is_none() && k.task.kind == kind)
    }

    /// A schedule of `kind` as the runner holds it now (SCENARIOS-RN2 RN2.3): its next round, what its due set last held, whether a
    /// round of it runs and what holds it. None where no loop of the kind lives. Reads only.
    pub fn schedule_now(&self, kind: &str) -> Option<cratarr_domain::waits::Schedule> {
        let running = self.round_runs(kind);
        let schedules = self.schedules.lock().unwrap_or_else(|e| e.into_inner());
        let s = schedules.iter().find(|s| s.shape.kind == kind && s.live())?;
        let said = s.said.lock().unwrap_or_else(|e| e.into_inner());
        Some(s.view(running, &said))
    }

    /// The running job of `kind` and `key`, as Activity shows it (a record's own reads, RN2.3); none where none runs. Reads only.
    pub fn running(&self, kind: &str, key: &str) -> Option<Row> {
        self.list().iter().find(|k| k.task.kind == kind && k.key.as_deref() == Some(key) && k.ended.is_none()).map(Kept::row)
    }

    /// What a schedule shows, told to Activity's pages where it changed (RN2.3): its row between its rounds, or its leaving where it
    /// showed one and shows nothing now. Its round's job tells its own patches.
    fn tell_schedule(&self, kind: &str) {
        let running = self.round_runs(kind);
        let row = {
            let schedules = self.schedules.lock().unwrap_or_else(|e| e.into_inner());
            let Some(s) = schedules.iter().find(|s| s.shape.kind == kind && s.live()) else { return };
            let mut said = s.said.lock().unwrap_or_else(|e| e.into_inner());
            let shows = cratarr_domain::waits::shows(&s.view(running, &said));
            if said.told == Some(shows) {
                return;
            }
            let was = said.told.replace(shows);
            match (shows, was) {
                // It showed a row (its round's, or what waits): its leaving, once.
                (Shows::Nothing, Some(was)) if was != Shows::Nothing => Some(Row { finished: Some(now()), ..schedule_row(kind, State::Done, None, None, None) }),
                _ => waiting_row(kind, shows),
            }
        };
        if let Some(row) = row {
            let _ = self.activity.send(row);
        }
    }

    /// What waits on the schedules (RN2.3): each one's row between its rounds, as the pure core decides (`waits::shows`); `rounds`
    /// the kinds whose round runs now (its job is its row).
    fn waiting_rows(&self, rounds: &[String]) -> Vec<Row> {
        let schedules = self.schedules.lock().unwrap_or_else(|e| e.into_inner());
        schedules
            .iter()
            .filter(|s| s.live())
            .filter_map(|s| {
                let said = s.said.lock().unwrap_or_else(|e| e.into_inner());
                waiting_row(&s.shape.kind, cratarr_domain::waits::shows(&s.view(rounds.contains(&s.shape.kind), &said)))
            })
            .collect()
    }

    /// The schedules begun, each by its kind, its period and whether it is paused now (LK.S1).
    pub fn schedules(&self) -> Vec<Schedule> {
        let schedules = self.schedules.lock().unwrap_or_else(|e| e.into_inner());
        schedules.iter().filter(|s| s.live()).map(|s| Schedule { paused: s.held() != Held::No, ..s.shape.clone() }).collect()
    }

    fn list(&self) -> std::sync::MutexGuard<'_, Vec<Kept>> {
        self.list.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn journal(&self) -> Option<Arc<Journal>> {
        self.journal.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Its jobs kept in the journal's file from now on, those kept before a restart read back first (at the start, before any job
    /// begins): what ran is cut off, each finished job kept for its hour, the rest pruned.
    pub fn attach(&self, journal: Arc<Journal>) -> anyhow::Result<()> {
        self.attach_at(journal, now())
    }

    /// `attach` at `now` (epoch s).
    pub fn attach_at(&self, journal: Arc<Journal>, now: i64) -> anyhow::Result<()> {
        journal.prune_jobs(now - KEPT_SECS)?;
        let rows = journal.jobs()?;
        let mut list = self.list();
        for mut row in rows {
            self.next.fetch_max(row.id.max(0) as u64, Ordering::Relaxed);
            let state = State::parse(&row.state).unwrap_or(State::Failed);
            if !state.is_final() {
                // Cut off by the stop: a kind with checkpoints goes on from them as a new job; the others say so.
                let resumes = crate::kinds::of(&row.kind).resumes;
                (row.state, row.finished) = (if resumes { State::Cancelled } else { State::Failed }.as_str().into(), Some(now));
                if !resumes {
                    row.error = Some(CUT_OFF.into());
                    // Its pages say so: its line (LOG.3), who began it as the row keeps it.
                    ended_in_error(row.id as u64, &row.kind, row.account.as_ref().map_or(CRATARR, AccountId::as_str), CUT_OFF, false);
                }
                journal.end_job(&row)?;
            }
            if list.iter().any(|k| k.task.id == row.id as u64) {
                continue;
            }
            let task = Task {
                id: row.id as u64,
                kind: row.kind.clone(),
                account: row.account.as_ref().map(ToString::to_string).unwrap_or_default() /* I2: '' = an own (Cratarr's) job: `own` is account.is_none() */,
                preview: row.preview,
                started: row.started,
                finished: row.finished,
                step: None,
                error: row.error.clone(),
                result: row.result.as_deref().and_then(|r| serde_json::from_str(r).ok()),
                followers: Vec::new(),
            };
            list.push(Kept {
                task,
                key: row.key.clone(),
                own: row.account.is_none(),
                state: State::parse(&row.state).unwrap_or(State::Failed),
                detail: None,
                unit: None,
                waits: None,
                ended: row.finished,
                told: Instant::now(),
                stop: Arc::new(AtomicBool::new(false)),
                by: row.account.as_ref().map_or(CRATARR, AccountId::as_str).to_string(),
                refused: false,
                round: false,
            });
        }
        drop(list);
        *self.journal.lock().unwrap_or_else(|e| e.into_inner()) = Some(journal);
        Ok(())
    }

    /// Every task change, as it happens (the live channel's `task`, to its account's pages).
    pub fn subscribe(&self) -> broadcast::Receiver<Task> {
        self.tell.subscribe()
    }

    /// Every Activity patch, as it happens (the live channel's `activity`, to administrators' pages).
    pub fn subscribe_activity(&self) -> broadcast::Receiver<Row> {
        self.activity.subscribe()
    }

    /// `account`'s tasks: running, or ended within the hour.
    pub fn of(&self, account: &str) -> Vec<Task> {
        self.of_at(account, now())
    }

    /// `of` at `now` (epoch s).
    pub fn of_at(&self, account: &str, now: i64) -> Vec<Task> {
        let mut list = self.list();
        list.retain(|k| k.ended.is_none_or(|e| now - e < KEPT_SECS));
        // Its own jobs, and the Cratarr-owned ones it follows (N8).
        list.iter().filter(|k| k.task.told_to(account)).map(|k| k.task.clone()).collect()
    }

    /// `account` follows the Cratarr-owned job of `kind` and `key` (N8, R-M1: an open several accounts may make): the one running,
    /// else the last kept its hour. Its task, to follow by its id; none where there is no such job.
    pub fn follow(&self, kind: &str, key: &str, account: &str) -> Option<Task> {
        let mut list = self.list();
        let k = list.iter_mut().filter(|k| k.own && k.task.kind == kind && k.key.as_deref() == Some(key)).max_by_key(|k| (k.ended.is_none(), k.task.id))?;
        if !account.is_empty() && !k.task.followers.iter().any(|f| f == account) {
            k.task.followers.push(account.to_string());
        }
        Some(k.task.clone())
    }

    /// A task begun for `account`; refused while one of its kind runs for it.
    pub fn begin(&'static self, kind: &str, account: &str, preview: bool) -> Result<Handle, String> {
        self.begin_in(kind, None, Some(account), preview, None)
    }

    /// A job of `kind` and `key` begun for `account` (none: Cratarr's own). Identical jobs are one: while one of this kind and key
    /// runs, the second asker is told the first's task to follow (`Err(Ok(task))`); one of a kind runs at a time for an account
    /// (`Err(Err(words))`).
    pub fn begin_keyed(&'static self, kind: &str, key: &str, account: Option<&str>) -> Result<Handle, Result<Task, String>> {
        self.begin_keyed_by(kind, key, account, None)
    }

    /// `begin_keyed`, begun by `by` where it is not the request's asker (a schedule).
    fn begin_keyed_by(&'static self, kind: &str, key: &str, account: Option<&str>, by: Option<&str>) -> Result<Handle, Result<Task, String>> {
        if let Some(k) = self.list().iter().find(|k| k.task.kind == kind && k.key.as_deref() == Some(key) && k.ended.is_none()) {
            return Err(Ok(k.task.clone()));
        }
        self.begin_in(kind, Some(key), account, false, by).map_err(Err)
    }

    /// Who begins a job now (LOG.3): `by` where given; else the request's asker (an account, "key <name>"); else its account; else
    /// Cratarr.
    fn begun_by(account: Option<&str>, by: Option<&str>) -> String {
        let asker = cratarr_core::serve::who::asker().map(|a| a.who).filter(|w| w != cratarr_core::serve::who::NOT_SIGNED_IN);
        by.map(str::to_string).or(asker).or_else(|| account.map(str::to_string)).unwrap_or_else(|| CRATARR.into())
    }

    fn begin_in(&'static self, kind: &str, key: Option<&str>, account: Option<&str>, preview: bool, by: Option<&str>) -> Result<Handle, String> {
        let mut list = self.list();
        if let Some(account) = account
            && list.iter().any(|k| !k.own && k.task.kind == kind && k.task.account == account && k.ended.is_none())
        {
            return Err(RUNNING_ALREADY.into());
        }
        // The last of a kind is the one kept for an account's pages.
        if let Some(account) = account {
            list.retain(|k| !(!k.own && k.task.kind == kind && k.task.account == account));
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let task = Task { id, kind: kind.into(), account: account.unwrap_or_default().into(), preview, started: now(), finished: None, step: None, error: None, result: None, followers: Vec::new() };
        let stop = Arc::new(AtomicBool::new(false));
        let kept = Kept {
            task: task.clone(),
            key: key.map(str::to_string),
            own: account.is_none(),
            state: State::Running,
            detail: None,
            unit: None,
            waits: None,
            ended: None,
            told: Instant::now(),
            stop: stop.clone(),
            by: Self::begun_by(account, by),
            refused: false,
            round: by == Some(SCHEDULE),
        };
        if let Some(j) = self.journal()
            && let Err(e) = j.begin_job(&kept.job_row())
        {
            tracing::warn!(target: "runner", kind, "a job's row not kept: {e:#}");
        }
        let row = kept.row();
        list.push(kept);
        drop(list);
        if account.is_some() {
            let _ = self.tell.send(task);
        }
        let _ = self.activity.send(row);
        Ok(Handle { runner: self, id, stop })
    }

    /// `account`'s running task `id` asked to stop (0.9.6: a cover picked ends its look). Work that looks (`Handle::stopped`) ends
    /// before its next step, with what it found; other work runs on. Whether it was running.
    pub fn stop(&self, account: &str, id: u64) -> bool {
        let list = self.list();
        let Some(k) = list.iter().find(|k| k.task.id == id && !k.own && k.task.account == account && k.ended.is_none()) else { return false };
        k.stop.store(true, Ordering::Relaxed);
        true
    }

    /// Every running job of `account` asked to stop: its account was deleted (AC6). How many.
    pub fn stop_account(&self, account: &str) -> usize {
        let list = self.list();
        let mine: Vec<&Kept> = list.iter().filter(|k| !k.own && k.task.account == account && k.ended.is_none()).collect();
        for k in &mine {
            k.stop.store(true, Ordering::Relaxed);
        }
        mine.len()
    }

    /// A part's own jobs, read from its rows when Activity is (the saved queues): `name` once.
    pub fn provide(&self, name: &'static str, rows: Provider) {
        let mut p = self.providers.lock().unwrap_or_else(|e| e.into_inner());
        p.retain(|(n, _)| *n != name);
        p.push((name, rows));
    }

    /// Activity: every job that runs or waits, its own and the parts', in the order they began, then what waits on the schedules
    /// between their rounds (RN2.3), one row a schedule. An ended job is not among them.
    pub fn rows(&self) -> Vec<Row> {
        let (mut rows, rounds): (Vec<Row>, Vec<String>) = {
            let list = self.list();
            let live = || list.iter().filter(|k| k.ended.is_none());
            (live().map(Kept::row).collect(), live().filter(|k| k.round).map(|k| k.task.kind.clone()).collect())
        };
        let providers: Vec<Provider> = self.providers.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(_, p)| p.clone()).collect();
        for p in providers {
            rows.extend(p());
        }
        // A decode asked for by no job of its own (a page's waveform): seen while it waits and while it decodes. Cratarr's runner's;
        // a runner of a test's own lists its own jobs alone.
        if std::ptr::eq(self, runner()) {
            rows.extend(crate::resource::DECODE.rows());
            // The background's reads with no job of their own (the library's tag reads), at the one pace (SCENARIOS-AN1 AN1.8).
            rows.extend(crate::resource::paced_rows(&cratarr_core::run::pace::BACKGROUND));
        }
        rows.extend(self.waiting_rows(&rounds));
        rows
    }

    /// A part's job changed (one of `provide`'s): its patch told to Activity's pages.
    pub fn told(&self, row: Row) {
        let _ = self.activity.send(row);
    }

    /// The finished jobs older than their hour pruned (R10), in memory and in the journal's file: at the start and each hour.
    /// Running, scheduled and retrying jobs stay; nothing else in the journal is touched. How many rows went.
    pub fn prune(&self, now: i64) -> anyhow::Result<usize> {
        self.list().retain(|k| k.ended.is_none_or(|e| now - e < KEPT_SECS));
        match self.journal() {
            Some(j) => j.prune_jobs(now - KEPT_SECS),
            None => Ok(0),
        }
    }

    /// The pruner, at once and every hour, as long as Cratarr runs.
    pub fn prune_hourly(&'static self) {
        cratarr_core::run::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(3600));
            loop {
                tick.tick().await;
                if let Err(e) = self.prune(now()) {
                    tracing::warn!(target: "runner", "finished jobs not pruned: {e:#}");
                }
            }
        });
    }

    fn change(&self, id: u64, f: impl FnOnce(&mut Kept), at_once: bool) {
        let mut list = self.list();
        let Some(k) = list.iter_mut().find(|k| k.task.id == id) else { return };
        let was = k.ended;
        f(k);
        let ended = was.is_none() && k.task.finished.is_some();
        if ended {
            k.ended = k.task.finished;
            // Once, as it ends (LOG.3): a drop after its end changes nothing.
            if let Some(words) = &k.task.error {
                ended_in_error(k.task.id, &k.task.kind, &k.by, words, k.refused);
            }
            if let Some(j) = self.journal()
                && let Err(e) = j.end_job(&k.job_row())
            {
                tracing::warn!(target: "runner", kind = %k.task.kind, "a job's end not kept: {e:#}");
            }
        }
        let mut round_ended = None;
        if at_once || ended || k.told.elapsed() >= EVERY {
            k.told = Instant::now();
            // An account's job to its pages; a Cratarr-owned one to its followers' alone (N8): none followed, none told.
            if !k.own || !k.task.followers.is_empty() {
                let _ = self.tell.send(k.task.clone());
            }
            // A schedule's round ended (RN2.3): its row is told as its schedule shows now, never as gone between its rounds; a patch of
            // a round already ended (its handle dropped after its end) tells nothing.
            if k.round && k.ended.is_some() {
                if ended {
                    round_ended = Some(k.task.kind.clone());
                }
            } else {
                let _ = self.activity.send(k.row());
            }
        }
        drop(list);
        if let Some(kind) = round_ended {
            self.tell_schedule(&kind);
        }
    }
}

/// The running job's own side: where it is, what it waits for, and how it ended. Dropped unfinished (a panic), it ends with an
/// error.
pub struct Handle {
    runner: &'static Runner,
    id: u64,
    stop: Arc<AtomicBool>,
}

/// A job's work as the runner runs it (`run`, `spawn`, a schedule's round): its handle, by `Deref`, and its `Job` (SCENARIOS-S3 H2):
/// what may wait on a build, a build's lock or the whole-library turn. Only work nothing awaits holds one: a handle begun alone
/// (`begin`, a job a request runs itself) lends none.
pub struct Running {
    handle: Arc<Handle>,
    job: cratarr_core::run::job::Job,
}

impl Running {
    /// Its `Job`: what its work hands to what waits on background work.
    pub fn job(&self) -> &cratarr_core::run::job::Job {
        &self.job
    }

    /// Its handle, shared: for work that keeps it beyond the round.
    pub fn handle(&self) -> &Arc<Handle> {
        &self.handle
    }
}

impl std::ops::Deref for Running {
    type Target = Handle;

    fn deref(&self) -> &Handle {
        &self.handle
    }
}

/// A job's steps told from work that cannot hold its handle (blocking work, a copy's files as each lands: TU2).
#[derive(Clone)]
pub struct Stepper {
    runner: &'static Runner,
    id: u64,
}

impl Stepper {
    /// As `Handle::step`.
    pub fn step(&self, name: &str, done: u64, total: Option<u64>) {
        step_in(self.runner, self.id, name, done, total);
    }
}

/// A job's step: a new step told at once, and a step done to its last (RY01.13); the same step's count at most four times a second.
fn step_in(runner: &Runner, id: u64, name: &str, done: u64, total: Option<u64>) {
    let mut new = total == Some(done);
    runner.change(
        id,
        |k| {
            new |= k.task.step.as_ref().is_none_or(|s| s.name != name) || k.waits.is_some();
            k.task.step = Some(Step { name: name.into(), done, total });
            (k.state, k.waits) = (State::Running, None);
        },
        false,
    );
    if new {
        runner.change(id, |_| {}, true);
    }
}

impl Handle {
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Its steps told from work that cannot hold it.
    pub fn stepper(&self) -> Stepper {
        Stepper { runner: self.runner, id: self.id }
    }

    /// Whether it was asked to stop.
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// What it has found so far, as its result while it runs (told with its steps, at most four times a second).
    pub fn found<T: Serialize>(&self, so_far: &T) {
        let value = serde_json::to_value(so_far).ok();
        self.runner.change(self.id, |k| k.task.result = value, false);
    }

    /// Where it is now. A new step is told at once, and so is a step done to its last (RY01.13: a page sees "3 of 3" before the
    /// task ends, which takes its step away); the same step's count otherwise at most four times a second. A step means it runs.
    pub fn step(&self, name: &str, done: u64, total: Option<u64>) {
        step_in(self.runner, self.id, name, done, total);
    }

    /// What it does its step to, and why ("Glass Harbour/Night Ferry/03 Neap.flac · catching up"), and what it counts.
    pub fn detail(&self, detail: Option<String>, unit: Option<&str>) {
        self.runner.change(self.id, |k| (k.detail, k.unit) = (detail, unit.map(str::to_string)), true);
    }

    /// It waits for `what` (until `until`, where known): Activity says so, at once.
    pub fn wait_for(&self, what: &str, until: Option<i64>) {
        let w = Wait { what: what.into(), until, source: None };
        self.runner.change(self.id, |k| (k.state, k.waits) = (State::Waiting, Some(w)), true);
    }

    /// It waits for `source`'s turn, held until `until` (RN2.4): "Paused for MusicBrainz until 14:05", rather than failing.
    pub fn paused_for(&self, source: &str, until: i64) {
        let w = Wait { what: String::new(), until: Some(until), source: Some(source.to_string()) };
        self.runner.change(self.id, |k| (k.state, k.waits) = (State::Waiting, Some(w)), true);
    }

    /// It waits no more: it runs.
    pub fn go(&self) {
        self.runner.change(self.id, |k| (k.state, k.waits) = (State::Running, None), true);
    }

    /// Ended: its result, or what went wrong.
    pub fn finish<T: Serialize>(self, result: anyhow::Result<T>) {
        match result {
            Ok(r) => self.end(serde_json::to_value(r).ok(), None),
            Err(e) => self.failed(&e),
        }
    }

    /// Ended with `e`: its words, and whether they refuse (LOG.3).
    fn failed(&self, e: &anyhow::Error) {
        self.end(None, Some((format!("{e:#}"), refusal(e))));
    }

    fn end(&self, result: Option<serde_json::Value>, error: Option<(String, bool)>) {
        let stopped = self.stopped();
        self.runner.change(
            self.id,
            |k| {
                if k.task.finished.is_none() {
                    k.task.finished = Some(now());
                    k.task.step = None;
                    k.task.result = result;
                    k.state = if error.is_some() { State::Failed } else if stopped && k.own { State::Cancelled } else { State::Done };
                    (k.task.error, k.refused) = error.map_or((None, false), |(words, refused)| (Some(words), refused));
                    k.waits = None;
                }
            },
            true,
        );
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // Finished already: nothing changes.
        self.end(None, Some((CUT_OFF.into(), false)));
    }
}

/// Runs `work` as a job of `kind` for `account`: begun now, its handle given to the work, its result kept.
pub fn spawn<T, F>(kind: &str, account: &str, preview: bool, work: impl FnOnce(Arc<Running>) -> F) -> Result<Task, String>
where
    T: Serialize,
    F: std::future::Future<Output = anyhow::Result<T>> + Send + 'static,
{
    let handle = Arc::new(runner().begin(kind, account, preview)?);
    run(handle, work)
}

/// Runs `work` on a job begun (`Runner::begin`, `begin_keyed`): its handle and its `Job` given to the work (`Running`), its result
/// kept; the job's task, never awaited by its caller.
pub fn run<T, F>(handle: Arc<Handle>, work: impl FnOnce(Arc<Running>) -> F) -> Result<Task, String>
where
    T: Serialize,
    F: std::future::Future<Output = anyhow::Result<T>> + Send + 'static,
{
    let task = handle.runner.list().iter().find(|k| k.task.id == handle.id).map(|k| k.task.clone()).ok_or("The task went missing.")?;
    // Boxed at once (S8): a job's work moves no further by value than here, through the scopes and the spawn.
    let fut = Box::pin(work(Arc::new(Running { handle: handle.clone(), job: cratarr_core::run::job::Job::of_the_runner() })));
    // Tests: its work marked a job's in the scope it was begun in (LOOKUPS LK.0b: an ask inside a job's work is the job's).
    #[cfg(any(test, feature = "test-utils"))]
    let fut = cratarr_core::run::scope::as_job(fut);
    // As the account that asked (a playlist an import makes is its own).
    cratarr_core::run::spawn(async move {
        let result = fut.await;
        match Arc::try_unwrap(handle) {
            Ok(h) => h.finish(result),
            // The work kept a copy of its handle: end it through that one's state.
            Err(h) => match result {
                Ok(r) => h.end(serde_json::to_value(r).ok(), None),
                Err(e) => h.failed(&e),
            },
        }
    });
    Ok(task)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PC4 (AWS: jitter on every timer): a spread schedule's rounds sit a fixed offset of its kind's own on, under a tenth of its
    /// period and a minute; the same kind, the same offset; a schedule is not spread unless it says so.
    #[test]
    fn a_spread_schedules_rounds_sit_its_own_offset_on() {
        let hour = Duration::from_secs(3600);
        let a = offset("harvest", hour);
        assert_eq!(a, offset("harvest", hour), "the same kind, the same offset");
        assert!(a < Duration::from_secs(60), "{a:?}");
        assert_ne!(offset("harvest", hour), offset("originals:look", hour), "kinds apart");
        assert!(offset("x", Duration::from_secs(5)) < Duration::from_millis(500));
        assert_eq!(offset("x", Duration::ZERO), Duration::ZERO);
        assert!(When::every(hour).spread().spread && !When::every(hour).spread);
    }

    /// A runner of the test's own (a restart is a new one on the same journal), living as long as the tests.
    fn fresh() -> &'static Runner {
        Box::leak(Box::new(Runner::new()))
    }

    /// LK.S1's shape (RV12 (d)): a schedule names its kind, period and pause in the runner's list, a second of one kind is refused;
    /// a tick begins a job of its kind, keyed by its work, only where work is due and nothing holds it: an idle or paused minute
    /// writes no job row. Red first: no schedules on the runner (bare `run::spawn` loops).
    #[tokio::test(start_paused = true)]
    async fn a_schedule_is_a_runner_job_each_tick() {
        static PAUSED: AtomicBool = AtomicBool::new(false);
        fn paused() -> bool {
            PAUSED.load(Ordering::SeqCst)
        }
        let r = fresh();
        let next: Arc<Mutex<Option<i64>>> = Arc::new(Mutex::new(None));
        let (asked, done) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
        let due = {
            let (next, asked) = (next.clone(), asked.clone());
            move || {
                asked.fetch_add(1, Ordering::SeqCst);
                let item = next.lock().unwrap().take();
                async move { item.map(|n| (format!("al-{n}"), n)) }
            }
        };
        let work = {
            let done = done.clone();
            move |_: i64| {
                done.fetch_add(1, Ordering::SeqCst);
                async { Ok(()) }
            }
        };
        r.every("record:read", Duration::from_secs(60), paused, due, work).unwrap();
        let none = || async { None::<(String, i64)> };
        assert!(r.every("record:read", Duration::from_secs(600), paused, none, |_| async { Ok(()) }).is_err(), "one loop a kind");
        assert_eq!(r.schedules(), [Schedule { kind: "record:read".into(), period_secs: 60, paused: false }]);
        let jobs = |key: &str| r.list().iter().filter(|k| k.task.kind == "record:read" && k.key.as_deref() == Some(key)).count();
        let minute = |secs: u64| async move {
            tokio::time::sleep(Duration::from_secs(secs)).await;
            for _ in 0..100 {
                tokio::task::yield_now().await;
            }
        };
        minute(61).await;
        assert_eq!((asked.load(Ordering::SeqCst), done.load(Ordering::SeqCst)), (1, 0), "nothing due: asked, no work");
        assert!(r.list().iter().all(|k| k.task.kind != "record:read"), "an idle minute writes no job row");
        *next.lock().unwrap() = Some(7);
        minute(60).await;
        assert_eq!((done.load(Ordering::SeqCst), jobs("al-7")), (1, 1), "work due: one job of its kind, keyed by its work");
        PAUSED.store(true, Ordering::SeqCst);
        *next.lock().unwrap() = Some(8);
        minute(60).await;
        assert_eq!((asked.load(Ordering::SeqCst), done.load(Ordering::SeqCst), jobs("al-8")), (2, 1, 0), "a paused minute asks nothing and writes no job row");
        assert!(r.schedules()[0].paused, "the schedule shows its pause");
        PAUSED.store(false, Ordering::SeqCst);
        minute(60).await;
        assert_eq!((done.load(Ordering::SeqCst), jobs("al-8")), (2, 1), "on again: the work due is done");
    }

    /// SCENARIOS-RN2 RN2.1's Never, "a schedule without a kind": a schedule's kind is one of KINDS, so Activity has its words; one
    /// the runner does not know is refused, and nothing starts. Each kind a moved loop runs as is known, with words of its own.
    #[tokio::test(start_paused = true)]
    async fn a_schedule_needs_a_kind_the_runner_knows() {
        let r = fresh();
        let none = || async { None::<(String, ())> };
        let refused = r.every_with("lookups:anything", When::every(Duration::from_secs(60)), none, |_, _| async { Ok(()) });
        assert!(refused.is_err(), "a schedule without a kind the runner knows is refused");
        assert!(r.schedules().is_empty(), "and nothing starts: {:?}", r.schedules());
        for kind in ["directory", "collection", "analysis", "look-ahead", "harvest", "carry-on", "bulk", "players", "artists", "discogs:records", "musicbrainz", "requests", "retention", "soulseek:round", "soulseek:follow", "offline", "sync", "record:read", "spotify:look", "lastfm:pro", "work-titles"] {
            assert!(crate::kinds::known(kind), "{kind}: a kind of its own");
            assert_ne!(crate::kinds::named(kind), "Working", "{kind}: its words");
        }
    }

    /// RN2.1's pin, "one loop a kind" (`Runner::every`'s rule): a second schedule of a kind is refused while the first's loop lives;
    /// once its runtime has ended (a test's), the kind may be begun again, its rounds coming in the runtime that lives.
    #[test]
    fn one_loop_a_kind_while_it_lives() {
        let r = fresh();
        let none = || async { None::<(String, ())> };
        let begin = || r.every_with("offline", When::every(Duration::from_secs(60)), none, |_, _| async { Ok(()) });
        let first = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        first.block_on(async {
            begin().unwrap();
            tokio::task::yield_now().await;
            assert!(begin().is_err(), "a second of a kind, the first's loop living, is refused");
        });
        drop(first);
        let second = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        second.block_on(async {
            assert!(begin().is_ok(), "the first's runtime ended: the kind begun again");
            assert_eq!(r.schedules().iter().filter(|s| s.kind == "offline").count(), 1, "one schedule of the kind");
        });
    }

    /// N8 (SCENARIOS-LOOKUPS LK.B2, R-N8, the page's contract in PAGE4-REPORT): a Cratarr-owned job begun by an open is followed by
    /// key. Root's open and dave's joining follow the release read of `al-42`; root's read-ahead of `al-43` is another key, never
    /// refused. `of_at` (and so `GET /api/tasks`) lists each followed job to its followers alone, its patches reach them alone, an
    /// unfollowed job of Cratarr's own reaches no account; ended, it is kept its hour for its followers. Never a Cratarr-owned job's
    /// patches told to an account that does not follow it. Red first: `of_at` excludes Cratarr's own jobs.
    #[tokio::test]
    async fn a_cratarr_owned_job_is_followed_by_key() {
        let r = fresh();
        let mut told = r.subscribe();
        let read = r.begin_keyed("release", "al-42", None).unwrap();
        let rooted = r.follow("release", "al-42", "root").expect("root follows the running read");
        assert_eq!(rooted.id, read.id(), "the task to follow by its id");
        let joined = match r.begin_keyed("release", "al-42", None) {
            Err(Ok(t)) => t,
            _ => panic!("a second open of one key follows the first"),
        };
        assert_eq!(joined.id, read.id());
        assert_eq!(r.follow("release", "al-42", "dave").map(|t| t.id), Some(read.id()));
        let ahead = r.begin_keyed("release", "al-43", None).expect("another album's read is never refused");
        r.follow("release", "al-43", "root").unwrap();
        let quiet = r.begin_keyed("discogs:type", "discogs:type", None).unwrap();
        let ids = |a: &str| r.of_at(a, now()).iter().map(|t| t.id).collect::<Vec<_>>();
        assert_eq!(ids("root"), [read.id(), ahead.id()], "each job root follows, and nothing of Cratarr's own besides");
        assert_eq!(ids("dave"), [read.id()]);
        assert!(ids("alice").is_empty(), "nothing alice follows");
        read.step("Reading the release", 1, Some(1));
        quiet.step("Typing records", 1, Some(1));
        let mut seen = Vec::new();
        while let Ok(Ok(t)) = tokio::time::timeout(Duration::from_millis(200), told.recv()).await {
            seen.push(t);
        }
        let step = seen.iter().find(|t| t.id == read.id()).expect("the followed read's patch told");
        assert!(step.told_to("root") && step.told_to("dave") && !step.told_to("alice"), "its followers alone: {:?}", step.followers);
        assert!(seen.iter().filter(|t| t.id == quiet.id()).all(|t| !t.told_to("root") && !t.told_to("alice")), "an unfollowed job of Cratarr's own reaches no account");
        let id = read.id();
        read.finish(Ok(serde_json::json!({ "tracks": 10 })));
        let ended = r.of_at("root", now()).into_iter().find(|t| t.id == id).expect("kept for its followers");
        assert!(ended.finished.is_some() && ended.error.is_none());
        assert_eq!(r.follow("release", "al-42", "erin").map(|t| t.id), Some(id), "a later open follows the read kept its hour");
        assert!(r.of_at("root", now() + KEPT_SECS + 1).iter().all(|t| t.id != id), "its hour over, gone");
        drop((ahead, quiet));
    }

    // ---- tasks.rs' three, moved with their assertions (SCENARIOS-RN's equivalence pins)

    #[tokio::test]
    async fn a_task_says_where_it_is_and_keeps_its_result() {
        let mut told = runner().subscribe();
        let task = spawn("test:kept", "tasks-test", true, |h| async move {
            h.step("Reading", 1, Some(4));
            h.step("Reading", 4, Some(4));
            Ok::<_, anyhow::Error>(serde_json::json!({ "found": 3 }))
        })
        .unwrap();
        assert!(task.finished.is_none());
        let mut seen = Vec::new();
        while let Ok(Ok(t)) = tokio::time::timeout(Duration::from_secs(2), told.recv()).await {
            if t.id != task.id {
                continue;
            }
            seen.push(t.clone());
            if t.finished.is_some() {
                break;
            }
        }
        let last = seen.last().unwrap();
        assert_eq!(last.result, Some(serde_json::json!({ "found": 3 })));
        assert!(seen.iter().any(|t| t.step.as_ref().is_some_and(|s| s.name == "Reading")), "the step was told");
        // Kept for the account's pages, and for nobody else's.
        assert!(runner().of("tasks-test").iter().any(|t| t.id == task.id && t.finished.is_some()));
        assert!(runner().of("someone else").iter().all(|t| t.id != task.id));
    }

    #[tokio::test]
    async fn one_of_a_kind_runs_at_a_time_for_an_account() {
        let (go, wait) = tokio::sync::oneshot::channel::<()>();
        spawn("test:one", "tasks-test-one", false, |_| async move {
            let _ = wait.await;
            Ok::<_, anyhow::Error>(())
        })
        .unwrap();
        assert!(spawn("test:one", "tasks-test-one", false, |_| async { Ok::<_, anyhow::Error>(()) }).is_err());
        assert!(spawn("test:one", "tasks-test-two", false, |_| async { Ok::<_, anyhow::Error>(()) }).is_ok(), "another account's own");
        go.send(()).unwrap();
    }

    #[tokio::test]
    async fn a_failure_is_kept_as_its_error() {
        let task = spawn("test:fails", "tasks-test-fails", false, |_| async { Err::<(), _>(anyhow::anyhow!("Last.fm said no")) }).unwrap();
        for _ in 0..100 {
            if let Some(t) = runner().of("tasks-test-fails").into_iter().find(|t| t.id == task.id && t.finished.is_some()) {
                assert_eq!(t.error.as_deref(), Some("Last.fm said no"));
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("never finished");
    }

    /// TU1's scan: every task runs on the runner. No `tasks::spawn`, `tasks().begin` or `tasks::tasks()` outside it, and no tasks.rs
    /// beside it.
    #[test]
    fn every_task_runs_on_the_runner() {
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let crates = here.parent().unwrap();
        // Every crate's production code and the binary's (`code::walk`), the runner's own aside.
        let mut files = cratarr_test_utils::code::walk(crates).unwrap();
        files.extend(cratarr_test_utils::code::walk(crates.parent().unwrap().join("src")).unwrap());
        let gone = [["tasks", "::spawn"].concat(), ["tasks", "().begin"].concat(), ["tasks", "::tasks()"].concat()];
        let mut found = Vec::new();
        for (f, text) in files.iter().filter(|(f, _)| !f.starts_with(here)) {
            for w in &gone {
                if text.contains(w.as_str()) {
                    found.push(format!("{}: {w}", f.display()));
                }
            }
            assert!(!f.ends_with("app/tasks.rs"), "tasks.rs is gone: {}", f.display());
        }
        assert!(files.len() > 100, "the sources read");
        assert!(found.is_empty(), "a task begun outside the runner: {found:#?}");
    }

    // ---- JR2–JR5

    const T0: i64 = 1_800_000_000;

    fn folder(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("cratarr-runner-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// JR2 (kind 3): alice's Last.fm import at page 120 of 400 (no checkpoints) and Discogs' typing pass at 30 of 300 (Cratarr's own,
    /// its own reading its checkpoint) run when the server stops. At the start every row reads back; the import ends failed with
    /// tasks' words and alice's pages see that; the pass's old row is no longer running and a new pass begins as one job. Never a
    /// cut-off job shown as running, two of one key at once after the start, nor a person's job resumed as another account's.
    /// (The bulk queue's item and its scheduled search are the queue's rows: `track_intake`'s restart tests.)
    #[tokio::test]
    async fn jobs_read_back_after_a_restart_and_the_cut_off_say_so() {
        let d = folder("jr2");
        let file = d.join("journal.sqlite");
        let (import, typing) = {
            let before = fresh();
            before.attach_at(Arc::new(Journal::open(Some(&file)).unwrap()), T0).unwrap();
            let import = before.begin("import:lastfm", "alice", false).unwrap();
            import.step("Reading scrobbles", 120, Some(400));
            let typing = before.begin_keyed("discogs:type", "discogs:type", None).unwrap();
            typing.step("Typing records", 30, Some(300));
            let ids = (import.id(), typing.id());
            // The stop: nothing ends them.
            std::mem::forget(import);
            std::mem::forget(typing);
            ids
        };
        let journal = Arc::new(Journal::open(Some(&file)).unwrap());
        let rows = journal.jobs().unwrap();
        assert_eq!(rows.len(), 2, "every row reads back");
        let after = fresh();
        after.attach_at(journal.clone(), T0 + 600).unwrap();
        let alices = after.of_at("alice", T0 + 600);
        let cut = alices.iter().find(|t| t.id == import).expect("alice's import on her pages");
        assert_eq!((cut.finished, cut.error.as_deref()), (Some(T0 + 600), Some(CUT_OFF)), "it says it was cut off");
        assert!(after.of_at("bob", T0 + 600).is_empty(), "not another account's");
        let kept = journal.jobs().unwrap();
        assert!(kept.iter().all(|r| r.state != "running"), "no cut-off job running: {kept:?}");
        assert_eq!(kept.iter().find(|r| r.id == typing as i64).map(|r| r.state.as_str()), Some("cancelled"), "the pass goes on as itself");
        assert!(after.rows().is_empty(), "nothing shown as running");
        let again = after.begin_keyed("discogs:type", "discogs:type", None).unwrap();
        assert!(matches!(after.begin_keyed("discogs:type", "discogs:type", None), Err(Ok(t)) if t.id == again.id()), "one pass at once");
        assert!(again.id() > typing, "a new job, its id never given twice");
        drop(again);
        drop(journal);
        std::fs::remove_dir_all(&d).ok();
    }

    /// JR3: alice's second Last.fm import while hers runs is refused with tasks' words; bob's runs; the covers look of `al-42` asked
    /// twice and a background job of key `discogs:type` asked twice are each one job, the second asker following the first. Never
    /// two running jobs of one key, nor one account's job refusing another's.
    #[tokio::test]
    async fn identical_jobs_are_one() {
        let r = fresh();
        let alice = r.begin("import:lastfm", "alice", false).unwrap();
        assert_eq!(r.begin("import:lastfm", "alice", false).err().as_deref(), Some(RUNNING_ALREADY));
        let bob = r.begin("import:lastfm", "bob", false).unwrap();
        let look = r.begin_keyed("covers", "al-42", Some("root")).unwrap();
        let second = r.begin_keyed("covers", "al-42", Some("root"));
        assert!(matches!(&second, Err(Ok(t)) if t.id == look.id()), "the second asker follows the first");
        let typing = r.begin_keyed("discogs:type", "discogs:type", None).unwrap();
        assert!(matches!(r.begin_keyed("discogs:type", "discogs:type", None), Err(Ok(t)) if t.id == typing.id()));
        let running: Vec<Row> = r.rows();
        assert_eq!(running.len(), 4, "alice's, bob's, the look and the pass: {running:?}");
        drop((alice, bob, look, typing));
    }

    /// JR4: alice's import ended at t0; a restart at t0+600; at t0+1800 her pages still see it (the hour counts from its end, kept in
    /// its row), bob's see nothing of hers; bob may not stop root's Renumber. At t0+3600 it is gone.
    #[tokio::test]
    async fn a_finished_task_is_kept_its_hour_across_a_restart() {
        let d = folder("jr4");
        let file = d.join("journal.sqlite");
        let journal = Arc::new(Journal::open(Some(&file)).unwrap());
        journal.begin_job(&JobRow { id: 7, kind: "import:lastfm".into(), key: None, account: Some(AccountId::from_raw("alice")), preview: false, state: "done".into(), started: T0 - 300, finished: Some(T0), error: None, result: Some("{\"read\":400}".into()) }).unwrap();
        drop(journal);
        let r = fresh();
        r.attach_at(Arc::new(Journal::open(Some(&file)).unwrap()), T0 + 600).unwrap();
        let renumber = r.begin("renumber:al-42", "root", false).unwrap();
        let seen = r.of_at("alice", T0 + 1800);
        assert_eq!(seen.iter().map(|t| (t.id, t.finished, t.result.clone())).collect::<Vec<_>>(), [(7, Some(T0), Some(serde_json::json!({ "read": 400 })))]);
        assert!(r.of_at("bob", T0 + 1800).is_empty());
        assert!(!r.stop("bob", renumber.id()), "not his to stop");
        assert!(r.of_at("alice", T0 + 3600).is_empty(), "its hour is over");
        drop(renumber);
        std::fs::remove_dir_all(&d).ok();
    }

    /// JR5 (R10): 10,000 finished jobs over a month, 4 running; the journal's 8 file runs and 30 changes; an intake item. The pruner
    /// takes the finished rows older than their hour and nothing else. Never a running job pruned, a file run, a change or an intake
    /// item pruned by it.
    #[test]
    fn finished_jobs_are_pruned_and_nothing_else() {
        let journal = Arc::new(Journal::open(None).unwrap());
        journal
            .write(|tx| {
                for n in 0..10_000i64 {
                    let at = T0 - 30 * 86_400 + n * 259;
                    tx.begin_job(&JobRow { id: n + 1, kind: "import:file".into(), key: None, account: Some(AccountId::from_raw("alice")), preview: false, state: "done".into(), started: at - 10, finished: Some(at), error: None, result: None })?;
                }
                for n in 0..4i64 {
                    tx.begin_job(&JobRow { id: 20_000 + n, kind: "renumber:al-1".into(), key: None, account: Some(AccountId::from_raw("root")), preview: false, state: "running".into(), started: T0 - 86_400, finished: None, error: None, result: None })?;
                }
                let item = cratarr_store::intake::ItemRow { id: "ti-1".into(), kind: "bulk".into(), seq: 1, state: "queued".into(), asked_by: None, fields: serde_json::json!({}) };
                tx.keep_items("bulk", Some(1), &[(item, Vec::new())], &[])?;
                Ok(())
            })
            .unwrap();
        let run = cratarr_store::journal::FileRun { what: "types".into(), title: "T".into(), records: Vec::new(), files: Vec::new(), failed: Vec::new(), planned: Vec::new() };
        for n in 0..8 {
            journal.record_run(T0 - 20 * 86_400 + n, &run, None, 365 * 86_400).unwrap();
        }
        for n in 0..30 {
            journal.record_change(T0 - 3_600 + n, &cratarr_store::journal::Change::Renamed { from: "a".into(), to: "b".into(), playlist: None }, None).unwrap();
        }
        let r = fresh();
        *r.journal.lock().unwrap() = Some(journal.clone());
        let gone = r.prune(T0).unwrap();
        let left = journal.jobs().unwrap();
        assert!(left.iter().all(|j| j.finished.is_none_or(|f| f >= T0 - KEPT_SECS)), "every finished row past its hour gone");
        assert_eq!(left.iter().filter(|j| j.state == "running").count(), 4, "the running stay");
        assert_eq!(gone + left.len(), 10_004);
        assert_eq!(journal.file_runs_since(0).unwrap().len(), 8, "the file runs untouched");
        assert_eq!((1..=30).filter(|id| journal.change(*id).unwrap().is_some()).count(), 30, "the changes untouched");
        assert_eq!(journal.intake("bulk").unwrap().1.len(), 1, "the intake item untouched");
    }

    /// SCENARIOS-LOG LOG.3: a task that ends with an error the page shows is logged once, by the runner, as it ends: its kind, who
    /// began it (an account; a key, the request's asker; a schedule; Cratarr itself) and the exact words of its `error`. A refusal (an
    /// address Cratarr does not fetch from) at INFO, a failure at WARN; a task done says nothing here, and its handle dropped after its
    /// end adds no second line.
    #[tokio::test(start_paused = true)]
    async fn a_jobs_error_is_logged_once_by_the_runner() {
        use cratarr_store::app::reach::address::Refused;
        use cratarr_core::{serve::who::asked_by, serve::who::Asker};
        fn never() -> bool {
            false
        }
        let r = fresh();
        let log = cratarr_core::diagnostics::printed();
        // COU.21's address at home, refused in an account's run.
        r.begin("cover:al-1", "alice", false).unwrap().finish::<()>(Err(anyhow::Error::from(Refused::NotPublic)));
        // A release read failing, begun with a key.
        let key = Asker { who: "key Home Assistant".into(), device: "Home Assistant".into() };
        let read = asked_by(key, async { r.begin("record:read", "alice", false) }).await.unwrap();
        read.finish::<()>(Err(anyhow::anyhow!("MusicBrainz did not answer")));
        // Cratarr's own: one done, one refused by Discogs.
        r.begin_keyed("discogs:type", "al-2", None).ok().unwrap().finish(Ok(1));
        r.begin_keyed("references:lists", "al-3", None).ok().unwrap().finish::<()>(Err(anyhow::anyhow!("Discogs refused the read")));
        // A schedule's, failing on its tick.
        let due = std::sync::Arc::new(AtomicBool::new(true));
        let once = move || {
            let first = due.swap(false, Ordering::SeqCst);
            async move { first.then(|| ("al-9".to_string(), 9i64)) }
        };
        r.every("soulseek:check", Duration::from_secs(60), never, once, |_| async { Err::<(), _>(anyhow::anyhow!("The check could not read the file")) }).unwrap();
        tokio::time::sleep(Duration::from_secs(61)).await;
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
        let lines = log.lines();
        let of = |kind: &str| lines.iter().filter(|l| l.contains(&format!("kind=\"{kind}\""))).collect::<Vec<_>>();
        for (kind, level, by, words) in [
            ("cover:al-1", "INFO", "alice", "Cratarr fetches only from public addresses"),
            ("record:read", "WARN", "key Home Assistant", "MusicBrainz did not answer"),
            ("references:lists", "WARN", "Cratarr", "Discogs refused the read"),
            ("soulseek:check", "WARN", "schedule", "The check could not read the file"),
        ] {
            let said = of(kind);
            assert_eq!(said.len(), 1, "{kind}: once: {lines:#?}");
            assert_eq!(cratarr_core::diagnostics::level_of(said[0]), level, "{}", said[0]);
            assert!(said[0].contains(&format!("by=\"{by}\"")) && said[0].contains(words), "{kind}: by {by}, its words: {}", said[0]);
        }
        assert!(of("discogs:type").is_empty(), "a task done says nothing: {lines:#?}");
        let rows = log.rows();
        assert!(rows.iter().any(|r| r.area == "server" && r.fields["kind"] == "cover:al-1" && r.fields["reason"] == "Cratarr fetches only from public addresses"), "kept in Cratarr's own log: {rows:#?}");
    }
}
