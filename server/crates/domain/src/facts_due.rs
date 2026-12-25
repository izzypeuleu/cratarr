//! When the crate facts (and the one similarity's library built over them) are due a rebuild, and why (SCENARIOS-S3.1, S3.2; DD1's
//! rule: derived library data is never built inside a request). A job rebuilds them behind; readers get the last complete version
//! at once. What they are read from changing makes them due: a library build, other folders, other tag rules, a classical mark or the
//! library's credits, a person's own words (2026-12-07) at once; the catalogue's writes (a background read's, an arrival's) and the words harvested only once quiet for
//! `QUIET` (or `MOST` after the first since the last build, while they keep coming), so a stream of writes rebuilds them once, and
//! never sooner than `SPACED` after the last build or `SHARE` times its own time. After a build that failed, not before its backoff
//! (1 min, doubling, at most 1 h), unless a person's own change came since (SCENARIOS-FB). Pure: the stamps and the times are handed in.

/// What the facts are read from, as stamps: equal stamps, the same inputs. The folders' and the rules' as their hashes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stamps {
    pub folders: u64,
    pub rules: u64,
    /// The library's last build that built something (epoch s): a build of no folder leaves it (issue #12).
    pub built: i64,
    /// The classical marks' stamp.
    pub marks: i64,
    /// The library's builds as of its credits.
    pub credited: u64,
    /// Its builds for the words store's genres alone (`Why::Genres`), in none of the others.
    pub genres: u64,
    /// Those of them a person's own change asked for (a request's: an artist set by hand, a label out), not a lookup's.
    pub by_hand: u64,
    /// The catalogue's writes to what they are read from, counted.
    pub written: u64,
    /// The words harvested (the services'), as one stamp: spaced.
    pub words: i64,
    /// A person's own words (a track's set by hand, the household's album tags, the Catalogue sheet's `words:` choices), as one
    /// stamp: at once (the owner, 2026-12-07).
    pub hand_words: i64,
}

/// The facts as kept: what they were built from, and when (epoch s).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kept {
    pub stamps: Stamps,
    pub at: i64,
    /// How long the build took (seconds): what spaces the next one for writes or words (S3.2, spaced).
    pub took: i64,
}

/// Why they are due a rebuild: the word the log line says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// None built yet (the first start).
    First,
    Build,
    Folders,
    Rules,
    Marks,
    Credits,
    /// A person's own change: credits by hand (the library built again), or their own words. At once, as their change shows.
    ByHand,
    /// The catalogue written to, quiet since (or long enough).
    Writes,
    /// Words harvested since, long enough ago.
    Words,
    /// The library built again for the genres the words store gave it, which came with the facts themselves: of all they read only
    /// Classical asks an album's genres, so they are built again only where a file's Classical is another now.
    Genres,
}

impl Why {
    pub fn word(self) -> &'static str {
        match self {
            Why::First => "first",
            Why::Build => "library built",
            Why::Folders => "folders",
            Why::Rules => "tag rules",
            Why::Marks => "classical marks",
            Why::Credits => "credits",
            Why::ByHand => "changed by hand",
            Why::Writes => "catalogue written",
            Why::Words => "words harvested",
            Why::Genres => "the library's genres",
        }
    }
}

/// How long the writes must be quiet before a rebuild (seconds).
pub const QUIET: i64 = 30;
/// The longest a stream of writes (or the words) holds a rebuild back, from the first since the last build (seconds).
pub const MOST: i64 = 300;

/// The soonest a rebuild for writes or words follows the last build (seconds; S3.2 spaced, the owner, 11-28): 0.17's FACTS_EVERY.
pub const SPACED: i64 = 300;

/// And at least this many times the last build's own time: the job holds at most about a fifth of the CPU at any library's size.
pub const SHARE: i64 = 4;

/// Whether the last build is far enough behind for writes or words to rebuild at `now`: the later of `SPACED` and `SHARE` builds.
fn spaced(kept: &Kept, now: i64) -> bool {
    now - kept.at >= SPACED.max(SHARE * kept.took)
}

/// The catalogue's writes since the facts were built: the first's time and the last's (epoch s); none since: `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Writes {
    pub first: i64,
    pub last: i64,
}

/// A build that failed, in a row (SCENARIOS-FB): the stamps it was tried with (none where they could not be read), when the run of
/// failures began and when the last one was (epoch s), and how many.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Failed {
    pub stamps: Option<Stamps>,
    pub first: i64,
    pub at: i64,
    pub failures: u32,
}

