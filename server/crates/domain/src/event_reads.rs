//! A subject's own reads, begun by its event (SCENARIOS-RN2 RN2.2: events first, rounds as backfill; the owner's "a pure core",
//! 2026-11-22). An arrival, a record opened by a person (LK's open route, never a GET) and a reference newly kept each begin one job
//! for their record, which reads what is due of it now: each MusicBrainz release it holds, its facts and works (the works pass's
//! read) and its group's year and types (the originals pass's), then Discogs' facts by a confirmed link (CRED.11's read, its own due
//! marker). Each read stands for its source's freshness, the same the global rounds read, so a round skips what an event read within
//! it, and an event reads nothing twice within it. A source switched off is asked nothing; an arrival, which nobody asked for, waits
//! while background reading is paused (the round reads it later). Pure: the time and what is kept are handed in.

/// What began the reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Cratarr first knows the record in an Incoming library.
    Arrival,
    /// A person opened it (LK's open route).
    Open,
    /// A reference of it newly kept: a match, a hand's link, a guess confirmed.
    Kept,
}

/// When a read was last asked (epoch s), and whether its source had what it asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asked {
    pub at: i64,
    pub found: bool,
}

/// One MusicBrainz release the record holds (its files' or a reference that counts), as the stores keep its reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub id: String,
    /// Its facts, works and credits: when asked (the works pass's `mb_releases`).
    pub facts: Option<Asked>,
    /// Its facts due again whatever their time: kept before their works' parents, or their credits.
    pub again: bool,
    /// Its group's types (`release_types`, under today's rule).
    pub types: Option<Asked>,
    /// Its group's first year wanted (the files carry no original date), and when asked (`original_years`).
    pub year_wanted: bool,
    pub year: Option<Asked>,
}

/// How long a read stands (seconds): a release's facts found, its facts not found, its group's year or types not found. A year or a
/// type found stands for good, as the originals pass reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fresh {
    pub facts: i64,
    pub facts_none: i64,
    pub group_none: i64,
}

/// The record as its reads see it: its releases; whether its Discogs facts are due by their own marker; which sources are switched
/// on; whether background reading is paused; the reads its sources refused lately (SCENARIOS-S2.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    pub releases: Vec<Release>,
    pub discogs_due: bool,
    pub musicbrainz: bool,
    pub discogs: bool,
    pub paused: bool,
    pub refused: Vec<(Read, Refused)>,
}

/// A read (or a matching) its source refused (asked Cratarr to wait, could not be reached, switched off) and kept so: when last, and
/// how many times in a row. An answer, found or none, clears it (SCENARIOS-S2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refused {
    pub at: i64,
    pub times: u32,
}

/// How many records' own reads read at once (SCENARIOS-S4 S4.4): the others wait, in the order they came. MusicBrainz answers one
/// ask a second whatever runs, so more at once read no sooner and each holds its client, its connection and its work under way.
pub const AT_ONCE: usize = 4;

/// The wait after the first refusal (seconds); it doubles with each refusal after it.
pub const BACKOFF_FIRST: i64 = 60;
/// The longest wait: a day.
pub const BACKOFF_MOST: i64 = 86_400;

/// How long a read refused `times` times in a row waits before it is due again: a minute after the first, doubling with each, a day
/// at most.
pub fn backoff(times: u32) -> i64 {
    let doubled = BACKOFF_FIRST.saturating_mul(1_i64.checked_shl(times.saturating_sub(1)).unwrap_or(i64::MAX));
    doubled.clamp(BACKOFF_FIRST, BACKOFF_MOST)
}

/// Whether a read refused so still waits at `now` (none kept: it does not).
pub fn waits(refused: Option<Refused>, now: i64) -> bool {
    refused.is_some_and(|r| now - r.at < backoff(r.times))
}

/// Whether `read` still waits on its refusal among `refused` at `now`.
fn held(refused: &[(Read, Refused)], read: &Read, now: i64) -> bool {
    waits(refused.iter().find(|(r, _)| r == read).map(|(_, kept)| *kept), now)
}

/// A read of the subject's, in the order the job reads them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    /// A release's facts, works and credits (the classical confirmation reads its works).
    Facts(String),
    /// A release's group's year (where wanted) and types.
    Group(String),
    /// Discogs' facts by a confirmed link (after the facts, whose links it reads by).
    Discogs,
}

