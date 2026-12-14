//! A page's own errors in the server's log (SCENARIOS-LOG LOG.2): words a page showed with no answer of the server's behind them
//! ("Cratarr can't be reached", a rule in index.wasm failing, an exception its error boundary caught), sent once (`POST
//! /api/log/page`) and logged at WARN as a `page:` line, with who and the device, in the request's span. At most [MOST] a device a
//! minute; the rest are counted, and said in one line as the minute ends. Nothing is kept but the line.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use axum::Json;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use cratarr_core::{serve::who, serve::who::Asker};

/// Lines a device's page errors take a minute.
pub const MOST: u32 = 20;
/// How long a device's count runs.
const MINUTE: Duration = Duration::from_secs(60);
/// The words, and the page and its part, cut to this many characters: a line is a line.
const WORDS: usize = 500;
const PART: usize = 100;

/// What a page showed (`POST /api/log/page`).
#[derive(Deserialize)]
pub struct Shown {
    words: String,
    /// The page and its part ("Library · Player"): no more (never a file's path).
    #[serde(rename = "where", default)]
    part: String,
    /// When the page showed it (ms since the epoch, on the page's clock).
    #[serde(default)]
    at: Option<i64>,
    /// A play that did not start (SCENARIOS-PF): its record, its first track, and why; logged as a `play:` line.
    #[serde(default)]
    play: Option<PlayPart>,
}

/// What a play that did not start names (SCENARIOS-PF): the record (an album's, a playlist's, a crate's id), its first track where
/// there is one, and why: one of [PlayReason]'s codes, read as it comes so that a code the server doesn't know is still logged.
#[derive(Deserialize)]
pub struct PlayPart {
    record: String,
    #[serde(default)]
    track: Option<String>,
    reason: String,
}

/// Why a play did not start (SCENARIOS-PF's codes), the page's as generated (lib/generated/PlayReason, lib/didNotStart's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
#[serde(rename_all = "kebab-case")]
pub enum PlayReason {
    Refused,
    Unreached,
    TooLong,
    NothingHere,
    StreamRefused,
    StreamUnreached,
    Format,
    PlayerError,
    HeldBack,
    NoPlayer,
    TargetRefused,
    App,
}

/// The code a play line logs for `raw`, and the raw words beside it where the code is none of [PlayReason]'s (`unknown`): a line
/// is never dropped for its code.
fn reason_of(raw: &str) -> (String, Option<String>) {
    match serde_json::from_value::<PlayReason>(serde_json::Value::String(raw.to_string())) {
        Ok(r) => (serde_json::to_value(r).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default(), None),
        Err(_) => ("unknown".to_string(), Some(cut(raw, PART))),
    }
}

/// One device's minute: from when, its lines said, and those held.
struct Minute {
    from: Instant,
    said: u32,
    held: u32,
}

/// What a page error comes to ([Cap::seen]).
#[derive(Debug, PartialEq, Eq)]
pub struct Seen {
    /// Its own line.
    pub say: bool,
    /// The device's last minute ended with these held and not said yet: said now.
    pub held_before: u32,
    /// The first held this minute: its count is said when the minute ends, then.
    pub count_at: Option<Instant>,
}

/// Each device's minute.
pub struct Cap {
    most: u32,
    minute: Duration,
    minutes: Mutex<HashMap<String, Minute>>,
}

impl Cap {
    pub fn new(most: u32, minute: Duration) -> Self {
        Self { most, minute, minutes: Mutex::new(HashMap::new()) }
    }

    fn minutes(&self) -> std::sync::MutexGuard<'_, HashMap<String, Minute>> {
        self.minutes.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A page error of `device` at `now`: said, or held.
    pub fn seen(&self, device: &str, now: Instant) -> Seen {
        let mut minutes = self.minutes();
        minutes.retain(|_, m| now.duration_since(m.from) < self.minute || m.held > 0);
        let m = minutes.entry(device.to_string()).or_insert(Minute { from: now, said: 0, held: 0 });
        let mut held_before = 0;
        if now.duration_since(m.from) >= self.minute {
            held_before = m.held;
            *m = Minute { from: now, said: 0, held: 0 };
        }
        if m.said < self.most {
            m.said += 1;
            return Seen { say: true, held_before, count_at: None };
        }
        m.held += 1;
        Seen { say: false, held_before, count_at: (m.held == 1).then(|| m.from + self.minute) }
    }

    /// `device`'s minute ending at `at` is over: how many it held that were not said yet (none: nothing to say).
    pub fn ended(&self, device: &str, at: Instant) -> u32 {
        let mut minutes = self.minutes();
        let Some(m) = minutes.get_mut(device).filter(|m| m.from + self.minute == at) else { return 0 };
        std::mem::take(&mut m.held)
    }
}

static PAGES: LazyLock<Cap> = LazyLock::new(|| Cap::new(MOST, MINUTE));

/// `text` cut to `most` characters.
fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((i, _)) => format!("{}…", &text[..i]),
        None => text.to_string(),
    }
}

/// The count of a device's minute, held: one line.
fn held(asker: &Asker, n: u32) {
    tracing::warn!(target: "page", who = asker.who.as_str(), device = asker.device.as_str(), held = n, "more shown on a page, not logged");
}

