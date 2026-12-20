//! One turn per outside service (TN: CU14, DI02 and DI03 as one; the owner's T1 and T2, 2026-11-17). Every question to a service
//! waits its turn, `apart` after the one before whoever asked it, and none goes while the service asked to be left alone. Its limit
//! answer (a 429, MusicBrainz's 503, AcoustID's code 14, GitHub's spent limit) holds every asker, those already waiting too (Y8),
//! for its Retry-After where it says (to its source's `longest`, PC3), else for the source's own default, doubling in a row up to its
//! cap; any other answer steps that run down a rung (PC1), and a hold only grows. The background's gap doubles with each limit
//! answer to a cap and narrows back a step an answer (O8, `hold::pace`); a person's keeps `apart`. Whoever asks can read until when it holds (`paused_until`), and an
//! asker with patience (a page's, MusicBrainz's background) is told so at once rather than held past it.
//!
//! And the one failure class (TN.1): what an error of any service comes to for whoever asked. A user's (another may serve), the
//! file's own, nothing there, the service away (no deadline), paused until when, or stuck until someone acts.
//!
//! slskd has no turn here: its turn is its lane (`slskd`, 0.17's round 1.3), where its "one operation at a time" 429 is slskd
//! busy, asked again, and never a limit answer.
//!
//! A server's turn keeps its hold in the journal's file, its source's row in `source_pauses` (RN's DI01; SCENARIOS-RN R4: one place
//! says a source's hold, where 0.17 kept `<source>:held_until` in the user data), and takes it up again at the start (`keep`), cut
//! to its cap: a restart asks nothing early.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use cratarr_store::intake::Pause;
use cratarr_store::journal::Journal;
use cratarr_domain::failures::{self, Failure, Trouble};
use cratarr_domain::hold::{Heard, Hold as HoldSet, Pace, Run, Waits, hear, jitter, pace};

use reqwest::StatusCode;
use reqwest::header::HeaderMap;
use tokio::time::Instant;

/// How a source is asked, and waited for when it asks to be left alone (OQ-T2 (a), TN.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// Its connection's name, as `reach` knows it.
    pub name: &'static str,
    /// Between two of its questions, whoever asks.
    pub apart: Duration,
    /// Its questions sent and not yet answered at once, at most (PC2: Picard's window, Wikimedia's etiquette): the next waits for
    /// an answer, so a slow source is not asked faster than it answers.
    pub at_once: usize,
    /// Its limit answer without a Retry-After holds it this long, doubling in a row up to `most` (as long as `first`: the same
    /// each time).
    pub first: Duration,
    pub most: Duration,
    /// The longest its own word may hold it (PC3): its Retry-After, a quota it says is spent, GitHub's reset, Bandcamp's bot check.
    /// The server's word takes precedence over the source's default up to this.
    pub longest: Duration,
    /// The statuses that are its limit answer (beside GitHub's 403 with none left, and AcoustID's code 14 under any status).
    pub limits: &'static [u16],
    /// When it is unreachable enough to hold (SCENARIOS-RN2 RN2.4): this many unreachable answers in a row within a window.
    pub unreachable: Unreachable,
}

/// A source's threshold of unreachability (RN2.4, CHECK-RN2 L2): `count` unreachable answers (a timeout, a refused connection, a 5xx
/// that is no limit answer) in a row, no other answer between, the first and the last within `within`. Reached, the turn holds as a
/// limit answer holds it: `first`, doubling at each probe that fails to `most`, kept in `source_pauses`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreachable {
    pub count: u32,
    pub within: Duration,
}

/// A quarter of an hour: the most several sources' limit answers hold, doubling, where they say nothing (TN.3).
pub const RETRY_AFTER_MOST: Duration = Duration::from_secs(15 * 60);
const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);

/// The services asked often (a page's, a pass's questions, each waiting at most its client's 20 s to 30 s): three unreachable answers
/// in a row within two minutes, so three timeouts asked one after another count, a single failure or two never holds, and a burst
/// an hour apart is no run. Reach's "failing" (three over five minutes, `reach::FAILURES`) is Health's word for the same trouble.
const OFTEN: Unreachable = Unreachable { count: 3, within: Duration::from_secs(120) };

/// MusicBrainz (S10, O5): one question a second from one address, a little more apart so two never fall in one second; its 503 (a
/// 429 alike) 5 s doubling to a minute, as built. Unreachable: `OFTEN` (the background pass asks it every two seconds).
pub const MUSICBRAINZ: Policy = Policy {
    name: "musicbrainz",
    apart: Duration::from_millis(1100),
    at_once: 1,
    first: Duration::from_secs(5),
    most: MINUTE,
    longest: HOUR,
    limits: &[429, 503],
    unreachable: OFTEN,
};
/// AcoustID (O6): three questions a second; its limit (a 429, or its code 14 under any status) a minute doubling to a quarter hour.
/// Unreachable: `OFTEN` (a fetch's checks ask it file after file).
pub const ACOUSTID: Policy =
    Policy { name: "acoustid", apart: Duration::from_millis(350), at_once: 3, first: MINUTE, most: RETRY_AFTER_MOST, longest: HOUR, limits: &[429], unreachable: OFTEN };
/// Discogs: its anonymous pace until a reply says its limit (`discogs::gap`); its 429 a minute doubling to a quarter hour.
/// Unreachable: `OFTEN` (its one scheduled job asks record after record, 30 s at most each).
pub const DISCOGS: Policy =
    Policy { name: "discogs", apart: Duration::from_millis(2450), at_once: 1, first: MINUTE, most: RETRY_AFTER_MOST, longest: HOUR, limits: &[429], unreachable: OFTEN };
/// Bandcamp (O4): a page a second; its 429 and 503 a minute each time; its bot check a day. Unreachable: `OFTEN`.
pub const BANDCAMP: Policy = Policy {
    name: "bandcamp",
    apart: Duration::from_secs(1),
    at_once: 1,
    first: MINUTE,
    most: MINUTE,
    longest: Duration::from_secs(86_400),
    limits: &[429, 503],
    unreachable: OFTEN,
};
/// GitHub's releases (UC01): its 429 a minute doubling to a quarter hour; its spent limit (a 403 with none left) until its reset,
/// an hour at most. Unreachable: three in a row within an hour, as it is asked seldom (a person's look for an update, a daily check):
/// two minutes would never see three.
pub const GITHUB: Policy = Policy {
    name: "github",
    apart: Duration::ZERO,
    at_once: 1,
    first: MINUTE,
    most: RETRY_AFTER_MOST,
    longest: HOUR,
    limits: &[429],
    unreachable: Unreachable { count: 3, within: Duration::from_secs(3600) },
};
/// Last.fm (O6): four questions a second; its rate limit (its error 29, in a body) a minute each time. Unreachable: `OFTEN`.
pub const LASTFM: Policy =
    Policy { name: "lastfm", apart: Duration::from_millis(250), at_once: 4, first: MINUTE, most: MINUTE, longest: HOUR, limits: &[], unreachable: OFTEN };

/// ListenBrainz (PC4): paced by its own word (its `X-RateLimit-*`, which its clients must read), one question at a time; its 429 a
/// minute doubling to a quarter hour. Unreachable: `OFTEN`.
pub const LISTENBRAINZ: Policy =
    Policy { name: "listenbrainz", apart: Duration::ZERO, at_once: 1, first: MINUTE, most: RETRY_AFTER_MOST, longest: HOUR, limits: &[429], unreachable: OFTEN };
/// Wikimedia (PC4, its API etiquette): one question at a time; its 429 and 503 (each with its Retry-After) a minute doubling to a
/// quarter hour. Its entity data is read whole, not through the action API, so no `maxlag` is sent. Unreachable: `OFTEN`.
pub const WIKIMEDIA: Policy =
    Policy { name: "wikimedia", apart: Duration::ZERO, at_once: 1, first: MINUTE, most: RETRY_AFTER_MOST, longest: HOUR, limits: &[429, 503], unreachable: OFTEN };
/// The Cover Art Archive (PC4): no rate limit of its own, so no gap; four open at once at most. Its 429 and 503 a minute doubling to a
/// quarter hour. Unreachable: `OFTEN`.
pub const COVERARTARCHIVE: Policy = Policy {
    name: "coverartarchive",
    apart: Duration::ZERO,
    at_once: 4,
    first: MINUTE,
    most: RETRY_AFTER_MOST,
    longest: HOUR,
    limits: &[429, 503],
    unreachable: OFTEN,
};
/// TheAudioDB (PC4): its free key's 30 questions a minute, one at a time; its 429 a minute doubling to a quarter hour. Unreachable:
/// `OFTEN`.
pub const THEAUDIODB: Policy =
    Policy { name: "theaudiodb", apart: Duration::from_secs(2), at_once: 1, first: MINUTE, most: RETRY_AFTER_MOST, longest: HOUR, limits: &[429], unreachable: OFTEN };
/// Spotify (PC4): its rolling 30 s window is unpublished, so paced by its 429 and its Retry-After, up to a day (its holds may run
/// hours); two open at once at most. Unreachable: `OFTEN`.
pub const SPOTIFY: Policy = Policy {
    name: "spotify",
    apart: Duration::ZERO,
    at_once: 2,
    first: MINUTE,
    most: RETRY_AFTER_MOST,
    longest: Duration::from_secs(86_400),
    limits: &[429],
    unreachable: OFTEN,
};
/// Deezer (the owner, 2026-12-20: a Discover card's thirty seconds): its public API's fifty questions in five seconds, so one
/// every 250 ms at most, two open at once; its 429 a minute doubling to a quarter hour. Askable only while someone waits (a card's
/// play), so a page's patience beside it. Unreachable: `OFTEN`.
pub const DEEZER: Policy =
    Policy { name: "deezer", apart: Duration::from_millis(250), at_once: 2, first: MINUTE, most: RETRY_AFTER_MOST, longest: HOUR, limits: &[429], unreachable: OFTEN };

/// Every source's policy.
const POLICIES: [&Policy; 12] = [&MUSICBRAINZ, &ACOUSTID, &DISCOGS, &BANDCAMP, &GITHUB, &LASTFM, &LISTENBRAINZ, &WIKIMEDIA, &COVERARTARCHIVE, &THEAUDIODB, &SPOTIFY, &DEEZER];

