//! An artist's own reads, begun by its open, by the builder's schedule, or by Discover's look (SCENARIOS-LOOKUPS LK.D3, LK.D4;
//! SCENARIOS-DC3 ENT.14, MATCH.8 (f); the owner's rule of 2026-11-21 04:43: a GET reads only what is stored, every outside lookup is a
//! job; SCENARIOS-RN2 RN2.2's shape: one job a subject, keyed by it, reading what is due of it now). An artist's open (any account's,
//! a POST) reads what is due of it: its name at MusicBrainz (NAMES.14), its picture and description (PIC), and each of its lists
//! ("Not in your library", ENT.14), each by its own freshness, so an open while they are fresh asks nothing. The builder's schedule
//! reads the library's artists' pictures and descriptions alone (its lists are retention's paced re-read, RT01c), and waits while
//! background reading is paused; a person's open does not. A source switched off is asked nothing; an artist with no list of its own
//! ("Various Artists", Z1) has none read; one a picture read could ask nothing (a name two artists here share and no id, X8) has none
//! begun, and a list is never read by a name two artists here share (X8): only by an id the artist holds at its source. Pure: the
//! time and what is kept are handed in.

/// What began the reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// A person opened the artist (`POST /api/artists/open { artist }`), any account's.
    Open,
    /// The builder's schedule came to it (the library's artists, one a tick).
    Schedule,
}

/// When a read was last asked (epoch s), and whether its source had what it asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asked {
    pub at: i64,
    pub found: bool,
}

/// One of the artist's lists, a source switched on: when it was last read, when a read of it last failed (none: never), and whether
/// the artist holds an id there to read it by (else its source finds it by the artist's name, or not at all).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
    pub source: String,
    pub read: Option<i64>,
    pub failed: Option<i64>,
    pub by_id: bool,
}

/// The artist as its reads see it: whether it has a list of its own, whether another artist here holds its name (X8), the MusicBrainz
/// ids it holds (every one, MATCH.8 (f)), when MusicBrainz's name of it was read, when its picture and description were, whether a
/// picture read could ask anything of it, its lists at the sources switched on, whether MusicBrainz is switched on, whether
/// background reading is paused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    pub listless: bool,
    pub namesake: bool,
    pub mbids: Vec<String>,
    pub name_read: Option<i64>,
    pub facts: Option<Asked>,
    pub asks_facts: bool,
    pub lists: Vec<List>,
    pub musicbrainz: bool,
    pub paused: bool,
    /// Its related artists and MusicBrainz's relations (SCENARIOS-DC3 REL.8; LK.D4 row 15), one look a MusicBrainz id it holds: each
    /// as a `List` whose `source` is that id (MATCH.8 (f)).
    pub related: Vec<List>,
    /// Its Discogs facts and relations (REL.8, REL.9), Discogs switched on with the server's key: whether it can be asked by an id
    /// (a Discogs id held, or MusicBrainz's link from one held; never a search by its name), and when it was last asked. None:
    /// switched off, or no key.
    pub discogs: Option<Discogs>,
}

/// An artist's Discogs read as `due` sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Discogs {
    pub by_id: bool,
    pub read: Option<Asked>,
}

/// How long each read stands (seconds): its name read; its facts found (a picture or a description), and none found; its lists, and
/// a list whose read failed before it is asked again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fresh {
    pub name: i64,
    pub facts: i64,
    pub facts_none: i64,
    pub lists: i64,
    pub list_retry: i64,
    /// Its related artists' look; its Discogs facts found, and none found.
    pub related: i64,
    pub discogs: i64,
    pub discogs_none: i64,
}

/// A read of the artist's, in the order its job reads them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    /// Its name at MusicBrainz, by the id it holds (NAMES.14).
    Name,
    /// Its picture and description, every id it holds asked (PIC, MATCH.8 (f)).
    Facts,
    /// Its list at a source ("Not in your library", ENT.14).
    List(String),
    /// Its related artists and MusicBrainz's relations, by every MusicBrainz id it holds (REL.8 (b), MATCH.8 (f)).
    Related,
    /// Its Discogs facts and relations, by the id it holds there (REL.8 (b), REL.9 (b)).
    Discogs,
}