/// What Health says of failing builds (FB4): how many in a row, since when (epoch s), and the last error's first line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failing {
    pub failures: u32,
    pub since: i64,
    pub error: String,
}

/// From this many failures in a row Health says so (FB4).
pub const FAILING: u32 = 3;
/// The first wait after a failure, and the longest (seconds; the owner, 12-04: 1 min, doubling, at most 1 h).
pub const BACKOFF_FIRST: i64 = 60;
pub const BACKOFF_MOST: i64 = 3600;

/// How long after its `failures`-th failure in a row a build is not tried again (FB2): 1 min, doubling, at most 1 h.
pub fn backoff(failures: u32) -> i64 {
    match failures {
        0 => 0,
        n => (BACKOFF_FIRST << (n - 1).min(6)).min(BACKOFF_MOST),
    }
}

/// The failure kept after one more, `before` the run so far (none: the first), the build tried with `stamps`, at `now`.
pub fn failed_again(before: Option<&Failed>, stamps: Option<Stamps>, now: i64) -> Failed {
    Failed { stamps, first: before.map_or(now, |b| b.first), at: now, failures: before.map_or(1, |b| b.failures + 1) }
}

/// Whether a person's own change came between `tried` and `now`: other folders, tag rules, a classical mark, credits by hand (FB3;
/// the stamps S3 makes due at once for a person). A library build, the catalogue's writes, lookups' credits and words are no one's.
fn by_a_person(tried: &Stamps, now: &Stamps) -> bool {
    tried.folders != now.folders || tried.rules != now.rules || tried.marks != now.marks || tried.by_hand != now.by_hand || tried.hand_words != now.hand_words
}

/// Whether the facts kept (`kept`; none yet: `None`) are due a rebuild at `now`, with `inputs` as they stand and `writes` since the
/// build, and why: none built, then what changes them at once (a build, folders, tag rules, marks, a person's own change, in that
/// order), then the writes
/// once quiet `QUIET` or `MOST` after the first, then the credits, then the words; writes, credits and words only once the last
/// build is `spaced` (credits since 11-28 ~22:00, the owner: the catch-up's lookups write them all the time). After a failure
/// (`failed`), not before its backoff, unless a person's own change came since (FB2, FB3).
pub fn due(kept: Option<&Kept>, inputs: &Stamps, writes: Option<Writes>, failed: Option<&Failed>, now: i64) -> Option<Why> {
    let why = due_by_inputs(kept, inputs, writes, now)?;
    if let Some(f) = failed
        && now < f.at + backoff(f.failures)
        && !f.stamps.is_some_and(|tried| by_a_person(&tried, inputs))
    {
        return None;
    }
    Some(why)
}