/// A source's policy, by its connection's name.
pub fn policy(name: &str) -> Option<&'static Policy> {
    POLICIES.into_iter().find(|p| p.name == name)
}

/// Where 0.17 kept a source's hold across a restart (OQ-T3): the user data's server choice `<source>:held_until`, epoch seconds
/// ("": none). Read once, by 0.18's step (its `pauses` part, SCENARIOS-RN DM5), which moves each into `source_pauses`.
pub fn held_choice(source: &str) -> String {
    format!("{source}:held_until")
}

/// Every source with a turn of the server's own, by its connection's name: those whose kept holds 0.18's step moves (DM5).
pub const KEPT: [&str; 6] = ["musicbrainz", "acoustid", "bandcamp", "discogs", "lastfm", "github"];

/// This server's own key for its jitter (PC4): drawn once from the operating system's random source as it starts.
fn server_key() -> u64 {
    static KEY: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *KEY.get_or_init(|| {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).expect("the operating system's random source");
        u64::from_le_bytes(b)
    })
}

/// How far a hold of `wait` on the turn named `name` ends later on this server (PC4, `hold::jitter`).
fn late(name: &str, wait: Duration) -> Duration {
    Duration::from_millis(jitter(wait.as_millis() as u64, server_key() ^ key_of(name)))
}

/// Tests: `late` for `policy`'s turn, so a test says when this server's hold ends (its key drawn as it starts).
#[cfg(any(test, feature = "test-utils"))]
pub fn late_for_tests(policy: &Policy, wait: Duration) -> Duration {
    late(policy.name, wait)
}

/// A name's key, the same each run.
fn key_of(name: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    name.hash(&mut h);
    h.finish()
}

/// The wait a limit answer's Retry-After asks (TN.2): its seconds, or the HTTP date it names, from `now` (epoch s). None where it is
/// absent, 0, negative, past or neither (the source's default then); `most` (its source's `longest`, PC3) at most. Pure.
pub fn retry_after(headers: &HeaderMap, now: i64, most: Duration) -> Option<Duration> {
    let said = headers.get(reqwest::header::RETRY_AFTER)?.to_str().ok()?.trim();
    let secs = match said.parse::<i64>() {
        Ok(secs) => secs,
        Err(_) => http_date(said)? - now,
    };
    (secs > 0).then(|| Duration::from_secs(secs as u64).min(most))
}

/// A server's own word on its quota (PC3): how many questions are left, and within how long they come back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quota {
    pub left: u64,
    pub within: Duration,
}

/// The quota an answer says, whatever its form (PC3): the IETF draft's `RateLimit` (draft-ietf-httpapi-ratelimit-headers: each
/// item's `a` left and `w` window, its most restrictive item), else `X-RateLimit-Remaining` with `X-RateLimit-Reset-In` (seconds,
/// ListenBrainz's) or `X-RateLimit-Reset` (epoch seconds; seconds where it is smaller than a day). None where it says none, or
/// says it malformed: the fields are never assumed. Pure.
pub fn quota_said(headers: &HeaderMap, now: i64) -> Option<Quota> {
    let text = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).map(str::trim);
    if let Some(field) = text("ratelimit") {
        let items = field.split(',').filter_map(|item| {
            let param = |key: &str| item.split(';').skip(1).find_map(|p| p.trim().strip_prefix(key)?.strip_prefix('=')?.parse::<u64>().ok());
            Some(Quota { left: param("a")?, within: Duration::from_secs(param("w")?) })
        });
        return items.max_by_key(|q| spread(*q).unwrap_or(Duration::MAX));
    }
    let left = text("x-ratelimit-remaining")?.parse::<u64>().ok()?;
    let within = match text("x-ratelimit-reset-in") {
        Some(secs) => secs.parse::<u64>().ok()?,
        None => {
            let reset = text("x-ratelimit-reset")?.parse::<i64>().ok()?;
            if reset < 86_400 { reset.max(0) as u64 } else { (reset - now).max(0) as u64 }
        }
    };
    Some(Quota { left, within: Duration::from_secs(within) })
}

/// How far apart a quota's questions go so none goes beyond it within its window (PC3): its window shared among those left. None
/// where it is spent: held for its window.
pub fn spread(q: Quota) -> Option<Duration> {
    (q.left > 0).then(|| q.within / q.left.min(u64::from(u32::MAX)) as u32)
}

/// An HTTP date as senders write it ("Wed, 21 Oct 2026 07:28:00 GMT", RFC 9110's IMF-fixdate), epoch seconds. Pure.
fn http_date(s: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (_, rest) = s.split_once(", ")?;
    let parts: Vec<&str> = rest.split(' ').collect();
    let [day, month, year, time, "GMT"] = parts[..] else { return None };
    let month = MONTHS.iter().position(|m| *m == month)? + 1;
    if day.len() != 2 || year.len() != 4 {
        return None;
    }
    let start = super::requests_turn::release_day(&format!("{year}-{month:02}-{day}"))?;
    let hms: Vec<i64> = time.split(':').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    let [h, m, s] = hms[..] else { return None };
    ((0..24).contains(&h) && (0..60).contains(&m) && (0..61).contains(&s)).then_some(start + h * 3600 + m * 60 + s)
}

/// Whether an answer is `p`'s source asking to be left alone (TN.1), and for how long it said: nothing said (its default then),
/// its Retry-After, or GitHub's reset (to its `longest`). None: no limit answer. Pure.
pub fn limit_said(p: &Policy, status: StatusCode, headers: &HeaderMap, now: i64) -> Option<Option<Duration>> {
    if p.name == GITHUB.name && status == StatusCode::FORBIDDEN {
        let number = |name: &str| headers.get(name)?.to_str().ok()?.trim().parse::<i64>().ok();
        if number("x-ratelimit-remaining") != Some(0) {
            return None;
        }
        return Some(number("x-ratelimit-reset").map(|at| at - now).filter(|w| *w > 0).map(|w| Duration::from_secs(w as u64).min(p.longest)));
    }
    // Retry-After first (the draft's rule), else a spent quota's window.
    let spent = || quota_said(headers, now).filter(|q| q.left == 0 && !q.within.is_zero()).map(|q| q.within.min(p.longest));
    p.limits.contains(&status.as_u16()).then(|| retry_after(headers, now, p.longest).or_else(spent))
}

/// What an answer of `p`'s source is to its turn (RN2.4): its limit answer, for how long it said (`limit_said`); unreachable, a 5xx
/// that is no limit answer (a timeout or a refused connection has no status: `unreachable`); else answered. A limit answer is never
/// unreachable, nor the reverse. Pure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Limit(Option<Duration>),
    Unreachable,
    Answered,
}

pub fn answer_of(p: &Policy, status: StatusCode, headers: &HeaderMap, now: i64) -> Answer {
    match limit_said(p, status, headers, now) {
        Some(said) => Answer::Limit(said),
        None if status.is_server_error() => Answer::Unreachable,
        None => Answer::Answered,
    }
}

/// Whether an error is its source out of reach (RN2.4): a timeout or a connection that could not be made, anywhere in its causes.
pub fn unreachable(e: &anyhow::Error) -> bool {
    e.chain().any(|cause| cause.downcast_ref::<reqwest::Error>().is_some_and(|r| r.is_timeout() || r.is_connect()))
}

/// A turn's trouble while it holds (HL.1's row, read from the hold): since when its source has been in trouble (the first answer of
/// the run that holds it), until when it holds, and whether it holds for unreachability rather than a limit answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Out {
    pub since: i64,
    pub until: i64,
    pub unreachable: bool,
}

/// A source's questions in turn, whoever asks (S10, O6, TN), each `apart` after the one before: a page, a pass and a fetch asking
/// at once share the source between them, which a sleep of each caller's own could not. They go in the order they came, but for the
/// background asker's (`behind`, MusicBrainz's): one of those goes only when no other question waits, so a page asking meanwhile goes
/// first, however long the pass. The wait is before a question, not after it, so one asked after a quiet while goes at once. None
/// goes while the source is held (`heard`), those already waiting too (Y8).
pub struct Turn {
    policy: Policy,
    /// Between two of its questions now (ms): its policy's, or what the source last said its limit is (Discogs', TN.4).
    apart: AtomicU64,
    /// Between two of its questions as its last answer's quota says (ms, PC3: `quota_said`, `spread`); none said, 0.
    said_apart: AtomicU64,
    /// The background's gap (ms, O8): widened by limit answers, narrowed back by answers; under `apart`, `apart`.
    paced: AtomicU64,
    /// Its questions open (PC2): a permit each, from its turn until its answer is heard, `at_once` at most.
    open: tokio::sync::Semaphore,
    /// When the last question went; none before the first. The next goes `apart` after it.
    last: tokio::sync::Mutex<Option<Instant>>,
    /// Questions waiting that are not the background's.
    waiting: AtomicUsize,
    /// Told when none waits any more.
    quiet: tokio::sync::Notify,
    /// Its runs of limit answers and of unreachable ones, and since when it has been in trouble, as the pure core decides them
    /// (`cratarr_domain::hold`: TN.3, RN2.4).
    run: std::sync::Mutex<Run>,
    held: std::sync::Mutex<Option<Hold>>,
    /// Its run of limit answers as the log says it (O6): how many in a row, and how long they held in all (s). Said once, when an
    /// answer ends it.
    refusals: std::sync::Mutex<(u32, u64)>,
    /// Where its hold is kept across a restart (OQ-T3, R4): the journal's file, for the server's own turns (`keep`).
    kept: std::sync::Mutex<Option<Arc<Journal>>>,
}

/// A turn's hold.
#[derive(Debug, Clone, Copy)]
struct Hold {
    /// The instant no question goes before.
    at: Instant,
    /// The same as epoch seconds: what an asker is told.
    until: i64,
    /// A deadline of the source's own (`hold_until`: Bandcamp's bot check's day), not a limit answer's.
    own: bool,
    /// Set for its unreachability (RN2.4), not for a limit answer.
    unreachable: bool,
}

/// A question open (PC2): taken in its turn, kept until its answer is heard; one fewer of its turn's `at_once` while it lives.
pub struct Asking<'t> {
    /// Its place in the turn, given back as it drops.
    _place: Option<tokio::sync::SemaphorePermit<'t>>,
}

