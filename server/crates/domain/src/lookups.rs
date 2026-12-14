//! The outside lookups' small decisions (SCENARIOS-LOOKUPS; the owner's rule of 2026-11-21 04:43: a GET reads only what is stored,
//! every outside lookup is a job begun by an open or a schedule). Pure: the words, the times and what is kept are handed in.
//!
//! - **A typed search's key** ([`search_key`], LK.D8): one Cratarr-owned job a query, whoever asks: its words folded (case and
//!   spaces), its sources and kinds as a set, its page (`limit`, `offset`: Find's next page is another key). No words, no search.
//! - **Discover's look at its open** ([`look_due`], LK.D5; OQ-LK-1 (a)): begun when the last is over a day old and none runs, today's
//!   GET condition moved onto the open.

/// The sources a typed search asks by default, in their order (LK.D8).
pub const SEARCH_SOURCES: [&str; 2] = ["musicbrainz", "discogs"];
/// The kinds of row a typed search lists by default (LK.D8; SLB's labels the third).
pub const SEARCH_KINDS: [&str; 3] = ["albums", "artists", "labels"];

/// A typed search's key (LK.D8): `q`'s words folded (lower case, one space between, none around), the `sources` and `kinds` asked
/// (each a set, in the defaults' order; none given: the defaults; an unknown one dropped), and the page. None: no words, or no source
/// or kind left.
pub fn search_key(q: &str, sources: &[String], kinds: &[String], limit: usize, offset: usize) -> Option<String> {
    let words = q.split_whitespace().map(str::to_lowercase).collect::<Vec<_>>().join(" ");
    if words.is_empty() {
        return None;
    }
    // Each a set, in the defaults' order: none given, the defaults; an unknown one dropped.
    let pick = |given: &[String], all: &[&'static str]| -> String {
        let picked: Vec<&str> = all.iter().copied().filter(|a| given.is_empty() || given.iter().any(|g| g.trim().eq_ignore_ascii_case(a))).collect();
        picked.join(",")
    };
    let (sources, kinds) = (pick(sources, &SEARCH_SOURCES), pick(kinds, &SEARCH_KINDS));
    if sources.is_empty() || kinds.is_empty() {
        return None;
    }
    Some(format!("{words}|{sources}|{kinds}|{limit}|{offset}"))
}

/// Whether Discover's open begins the account's look (LK.D5): the last look over `fresh` seconds old at `now` (or none yet), and
/// none running.
pub fn look_due(last: Option<i64>, running: bool, now: i64, fresh: i64) -> bool {
    !running && last.is_none_or(|at| now - at > fresh)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| (*x).to_string()).collect()
    }

    /// LK.D8: one key a query, whoever asks and however they typed it ("warp" and "WARP " are one job); the sources and kinds a set, the
    /// defaults where none is given; "warp films" and "warp records" two keys, neither the other's; Find's next page another key; no
    /// words, no search. Red first: the stub keys nothing.
    #[test]
    fn a_typed_search_is_keyed_by_its_folded_words() {
        let warp = search_key("warp", &[], &[], 20, 0);
        assert!(warp.is_some(), "a query of words is keyed");
        assert_eq!(search_key("  WARP ", &[], &[], 20, 0), warp, "carol's \"WARP \" is alice's \"warp\"");
        assert_eq!(search_key("warp", &v(&["discogs", "musicbrainz"]), &v(&["labels", "artists", "albums"]), 20, 0), warp, "the defaults, in any order");
        assert_eq!(search_key("warp", &v(&["musicbrainz", "musicbrainz", "spotify"]), &[], 20, 0), search_key("warp", &v(&["musicbrainz"]), &[], 20, 0), "a set; an unknown source dropped");
        assert_ne!(search_key("warp", &v(&["musicbrainz"]), &[], 20, 0), warp, "\"Find more music\" (MusicBrainz alone) is its own key");
        assert_ne!(search_key("warp films", &[], &[], 20, 0), search_key("warp records", &[], &[], 20, 0), "two queries, two keys");
        assert_eq!(search_key("warp  films", &[], &[], 20, 0), search_key("Warp Films", &[], &[], 20, 0));
        assert_ne!(search_key("warp", &[], &[], 20, 20), warp, "Find's next page is another key");
        assert_eq!(search_key("   ", &[], &[], 20, 0), None, "no words, no search");
        assert_eq!(search_key("warp", &v(&["spotify"]), &[], 20, 0), None, "no source left");
    }

    /// LK.D5 (OQ-LK-1 (a)): Discover's open begins the look when the last is over a day old, or none was made, and none runs; within the
    /// day, or while one runs, none (Look again stays its own POST). Red first: the stub begins none.
    #[test]
    fn discovers_open_begins_its_look_when_a_day_old() {
        const DAY: i64 = 86_400;
        const NOW: i64 = 1_800_000_000;
        let cases = [
            (None, false, true, "never looked: begun"),
            (Some(NOW - 25 * 3600), false, true, "alice's, 25 hours old: begun"),
            (Some(NOW - 2 * 3600), false, false, "bob's, 2 hours old: none"),
            (Some(NOW - 25 * 3600), true, false, "one running: none"),
            (None, true, false, "one running, never ended: none"),
        ];
        for (last, running, want, case) in cases {
            assert_eq!(look_due(last, running, NOW, DAY), want, "{case}");
        }
    }
}