/// `due` as the inputs and the writes alone say it.
fn due_by_inputs(kept: Option<&Kept>, inputs: &Stamps, writes: Option<Writes>, now: i64) -> Option<Why> {
    let Some(kept) = kept else { return Some(Why::First) };
    let was = &kept.stamps;
    let at_once = [
        (was.built != inputs.built, Why::Build),
        (was.folders != inputs.folders, Why::Folders),
        (was.rules != inputs.rules, Why::Rules),
        (was.marks != inputs.marks, Why::Marks),
        (was.by_hand != inputs.by_hand, Why::ByHand),
        (was.hand_words != inputs.hand_words, Why::ByHand),
    ];
    if let Some((_, why)) = at_once.into_iter().find(|(changed, _)| *changed) {
        return Some(why);
    }
    if was.written != inputs.written {
        // Writes recorded since (their times); a count moved with none recorded (a write before the times were kept): as quiet.
        let settled = writes.is_none_or(|w| now - w.last >= QUIET || now - w.first >= MOST);
        if settled && spaced(kept, now) {
            return Some(Why::Writes);
        }
    }
    if was.credited != inputs.credited && spaced(kept, now) {
        return Some(Why::Credits);
    }
    if was.words != inputs.words && spaced(kept, now) {
        return Some(Why::Words);
    }
    (was.genres != inputs.genres).then_some(Why::Genres)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;
    const BUILT: Stamps = Stamps { folders: 1, rules: 2, built: 100, marks: 3, credited: 4, genres: 1, by_hand: 1, written: 50, words: 6, hand_words: 5 };

    fn kept(ago: i64) -> Kept {
        Kept { stamps: BUILT, at: NOW - ago, took: 40 }
    }

    /// Built `ago` seconds ago, the build taking `took` seconds.
    fn kept_took(ago: i64, took: i64) -> Kept {
        Kept { stamps: BUILT, at: NOW - ago, took }
    }

    fn writes(first_ago: i64, last_ago: i64) -> Option<Writes> {
        Some(Writes { first: NOW - first_ago, last: NOW - last_ago })
    }

    /// S3.1, S3.2 (red first): the facts are due a rebuild, and why, by hand. A build, folders, rules, marks or credits at once; the
    /// catalogue's writes once quiet 30 s, or 5 minutes after the first while they keep coming; words harvested 5 minutes after the
    /// facts were built; nothing changed: not due.
    #[test]
    fn the_facts_are_due_when_their_inputs_change_and_writes_go_quiet() {
        let with = |f: fn(&mut Stamps)| {
            let mut s = BUILT;
            f(&mut s);
            s
        };
        let written = with(|s| s.written = 51);
        let words = with(|s| s.words = 7);
        let rows: [(&str, Option<Kept>, Stamps, Option<Writes>, Option<Why>); 28] = [
            ("none built yet: the first start", None, BUILT, None, Some(Why::First)),
            ("nothing changed", Some(kept(10)), BUILT, None, None),
            ("the library built again", Some(kept(10)), with(|s| s.built = 200), None, Some(Why::Build)),
            ("other folders", Some(kept(10)), with(|s| s.folders = 9), None, Some(Why::Folders)),
            ("other tag rules", Some(kept(10)), with(|s| s.rules = 9), None, Some(Why::Rules)),
            ("a classical mark", Some(kept(10)), with(|s| s.marks = 9), None, Some(Why::Marks)),
            // Credits spaced as writes and words (the owner, 11-28 ~22:00: the catch-up's lookups write them all the time).
            ("the library's credits, built 10 s ago: spaced", Some(kept(10)), with(|s| s.credited = 9), None, None),
            ("the library's credits, built 5 minutes ago", Some(kept(300)), with(|s| s.credited = 9), None, Some(Why::Credits)),
            ("the library's credits, a 100 s build 5 minutes ago: 4x its time", Some(kept_took(300, 100)), with(|s| s.credited = 9), None, None),
            // A person's own change (11-28 ~23:20: the owner's ruling spaces lookups' credits only): at once.
            ("credits by hand, built 10 s ago: at once", Some(kept(10)), with(|s| (s.credited, s.by_hand) = (9, 2)), None, Some(Why::ByHand)),
            ("credits by hand beside a lookup's: at once", Some(kept_took(300, 100)), with(|s| (s.credited, s.by_hand) = (12, 2)), None, Some(Why::ByHand)),
            ("a build beside writes: at once, as a build", Some(kept(10)), with(|s| (s.built, s.written) = (200, 60)), writes(5, 1), Some(Why::Build)),
            ("written to 29 s ago: not quiet yet", Some(kept(400)), written, writes(29, 29), None),
            ("written to 30 s ago: quiet", Some(kept(400)), written, writes(30, 30), Some(Why::Writes)),
            ("writes still coming, the first 299 s ago", Some(kept(400)), written, writes(299, 2), None),
            ("writes still coming, the first 5 minutes ago", Some(kept(400)), written, writes(300, 2), Some(Why::Writes)),
            ("words harvested, built 299 s ago", Some(kept(299)), words, None, None),
            // A person's own words (the owner, 2026-12-07: they show at once; only the services' harvested words stay spaced): a track's
            // words set by hand, the household's album tags, the Catalogue sheet's choices.
            ("a person's own words, built 10 s ago: at once", Some(kept(10)), with(|s| s.hand_words = 8), None, Some(Why::ByHand)),
            ("a person's own words beside the services': at once", Some(kept(10)), with(|s| (s.words, s.hand_words) = (7, 8)), None, Some(Why::ByHand)),
            ("words harvested, built 5 minutes ago", Some(kept(300)), words, None, Some(Why::Words)),
            // Spaced (the owner, 11-28): writes or words wait for the later of 5 min after the build and 4x its time.
            ("quiet, but built 299 s ago: 5 min after the build", Some(kept(299)), written, writes(60, 60), None),
            ("quiet, built 5 minutes ago", Some(kept(300)), written, writes(60, 60), Some(Why::Writes)),
            ("quiet, a 100 s build 399 s ago: 4x its time", Some(kept_took(399, 100)), written, writes(60, 60), None),
            ("quiet, a 100 s build 400 s ago", Some(kept_took(400, 100)), written, writes(60, 60), Some(Why::Writes)),
            ("still coming 5 min, a 100 s build 399 s ago", Some(kept_took(399, 100)), written, writes(300, 2), None),
            ("words, a 100 s build 399 s ago", Some(kept_took(399, 100)), words, None, None),
            ("words, a 100 s build 400 s ago", Some(kept_took(400, 100)), words, None, Some(Why::Words)),
            ("a build just after a long build: at once", Some(kept_took(10, 100)), with(|s| s.built = 200), None, Some(Why::Build)),
        ];
        for (row, kept, inputs, writes, why) in rows {
            assert_eq!(due(kept.as_ref(), &inputs, writes, None, NOW), why, "{row}");
        }
        assert_eq!(Why::Build.word(), "library built");
    }

    /// SCENARIOS-FB FB2, FB3 (red first): after a failure the facts are not due before its backoff (1 min, doubling, at most 1 h),
    /// unless a person's own change came since: folders, tag rules, a classical mark, credits by hand; a library build, writes and
    /// lookups' credits do not lift it.
    #[test]
    fn a_failed_build_waits_its_backoff_and_a_persons_change_lifts_it() {
        assert_eq!([1, 2, 3, 4, 5, 6, 7, 8, 40].map(backoff), [60, 120, 240, 480, 960, 1920, 3600, 3600, 3600]);
        let with = |f: fn(&mut Stamps)| {
            let mut s = BUILT;
            s.rules = 9;
            f(&mut s);
            s
        };
        // Tried for other tag rules (9), and failed.
        let tried = with(|_| {});
        let failed = |ago: i64, failures: u32| Some(Failed { stamps: Some(tried), first: NOW - 5000, at: NOW - ago, failures });
        let rows: [(&str, Stamps, Option<Failed>, Option<Why>); 15] = [
            ("no failure kept: due", tried, None, Some(Why::Rules)),
            ("failed once 59 s ago", tried, failed(59, 1), None),
            ("failed once 60 s ago", tried, failed(60, 1), Some(Why::Rules)),
            ("failed twice 119 s ago", tried, failed(119, 2), None),
            ("failed twice 120 s ago", tried, failed(120, 2), Some(Why::Rules)),
            ("failed 7 times 3599 s ago", tried, failed(3599, 7), None),
            ("failed 40 times an hour ago", tried, failed(3600, 40), Some(Why::Rules)),
            ("other tag rules since: at once", with(|s| s.rules = 10), failed(10, 4), Some(Why::Rules)),
            ("other folders since: at once", with(|s| s.folders = 9), failed(10, 4), Some(Why::Folders)),
            ("a classical mark since: at once", with(|s| s.marks = 9), failed(10, 4), Some(Why::Rules)),
            ("credits by hand since: at once", with(|s| (s.credited, s.by_hand) = (9, 2)), failed(10, 4), Some(Why::Rules)),
            ("a person's own words since: at once", with(|s| s.hand_words = 8), failed(10, 4), Some(Why::Rules)),
            ("the library built since: waits", with(|s| s.built = 200), failed(10, 4), None),
            ("written to since: waits", with(|s| s.written = 99), failed(10, 4), None),
            ("lookups' credits since: waits", with(|s| s.credited = 9), failed(10, 4), None),
        ];
        for (row, inputs, failed, why) in rows {
            assert_eq!(due(Some(&kept(400)), &inputs, None, failed.as_ref(), NOW), why, "{row}");
        }
        // The run of failures: its first kept, one more each time; tried with stamps none could read, no change lifts it.
        let one = failed_again(None, Some(tried), NOW - 100);
        assert_eq!((one.first, one.at, one.failures), (NOW - 100, NOW - 100, 1));
        let two = failed_again(Some(&one), None, NOW);
        assert_eq!((two.first, two.at, two.failures, two.stamps), (NOW - 100, NOW, 2, None));
        assert_eq!(due(Some(&kept(400)), &with(|s| s.rules = 10), None, Some(&two), NOW + 10), None, "no stamps kept: nothing lifts it");
    }
}