impl Asking<'_> {
    /// A question to a source with no turn: nothing counted.
    pub fn unpaced() -> Self {
        Asking { _place: None }
    }
}

/// A question waiting that is not the background's, counted while it waits, a question dropped meanwhile too.
struct Waiting<'t>(&'t Turn);

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        if self.0.waiting.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.0.quiet.notify_waiters();
        }
    }
}

impl Turn {
    pub const fn new(policy: Policy) -> Self {
        Self {
            policy,
            apart: AtomicU64::new(policy.apart.as_millis() as u64),
            said_apart: AtomicU64::new(0),
            paced: AtomicU64::new(0),
            open: tokio::sync::Semaphore::const_new(policy.at_once),
            last: tokio::sync::Mutex::const_new(None),
            waiting: AtomicUsize::new(0),
            quiet: tokio::sync::Notify::const_new(),
            run: std::sync::Mutex::new(Run { limit: None, out: 0, out_since: None, out_wait: None, since: None }),
            held: std::sync::Mutex::new(None),
            refusals: std::sync::Mutex::new((0, 0)),
            kept: std::sync::Mutex::new(None),
        }
    }

    /// Its policy (OS4: read through `outside::SERVICES`).
    pub fn policy(&self) -> &Policy {
        &self.policy
    }

    /// Its questions `apart` apart from the next on (Discogs' limit as its answers say it, TN.4).
    pub fn set_apart(&self, apart: Duration) {
        self.apart.store(apart.as_millis() as u64, Ordering::Relaxed);
    }

    /// Its gap now, as Settings shows it (EQ1): `apart`.
    pub fn apart_now(&self) -> Duration {
        self.apart(false)
    }

    /// The background's gap now, as Settings shows a pass's pace (O8).
    pub fn background_apart_now(&self) -> Duration {
        self.apart(true)
    }

    /// Its gap now: its pace, and the background's widened after limit answers and narrowed back answer by answer (O8,
    /// `hold::pace`), never under what its last answer's quota says (PC3).
    fn apart(&self, behind: bool) -> Duration {
        let floor = self.apart.load(Ordering::Relaxed);
        let paced = if behind { self.paced.load(Ordering::Relaxed).max(floor) } else { floor };
        Duration::from_millis(paced.max(self.said_apart.load(Ordering::Relaxed)))
    }

    /// Waits for a question's turn and takes it, a hold waited out however long.
    pub async fn turn(&self) {
        self.take(false).await;
    }

    /// Waits for a question's turn (the background's `behind` any other) and takes it, a hold waited out however long.
    pub async fn take(&self, behind: bool) {
        let _ = self.taken(behind, None).await;
    }

    /// As `take`, but a hold out past `patience` from now is not waited for (OQ-T1 (a)): the asker is told until when at once, and
    /// so too when one comes while it waits.
    pub async fn take_within(&self, behind: bool, patience: Duration) -> Result<(), Paused> {
        self.taken(behind, Some(Instant::now() + patience)).await.map(drop)
    }

