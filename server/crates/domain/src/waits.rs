//! What waits, and why (SCENARIOS-RN2 RN2.3; CHECK-RN2 M2, M5; the owner's "a pure core", 2026-11-22). Health › Activity lists,
//! besides what runs, what waits: a schedule's next round while its due set holds something, a round held by background reading's
//! pause, a poll's one row; and a record's entity carries its pending reads: its own event job's state, or its round's next time only
//! where the round's own set holds the record. Pure: what the runner holds (a schedule's next round, its last answer, its jobs) and
//! what the stores keep (when each read was asked, which releases each round reads) are handed in; a time is given only where one of
//! them holds it, never guessed.

use serde::Serialize;

use crate::event_reads::{Asked, Fresh, Subject};

/// Why a schedule is held now, where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// Nothing holds it.
    No,
    /// Background reading is paused ("Pause background reading", Y7): its round waits for that switch.
    Background,
    /// Something else: its pass or its source switched off. Nothing waits for it.
    Off,
}

/// A schedule as the runner holds it now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    /// A round of it runs now (its job).
    pub running: bool,
    /// It polls (the reading, 2026-11-23: `sync`, `offline`): every round has its look due, by its period.
    pub polls: bool,
    pub held: Held,
    /// What its due set held when last asked, without a job (none: not asked since its last round, or never).
    pub holds: Option<bool>,
    /// Its next round (epoch s), as its loop holds it.
    pub next: i64,
    /// When it last looked (epoch s): its last ask, or its last round's end.
    pub last: Option<i64>,
}

/// What a schedule shows in Activity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shows {
    /// Its round's job, as its one row: a running schedule is never hidden while it works (M2).
    Round,
    /// Nothing: a round with nothing due is not shown (M2); a pass switched off waits for nothing.
    Nothing,
    /// Its next round while its due set holds something, and when it last looked where it has (the owner, 2026-12-08: the row
    /// says both).
    Due { at: i64, last: Option<i64> },
    /// Held by background reading's pause while its due set holds something: no time, it waits for a switch.
    BackgroundOff,
    /// A poll between its rounds: one row for its kind, when it last looked (not a new row each round).
    Looked { at: i64 },
}

/// What holds a schedule now: background reading's pause where it is one of its holds and holds now (`by_background`), else its
/// other holds (`paused`: its pass or its source switched off), else nothing.
pub fn held(paused: bool, by_background: bool) -> Held {
    match (paused, by_background) {
        (_, true) => Held::Background,
        (true, false) => Held::Off,
        (false, false) => Held::No,
    }
}

/// What `s` shows in Activity now (M2): its round's job while it works; a poll, whose look is always due, as its one row, when it
/// last looked; else its next round while its due set holds something, as last asked. Held by background reading's pause, it waits
/// for that switch, no time; switched off, it waits for nothing.
pub fn shows(s: &Schedule) -> Shows {
    if s.running {
        return Shows::Round;
    }
    let due = s.polls || s.holds == Some(true);
    match s.held {
        Held::Off => Shows::Nothing,
        Held::Background if due => Shows::BackgroundOff,
        Held::Background => Shows::Nothing,
        Held::No if s.polls => s.last.map_or(Shows::Nothing, |at| Shows::Looked { at }),
        Held::No if due => Shows::Due { at: s.next, last: s.last },
        Held::No => Shows::Nothing,
    }
}

/// What of a record waits to be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
#[serde(rename_all = "snake_case")]
pub enum PendingOf {
    /// Its files, placed in Incoming and not yet read (the owner, 2026-12-07: "In Incoming, being read").
    Files,
    /// Its own reads, begun by its event (RN2.2's `record:reads` job): whatever was due of it.
    Own,
    /// A release's facts, works and credits (the works, whose composers confirm it classical): MusicBrainz' works round.
    Works,
    /// A release's group's first year and types: MusicBrainz' round.
    Types,
}

/// How a read of a record waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
#[serde(rename_all = "snake_case")]
pub enum PendingHow {
    /// Read now: its own job runs, or the round under way reaches it.
    Reading,
    /// At its round's next time (`at`), as the runner holds it.
    Due,
    /// Its service held until `at` (its turn's `paused_until`), the service by its label (`source`).
    Paused,
    /// Background reading is paused: its round waits for that switch, no time.
    BackgroundOff,
}