/// `POST /api/log/page {words, where, at}`: what a page showed, logged once at WARN with who and the device (LOG.2); nothing kept.
pub async fn report(Json(s): Json<Shown>) -> StatusCode {
    let asker = who::asker().unwrap_or_else(|| Asker { who: who::NOT_SIGNED_IN.into(), device: String::new() });
    let device = format!("{}\u{1f}{}", asker.who, asker.device);
    let seen = PAGES.seen(&device, Instant::now());
    if seen.held_before > 0 {
        held(&asker, seen.held_before);
    }
    if seen.say {
        let (words, part) = (cratarr_core::diagnostics::no_query(&cut(&s.words, WORDS)), cut(&s.part, PART));
        match &s.play {
            // A play that did not start: its own line, with the record and why (SCENARIOS-PF), not a `page:` one beside it.
            Some(p) => {
                let (record, track) = (cut(&p.record, PART), p.track.as_deref().map(|t| cut(t, PART)));
                let (reason, raw) = reason_of(&p.reason);
                tracing::warn!(target: "play", record, track, reason, raw, words, part, at = s.at, who = asker.who.as_str(), device = asker.device.as_str(), "did not start");
            }
            None => tracing::warn!(target: "page", words, part, at = s.at, who = asker.who.as_str(), device = asker.device.as_str(), "shown on a page"),
        }
    }
    if let Some(at) = seen.count_at {
        cratarr_core::run::spawn(async move {
            tokio::time::sleep_until(at).await;
            let n = PAGES.ended(&device, at);
            if n > 0 {
                held(&asker, n);
            }
        });
    }
    StatusCode::NO_CONTENT
}

#[cfg(test)]
mod tests {
    /// SCENARIOS-PF's reason codes, the set the page sends (lib/didNotStart, its type generated from [super::PlayReason]): each
    /// logged as itself; a code the server doesn't know logged as `unknown`, its words beside it, cut.
    #[test]
    fn a_play_lines_reason_is_one_of_pfs_codes_or_unknown() {
        use super::{PlayReason, reason_of};
        let codes = [
            ("refused", PlayReason::Refused),
            ("unreached", PlayReason::Unreached),
            ("too-long", PlayReason::TooLong),
            ("nothing-here", PlayReason::NothingHere),
            ("stream-refused", PlayReason::StreamRefused),
            ("stream-unreached", PlayReason::StreamUnreached),
            ("format", PlayReason::Format),
            ("player-error", PlayReason::PlayerError),
            ("held-back", PlayReason::HeldBack),
            ("no-player", PlayReason::NoPlayer),
            ("target-refused", PlayReason::TargetRefused),
            ("app", PlayReason::App),
        ];
        for (code, reason) in codes {
            assert_eq!(serde_json::to_value(reason).unwrap(), serde_json::json!(code), "{code}");
            assert_eq!(reason_of(code), (code.to_string(), None), "{code}");
        }
        assert_eq!(reason_of("made-up"), ("unknown".to_string(), Some("made-up".to_string())));
        assert_eq!(reason_of("Refused"), ("unknown".to_string(), Some("Refused".to_string())), "the codes as written, no other case");
        let long = "x".repeat(300);
        assert_eq!(reason_of(&long).1.map(|r| r.chars().count()), Some(super::PART + 1), "cut, with its ellipsis");
    }

    use super::*;

    /// LOG.2's cap: [MOST] lines a device a minute, the rest held and their count said once, when the minute ends or, where a page
    /// error of the next minute comes first, with it; another device has its own minute.
    #[test]
    fn a_device_says_at_most_its_share_a_minute_and_the_rest_once_counted() {
        let cap = Cap::new(3, Duration::from_secs(60));
        let t0 = Instant::now();
        let said: Vec<Seen> = (0..6).map(|n| cap.seen("alice · Firefox", t0 + Duration::from_secs(n))).collect();
        assert_eq!(said.iter().filter(|s| s.say).count(), 3);
        assert_eq!(said.iter().filter_map(|s| s.count_at).collect::<Vec<_>>(), [t0 + Duration::from_secs(60)], "the first held starts the count");
        assert!(cap.seen("bob · Phone", t0 + Duration::from_secs(5)).say, "another device's own minute");
        assert_eq!(cap.ended("alice · Firefox", t0 + Duration::from_secs(60)), 3, "the minute's end says the three held");
        assert_eq!(cap.ended("alice · Firefox", t0 + Duration::from_secs(60)), 0, "once");
        let next = cap.seen("alice · Firefox", t0 + Duration::from_secs(61));
        assert_eq!(next, Seen { say: true, held_before: 0, count_at: None }, "a new minute");
        // Held again, and the next minute's first comes before the count is said: it says it, and the minute's end says nothing.
        for n in 0..5 {
            cap.seen("alice · Firefox", t0 + Duration::from_secs(62 + n));
        }
        let after = cap.seen("alice · Firefox", t0 + Duration::from_secs(125));
        assert_eq!((after.say, after.held_before), (true, 3));
        assert_eq!(cap.ended("alice · Firefox", t0 + Duration::from_secs(121)), 0, "said already");
    }

    #[test]
    fn words_and_their_part_are_cut_to_a_line() {
        assert_eq!(cut("abc", 5), "abc");
        assert_eq!(cut("Library · Player", 7), "Library…");
    }
}