fn stale(asked: Option<Asked>, now: i64, found: i64, none: i64) -> bool {
    asked.is_none_or(|a| now - a.at >= if a.found { found } else { none })
}

/// What `event` begins of `subject` at `now`: for an open, its name where it holds a MusicBrainz id and MusicBrainz is on and the
/// name is stale, its facts where stale, each list stale and not failed within its retry, and read by an id where another artist
/// holds its name (X8); for the builder's schedule its facts alone, nothing while background reading is paused. Empty: no job
/// begins.
pub fn due(event: Event, subject: &Subject, now: i64, fresh: &Fresh) -> Vec<Read> {
    if event == Event::Schedule && subject.paused {
        return Vec::new();
    }
    let mut out = Vec::new();
    let open = event == Event::Open;
    if open && subject.musicbrainz && !subject.mbids.is_empty() && subject.name_read.is_none_or(|at| now - at >= fresh.name) {
        out.push(Read::Name);
    }
    if subject.asks_facts && stale(subject.facts, now, fresh.facts, fresh.facts_none) {
        out.push(Read::Facts);
    }
    if open && !subject.listless {
        for list in &subject.lists {
            let read_due = list.read.is_none_or(|at| now - at >= fresh.lists);
            let waits = list.failed.is_some_and(|at| now - at < fresh.list_retry);
            // X8: never by a name another artist here holds; only by an id held at its source.
            if read_due && !waits && (list.by_id || !subject.namesake) {
                out.push(Read::List(list.source.clone()));
            }
        }
        // REL.8 (b), MATCH.8 (f): every id held looked again where any one's look is stale and has not just failed.
        if subject.related.iter().any(|l| l.read.is_none_or(|at| now - at >= fresh.related) && !l.failed.is_some_and(|at| now - at < fresh.list_retry)) {
            out.push(Read::Related);
        }
        // REL.8 (b), (d), (e): by an id alone, Discogs on with the server's key.
        if let Some(d) = subject.discogs
            && d.by_id
            && stale(d.read, now, fresh.discogs, fresh.discogs_none)
        {
            out.push(Read::Discogs);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400;
    const NOW: i64 = 1_800_000_000;
    const FRESH: Fresh = Fresh { name: 30 * DAY, facts: 90 * DAY, facts_none: 30 * DAY, lists: 30 * DAY, list_retry: 15 * 60, related: 30 * DAY, discogs: 30 * DAY, discogs_none: 7 * DAY };

    fn list(source: &str, read_days_ago: Option<i64>, failed_mins_ago: Option<i64>) -> List {
        List { source: source.into(), read: read_days_ago.map(|d| NOW - d * DAY), failed: failed_mins_ago.map(|m| NOW - m * 60), by_id: true }
    }

    fn by_name(source: &str) -> List {
        List { by_id: false, ..list(source, None, None) }
    }

    /// Sigur Rós (`mb:sigur`), never read: MusicBrainz and Discogs switched on.
    fn sigur() -> Subject {
        Subject {
            listless: false,
            namesake: false,
            mbids: vec!["sigur".into()],
            name_read: None,
            facts: None,
            asks_facts: true,
            lists: vec![list("musicbrainz", None, None), list("discogs", None, None)],
            musicbrainz: true,
            paused: false,
            related: Vec::new(),
            discogs: None,
        }
    }

    fn with(f: impl FnOnce(&mut Subject)) -> Subject {
        let mut s = sigur();
        f(&mut s);
        s
    }

    fn lists(sources: &[&str]) -> Vec<Read> {
        sources.iter().map(|s| Read::List((*s).into())).collect()
    }

    /// LK.D3, LK.D4, ENT.14 (the artist's own reads): an open reads what is due of the artist, its name, its picture and description,
    /// then each list, each by its own freshness, so a second open within them asks nothing; the builder's schedule its picture and
    /// description alone, and nothing while background reading is paused (a person's open all the same); a source switched off never
    /// (it is not among the lists); a list failed a moment ago waits its retry; "Various Artists" no list; an artist a picture read could
    /// ask nothing of (a shared name, no id: X8) no facts read, and no list read by the name it shares; one holding no MusicBrainz id
    /// no name read. Red first: the stub begins nothing.
    #[test]
    fn an_open_reads_what_is_due_of_its_artist() {
        let all = [vec![Read::Name, Read::Facts], lists(&["musicbrainz", "discogs"])].concat();
        let cases: Vec<(Event, Subject, Vec<Read>, &str)> = vec![
            (Event::Open, sigur(), all.clone(), "never read: its name, its facts, its lists, in that order"),
            (Event::Schedule, sigur(), vec![Read::Facts], "the builder: its facts alone"),
            (Event::Schedule, with(|s| s.paused = true), vec![], "the builder waits while background reading is paused"),
            (Event::Open, with(|s| s.paused = true), all.clone(), "a person's open all the same"),
            (
                Event::Open,
                with(|s| {
                    s.name_read = Some(NOW - 2 * DAY);
                    s.facts = Some(Asked { at: NOW - 10 * DAY, found: true });
                    s.lists = vec![list("musicbrainz", Some(1), None), list("discogs", Some(3), None)];
                }),
                vec![],
                "an open within their freshness asks nothing",
            ),
            (Event::Open, with(|s| s.facts = Some(Asked { at: NOW - 40 * DAY, found: false })), all.clone(), "none found forty days ago: due"),
            (
                Event::Open,
                with(|s| s.facts = Some(Asked { at: NOW - 40 * DAY, found: true })),
                [vec![Read::Name], lists(&["musicbrainz", "discogs"])].concat(),
                "found forty days ago: not yet",
            ),
            (Event::Open, with(|s| s.name_read = Some(NOW - 31 * DAY)), all.clone(), "its name read a month ago: due"),
            (
                Event::Open,
                with(|s| s.lists = vec![list("musicbrainz", None, Some(5)), list("discogs", Some(40), Some(20))]),
                [vec![Read::Name, Read::Facts], lists(&["discogs"])].concat(),
                "a list failed five minutes ago waits its retry; one failed twenty minutes ago is asked again",
            ),
            (
                Event::Open,
                with(|s| {
                    s.musicbrainz = false;
                    s.lists = vec![list("discogs", None, None)];
                }),
                [vec![Read::Facts], lists(&["discogs"])].concat(),
                "MusicBrainz switched off: no name read, its list not among them",
            ),
            (Event::Open, with(|s| s.listless = true), vec![Read::Name, Read::Facts], "\"Various Artists\": no list read"),
            (
                Event::Open,
                with(|s| {
                    s.mbids.clear();
                    s.asks_facts = false;
                }),
                lists(&["musicbrainz", "discogs"]),
                "no MusicBrainz id, nothing a picture read could ask by, a name of its own: its lists found by its name",
            ),
            (
                Event::Open,
                with(|s| {
                    s.namesake = true;
                    s.mbids.clear();
                    s.asks_facts = false;
                    s.lists = vec![by_name("musicbrainz"), by_name("discogs"), by_name("bandcamp")];
                }),
                vec![],
                "a name two artists here share, no id: nothing read, never by the name (X8)",
            ),
            (
                Event::Open,
                with(|s| {
                    s.namesake = true;
                    s.mbids.clear();
                    s.lists = vec![by_name("musicbrainz"), list("discogs", None, None)];
                }),
                [vec![Read::Facts], lists(&["discogs"])].concat(),
                "a shared name holding a Discogs id: its facts and Discogs' list by it, MusicBrainz's not by the name (X8)",
            ),
            (
                Event::Open,
                with(|s| s.mbids = vec!["261".into(), "262".into()]),
                all.clone(),
                "MATCH.8 (f): an artist holding two ids is one subject, read once",
            ),
        ];
        for (event, subject, want, case) in cases {
            assert_eq!(due(event, &subject, NOW, &FRESH), want, "{case}");
        }
    }

    /// REL.8 (b), (c), (d), (e); LK.D4 row 15; MATCH.8 (f): an open reads its related artists and MusicBrainz's relations by every
    /// MusicBrainz id it holds where any one's look is stale (each once a month; one that failed a moment ago waits its retry), and its
    /// Discogs facts and relations where Discogs is on with the server's key and it can be asked by an id, once while fresh (a month;
    /// a week where it had none); the builder's schedule neither; Kelpe (no id at either) neither; Discogs switched off, none. Red
    /// first: the stub reads neither.
    #[test]
    fn an_open_reads_its_relations_by_its_ids() {
        let fresh = |s: &mut Subject| {
            s.name_read = Some(NOW - DAY);
            s.facts = Some(Asked { at: NOW - DAY, found: true });
            s.lists = vec![list("musicbrainz", Some(1), None), list("discogs", Some(1), None)];
        };
        let related = |reads: &[Option<i64>]| reads.iter().enumerate().map(|(i, r)| List { source: format!("mb{i}"), read: r.map(|d| NOW - d * DAY), failed: None, by_id: true }).collect::<Vec<_>>();
        let cases: Vec<(Event, Subject, Vec<Read>, &str)> = vec![
            (Event::Open, with(|s| { fresh(s); s.related = related(&[None]); s.discogs = Some(Discogs { by_id: true, read: None }); }), vec![Read::Related, Read::Discogs], "(b) never read: both, after the rest"),
            (Event::Schedule, with(|s| { fresh(s); s.related = related(&[None]); s.discogs = Some(Discogs { by_id: true, read: None }); }), vec![], "the builder: neither"),
            (Event::Open, with(|s| { fresh(s); s.related = related(&[Some(1)]); s.discogs = Some(Discogs { by_id: true, read: Some(Asked { at: NOW - 60, found: true }) }); }), vec![], "(c) fresh: neither"),
            (Event::Open, with(|s| { fresh(s); s.related = related(&[Some(1), None]); }), vec![Read::Related], "MATCH.8 (f): one id never looked: the look, by both"),
            (Event::Open, with(|s| { fresh(s); s.related = related(&[Some(31)]); s.discogs = Some(Discogs { by_id: true, read: Some(Asked { at: NOW - 31 * DAY, found: true }) }); }), vec![Read::Related, Read::Discogs], "a month on: both due"),
            (Event::Open, with(|s| { fresh(s); s.discogs = Some(Discogs { by_id: true, read: Some(Asked { at: NOW - 8 * DAY, found: false }) }); }), vec![Read::Discogs], "none found a week ago: due"),
            (Event::Open, with(|s| { fresh(s); s.discogs = Some(Discogs { by_id: true, read: Some(Asked { at: NOW - 8 * DAY, found: true }) }); }), vec![], "found eight days ago: not yet"),
            (Event::Open, with(|s| { fresh(s); s.related = vec![List { failed: Some(NOW - 60), ..related(&[None])[0].clone() }]; }), vec![], "a look failed a minute ago waits its retry"),
            (Event::Open, with(|s| { fresh(s); s.mbids.clear(); s.discogs = Some(Discogs { by_id: false, read: None }); }), vec![], "(d) Kelpe: no id at either, nothing; never by a name"),
            (Event::Open, with(|s| { fresh(s); s.related = related(&[None]); s.discogs = None; }), vec![Read::Related], "(e) Discogs switched off: none of it"),
        ];
        for (event, subject, want, case) in cases {
            assert_eq!(due(event, &subject, NOW, &FRESH), want, "{case}");
        }
    }
}