/// A read of a record that waits, and why (RN2.3): its own job's state, or its round's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct PendingRead {
    pub read: PendingOf,
    pub how: PendingHow,
    /// The service it asks, by its label ("MusicBrainz"): a round's; its own job's where it is paused for one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub source: Option<String>,
    /// Due: its round's next time; paused: its service's hold's end (epoch s). Never another.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub at: Option<i64>,
}

/// For each of a subject's releases (in its order), the rounds' own sets as the stores keep them: whether the works round reads its
/// facts (the library's release, or a had record's held one: `works::releases_due`'s `all`), and whether the types round reads its
/// group (the library's release: `originals::due_now`'s; its first year wanted is the years round's, `Release::year_wanted`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sets {
    pub works: bool,
    pub types: bool,
}

/// Whether a read asked as `asked` is due again at `now` as the rounds' own stores read it: a fact found stands `found` (for good where
/// none), none found stands `none`; asked at the cut-off is fresh (the stores keep `at >= now - fresh`).
fn due_by_store(asked: Option<Asked>, now: i64, found: Option<i64>, none: i64) -> bool {
    asked.is_none_or(|a| match (a.found, found) {
        (true, Some(stands)) => now - a.at > stands,
        (true, None) => false,
        (false, _) => now - a.at > none,
    })
}

/// What of `subject` MusicBrainz' rounds would read at `now` (M5: only what the round's own set holds, by its own freshness): its
/// works where a release the works round holds is due its facts, its types where a release the types round holds is due its group,
/// or its first year is wanted and due. Each once, works first. Empty while MusicBrainz is switched off.
pub fn round_reads(subject: &Subject, sets: &[Sets], now: i64, fresh: &Fresh) -> Vec<PendingOf> {
    if !subject.musicbrainz {
        return Vec::new();
    }
    let (mut works, mut types) = (false, false);
    for (r, set) in subject.releases.iter().zip(sets) {
        works |= set.works && (r.again || due_by_store(r.facts, now, Some(fresh.facts), fresh.facts_none));
        types |= (set.types && due_by_store(r.types, now, None, fresh.group_none)) || (r.year_wanted && due_by_store(r.year, now, None, fresh.group_none));
    }
    [(works, PendingOf::Works), (types, PendingOf::Types)].into_iter().filter(|(due, _)| *due).map(|(_, read)| read).collect()
}

/// The record's own job now (RN2.2's `record:reads`), as the runner holds it: where it waits for a service's turn held, the service
/// by its label and until when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnJob {
    pub paused: Option<(String, i64)>,
}

/// The round the record's reads wait for: its schedule as the runner holds it (none: not scheduled, so no time to give), its service
/// by its label, and until when that service's turn holds (none: it does not).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Round {
    pub schedule: Option<Schedule>,
    pub source: String,
    pub held_until: Option<i64>,
}