fn stale(asked: Option<Asked>, now: i64, found: Option<i64>, none: i64) -> bool {
    asked.is_none_or(|a| match (a.found, found) {
        (true, Some(stands)) => now - a.at >= stands,
        (true, None) => false,
        (false, _) => now - a.at >= none,
    })
}

/// What `event` begins of `subject` at `now`: each release's facts where stale or due again, each release's group where its types,
/// or its wanted year, are stale, then Discogs' facts where due; MusicBrainz' reads none while it is switched off, Discogs' none while
/// it is; nothing for an arrival while background reading is paused; no read its source refused within its backoff, by any event
/// (SCENARIOS-S2.3). Empty: no job begins.
pub fn due(event: Event, subject: &Subject, now: i64, fresh: &Fresh) -> Vec<Read> {
    if event == Event::Arrival && subject.paused {
        return Vec::new();
    }
    let mut out = Vec::new();
    if subject.musicbrainz {
        for r in &subject.releases {
            if r.again || stale(r.facts, now, Some(fresh.facts), fresh.facts_none) {
                out.push(Read::Facts(r.id.clone()));
            }
        }
        for r in &subject.releases {
            if stale(r.types, now, None, fresh.group_none) || (r.year_wanted && stale(r.year, now, None, fresh.group_none)) {
                out.push(Read::Group(r.id.clone()));
            }
        }
    }
    if subject.discogs && subject.discogs_due {
        out.push(Read::Discogs);
    }
    out.retain(|read| !held(&subject.refused, read, now));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400;
    const NOW: i64 = 1_800_000_000;
    const FRESH: Fresh = Fresh { facts: 180 * DAY, facts_none: 30 * DAY, group_none: 90 * DAY };

    fn asked(days_ago: i64, found: bool) -> Option<Asked> {
        Some(Asked { at: NOW - days_ago * DAY, found })
    }

    /// "Nightfall", an arrival whose files name its release, never read.
    fn nightfall() -> Subject {
        Subject {
            releases: vec![Release { id: "R1".into(), facts: None, again: false, types: None, year_wanted: true, year: None }],
            discogs_due: true,
            musicbrainz: true,
            discogs: true,
            paused: false,
            refused: Vec::new(),
        }
    }

    fn with(f: impl FnOnce(&mut Subject)) -> Subject {
        let mut s = nightfall();
        f(&mut s);
        s
    }

    fn release(f: impl FnOnce(&mut Release)) -> Subject {
        with(|s| f(&mut s.releases[0]))
    }

    /// RN2.2: an event reads what is due of its subject, each source by its own freshness, in its order (the facts, whose works confirm
    /// it classical and whose links Discogs is read by, first); nothing twice within its freshness; a source switched off never; an
    /// arrival nothing while background reading is paused, an open or a kept reference all the same.
    #[test]
    fn an_event_reads_what_is_due_of_its_subject() {
        let all = vec![Read::Facts("R1".into()), Read::Group("R1".into()), Read::Discogs];
        let cases: Vec<(Event, Subject, Vec<Read>, &str)> = vec![
            (Event::Arrival, nightfall(), all.clone(), "never read: its facts, its group, Discogs, in that order"),
            (Event::Open, nightfall(), all.clone(), "an open reads the same"),
            (Event::Kept, nightfall(), all.clone(), "a kept reference the same"),
            (Event::Arrival, release(|r| r.facts = asked(10, true)), vec![Read::Group("R1".into()), Read::Discogs], "its facts read ten days ago: not again"),
            (Event::Arrival, release(|r| r.facts = asked(180, true)), all.clone(), "its facts past their 180 days"),
            (Event::Arrival, release(|r| r.facts = asked(29, false)), vec![Read::Group("R1".into()), Read::Discogs], "none found 29 days ago: not yet"),
            (Event::Arrival, release(|r| r.facts = asked(30, false)), all.clone(), "none found 30 days ago: again"),
            (Event::Arrival, release(|r| (r.facts, r.again) = (asked(1, true), true)), all.clone(), "kept before its parents or credits: due again"),
            (Event::Open, release(|r| (r.types, r.year) = (asked(900, true), asked(900, true))), vec![Read::Facts("R1".into()), Read::Discogs], "a type and a year found stand"),
            (Event::Open, release(|r| (r.types, r.year) = (asked(89, false), asked(2, true))), vec![Read::Facts("R1".into()), Read::Discogs], "no type found 89 days ago: not yet"),
            (Event::Open, release(|r| (r.types, r.year) = (asked(90, false), asked(2, true))), all.clone(), "no type found 90 days ago: again"),
            (Event::Open, release(|r| (r.types, r.year, r.year_wanted) = (asked(2, true), asked(95, false), true)), all.clone(), "its year wanted, none found 95 days ago"),
            (Event::Open, release(|r| (r.types, r.year, r.year_wanted) = (asked(2, true), None, false)), vec![Read::Facts("R1".into()), Read::Discogs], "its files carry a year: none wanted"),
            (Event::Open, with(|s| s.discogs_due = false), vec![Read::Facts("R1".into()), Read::Group("R1".into())], "Discogs' facts fresh by their marker"),
            (Event::Kept, with(|s| s.musicbrainz = false), vec![Read::Discogs], "MusicBrainz switched off: asked nothing"),
            (Event::Kept, with(|s| s.discogs = false), vec![Read::Facts("R1".into()), Read::Group("R1".into())], "Discogs switched off: asked nothing"),
            (Event::Arrival, with(|s| s.paused = true), vec![], "an arrival while background reading is paused: the round reads it later"),
            (Event::Open, with(|s| s.paused = true), all.clone(), "a person's open while paused: read"),
            (Event::Kept, with(|s| s.paused = true), all.clone(), "a reference a person kept while paused: read"),
            (Event::Arrival, with(|s| (s.releases, s.discogs_due) = (Vec::new(), false)), vec![], "nothing it holds is due: no job"),
        ];
        for (event, subject, reads, why) in cases {
            assert_eq!(due(event, &subject, NOW, &FRESH), reads, "{why}");
        }
        let two = with(|s| s.releases.push(Release { id: "R2".into(), facts: None, again: false, types: None, year_wanted: false, year: None }));
        assert_eq!(
            due(Event::Arrival, &two, NOW, &FRESH),
            [Read::Facts("R1".into()), Read::Facts("R2".into()), Read::Group("R1".into()), Read::Group("R2".into()), Read::Discogs],
            "two releases: their facts first, then their groups, Discogs last"
        );
    }

    /// S2.3 (red first): a read its source refused (asked Cratarr to wait, out of reach, switched off) waits before it is due again: a
    /// minute after the first refusal, doubling with each, a day at most; each read its own wait; an answer clears it (no refusal
    /// kept: only its freshness counts).
    #[test]
    fn a_refused_read_waits_its_backoff() {
        let facts = |times: u32, secs_ago: i64| vec![(Read::Facts("R1".into()), Refused { at: NOW - secs_ago, times })];
        let facts_due = |s: &Subject| due(Event::Arrival, s, NOW, &FRESH).contains(&Read::Facts("R1".into()));
        let rows: [(&str, Vec<(Read, Refused)>, bool); 10] = [
            ("none kept", vec![], true),
            ("refused once, 59 s ago", facts(1, 59), false),
            ("refused once, a minute ago", facts(1, 60), true),
            ("twice, 119 s ago", facts(2, 119), false),
            ("twice, 2 minutes ago", facts(2, 120), true),
            ("five times, 959 s ago", facts(5, 959), false),
            ("five times, 16 minutes ago", facts(5, 960), true),
            ("twelve times, a day less a second ago", facts(12, 86_399), false),
            ("twelve times, a day ago: never longer than a day", facts(12, 86_400), true),
            ("another read refused holds this one nothing", vec![(Read::Group("R1".into()), Refused { at: NOW, times: 3 })], true),
        ];
        for (row, kept, is_due) in rows {
            assert_eq!(facts_due(&with(|s| s.refused = kept)), is_due, "{row}");
        }
        let held = with(|s| s.refused = vec![(Read::Group("R1".into()), Refused { at: NOW - 10, times: 1 }), (Read::Discogs, Refused { at: NOW - 10, times: 1 })]);
        assert_eq!(due(Event::Arrival, &held, NOW, &FRESH), vec![Read::Facts("R1".into())], "its group and Discogs wait, its facts are due");
        assert!(!facts_due(&release(|r| r.facts = asked(0, true))), "answered after them (its refusal cleared): its freshness holds it");
        assert_eq!([backoff(1), backoff(2), backoff(5), backoff(12), backoff(40)], [60, 120, 960, 86_400, 86_400]);
        assert!(waits(Some(Refused { at: NOW - 30, times: 1 }), NOW) && !waits(None, NOW));
    }
}