    /// As `take` (`take_within`, with `patience`), the question kept open until the `Asking` is dropped, once its answer is heard
    /// (PC2): the gate's.
    pub async fn open(&self, behind: bool, patience: Option<Duration>) -> Result<Asking<'_>, Paused> {
        self.taken(behind, patience.map(|p| Instant::now() + p)).await
    }

    /// `take`, refusing a hold out past `by`. One `behind` waits while another waits, and holds no place in the line while it sleeps:
    /// woken, it looks again, so a question that came meanwhile goes before it. Its gap out, it waits for a question open to be
    /// answered where `at_once` are (PC2), then looks again: the answer may have held it. One `behind` holds no permit while it waits
    /// for one either.
    #[allow(clippy::await_holding_invalid_type, reason = "the sources' turns: one request at a time per source, paced (clients::turn)")]
    async fn taken(&self, behind: bool, by: Option<Instant>) -> Result<Asking<'_>, Paused> {
        let past = |held: Option<Instant>| matches!((by, held), (Some(by), Some(held)) if held > by);
        if !behind {
            self.waiting.fetch_add(1, Ordering::SeqCst);
            let _waiting = Waiting(self);
            let mut last = self.last.lock().await;
            let mut open = None;
            // The turn's own instant and the hold's, looked at again on waking: a hold set meanwhile holds on (Y8), a pace said
            // meanwhile paces (TN.4), an answer heard meanwhile holds or slows it (PC1).
            loop {
                let held = self.held_at();
                if past(held) {
                    return Err(self.paused());
                }
                match last.map(|l| l + self.apart(false)).max(held).filter(|at| *at > Instant::now()) {
                    Some(at) => tokio::time::sleep_until(at).await,
                    None if open.is_none() => open = Some(self.open.acquire().await.expect("a turn's questions are never closed")),
                    None => break,
                }
            }
            *last = Some(Instant::now());
            return Ok(Asking { _place: open });
        }
        loop {
            let quiet = self.quiet.notified();
            if self.waiting.load(Ordering::SeqCst) > 0 {
                quiet.await;
                continue;
            }
            let mut last = self.last.lock().await;
            let held = self.held_at();
            if past(held) {
                return Err(self.paused());
            }
            match last.map(|l| l + self.apart(true)).max(held) {
                Some(at) if at > Instant::now() => {
                    drop(last);
                    tokio::time::sleep_until(at).await;
                }
                _ if self.waiting.load(Ordering::SeqCst) > 0 => {}
                _ => match self.open.try_acquire() {
                    Ok(open) => {
                        *last = Some(Instant::now());
                        return Ok(Asking { _place: Some(open) });
                    }
                    Err(_) => {
                        drop(last);
                        drop(self.open.acquire().await);
                    }
                },
            }
        }
    }

    /// An answer heard (TN.3, O5): its limit (`limit`) holds every asker, those already waiting too, for `said` (its Retry-After or
    /// reset, capped) where it said, else for the source's default, `first` doubling in a row to `most`; any other answer steps the
    /// run down a rung (PC1). Held at once, not behind the questions waiting for the turn's lock. The wait, after a limit answer.
    pub fn heard(&self, limit: bool, said: Option<Duration>) -> Option<Duration> {
        let heard = if limit { Heard::Limit { said: said.map(|d| d.as_secs() + u64::from(d.subsec_nanos() > 0)) } } else { Heard::Answered };
        let hold = self.hear(heard);
        let mut refusals = self.refusals.lock().unwrap_or_else(|p| p.into_inner());
        let Some(hold) = hold else {
            // An answer ends the run: one line for it (O6), not one per refusal.
            if let (times @ 1.., secs) = std::mem::take(&mut *refusals) {
                tracing::warn!(target: "connections", source = self.policy.name, times, secs, "a source asked Cratarr to wait: its questions waited, then went on");
            }
            return None;
        };
        let wait = Duration::from_secs(hold.wait);
        *refusals = (refusals.0 + 1, refusals.1 + hold.wait);
        drop(refusals);
        self.hold_as(wait, false);
        tracing::debug!(target: "connections", source = self.policy.name, secs = wait.as_secs(), "a source asked Cratarr to wait: its questions wait");
        Some(wait)
    }

    /// An unreachable answer heard (RN2.4): a timeout, a refused connection, a 5xx that is no limit answer. Counted in a row; at its
    /// policy's threshold within its window, the turn holds every asker as a limit answer would, `first` doubling at each probe that
    /// fails to `most`, kept in `source_pauses`. The pause, where it holds.
    pub fn heard_unreachable(&self) -> Option<Paused> {
        let hold = self.hear(Heard::Unreachable)?;
        let wait = Duration::from_secs(hold.wait);
        self.hold_as(wait, true);
        tracing::warn!(target: "connections", source = self.policy.name, secs = wait.as_secs(), "a source could not be reached: its questions wait");
        Some(self.paused())
    }

    /// An error a question to its source ended in (RN2.4): where it is the source out of reach (`unreachable`: a timeout, a refused
    /// connection), heard as an unreachable answer. The pause, where it now holds; the error is the asker's to tell otherwise.
    pub fn heard_error(&self, e: &anyhow::Error) -> Option<Paused> {
        if unreachable(e) { self.heard_unreachable() } else { None }
    }

    /// An answer through the pure core (`cratarr_domain::hold::hear`), its run kept: the hold it sets, if any.
    fn hear(&self, heard: Heard) -> Option<HoldSet> {
        let p = &self.policy;
        let waits = Waits { first: p.first.as_secs(), most: p.most.as_secs(), count: p.unreachable.count, within: p.unreachable.within.as_secs() };
        let mut run = self.run.lock().unwrap_or_else(|p| p.into_inner());
        let (next, hold) = hear(&run, heard, cratarr_store::app::moment::now_secs(), &waits);
        *run = next;
        // The background's pace (O8), from the turn's floor now.
        let p = Pace::of(self.apart.load(Ordering::Relaxed));
        self.paced.store(pace(self.paced.load(Ordering::Relaxed), heard, &p), Ordering::Relaxed);
        hold
    }

    /// Its trouble while it holds (HL.1's row): since when, until when, and why; none while it holds nothing. A hold of its own
    /// (Bandcamp's bot check) is no trouble of this kind: Health says it as it does.
    pub fn out(&self) -> Option<Out> {
        let held = self.held.lock().unwrap_or_else(|p| p.into_inner()).filter(|h| h.at > Instant::now() && !h.own)?;
        let since = self.run.lock().unwrap_or_else(|p| p.into_inner()).since.unwrap_or_else(cratarr_store::app::moment::now_secs);
        Some(Out { since, until: held.until, unreachable: held.unreachable })
    }

    /// Its limit answer heard (`heard`), for `said`: the pause, to tell whoever asked.
    pub fn limited(&self, said: Option<Duration>) -> Paused {
        self.heard(true, said);
        self.paused()
    }

    /// An answer's status and headers heard (`limit_said`, `heard`): its limit answer the pause, to tell whoever asked.
    pub fn heard_answer(&self, status: StatusCode, headers: &HeaderMap) -> Result<(), Paused> {
        match answer_of(&self.policy, status, headers, cratarr_store::app::moment::now_secs()) {
            Answer::Limit(said) => Err(self.limited(said)),
            Answer::Unreachable => self.heard_unreachable().map_or(Ok(()), Err),
            Answer::Answered => {
                self.heard_quota(headers);
                self.heard(false, None);
                Ok(())
            }
        }
    }

    /// The quota an answer says (PC3): its questions spread over it from the next on; spent, held for its window (to its
    /// `longest`); none said, paced as its policy says again.
    fn heard_quota(&self, headers: &HeaderMap) {
        let quota = quota_said(headers, cratarr_store::app::moment::now_secs());
        let said = quota.and_then(spread).map_or(Duration::ZERO, |d| d.min(self.policy.longest));
        self.said_apart.store(said.as_millis() as u64, Ordering::Relaxed);
        if let Some(q) = quota.filter(|q| q.left == 0 && !q.within.is_zero()) {
            self.hold_for(q.within.min(self.policy.longest));
        }
    }

    /// No question for `wait`, whoever asks (a limit answer's, or Discogs' moving minute spent): a later hold set already stays (a
    /// hold only grows). Kept where the turn is (OQ-T3).
    pub fn hold_for(&self, wait: Duration) {
        self.hold_as(wait, false);
    }

    /// `hold_for`, said as for its unreachability (RN2.4) or not. Its end moved on by its jitter (PC4, `hold::jitter`: the
    /// server's own, by its source), so askers held together do not all ask again at once; the asker is told the hold as said.
    fn hold_as(&self, wait: Duration, unreachable: bool) {
        let at = Instant::now() + wait + late(self.policy.name, wait);
        let until = cratarr_store::app::moment::now_secs() + wait.as_secs() as i64 + i64::from(wait.subsec_nanos() > 0);
        if self.grow(Hold { at, until, own: false, unreachable }) {
            self.keep_until(None, Some(until));
        }
    }

    /// No question until `until` (epoch s), whoever asks: a deadline of the source's own (Bandcamp's bot check's day), not waited
    /// out by an asker's patience. A later hold set already stays. Kept in `ud` where given, else where the turn is (OQ-T3).
    pub fn hold_until(&self, until: i64, ud: Option<&Journal>) {
        let now = cratarr_store::app::moment::now_secs();
        if until <= now {
            return;
        }
        self.grow(Hold { at: Instant::now() + Duration::from_secs((until - now) as u64), until, own: true, unreachable: false });
        let kept = self.held.lock().unwrap_or_else(|p| p.into_inner()).map(|h| h.until);
        self.keep_until(ud, kept);
    }

    /// The hold `h` set where it ends later than the one there (a hold only grows): whether it was.
    fn grow(&self, h: Hold) -> bool {
        let mut held = self.held.lock().unwrap_or_else(|p| p.into_inner());
        let later = held.is_none_or(|was| was.at < h.at);
        if later {
            *held = Some(h);
        }
        later
    }

    /// Its hold lifted, the run of limit answers over (Bandcamp switched on again, V8): asked again at once, in memory and in the
    /// journal `ud` where given, else where the turn is kept, so a restart takes up nothing.
    pub fn lift(&self, ud: Option<&Journal>) {
        *self.held.lock().unwrap_or_else(|p| p.into_inner()) = None;
        *self.run.lock().unwrap_or_else(|p| p.into_inner()) = Run::default();
        // Its last question forgotten too, so the next goes at once (an asker waiting now holds it, and goes at the gap it took).
        // A static turn's last question may be on another clock: a paused test's, ahead of every other's.
        if let Ok(mut last) = self.last.try_lock() {
            *last = None;
        }
        self.keep_until(ud, None);
    }

    /// Until when (epoch s) its own hold (`hold_until`) holds at `now`, where it does. Never longer than its `longest` from `now`
    /// (U11): one set while the clock ran ahead is cut to that as it is read, and held so.
    pub fn own_until(&self, now: i64) -> Option<i64> {
        let mut held = self.held.lock().unwrap_or_else(|p| p.into_inner());
        let h = held.as_mut().filter(|h| h.own)?;
        let most = now + self.policy.longest.as_secs() as i64;
        if h.until > most {
            h.at = h.at.checked_sub(Duration::from_secs((h.until - most) as u64)).unwrap_or(h.at);
            h.until = most;
        }
        (h.until > now).then_some(h.until)
    }

    /// Its holds kept in the journal's file from now on (OQ-T3, R4), the one kept before a restart taken up first (`take_up`): at
    /// the start.
    pub fn keep(&self, journal: Arc<Journal>) {
        self.take_up(&journal);
        *self.kept.lock().unwrap_or_else(|p| p.into_inner()) = Some(journal);
    }

    /// The hold kept in the journal's file before a restart taken up (OQ-T3, R4), so nothing is asked of the source before it is out:
    /// never longer than its `longest` from now (V8), one kept while the clock ran ahead cut to that, in its row too, and never
    /// lengthened. Its row says whether it is the source's own deadline (Bandcamp's day): a server's word may hold for as long
    /// (PC3). Until when it holds.
    pub fn take_up(&self, journal: &Journal) -> Option<i64> {
        let kept = match journal.pause(self.policy.name) {
            Ok(p) => p?,
            Err(e) => {
                tracing::warn!(target: "connections", source = self.policy.name, "a source's kept hold not read: {e:#}");
                return None;
            }
        };
        let now = cratarr_store::app::moment::now_secs();
        let until = kept.until.min(now + self.policy.longest.as_secs() as i64);
        if until < kept.until
            && let Err(e) = journal.set_pause(&Pause { until, ..kept.clone() })
        {
            tracing::warn!(target: "connections", source = self.policy.name, "a hold cut to its cap is not kept for a restart: {e:#}");
        }
        if until <= now {
            return None;
        }
        let own = kept.own;
        // Kept for its unreachability (its row's why says so): read again as such, its trouble since the start.
        let unreachable = !own && kept.why.as_deref() == Some(self.why(false, true).as_str());
        self.grow(Hold { at: Instant::now() + Duration::from_secs((until - now) as u64), until, own, unreachable });
        self.run.lock().unwrap_or_else(|p| p.into_inner()).since.get_or_insert(now);
        tracing::info!(target: "connections", source = self.policy.name, until, "a source's hold kept across the restart: its questions wait");
        Some(until)
    }

    /// Its hold's deadline (none: lifted) kept for a restart in its row (R4), in the journal `ud` where given, else where the turn is
    /// kept; nowhere otherwise. A hold only grows: a shorter one leaves the row as it is.
    fn keep_until(&self, ud: Option<&Journal>, until: Option<i64>) {
        let kept = self.kept.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let Some(journal) = ud.or(kept.as_deref()) else { return };
        let (own, unreachable) = self.held.lock().unwrap_or_else(|p| p.into_inner()).map_or((false, false), |h| (h.own, h.unreachable));
        let written = match until {
            Some(until) => journal.keep_pause(&Pause { source: self.policy.name.to_string(), until, why: Some(self.why(own, unreachable)), own }).map(drop),
            None => journal.lift_pause(self.policy.name),
        };
        if let Err(e) = written {
            tracing::warn!(target: "connections", source = self.policy.name, "a source's hold is not kept for a restart: {e:#}");
        }
    }

    /// Why it holds, as its row says (AC4: the hold's own words): its source asked Cratarr to wait, could not be reached (RN2.4), or
    /// Bandcamp's check.
    fn why(&self, own: bool, unreachable: bool) -> String {
        if own && self.policy.name == BANDCAMP.name {
            return "Bandcamp asked for a browser check".into();
        }
        if unreachable {
            return format!("{} could not be reached", cratarr_store::app::reach::label(self.policy.name));
        }
        Paused { source: self.policy.name, until: 0 }.to_string()
    }

    /// Its source's connection name.
    pub fn source(&self) -> &'static str {
        self.policy.name
    }

    /// The instant its hold ends, where one was set.
    pub fn held_at(&self) -> Option<Instant> {
        self.held.lock().unwrap_or_else(|p| p.into_inner()).map(|h| h.at)
    }

    /// Until when it holds (epoch s), while it does.
    pub fn paused_until(&self) -> Option<i64> {
        self.held.lock().unwrap_or_else(|p| p.into_inner()).filter(|h| h.at > Instant::now()).map(|h| h.until)
    }

    /// The pause it holds for, as the error an asker is told: its source, and until when.
    pub fn paused(&self) -> Paused {
        let until = self.held.lock().unwrap_or_else(|p| p.into_inner()).map_or_else(cratarr_store::app::moment::now_secs, |h| h.until);
        Paused { source: self.policy.name, until }
    }
}

/// Tests: a turn's hold as it was, to put back (`switches::TEST_STATE`'s rule for the state the process shares).
#[cfg(any(test, feature = "test-utils"))]
pub struct Held(Option<Hold>);

#[cfg(any(test, feature = "test-utils"))]
impl Turn {
    pub fn as_held(&self) -> Held {
        Held(*self.held.lock().unwrap_or_else(|p| p.into_inner()))
    }

    pub fn put_back(&self, was: Held) {
        *self.held.lock().unwrap_or_else(|p| p.into_inner()) = was.0;
    }
}

/// A source asked to be left alone, until when (epoch s) (TN.1): raised where its limit answer is heard, and to whoever its turn
/// refuses meanwhile. It says nothing of what was asked for: no user, file or record is held against for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paused {
    pub source: &'static str,
    pub until: i64,
}

impl std::fmt::Display for Paused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} asked Cratarr to wait", cratarr_store::app::reach::label(self.source))
    }
}

impl std::error::Error for Paused {}

/// A source's refusal by its status, in its own words (Bandcamp's "Bandcamp answered 404 Not Found", AcoustID's or GitHub's): read
/// by its status (TN.1).
#[derive(Debug)]
pub struct Refused {
    pub source: &'static str,
    pub status: StatusCode,
    words: String,
}

impl Refused {
    pub fn new(source: &'static str, status: StatusCode, words: String) -> Self {
        Self { source, status, words }
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.words)
    }
}

impl std::error::Error for Refused {}

/// What cannot go on until someone acts (TN.1): no list to judge a record by, no library to put it in. Reads as why.
#[derive(Debug)]
pub struct Stuck(pub String);

impl std::fmt::Display for Stuck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Stuck {}

/// What an error comes to (TN.1), now.
pub fn class(e: &anyhow::Error) -> Failure {
    class_at(e, cratarr_store::app::moment::now_secs())
}