/// A record's pending reads at `now` (RN2.3): its own job's state where one runs (it reads all that was due of it, before any
/// round): paused for its service until the hold's end while it holds, else reading. Else each of `reads` (what its round's own set
/// holds of it, `round_reads`) by its round: read now while the round is under way, due at its next time, paused until its service's
/// hold ends where that is later, waiting with no time while background reading is paused; nothing where no round is scheduled or
/// it is switched off. A hold already over holds nothing.
pub fn pending(own: Option<&OwnJob>, reads: &[PendingOf], round: &Round, now: i64) -> Vec<PendingRead> {
    if let Some(own) = own {
        return vec![match own.paused.as_ref().filter(|(_, until)| *until > now) {
            Some((source, until)) => PendingRead { read: PendingOf::Own, how: PendingHow::Paused, source: Some(source.clone()), at: Some(*until) },
            None => PendingRead { read: PendingOf::Own, how: PendingHow::Reading, source: None, at: None },
        }];
    }
    let Some(s) = round.schedule else { return Vec::new() };
    let hold = round.held_until.filter(|until| *until > now);
    let (how, at) = match s.held {
        Held::Off => return Vec::new(),
        Held::Background => (PendingHow::BackgroundOff, None),
        Held::No if s.running => hold.map_or((PendingHow::Reading, None), |until| (PendingHow::Paused, Some(until))),
        Held::No => match hold {
            Some(until) if until > s.next => (PendingHow::Paused, Some(until)),
            _ => (PendingHow::Due, Some(s.next)),
        },
    };
    reads.iter().map(|&read| PendingRead { read, how, source: Some(round.source.clone()), at }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event_reads::{Asked, Release};

    const DAY: i64 = 86_400;
    const NOW: i64 = 1_800_000_000;
    const NEXT: i64 = NOW + 3 * 3600;
    const LAST: i64 = NOW - 30;
    const FRESH: Fresh = Fresh { facts: 90 * DAY, facts_none: 30 * DAY, group_none: 90 * DAY };

    fn sched(running: bool, polls: bool, held: Held, holds: Option<bool>, last: Option<i64>) -> Schedule {
        Schedule { running, polls, held, holds, next: NEXT, last }
    }

    /// RN2.3, M2: a schedule shows in Activity while its due set holds something (its next round, the runner's time), as its round
    /// while it works, held by background reading's pause with no time; a poll as one row, when it last looked. Never a round with
    /// nothing due shown, a running schedule hidden, a time the runner does not hold, a time while it waits for a switch.
    #[test]
    fn a_schedule_shows_what_it_waits_for() {
        use Held::{Background, No, Off};
        let cases: Vec<(Schedule, Shows, &str)> = vec![
            (sched(true, false, No, Some(true), None), Shows::Round, "a round at work: its one row"),
            (sched(true, false, No, Some(false), None), Shows::Round, "at work, whatever it last said"),
            (sched(true, true, No, None, Some(LAST)), Shows::Round, "a poll at work: its one row, running"),
            (sched(true, false, Background, Some(true), None), Shows::Round, "held while it works: still seen until its round stops"),
            (sched(false, false, No, Some(true), None), Shows::Due { at: NEXT, last: None }, "something due: its next round, the runner's time"),
            (sched(false, false, No, Some(true), Some(LAST)), Shows::Due { at: NEXT, last: Some(LAST) }, "something due, looked before: both times, as held"),
            (sched(false, false, No, Some(false), None), Shows::Nothing, "nothing due: not shown"),
            (sched(false, false, No, None, None), Shows::Nothing, "not asked yet: nothing known, nothing shown"),
            (sched(false, false, Background, Some(true), None), Shows::BackgroundOff, "something due, background reading paused: no time"),
            (sched(false, false, Background, Some(false), None), Shows::Nothing, "paused with nothing due: not shown"),
            (sched(false, false, Background, None, None), Shows::Nothing, "paused, not asked: not shown"),
            (sched(false, false, Off, Some(true), None), Shows::Nothing, "switched off: it waits for nothing"),
            (sched(false, true, No, Some(true), Some(LAST)), Shows::Looked { at: LAST }, "a poll between its rounds: when it last looked"),
            (sched(false, true, No, Some(false), Some(LAST)), Shows::Looked { at: LAST }, "a poll that found nothing: the same one row"),
            (sched(false, true, No, None, None), Shows::Nothing, "a poll before its first look"),
            (sched(false, true, Background, None, Some(LAST)), Shows::BackgroundOff, "a poll held by background reading's pause: its look waits for the switch"),
            (sched(false, true, Off, None, Some(LAST)), Shows::Nothing, "a poll switched off waits for nothing"),
        ];
        for (s, want, why) in &cases {
            let got = shows(s);
            assert_eq!(got, *want, "{why}: {s:?}");
            match got {
                Shows::Due { at, last } => assert_eq!((at, last), (s.next, s.last), "{why}: never a time the runner does not hold"),
                Shows::Looked { at } => assert_eq!(Some(at), s.last, "{why}: when it last looked, as held"),
                Shows::Nothing => assert!(!s.running, "{why}: a running schedule never hidden"),
                Shows::BackgroundOff => assert_eq!(s.held, Background),
                Shows::Round => assert!(s.running),
            }
        }
    }

    /// What holds a schedule: background reading's pause where it is one of its holds and holds (its own words, no time), else its
    /// other holds (switched off), else nothing.
    #[test]
    fn what_holds_a_schedule() {
        let cases = [((false, false), Held::No, "nothing holds it"), ((true, false), Held::Off, "its pass or source switched off"), ((true, true), Held::Background, "background reading paused"), ((false, true), Held::Background, "background reading's pause, its own hold")];
        for ((paused, by_background), want, why) in cases {
            assert_eq!(held(paused, by_background), want, "{why}");
        }
    }

    fn asked(days_ago: i64, found: bool) -> Option<Asked> {
        Some(Asked { at: NOW - days_ago * DAY, found })
    }

    fn release(f: impl FnOnce(&mut Release)) -> Release {
        let mut r = Release { id: "R1".into(), facts: None, again: false, types: None, year_wanted: false, year: None };
        f(&mut r);
        r
    }

    fn subject(releases: Vec<Release>) -> Subject {
        Subject { releases, discogs_due: true, musicbrainz: true, discogs: true, paused: false, refused: Vec::new() }
    }

    const BOTH: Sets = Sets { works: true, types: true };
    const NEITHER: Sets = Sets { works: false, types: false };

    /// RN2.3, M5: what of a record MusicBrainz' rounds would read is what their own sets hold of it, by their own freshness (the
    /// stores' cut-offs: asked at the cut-off is fresh): a had record's release never read, its facts and its group; a release the
    /// works round does not hold (a record not had) nothing, though an event would read it; its first year wanted, the years round's.
    /// Never a read the round would skip; never Discogs' (its round reads a batch in an order, not this one record by a time).
    #[test]
    fn a_rounds_reads_are_what_its_set_holds() {
        use PendingOf::{Types, Works};
        let cases: Vec<(Subject, Vec<Sets>, Vec<PendingOf>, &str)> = vec![
            (subject(vec![release(|_| {})]), vec![BOTH], vec![Works, Types], "a had record's release never read: its works, its group"),
            (subject(vec![release(|_| {})]), vec![NEITHER], vec![], "a record not had: the rounds skip it"),
            (subject(vec![release(|r| r.year_wanted = true)]), vec![NEITHER], vec![Types], "its first year wanted: the years round reads its group"),
            (subject(vec![release(|_| {})]), vec![Sets { works: true, types: false }], vec![Works], "a had record's held release: the works round alone"),
            (subject(vec![release(|r| (r.facts, r.types) = (asked(10, true), asked(10, true)))]), vec![BOTH], vec![], "read within their freshness"),
            (subject(vec![release(|r| (r.facts, r.types) = (asked(91, true), asked(400, true)))]), vec![BOTH], vec![Works], "facts stale; a type found stands"),
            (subject(vec![release(|r| (r.facts, r.types) = (asked(31, false), asked(91, false)))]), vec![BOTH], vec![Works, Types], "none found, past their time"),
            (subject(vec![release(|r| (r.facts, r.types) = (asked(30, false), asked(90, false)))]), vec![BOTH], vec![], "asked at the cut-off: fresh, as the stores read it"),
            (subject(vec![release(|r| (r.facts, r.again, r.types) = (asked(1, true), true, asked(1, true)))]), vec![BOTH], vec![Works], "due again before its parents or credits"),
            (subject(vec![release(|r| (r.types, r.year_wanted, r.year) = (asked(1, true), true, asked(91, false)))]), vec![Sets { works: false, types: true }], vec![Types], "its year not found, past its time"),
            (
                subject(vec![release(|_| {}), release(|r| r.id = "R2".into())]),
                vec![BOTH, BOTH],
                vec![Works, Types],
                "two releases: each read once in the list",
            ),
            (Subject { musicbrainz: false, ..subject(vec![release(|_| {})]) }, vec![BOTH], vec![], "MusicBrainz switched off: nothing"),
        ];
        for (s, sets, want, why) in &cases {
            assert_eq!(round_reads(s, sets, NOW, &FRESH), *want, "{why}");
        }
    }

    fn round(schedule: Option<Schedule>, held_until: Option<i64>) -> Round {
        Round { schedule, source: "MusicBrainz".into(), held_until }
    }

    fn read(read: PendingOf, how: PendingHow, at: Option<i64>, source: Option<&str>) -> PendingRead {
        PendingRead { read, how, at, source: source.map(str::to_string) }
    }

    /// RN2.3: a record's pending reads are its own: its event job's state where one runs (paused for its service until the hold's end,
    /// from `paused_until`); else each read its round's set holds, at the round's next time, read now where the round is under way,
    /// paused until the hold's end where its service is held past the round's time, waiting with no time while background reading is
    /// paused. Never a time the runner or the store does not hold; nothing where no round is scheduled or it is switched off.
    #[test]
    fn a_records_pending_reads_say_why() {
        use PendingHow::{BackgroundOff, Due, Paused, Reading};
        use PendingOf::{Own, Types, Works};
        let idle = sched(false, false, Held::No, Some(true), None);
        let both = [Works, Types];
        let mine = |paused: Option<(&str, i64)>| OwnJob { paused: paused.map(|(s, u)| (s.to_string(), u)) };
        let cases: Vec<(Option<OwnJob>, &[PendingOf], Round, Vec<PendingRead>, &str)> = vec![
            (Some(mine(None)), &both, round(Some(idle), None), vec![read(Own, Reading, None, None)], "its own job runs: its state, no round time"),
            (
                Some(mine(Some(("MusicBrainz", NOW + 600)))),
                &both,
                round(Some(idle), Some(NOW + 600)),
                vec![read(Own, Paused, Some(NOW + 600), Some("MusicBrainz"))],
                "its own job paused for MusicBrainz until the hold's end",
            ),
            (Some(mine(None)), &[], round(None, None), vec![read(Own, Reading, None, None)], "its own job, nothing else due"),
            (None, &both, round(Some(idle), None), vec![read(Works, Due, Some(NEXT), Some("MusicBrainz")), read(Types, Due, Some(NEXT), Some("MusicBrainz"))], "in its round's set: the round's next time"),
            (None, &[], round(Some(idle), None), vec![], "nothing in its round's set: nothing"),
            (None, &both, round(None, None), vec![], "no round scheduled: no time to give"),
            (None, &[Works], round(Some(sched(false, false, Held::Background, Some(true), None)), None), vec![read(Works, BackgroundOff, None, Some("MusicBrainz"))], "background reading paused: no time"),
            (None, &[Works], round(Some(sched(false, false, Held::Off, Some(true), None)), None), vec![], "switched off: nothing waits"),
            (None, &[Works], round(Some(sched(true, false, Held::No, Some(true), None)), None), vec![read(Works, Reading, None, Some("MusicBrainz"))], "the round under way reaches it"),
            (None, &[Works], round(Some(idle), Some(NOW + 600)), vec![read(Works, Due, Some(NEXT), Some("MusicBrainz"))], "a hold that ends before its round: the round's time"),
            (None, &[Works], round(Some(idle), Some(NEXT + 600)), vec![read(Works, Paused, Some(NEXT + 600), Some("MusicBrainz"))], "held past its round: until the hold's end"),
            (None, &[Works], round(Some(sched(true, false, Held::No, Some(true), None)), Some(NOW + 60)), vec![read(Works, Paused, Some(NOW + 60), Some("MusicBrainz"))], "under way while held: until the hold's end"),
            (None, &[Works], round(Some(idle), Some(NOW - 5)), vec![read(Works, Due, Some(NEXT), Some("MusicBrainz"))], "a hold already over holds nothing"),
        ];
        for (own, reads, r, want, why) in &cases {
            let got = pending(own.as_ref(), reads, r, NOW);
            assert_eq!(got, *want, "{why}");
            for p in &got {
                let held = [r.schedule.map(|s| s.next), r.held_until, own.as_ref().and_then(|o| o.paused.as_ref().map(|p| p.1))];
                assert!(p.at.is_none_or(|at| held.contains(&Some(at))), "{why}: {p:?}: a time the runner or the store holds");
            }
        }
    }
}
