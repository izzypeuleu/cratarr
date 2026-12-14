//! A service's hold, decided (SCENARIOS-RN2 RN2.4; TN.3; the owner's "a pure core", 2026-11-22 18:17): what each answer of a service
//! does to its run, and how long its turn holds every asker after it. The turn (`clients::turn`) reads its policy, calls this with each
//! answer and the time, keeps the run, and keeps the hold in the journal's `source_pauses`. Pure: no clock, the time is handed in.
//!
//! - **A limit answer** (a 429, MusicBrainz's 503, AcoustID's code 14): a run's first holds for what it said, else for `first`; each
//!   in a row for `max(said, min(last × 2, most))`, so never above `most` unless it said more, never below what it said; the run
//!   keeps that wait (O4). Being an answer, it ends a run of unreachable answers. Its jitter is the turn's (PC4), never the run's.
//! - **An unreachable answer** (a timeout, a refused connection, a 5xx that is no limit answer) is counted in a row: at the source's
//!   threshold, `count` within `within` seconds of the run's first, it holds for `first`; each one after it in the run (a probe that
//!   fails) doubles that to `most`. It leaves the limit answers' run alone, and is never counted as one.
//! - **Any other answer** ends the unreachable run and the trouble, and steps the limit answers' run down a rung (PC1, Lidarr's
//!   escalation ladder): the next limit answer holds for the rung below the last, not for `first` again.
//!
//! And the background's pace (SCENARIOS-S3 O8, AIMD): each limit answer doubles its gap between questions, to a cap; each other
//! answer narrows it a step, back to its floor (the source's rule). An unreachable answer leaves it: its probes are held already.
//! A person's questions keep the source's own gap.

use serde::{Deserialize, Serialize};

/// What an answer is to a service's turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Heard {
    /// Its limit answer, and how long it said to wait (seconds), where it said.
    Limit { said: Option<u64> },
    Unreachable,
    Answered,
}

/// A source's waits (its policy's): a hold's first, its cap, and its threshold of unreachability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waits {
    pub first: u64,
    pub most: u64,
    /// Unreachable answers in a row that hold it…
    pub count: u32,
    /// …the first and the last within this many seconds.
    pub within: u64,
}

/// A source's runs as its turn keeps them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    /// The limit answers' run: its last wait (seconds), none after any other answer.
    pub limit: Option<u64>,
    /// The unreachable answers in a row, and when the first of them came (epoch s).
    pub out: u32,
    pub out_since: Option<i64>,
    /// Its unreachability's hold, once its threshold was met: its last wait (seconds), doubling at each failed probe.
    pub out_wait: Option<u64>,
    /// Since when it has been in trouble (epoch s): the first answer of the run that holds it. None while it holds nothing.
    pub since: Option<i64>,
}

/// A hold an answer sets: for how long (seconds), and whether for unreachability (else a limit answer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hold {
    pub wait: u64,
    pub unreachable: bool,
}

/// An answer `heard` at `at` (epoch s), with the source's `waits`, after `run`: the run after it, and the hold it sets, if any.
pub fn hear(run: &Run, heard: Heard, at: i64, waits: &Waits) -> (Run, Option<Hold>) {
    match heard {
        Heard::Answered => {
            // A rung down; a run with nothing left to step down (a first of nothing) ends.
            let limit = run.limit.map(|d| d / 2).filter(|d| *d >= waits.first && *d > 0);
            (Run { limit, ..Run::default() }, None)
        }
        Heard::Limit { said } => {
            let wait = match run.limit {
                None => said.unwrap_or(waits.first),
                Some(last) => last.saturating_mul(2).min(waits.most).max(said.unwrap_or(0)),
            };
            let next = Run { limit: Some(wait), since: run.since.or(Some(at)), ..Run::default() };
            (next, Some(Hold { wait, unreachable: false }))
        }
        Heard::Unreachable => {
            let mut next = *run;
            if let Some(w) = run.out_wait {
                let wait = (w * 2).min(waits.most);
                next.out_wait = Some(wait);
                return (next, Some(Hold { wait, unreachable: true }));
            }
            match run.out_since {
                Some(first) if at - first <= waits.within as i64 => next.out += 1,
                _ => (next.out, next.out_since) = (1, Some(at)),
            }
            if next.out < waits.count.max(2) {
                return (next, None);
            }
            next.out_wait = Some(waits.first);
            next.since = run.since.or(next.out_since);
            (next, Some(Hold { wait: waits.first, unreachable: true }))
        }
    }
}

/// A source's background pace (SCENARIOS-S3 O8, AIMD): its floor, its rule's gap (ms); the most a run of refusals widens it to (ms);
/// how much each answer narrows it back (ms).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pace {
    pub floor: u64,
    pub cap: u64,
    pub step: u64,
}

/// The background's gap (ms) after `heard` at gap `gap` (O8): a limit answer doubles it to the cap, any other answer narrows it a
/// step to the floor, an unreachable answer leaves it (its probes are held already). Never under the floor. Pure.
pub fn pace(gap: u64, heard: Heard, pace: &Pace) -> u64 {
    let gap = gap.max(pace.floor);
    match heard {
        Heard::Limit { .. } => gap.saturating_mul(2).min(pace.cap.max(pace.floor)),
        Heard::Answered => gap.saturating_sub(pace.step).max(pace.floor),
        Heard::Unreachable => gap,
    }
}

impl Pace {
    /// A source's background pace from its floor (ms, O8): a cap of four times it, and a step that brings the cap back to the floor
    /// in ten answers (MusicBrainz: 1.1 s, 4.4 s, 0.33 s; production's refusals, 12-01 to 12-07, came 5 to 14 a minute against
    /// about 55 questions: one refusal in five answers stays within twice the floor).
    pub const fn of(floor: u64) -> Pace {
        Pace { floor, cap: floor * 4, step: floor * 3 / 10 }
    }
}

/// The most a hold's end is moved on (ms, PC4): half a minute.
pub const JITTER_MOST_MS: u64 = 30_000;

/// How far a hold of `wait` (ms) ends later (ms), for `key` (PC4, AWS: jitter on every timer, a consistent one per server): a tenth
/// of it at most, `JITTER_MOST_MS` at most; the same key, the same jitter.
pub fn jitter(wait: u64, key: u64) -> u64 {
    let most = (wait / 10).min(JITTER_MOST_MS);
    if most == 0 { 0 } else { key % (most + 1) }
}