/// What an error comes to at `now` (epoch s), by the first of its causes one of the services' kinds names. Pure.
pub fn class_at(e: &anyhow::Error, now: i64) -> Failure {
    e.chain().find_map(|cause| class_of(cause, now)).unwrap_or(Failure::Other)
}

/// What a page shows of an error (the owner, 2026-12-06 for holds, 2026-12-07 for failures: one rule): the words of the first cause
/// a kind of trouble names, its source and its trouble where it is a source away or pausing (`failures::said`), else that cause's
/// own words; an error no kind names, its outermost words. Never the chain beneath (an address, a path, the system's own error):
/// the log keeps it.
pub fn said(e: &anyhow::Error) -> String {
    said_at(e, cratarr_store::app::moment::now_secs())
}

/// `said` at `now` (epoch s). Pure.
pub fn said_at(e: &anyhow::Error, now: i64) -> String {
    let Some((cause, trouble)) = e.chain().find_map(|c| trouble_of(c).map(|t| (c, t))) else { return e.to_string() };
    match cratarr_domain::failures::class(trouble.clone(), now) {
        Failure::Away(words) => words,
        // A pause by its source (a limit answer, a turn's `Paused`, AcoustID's): "… asked Cratarr to wait", as the cause says it.
        Failure::Paused { .. } => cratarr_domain::failures::said(&trouble).unwrap_or_else(|| cause.to_string()),
        _ => match cause.downcast_ref::<reqwest::Error>() {
            Some(r) => {
                use cratarr_store::app::reach::{label, name_of, trouble_words};
                trouble_words(label(r.url().and_then(name_of).unwrap_or_default()), r)
            }
            None => cause.to_string(),
        },
    }
}

/// One cause's class, where it is one of the kinds the services or the fetchers raise: its trouble (`trouble_of`), decided by
/// the one rule (`failures::class`). Pure.
fn class_of(cause: &(dyn std::error::Error + 'static), now: i64) -> Option<Failure> {
    trouble_of(cause).map(|t| failures::class(t, now))
}

/// A service's hold for its limit answer, by its name (its policy's first, else a minute), and whether its 503 is one
/// (MusicBrainz's).
fn limit_of(source: Option<&'static str>) -> (i64, bool) {
    (source.and_then(policy).map_or(MINUTE, |p| p.first).as_secs() as i64, source == Some(MUSICBRAINZ.name))
}

/// The trouble a cause names: the turns' own kinds here, the rest as every side reads them (`reach::trouble_of`).
fn trouble_of(cause: &(dyn std::error::Error + 'static)) -> Option<Trouble> {
    let said = || cause.to_string();
    if let Some(p) = cause.downcast_ref::<Paused>() {
        return Some(Trouble::Paused { until: p.until });
    }
    // Bandcamp's bot check: left alone a day (O4).
    if cause.is::<crate::bandcamp::NotRead>() {
        return Some(Trouble::HeldFor { secs: BANDCAMP.longest.as_secs() as i64 });
    }
    // The gate's AcoustID not asked: its pause where AcoustID asked to be left alone, else away.
    if let Some(n) = cause.downcast_ref::<super::track_fetch_turn::NotAsked>() {
        return Some(Trouble::NotAsked { until: n.1, said: said() });
    }
    if cause.is::<super::references_turn::SwitchedOff>() {
        return Some(Trouble::Unreachable { said: said() });
    }
    if cause.is::<super::track_fetch_turn::Unfit>() {
        return Some(Trouble::File);
    }
    if cause.is::<Stuck>() {
        return Some(Trouble::Stuck);
    }
    if let Some(p) = cause.downcast_ref::<crate::acoustid::Problem>() {
        return Some(match p.code {
            // Its fingerprint or its length refused: the file's.
            crate::acoustid::BAD_PRINT | crate::acoustid::BAD_DURATION => Trouble::File,
            crate::acoustid::LIMIT => Trouble::HeldFor { secs: ACOUSTID.first.as_secs() as i64 },
            // Its key refused, its service unavailable, or Cratarr's own question refused: nothing of the file.
            _ => Trouble::Unreachable { said: said() },
        });
    }
    if let Some(r) = cause.downcast_ref::<Refused>() {
        return Some(cratarr_store::app::reach::status_trouble(Some(r.source), r.status, &limit_of));
    }
    cratarr_store::app::reach::trouble_of(cause, &limit_of)
}

/// Tests: the epoch clock (`moment::PINNED`) held at its time now until dropped, so deadlines are exact. Under `TEST_STATE`.
#[cfg(any(test, feature = "test-utils"))]
pub struct Pinned(pub i64);

#[cfg(any(test, feature = "test-utils"))]
impl Pinned {
    pub fn now() -> Self {
        let now = cratarr_store::app::moment::now_secs();
        cratarr_store::app::moment::PINNED.store(now, Ordering::Relaxed);
        Pinned(now)
    }
}

#[cfg(any(test, feature = "test-utils"))]
impl Drop for Pinned {
    fn drop(&mut self) {
        cratarr_store::app::moment::PINNED.store(0, Ordering::Relaxed);
    }
}

/// Tests: the fakes the turns' tests share.
#[cfg(any(test, feature = "test-utils"))]
pub mod fakes {
    /// A server of the test's own on this machine, answering as `app` does: its address.
    pub async fn serve(app: axum::Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        cratarr_core::run::spawn(async move { axum::serve(listener, app).await.unwrap() });
        at
    }

    /// MusicBrainz's global limiter's 503 as captured on 2026-11-17 (its body and headers, `tests/fixtures/listings`), its
    /// Retry-After as it was (1), as `retry_after` says, or none.
    pub fn musicbrainz_busy(retry_after: Option<Option<&str>>) -> axum::response::Response {
        use axum::http::{HeaderName, HeaderValue, StatusCode};
        use axum::response::IntoResponse;
        let head = include_str!("../../../../tests/fixtures/listings/mb-503-global.headers");
        let body = include_str!("../../../../tests/fixtures/listings/mb-503-global.json").trim().to_string();
        let mut r = (StatusCode::SERVICE_UNAVAILABLE, body).into_response();
        for line in head.lines().skip(1) {
            let Some((name, value)) = line.split_once(':') else { continue };
            let name = name.trim().to_ascii_lowercase();
            // What the connection was, not the answer: hyper sets its own.
            if ["transfer-encoding", "connection", "keep-alive", "date"].contains(&name.as_str()) {
                continue;
            }
            r.headers_mut().insert(HeaderName::from_bytes(name.as_bytes()).unwrap(), HeaderValue::from_str(value.trim()).unwrap());
        }
        if let Some(said) = retry_after {
            r.headers_mut().remove(axum::http::header::RETRY_AFTER);
            if let Some(said) = said {
                r.headers_mut().insert(axum::http::header::RETRY_AFTER, HeaderValue::from_str(said).unwrap());
            }
        }
        r
    }

    /// Headers holding these.
    pub fn headers(pairs: &[(&'static str, String)]) -> reqwest::header::HeaderMap {
        let mut h = reqwest::header::HeaderMap::new();
        for (name, value) in pairs {
            h.insert(*name, value.parse().unwrap());
        }
        h
    }

    /// A failure as compared here: Away's words left out.
    pub fn kind(f: super::Failure) -> super::Failure {
        match f {
            super::Failure::Away(_) => super::Failure::Away(String::new()),
            f => f,
        }
    }

    /// A print as the tests' AcoustID lookups take it.
    pub fn print() -> crate::acoustid::Print {
        crate::acoustid::Print { fingerprint: "AQAAT0mUaEkSRZEGAA".into(), duration_secs: 241.0, damaged: 0, flaws: Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use super::*;

    use super::fakes::{headers, print};

    /// Failures by the hold's rule (the owner, 2026-12-07): what a page shows of any error is its source and its trouble, or the words
    /// of the cause that says what happened; never the chain beneath (an address, a path, the system's own error), which the log keeps.
    #[tokio::test]
    async fn what_a_page_shows_of_a_failure_is_its_trouble_never_the_chain_beneath() {
        let now = 1_000;
        // A placing that failed on the disk: its own words, not the system's.
        let disk = anyhow::Error::new(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "Permission denied (os error 13)"))
            .context("/media/soulseek/Prism/Fallen Angel (1997): could not be renamed")
            .context("It could not be placed");
        assert_eq!(said_at(&disk, now), "It could not be placed");
        // A source that refused the connection, under words of Cratarr's own: the source and its trouble (as a hold says it).
        let gone = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
        let refused = anyhow::Error::new(reqwest::get(format!("http://{gone}/x")).await.unwrap_err()).context("The list could not be read");
        let said = said_at(&refused, now);
        assert!(!said.contains("127.0.0.1") && !said.contains("os error") && !said.contains("tcp"), "{said}");
        assert_eq!(said, "A connection could not be reached");
        // A file's failure: the words of the cause that says so, nothing around it.
        let unfit = anyhow::Error::new(super::super::track_fetch_turn::Unfit("2 frames would not decode".into())).context("checking 01 - 4°C.flac");
        assert_eq!(said_at(&unfit, now), "2 frames would not decode");
    }

    /// O6 (moved from `reach.rs`, its `Pacer` folded into the turn): every asker's questions `apart` apart, and none while it is held,
    /// whoever asks.
    #[tokio::test(start_paused = true)]
    async fn a_pacer_spaces_every_askers_questions_and_holds_them_all() {
        let gap = Duration::from_millis(250);
        let p = Arc::new(Turn::new(Policy { apart: gap, ..LASTFM }));
        let askers: Vec<_> = (0..5)
            .map(|_| {
                let p = p.clone();
                cratarr_core::run::spawn(async move {
                    p.turn().await;
                    Instant::now()
                })
            })
            .collect();
        let mut at = Vec::new();
        for a in askers {
            at.push(a.await.unwrap());
        }
        at.sort();
        assert!(at.windows(2).all(|w| w[1] - w[0] >= gap), "{at:?}");
        p.hold_for(Duration::from_secs(60));
        let before = Instant::now();
        p.turn().await;
        assert!(Instant::now() - before >= Duration::from_secs(59), "held for everyone");
    }

    /// Y8 (moved from `reach.rs`): a hold holds the askers already waiting for their turn too, not only the next to come.
    #[tokio::test(start_paused = true)]
    async fn a_pacer_hold_holds_the_askers_already_waiting() {
        async fn went(p: &Turn, start: Instant) -> Duration {
            p.turn().await;
            Instant::now() - start
        }
        let (p, start) = (Turn::new(Policy { apart: Duration::from_millis(250), ..LASTFM }), Instant::now());
        p.turn().await;
        let held = async {
            tokio::task::yield_now().await;
            p.hold_for(Duration::from_secs(60));
        };
        let (a, b, ()) = tokio::join!(went(&p, start), went(&p, start), held);
        assert!(a.min(b) >= Duration::from_secs(60), "{a:?} {b:?}");
    }

    /// AcoustID's answers in turn, as scripted (TN.2's fake, standing in for its address): each lookup's instant kept. A lookup under
    /// 333 ms after the one before, one while a 429's Retry-After holds, one whose `meta` is not `recordings releasegroups`, or one without the key
    /// in its form, is a violation.
    #[derive(Default)]
    struct AcoustidFake {
        script: Mutex<VecDeque<(u16, Option<&'static str>)>>,
        asked: Mutex<Vec<Instant>>,
        held: Mutex<Option<Instant>>,
        violations: Mutex<Vec<String>>,
    }

    impl AcoustidFake {
        fn script(answers: &[(u16, Option<&'static str>)]) -> Self {
            Self { script: Mutex::new(answers.iter().copied().collect()), ..Default::default() }
        }

        fn answer(&self, form: Vec<(&'static str, String)>) -> std::future::Ready<anyhow::Result<crate::acoustid::Heard>> {
            let now = Instant::now();
            let mut violations = self.violations.lock().unwrap();
            let field = |k: &str| form.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
            if field("meta") != Some("recordings releasegroups") || field("client") != Some("key") {
                violations.push(format!("asked {form:?}"));
            }
            let mut asked = self.asked.lock().unwrap();
            if asked.last().is_some_and(|last| now - *last < Duration::from_millis(333)) {
                violations.push(format!("two lookups under 333 ms apart at {now:?}"));
            }
            if self.held.lock().unwrap().is_some_and(|until| now < until) {
                violations.push(format!("a lookup while held at {now:?}"));
            }
            asked.push(now);
            let (status, said) = self.script.lock().unwrap().pop_front().unwrap_or((200, None));
            let mut h = HeaderMap::new();
            if let Some(said) = said {
                h.insert(reqwest::header::RETRY_AFTER, said.parse().unwrap());
                if let Ok(secs) = said.parse::<u64>() {
                    *self.held.lock().unwrap() = Some(now + Duration::from_secs(secs));
                }
            }
            let body = if status == 429 { r#"{"status":"error","error":{"code":14,"message":"rate limit exceeded"}}"# } else { r#"{"status":"ok","results":[]}"# };
            std::future::ready(Ok(crate::acoustid::Heard { status: StatusCode::from_u16(status).unwrap(), headers: h, body: body.to_string() }))
        }
    }

    /// TN.2: AcoustID's 429 with its Retry-After holds its turn: the lookup that met it is told until when; the two asked with it wait,
    /// none asked before then, and go after it, as does the first asked again, each a turn apart. Every asker reads until when while it
    /// holds. Retry-After as a date is that instant; 0, -5 or words are the source's default; a day is cut to a quarter hour; a hold
    /// only grows.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_429_holds_the_turn_for_its_retry_after() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let t0 = Pinned::now();
        let t0 = t0.0;
        let turn = Turn::new(ACOUSTID);
        let fake = AcoustidFake::script(&[(429, Some("30")), (200, None), (200, None), (200, None)]);
        let print = print();
        let by = crate::app::outside::By::for_tests();
        let ask = || crate::acoustid::lookup_in(&turn, |form| fake.answer(form), "key", &print, &by);
        let start = Instant::now();
        let read_meanwhile = async {
            tokio::time::sleep(Duration::from_secs(10)).await;
            turn.paused_until()
        };
        let (a, b, c, meanwhile) = tokio::join!(ask(), ask(), ask(), read_meanwhile);
        assert!(matches!(class(&a.unwrap_err()), Failure::Paused { until } if until == t0 + 30));
        assert!(b.is_ok() && c.is_ok(), "the two that waited are answered");
        assert_eq!(meanwhile, Some(t0 + 30), "every caller reads until when while it holds");
        ask().await.unwrap();
        let sent = fake.asked.lock().unwrap().clone();
        assert_eq!(sent.len(), 4);
        assert!(sent[1] - sent[0] >= Duration::from_secs(30) && sent.windows(2).skip(1).all(|w| w[1] - w[0] >= Duration::from_millis(350)), "{sent:?}");
        assert!(sent[1] - start >= Duration::from_secs(30), "nothing asked before t0+30");
        assert!(fake.violations.lock().unwrap().is_empty(), "{:?}", fake.violations.lock().unwrap());
        assert_eq!(turn.paused_until(), None, "its hold is out");

        // Retry-After's forms.
        let date = 1_792_567_680; // Wed, 21 Oct 2026 07:28:00 GMT
        let said = |v: &str, now: i64| retry_after(&headers(&[("retry-after", v.to_string())]), now, ACOUSTID.longest);
        assert_eq!(said("Wed, 21 Oct 2026 07:28:00 GMT", date - 120), Some(Duration::from_secs(120)), "a date is that instant");
        for v in ["0", "-5", "soon", "Wed, 21 Oct 2026 07:28:00 GMT"] {
            assert_eq!(said(v, date), None, "{v}: the source's default");
        }
        assert_eq!(said("86400", t0), Some(Duration::from_secs(3600)), "a day cut to AcoustID's longest, an hour (PC3)");
        let held = Turn::new(ACOUSTID);
        let limit = |v: &str| held.limited(retry_after(&headers(&[("retry-after", v.to_string())]), t0, ACOUSTID.longest));
        assert_eq!(limit("0").until, t0 + 60, "0: the source's default");
        assert_eq!(limit("86400").until, t0 + 3600, "cut to its longest");
        assert_eq!(limit("5").until, t0 + 3600, "a later answer never shortens the hold");
        assert_eq!(held.paused_until(), Some(t0 + 3600));
    }

    /// PC3: a server's own word on its quota left, read in one place whatever its form: the IETF draft's `RateLimit` (its most
    /// restrictive item), else `X-RateLimit-Remaining` with `-Reset-In` (seconds) or `-Reset` (epoch seconds, or seconds where small).
    /// A malformed field is ignored, and none is assumed.
    #[test]
    fn a_servers_own_quota_is_read_in_one_place() {
        let now = 1_800_000_000;
        let q = |pairs: &[(&'static str, &str)]| quota_said(&headers(&pairs.iter().map(|(k, v)| (*k, v.to_string())).collect::<Vec<_>>()), now);
        let quota = |left: u64, secs: u64| Some(Quota { left, within: Duration::from_secs(secs) });
        assert_eq!(q(&[("ratelimit", "default;a=50;w=30")]), quota(50, 30), "the draft's field");
        assert_eq!(q(&[("ratelimit", "burst;a=0;w=1, daily;a=900;w=86400")]), quota(0, 1), "its most restrictive item");
        assert_eq!(q(&[("ratelimit", "daily;a=900;w=86400, burst;a=10;w=1")]), quota(900, 86_400), "900 a day is slower than 10 a second");
        assert_eq!(q(&[("ratelimit", "default;a=x;w=30")]), None, "malformed: ignored");
        assert_eq!(q(&[("ratelimit", "default;a=5")]), None, "no window: nothing to pace by");
        assert_eq!(q(&[("x-ratelimit-remaining", "4"), ("x-ratelimit-reset-in", "2")]), quota(4, 2), "ListenBrainz's");
        assert_eq!(q(&[("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", "1800000010")]), quota(0, 10), "an epoch reset");
        assert_eq!(q(&[("x-ratelimit-remaining", "3"), ("x-ratelimit-reset", "7")]), quota(3, 7), "a small reset is seconds");
        assert_eq!(q(&[("x-ratelimit-remaining", "3")]), None, "no reset: nothing to pace by");
        assert_eq!(q(&[]), None);
        assert_eq!(spread(Quota { left: 4, within: Duration::from_secs(2) }), Some(Duration::from_millis(500)));
        assert_eq!(spread(Quota { left: 0, within: Duration::from_secs(2) }), None, "spent: held for its window");
    }

    /// PC3: the quota an answer says paces the turn (none sent beyond it within its window); spent, it holds the turn for its window;
    /// an answer that says none paces it as its policy does again. A limit answer's Retry-After takes precedence over the quota
    /// (the draft's rule); without one, a spent quota's window is its wait; either is cut to the source's `longest`.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn the_quota_an_answer_says_paces_its_turn() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let t0 = Pinned::now();
        let t0 = t0.0;
        let t = Turn::new(LASTFM);
        assert_eq!(t.heard_answer(StatusCode::OK, &headers(&[("ratelimit", "default;a=2;w=4".into())])), Ok(()));
        assert_eq!(t.apart(false), Duration::from_secs(2), "two left in four seconds: two seconds apart");
        assert_eq!(t.heard_answer(StatusCode::OK, &headers(&[])), Ok(()));
        assert_eq!(t.apart(false), LASTFM.apart, "none said: its policy's pace");
        let spent = headers(&[("x-ratelimit-remaining", "0".into()), ("x-ratelimit-reset-in", "30".into())]);
        assert_eq!(t.heard_answer(StatusCode::OK, &spent), Ok(()), "a spent quota is no limit answer");
        assert_eq!(t.paused_until(), Some(t0 + 30), "held for its window");

        let p = MUSICBRAINZ;
        let both = headers(&[("retry-after", "10".into()), ("ratelimit", "default;a=0;w=100".into())]);
        assert_eq!(limit_said(&p, StatusCode::SERVICE_UNAVAILABLE, &both, t0), Some(Some(Duration::from_secs(10))), "Retry-After first");
        let quota_only = headers(&[("ratelimit", "default;a=0;w=100".into())]);
        assert_eq!(limit_said(&p, StatusCode::SERVICE_UNAVAILABLE, &quota_only, t0), Some(Some(Duration::from_secs(100))), "else its window");
        let long = headers(&[("retry-after", "86400".into())]);
        assert_eq!(limit_said(&p, StatusCode::SERVICE_UNAVAILABLE, &long, t0), Some(Some(p.longest)), "cut to its longest");
        assert_eq!(p.longest, Duration::from_secs(3600), "MusicBrainz: an hour");
    }

    /// TN.3 (OQ-T2 (a)): each source's limit answered five times in a row without Retry-After, then once ok, then again: MusicBrainz
    /// 5 s doubling to a minute; AcoustID, Discogs and GitHub a minute doubling to a quarter hour; Bandcamp a minute each time,
    /// its bot check a day. Never under its first, never doubled past its cap; an ok steps the run down a rung, not back to its first
    /// (PC1): the next limit answer holds for its cap again.
    #[test]
    fn a_pause_without_retry_after_doubles_to_its_cap() {
        let s = |n: &[u64]| n.iter().map(|n| Duration::from_secs(*n)).collect::<Vec<_>>();
        let cases = [
            (MUSICBRAINZ, s(&[5, 10, 20, 40, 60, 60])),
            (ACOUSTID, s(&[60, 120, 240, 480, 900, 900])),
            (DISCOGS, s(&[60, 120, 240, 480, 900, 900])),
            (GITHUB, s(&[60, 120, 240, 480, 900, 900])),
            (BANDCAMP, s(&[60, 60, 60, 60, 60, 60])),
        ];
        for (p, want) in cases {
            let t = Turn::new(p);
            let waits: Vec<Duration> = (0..6).map(|_| t.heard(true, None).unwrap()).collect();
            assert_eq!(waits, want, "{}", p.name);
            assert!(waits.iter().all(|w| *w >= p.first && *w <= p.most), "{}", p.name);
            assert_eq!(t.heard(false, None), None, "{}: an ok", p.name);
            assert_eq!(t.heard(true, None), Some(p.most), "{}: an ok steps the run down a rung (PC1)", p.name);
        }
        assert_eq!(policy("bandcamp").map(|p| p.longest), Some(Duration::from_secs(86_400)), "Bandcamp's bot check holds a day");
        assert_eq!(class_at(&crate::bandcamp::NotRead.into(), 1_800_000_000), Failure::Paused { until: 1_800_000_000 + 86_400 });
        assert!(POLICIES.iter().all(|p| policy(p.name) == Some(*p) && p.first <= p.most && p.most <= RETRY_AFTER_MOST.max(p.longest)), "every source declared once");
    }

    /// TN.9 (OQ-T3), the turn's half: a restart mid-pause asks nothing early. AcoustID held until t0+600 (its 429 saying 600), Discogs
    /// until t0+300 (its 429 saying 300), Bandcamp for its bot check's day, each kept in its `source_pauses` row as it is set (RN's R4;
    /// SCENARIOS-RN DS3's pin: read from the rows, its assertions unchanged); the server stops at t0+60 and starts at t0+120: each hold
    /// is taken up again, never lengthened, and nothing is asked before it is out. A kept deadline beyond its cap (kept while the clock
    /// ran ahead) is cut to it as it is taken up, in its row too.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_restart_mid_pause_asks_nothing_early() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let t0 = 1_800_000_000;
        let _pinned = Pinned(t0);
        let clock = |secs: i64| cratarr_store::app::moment::PINNED.store(t0 + secs, Ordering::Relaxed);
        clock(0);
        let journal = Arc::new(Journal::open(None).unwrap());
        let kept = |source: &str| journal.pause(source).unwrap().map(|p| p.until);
        let made = || {
            let turns = (Turn::new(ACOUSTID), Turn::new(DISCOGS), Turn::new(BANDCAMP));
            for turn in [&turns.0, &turns.1, &turns.2] {
                turn.keep(journal.clone());
            }
            turns
        };
        let fake = AcoustidFake::script(&[(429, Some("600"))]);
        let print = print();
        let start = Instant::now();

        // Before the stop: each source's limit (Bandcamp's check) holds its turn, kept as it is set.
        let (acoustid, discogs, bandcamp) = made();
        let limited = crate::acoustid::lookup_in(&acoustid, |form| fake.answer(form), "key", &print, &crate::app::outside::By::for_tests()).await;
        assert_eq!(class(&limited.unwrap_err()), Failure::Paused { until: t0 + 600 });
        let rate = discogs.heard_answer(StatusCode::TOO_MANY_REQUESTS, &headers(&[("retry-after", "300".into())]));
        assert_eq!(rate, Err(Paused { source: "discogs", until: t0 + 300 }));
        bandcamp.hold_until(t0 + 86_400, None);
        assert_eq!([kept("acoustid"), kept("discogs"), kept("bandcamp")], [Some(t0 + 600), Some(t0 + 300), Some(t0 + 86_400)], "kept as each is set");
        assert!(journal.pause("bandcamp").unwrap().is_some_and(|p| p.own), "Bandcamp's its own deadline, in its row");

        // The server stops at t0+60 and starts at t0+120: each turn made anew, its hold taken up from its row.
        tokio::time::advance(Duration::from_secs(60)).await;
        clock(60);
        drop((acoustid, discogs, bandcamp));
        tokio::time::advance(Duration::from_secs(60)).await;
        clock(120);
        let (acoustid, discogs, bandcamp) = made();
        let held = [acoustid.paused_until(), discogs.paused_until(), bandcamp.paused_until()];
        assert_eq!(held, [Some(t0 + 600), Some(t0 + 300), Some(t0 + 86_400)], "taken up, never lengthened");

        // Nothing asked early: AcoustID not before t0+600, Discogs not before t0+300, Bandcamp not before its day is out.
        let asked_discogs = async {
            discogs.turn().await;
            Instant::now()
        };
        let by = crate::app::outside::By::for_tests();
        let looked = crate::acoustid::lookup_in(&acoustid, |form| fake.answer(form), "key", &print, &by);
        let (discogs_at, looked) = tokio::join!(asked_discogs, looked);
        assert!(looked.is_ok());
        let sent = fake.asked.lock().unwrap().clone();
        assert_eq!(sent.len(), 2);
        assert!(sent[1] - start >= Duration::from_secs(600), "AcoustID asked at {:?}", sent[1] - start);
        assert!(discogs_at - start >= Duration::from_secs(300), "Discogs asked at {:?}", discogs_at - start);
        assert_eq!(bandcamp.take_within(false, Duration::from_secs(10)).await, Err(Paused { source: "bandcamp", until: t0 + 86_400 }));
        assert!(fake.violations.lock().unwrap().is_empty(), "{:?}", fake.violations.lock().unwrap());

        // Kept beyond its cap (the clock ran ahead): cut to it as it is taken up, in the user data too.
        clock(600);
        let now = t0 + 600;
        for (source, far) in [("acoustid", t0 + 5_000), ("discogs", t0 + 5_000), ("bandcamp", t0 + 30 * 86_400)] {
            journal.set_pause(&Pause { source: source.into(), until: far, why: None, own: source == "bandcamp" }).unwrap();
        }
        let (acoustid, discogs, bandcamp) = made();
        let held = [acoustid.paused_until(), discogs.paused_until(), bandcamp.paused_until()];
        assert_eq!(held, [Some(now + 3600), Some(now + 3600), Some(now + 86_400)], "each cut to its cap (an hour, PC3)");
        assert_eq!([kept("acoustid"), kept("discogs"), kept("bandcamp")], held, "cut in its row too");
    }

    /// DS3 (DI01's `a_pause_reads_back_after_reopening`): AcoustID held until t0+600, Bandcamp for its bot check's day (its own
    /// deadline), MusicBrainz until t0+30, each in its `source_pauses` row as the turn sets it, a shorter hold later leaving the longer.
    /// The server stops and starts at t0+60 (the journal's file opened again): AcoustID holds to t0+600, MusicBrainz to nothing,
    /// Bandcamp to its day, and nothing is asked before its kept deadline. Bandcamp switched on again: its row is gone, in memory and in
    /// the file. One kept while the clock ran ahead is cut to its `longest`, never lengthened. Never a row for slskd, nor a hold in the
    /// user data (R4: one place says a source's hold).
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_pause_reads_back_after_reopening() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let t0 = 1_800_000_000;
        let _pinned = Pinned(t0);
        let clock = |secs: i64| cratarr_store::app::moment::PINNED.store(t0 + secs, Ordering::Relaxed);
        clock(0);
        let d = std::env::temp_dir().join(format!("cratarr-turn-ds3-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("journal.sqlite");
        // R4: the user data the switches keep, row by row, as the holds begin (K6: read as values).
        let switches = cratarr_store::app::switches::user_data_for_tests();
        let choices = switches.import_choices("").unwrap();
        let made = |journal: &Arc<Journal>| {
            let turns = (Turn::new(ACOUSTID), Turn::new(BANDCAMP), Turn::new(MUSICBRAINZ));
            for turn in [&turns.0, &turns.1, &turns.2] {
                turn.keep(journal.clone());
            }
            turns
        };
        let start = Instant::now();
        {
            let journal = Arc::new(Journal::open(Some(&file)).unwrap());
            let (acoustid, bandcamp, musicbrainz) = made(&journal);
            acoustid.heard(true, Some(Duration::from_secs(600)));
            bandcamp.hold_until(t0 + 86_400, None);
            musicbrainz.heard(true, Some(Duration::from_secs(30)));
            acoustid.heard(true, Some(Duration::from_secs(100)));
            let rows = journal.pauses().unwrap();
            let read: Vec<(&str, i64, bool)> = rows.iter().map(|p| (p.source.as_str(), p.until, p.own)).collect();
            // O4: a second limit answer in the run doubles the wait it held, to its most (600 s, then 900 s), never below what it said.
            assert_eq!(read, [("acoustid", t0 + 900, false), ("bandcamp", t0 + 86_400, true), ("musicbrainz", t0 + 30, false)], "the run's doubled wait, to its most");
            assert_eq!(rows[0].why.as_deref(), Some("AcoustID asked Cratarr to wait"));
        }

        // The server stops and starts at t0+60: the journal's file opened again, each turn made anew.
        tokio::time::advance(Duration::from_secs(60)).await;
        clock(60);
        let journal = Arc::new(Journal::open(Some(&file)).unwrap());
        let (acoustid, bandcamp, musicbrainz) = made(&journal);
        assert_eq!([acoustid.paused_until(), bandcamp.paused_until(), musicbrainz.paused_until()], [Some(t0 + 900), Some(t0 + 86_400), None]);
        assert_eq!(acoustid.take_within(false, Duration::from_secs(10)).await, Err(Paused { source: "acoustid", until: t0 + 900 }), "not asked before its deadline");
        musicbrainz.turn().await;
        assert!(Instant::now() - start < Duration::from_secs(61), "MusicBrainz's hold is past: asked at once");
        acoustid.turn().await;
        assert!(Instant::now() - start >= Duration::from_secs(900), "AcoustID asked at {:?}", Instant::now() - start);
        clock(600);

        // Bandcamp switched off and on again (V8): its hold lifted in memory and in the file; a restart takes up nothing.
        bandcamp.lift(None);
        assert_eq!((bandcamp.paused_until(), journal.pause("bandcamp").unwrap()), (None, None), "its row gone");
        assert_eq!(Turn::new(BANDCAMP).take_up(&journal), None);

        // Kept while the clock ran ahead: cut to its longest as it is taken up, in its row too, never lengthened.
        journal.set_pause(&Pause { source: "bandcamp".into(), until: t0 + 600 + 30 * 86_400, why: None, own: true }).unwrap();
        let again = Turn::new(BANDCAMP);
        assert_eq!(again.take_up(&journal), Some(t0 + 600 + 86_400));
        assert_eq!(journal.pause("bandcamp").unwrap().map(|p| p.until), Some(t0 + 600 + 86_400), "cut in its row");

        assert!(journal.pauses().unwrap().iter().all(|p| p.source != "slskd"), "no row for slskd: its 429 is busy, never a pause");
        assert_eq!(switches.import_choices("").unwrap(), choices, "no hold kept in the user data: its rows as they were");
        drop(journal);
        std::fs::remove_dir_all(&d).ok();
    }

    /// RN2.4: MusicBrainz unreachable (timeouts, refused connections, a 500), Discogs fine. Two in a row hold nothing; the third
    /// within its window holds the turn as its limit answer would, every asker at once: 5 s, kept in its `source_pauses` row with its
    /// own why, its trouble read since the first. Each probe that fails doubles it to its cap (a minute). A restart takes it up again.
    /// A probe answered ends the run: the next failure counts from one. Two failures, then one past the window, hold nothing.
    /// Discogs never waits for MusicBrainz's hold.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn an_unreachable_service_is_held_once_and_resumes() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let t0 = 1_800_000_000;
        let _pinned = Pinned(t0);
        let clock = |secs: i64| cratarr_store::app::moment::PINNED.store(t0 + secs, Ordering::Relaxed);
        clock(0);
        let journal = Arc::new(Journal::open(None).unwrap());
        let (musicbrainz, discogs) = (Turn::new(MUSICBRAINZ), Turn::new(DISCOGS));
        musicbrainz.keep(journal.clone());
        discogs.keep(journal.clone());
        let none = HeaderMap::new();
        // The epoch clock and the turn's instants moved together, to `secs` after t0.
        let start = Instant::now();
        let to = |secs: i64| {
            clock(secs);
            let target = start + Duration::from_secs(secs as u64);
            async move {
                let now = Instant::now();
                if target > now {
                    tokio::time::advance(target - now).await;
                }
            }
        };

        // A timeout, then a 500 (no limit answer of MusicBrainz's): told as they are, nothing held.
        assert_eq!(musicbrainz.heard_unreachable(), None, "one failure never holds");
        assert_eq!(musicbrainz.heard_answer(StatusCode::INTERNAL_SERVER_ERROR, &none), Ok(()), "a 500 is no pause");
        assert_eq!((musicbrainz.paused_until(), journal.pause("musicbrainz").unwrap()), (None, None), "two never hold");

        // The third, a refused connection, 30 s on: held 5 s, every asker, kept with its why; its trouble since the first.
        to(30).await;
        assert_eq!(musicbrainz.heard_unreachable(), Some(Paused { source: "musicbrainz", until: t0 + 35 }), "the third holds");
        assert_eq!(musicbrainz.paused_until(), Some(t0 + 35));
        let row = journal.pause("musicbrainz").unwrap().unwrap();
        assert_eq!((row.until, row.why.as_deref(), row.own), (t0 + 35, Some("MusicBrainz could not be reached"), false), "kept in its row");
        assert_eq!(musicbrainz.out(), Some(Out { since: t0, until: t0 + 35, unreachable: true }));
        assert_eq!(musicbrainz.take_within(false, Duration::from_secs(1)).await, Err(Paused { source: "musicbrainz", until: t0 + 35 }), "every asker waits");
        assert_eq!((discogs.paused_until(), discogs.out()), (None, None), "Discogs never waits for MusicBrainz");

        // Each probe that fails doubles the hold to its cap: 10, 20, 40, then a minute each time.
        let mut at = 35;
        for wait in [10, 20, 40, 60, 60] {
            to(at).await;
            assert_eq!(musicbrainz.heard_unreachable(), Some(Paused { source: "musicbrainz", until: t0 + at + wait }), "a probe failed at +{at}");
            at += wait;
        }
        assert_eq!(journal.pause("musicbrainz").unwrap().map(|p| p.until), Some(t0 + at), "each kept as it grows");

        // A restart mid-hold takes it up again from its row: nothing asked early.
        to(at - 30).await;
        let again = Turn::new(MUSICBRAINZ);
        again.keep(journal.clone());
        assert_eq!(again.paused_until(), Some(t0 + at), "taken up, never lengthened");
        assert!(again.out().is_some_and(|o| o.unreachable && o.until == t0 + at), "its trouble read again as unreachability");

        // The hold out, a probe answers: the run is over, and the next failure counts from one.
        to(at + 1).await;
        assert_eq!(again.heard_answer(StatusCode::OK, &none), Ok(()));
        assert_eq!((again.paused_until(), again.out()), (None, None), "it answers: no trouble");
        assert_eq!(again.heard_unreachable(), None, "a new run counts from one");
        assert_eq!(again.heard_unreachable(), None);
        assert_eq!(again.paused_until(), None, "two in the new run hold nothing");

        // Two failures, then a third past the window (two minutes): no run of three.
        let apart = Turn::new(MUSICBRAINZ);
        assert_eq!((apart.heard_unreachable(), apart.heard_unreachable()), (None, None));
        to(at + 1 + 121).await;
        assert_eq!(apart.heard_unreachable(), None, "the first two are out of the window");
    }

    /// RN2.4's Never: a limit answer is never counted as unreachability, nor the reverse. Per policy, which statuses are which; two
    /// 500s then MusicBrainz's 503 hold for its limit (5 s, "asked Cratarr to wait"), and the limit answer, being an answer, ends the
    /// unreachable run: one 500 after it holds nothing. Three 503s in a row are limit holds doubling (5, 10, 20), never an
    /// unreachable hold. Three unreachable answers hold for unreachability, and leave the limit's run alone: a 503 after them holds
    /// its first, 5 s, not a doubled wait.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_limit_answer_is_never_counted_as_unreachable() {
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let t0 = 1_800_000_000;
        let _pinned = Pinned(t0);
        cratarr_store::app::moment::PINNED.store(t0, Ordering::Relaxed);
        let none = HeaderMap::new();
        let status = |s: u16| StatusCode::from_u16(s).unwrap();
        for (p, s, want) in [
            (&MUSICBRAINZ, 503, Answer::Limit(None)),
            (&MUSICBRAINZ, 429, Answer::Limit(None)),
            (&MUSICBRAINZ, 500, Answer::Unreachable),
            (&MUSICBRAINZ, 502, Answer::Unreachable),
            (&BANDCAMP, 503, Answer::Limit(None)),
            (&BANDCAMP, 502, Answer::Unreachable),
            (&DISCOGS, 503, Answer::Unreachable),
            (&DISCOGS, 429, Answer::Limit(None)),
            (&ACOUSTID, 504, Answer::Unreachable),
            (&GITHUB, 500, Answer::Unreachable),
            (&LASTFM, 503, Answer::Unreachable),
            (&MUSICBRAINZ, 200, Answer::Answered),
            (&MUSICBRAINZ, 404, Answer::Answered),
            (&DISCOGS, 401, Answer::Answered),
        ] {
            assert_eq!(answer_of(p, status(s), &none, t0), want, "{} {s}", p.name);
        }

        // Two 500s, then the limit answer: a limit hold, and the unreachable run over.
        let mb = Turn::new(MUSICBRAINZ);
        assert_eq!(mb.heard_answer(status(500), &none), Ok(()));
        assert_eq!(mb.heard_answer(status(500), &none), Ok(()));
        assert_eq!(mb.heard_answer(status(503), &none), Err(Paused { source: "musicbrainz", until: t0 + 5 }), "its limit answer");
        assert_eq!(mb.out().map(|o| o.unreachable), Some(false), "held for its limit, not for unreachability");
        tokio::time::advance(Duration::from_secs(6)).await;
        assert_eq!(mb.heard_answer(status(500), &none), Ok(()), "the limit answer ended the unreachable run: one 500 is one");
        assert!(mb.out().is_none_or(|o| !o.unreachable));

        // Three limit answers in a row: limit holds, doubling, never unreachability (the epoch clock stays at t0).
        let limited = Turn::new(MUSICBRAINZ);
        for wait in [5, 10, 20] {
            assert_eq!(limited.heard_answer(status(503), &none), Err(Paused { source: "musicbrainz", until: t0 + wait }));
            assert!(limited.out().is_some_and(|o| !o.unreachable), "a limit hold after {wait} s");
        }

        // Three unreachable answers: unreachability; the limit's run untouched, so a 503 after holds its first.
        let out = Turn::new(MUSICBRAINZ);
        let _ = (out.heard_unreachable(), out.heard_answer(status(502), &none));
        assert_eq!(out.heard_answer(status(500), &none), Err(Paused { source: "musicbrainz", until: t0 + 5 }), "the third unreachable holds");
        assert!(out.out().is_some_and(|o| o.unreachable));
        let after = out.heard_answer(status(503), &none).map_err(|p| p.until);
        assert_eq!(after, Err(t0 + 5), "after unreachability, a limit answer holds its first, not a doubled wait");
        assert!(!unreachable(&anyhow::Error::new(Stuck("no".into()))), "a stuck error is no unreachability");
    }
}
