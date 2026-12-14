//! Issues (IS.10; the owner's rule, PLAN §0, 2026-11-21 14:35): what is wrong with a subject, each kind decided by one function
//! here from what is stored, so Health's item and the subject's own entity read one result, words and fix alike. Started with a
//! library's `library:held` (CU17, LS13; AMENDMENTS 2026-11-21 19:10); HS01 gathers the other kinds here (its pure half): a
//! record's References missing (RI.1), No genre (RI.4), No year, No cover and No artist (RI.5), Tracks missing (RI.9), and a
//! service in trouble (HL.1). Track and disc numbers off raise none (RI.7). Each takes what the database knows of its subject,
//! as plain values the store reads, and answers the issue or none. Pure.

use serde::{Deserialize, Serialize};

use crate::facts::{List, Present, RefTrack, Resolved, agree, confirms};
use crate::picture::{Picture, Shows};

/// How much it asks of the owner, most first (Health's levels, decision 0063): here, as an issue's level is its rule's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(rename = "IssueLevel"))]
#[cfg_attr(test, ts(export))]
pub enum Level {
    /// Broken or blind (the owner, 2026-11-04, for 0.16): the music can't play right, or Cratarr can't see (called
    /// "needs you" until the owner renamed it, 2026-10-23; "the owner has to act" until 0.16).
    Critical,
    /// Something is wrong but the music plays: data that is incomplete, what retries by itself, a decision waiting on
    /// the owner.
    Warning,
    /// Worth knowing.
    Info,
}

/// A walk the guard held (CU17, LS6): how many of its folder's files it missed at once, and since when (epoch s). The catalogue
/// keeps it as `held:<the folder's id for life>` (R16) until a walk of that folder goes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hold {
    pub missing: u64,
    pub since: i64,
}

/// What an issue is about (C-HS01-5: an issue is no object of its own; it is drawn with its subject's parts), as text, serialized
/// as one field named by its kind: `"folder": "0"`, `"record": "al-404"`, `"service": "musicbrainz"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(rename = "IssueAbout"))]
#[cfg_attr(test, ts(export))]
pub enum Subject {
    /// A library's folder, by its id for life (R16): what a held walk's fix, "They are gone", names.
    Folder(String),
    /// A record, by its `al-<id>`.
    Record(String),
    /// A service Cratarr asks (reach's name, `slskd`, `lidarr`, a media server's id).
    Service(String),
}

/// An issue as its subject's entity and Health's item both say it (IS.10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct Issue {
    /// Its kind: the Health finding it is an item of (`library:held`, `library:references`, …). A service's is its row's kind
    /// (`connections`, `servers`), the row being `<kind>:<the service's name>` (HL.1: one row per service).
    pub key: &'static str,
    pub level: Level,
    /// Its subject, by name.
    pub title: String,
    pub line: String,
    /// What it means, in as few words.
    pub detail: &'static str,
    /// Since when (epoch s), where the rule knows: a hold's, a service's first failure. A record's issue is as old as Health
    /// first found it, which Health keeps (decision 0063).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub since: Option<i64>,
    #[serde(flatten)]
    pub subject: Subject,
    /// What is missing, where it lists things (Tracks missing: the numbers, or the tracks of the list judging it).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(as = "Option<Vec<String>>", optional))]
    pub missing: Vec<String>,
}

impl Issue {
    /// The folder it is about, by its id for life as text, where its subject is one.
    pub fn folder(&self) -> Option<&str> {
        match &self.subject {
            Subject::Folder(f) => Some(f),
            _ => None,
        }
    }
}

/// LS13 (R17): a held library is Critical, one issue per held folder: titled by its library's name, "{n} not found at once", since
/// the hold, its folder by id. Its detail says nothing was changed.
pub fn library_held(library: &str, folder: crate::ids::FolderId, hold: &Hold) -> Issue {
    Issue {
        key: "library:held",
        level: Level::Critical,
        title: library.to_string(),
        line: format!("{} not found at once", grouped(hold.missing)),
        detail: "Nothing was changed.",
        since: Some(hold.since),
        subject: Subject::Folder(folder.number().to_string()),
        missing: Vec::new(),
    }
}

/// A record as its issues' scope reads it (RI.1's, GEN.65's): its `al-<id>`, its title, whether the house has it (a copy in any
/// library, switched off and own music included: T-HS01-21), and whether it is live (neither retired nor merged).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub title: String,
    pub had: bool,
    pub live: bool,
}

/// One copy of a record as the pairing reads it: whether it is sure (in a library that is no Incoming: a guess's list is judged
/// only against such a copy), and its present files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Copy {
    pub sure: bool,
    pub files: Vec<Present>,
}

/// What the database knows of a record's references (RI.1; VR11, VR15): whether it is checked by hand (VR11 (d)); whether its
/// files name a MusicBrainz release (VR11 (c)); how many references it holds that are no guess (by a link, its files, a source's
/// id, a hand's paste or Confirm); whether Last.fm's words are kept for it (its Last.fm reference, OQ-HS01-5 (a), whatever the
/// last ask's `ok`); every list kept for it, a guess's marked; and its copies.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct References {
    pub checked_by_hand: bool,
    pub files_name_release: bool,
    pub references: usize,
    pub lastfm_words: bool,
    pub lists: Vec<List>,
    pub copies: Vec<Copy>,
}

/// RI.1's two lines, the wording table's.
pub const NO_REFERENCE: &str = "No reference yet";
pub const NO_LIST_AGREES: &str = "No list agrees yet";

/// What the database knows of a record's tracks for Tracks missing (RI.9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tracks {
    /// Judged against a list picked or linked (VR31, as today): how many of its tracks the record has, of how many, and those it
    /// lacks as their items say them.
    Judged { has: u32, of: u32, missing: Vec<String> },
    /// No list judges it: its files' own numbers (disc, track) and the track totals their tags say (OQ-COU-1 (a), COU.6).
    Numbers { numbers: Vec<(Option<u32>, Option<u32>)>, totals: Vec<u32> },
}

/// RI.9's line for a gap item, the wording table's.
pub const NO_LIST_JUDGES: &str = "No list kept to judge it by";

/// Everything the database knows of a record that its issues read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub references: References,
    /// The genres the record shows, as the store keeps what `with_links` gave it (GEN.22: the links are read there alone).
    pub genres: Vec<String>,
    /// Its year as every surface shows it ([`crate::facts::record_year`]).
    pub year: Resolved<i32>,
    /// Its one picture ([`crate::picture::resolve`]).
    pub picture: Picture,
    /// The names it credits as the record's (its ARTIST and ALBUMARTIST, a reference's credit).
    pub credited: Vec<String>,
    pub tracks: Tracks,
}

/// RI.1 (VR11, VR15; OQ-VR-6 (c)): a had, live record not checked by hand, whose files name no MusicBrainz release, and which no
/// kept list agrees with ([`agrees`]) is on References missing, a Warning (OQ-HS01-4 (a)): "No list agrees yet" where it has a
/// reference, Last.fm's words, or a kept list (a guess's included: not known whole, VR01's rule 6), else "No reference yet".
pub fn references_missing(record: &Record, known: &References) -> Option<Issue> {
    if known.checked_by_hand || known.files_name_release || agrees(&known.lists, &known.copies) {
        return None;
    }
    let listed = known.references > 0 || known.lastfm_words || known.lists.iter().any(|l| !l.tracks.is_empty());
    let (line, detail) = if listed {
        (NO_LIST_AGREES, "It has references, but no kept list agrees with its files.")
    } else {
        (NO_REFERENCE, "No source references it yet.")
    };
    of_record(record, "library:references", line, detail, Vec::new())
}

/// A record's issue, where it is in scope (a had, live record: RI.1's, GEN.65's): titled by its name, its subject the record, a
/// Warning (each record kind is: the music plays).
fn of_record(record: &Record, key: &'static str, line: &str, detail: &'static str, missing: Vec<String>) -> Option<Issue> {
    (record.had && record.live).then(|| Issue {
        key,
        level: Level::Warning,
        title: record.title.clone(),
        line: line.to_string(),
        detail,
        since: None,
        subject: Subject::Record(record.id.clone()),
        missing,
    })
}

/// Whether a kept list agrees with a record's files (VR2's one rule, VR11 (a)): a list that is no guess, with a copy's files as they
/// are placed (in their numbers' order); a guess's, only where it pairs whole both ways with a sure copy's files ([`confirms`]: a
/// match found by name, confirmed by today's pairing, is a reference). Whichever source gave it, switched on or not.
pub fn agrees(lists: &[List], copies: &[Copy]) -> bool {
    let lists: Vec<&List> = lists.iter().filter(|l| !l.tracks.is_empty()).collect();
    !lists.is_empty()
        && copies.iter().any(|c| {
            let mut files: Vec<&Present> = c.files.iter().collect();
            files.sort_by_key(|f| (f.disc.unwrap_or(1), f.number.unwrap_or(0)));
            let placed: Vec<RefTrack> = files
                .iter()
                .map(|f| RefTrack { side: None, disc: f.disc.unwrap_or(1), position: f.number.unwrap_or(0), title: f.title.clone(), length_ms: f.ms, recording: None })
                .collect();
            lists.iter().any(|l| if l.guessed { c.sure && confirms(&l.tracks, &c.files) } else { agree(&l.tracks, &placed) })
        })
}

/// RI.4 (GEN.65): a had, live record that shows no genre: its shown genres (`genres`, what base `words/store.rs`'s `with_links` gave
/// it, the one place the links are read: GEN.22) are none. "No genre", a Warning.
pub fn no_genre(record: &Record, genres: &[String]) -> Option<Issue> {
    if genres.iter().any(|g| !g.trim().is_empty()) {
        return None;
    }
    of_record(record, "library:genre", "No genre", "It shows no genre.", Vec::new())
}

/// RI.5: a had, live record whose year shows none and has no versions (two sources that disagree are versions, not an issue:
/// FA13). "No year", a Warning.
pub fn no_year(record: &Record, year: &Resolved<i32>) -> Option<Issue> {
    if year.value.is_some() || !year.versions.is_empty() {
        return None;
    }
    of_record(record, "library:year", "No year", "No source gives its year.", Vec::new())
}

/// RI.5: a had, live record that shows no picture (FA14: the hand's, its files', or a service's kept). "No cover", a Warning.
pub fn no_cover(record: &Record, picture: &Picture) -> Option<Issue> {
    if picture.shows != Shows::None {
        return None;
    }
    of_record(record, "library:cover", "No cover", "It shows no picture.", Vec::new())
}

/// RI.5 (T-HS01-1): a had, live record that credits no one. "No artist", a Warning; its fix is Sources (NAMES.20).
pub fn no_artist(record: &Record, credited: &[String]) -> Option<Issue> {
    if credited.iter().any(|n| !n.trim().is_empty()) {
        return None;
    }
    of_record(record, "library:album-artist", "No artist", "It credits no one.", Vec::new())
}

/// RI.9: a had, live record missing tracks, a Warning: against the list that judges it (VR31), "{has} of {of}" and the tracks it
/// lacks; else a gap item by its files' own numbers (one disc only), "No list kept to judge it by" and the numbers it lacks.
pub fn tracks_missing(record: &Record, tracks: &Tracks) -> Option<Issue> {
    match tracks {
        Tracks::Judged { has, of, missing } if !missing.is_empty() => {
            of_record(record, "library:incomplete", &format!("{has} of {of}"), "Tracks of the list that judges it have no file.", missing.clone())
        }
        Tracks::Judged { .. } => None,
        Tracks::Numbers { numbers, totals } => {
            let missing = gaps_in(numbers, totals);
            if missing.is_empty() {
                return None;
            }
            of_record(record, "library:incomplete", NO_LIST_JUDGES, "Its files' own numbers leave these out.", missing)
        }
    }
}

/// The track numbers a record of one disc lacks by its files' own numbers: those below its highest number, and those above it up
/// to the total its tags agree on (0.14, the owner, 2026-11-02: "05/06" lacks 06 too). None for a record of several discs, or one
/// numbered nowhere.
pub fn gaps_in(numbers: &[(Option<u32>, Option<u32>)], totals: &[u32]) -> Vec<String> {
    if numbers.iter().any(|(d, _)| d.unwrap_or(1) > 1) {
        return Vec::new();
    }
    let mut seen: Vec<u32> = numbers.iter().filter_map(|(_, t)| *t).filter(|t| *t > 0).collect();
    seen.sort_unstable();
    seen.dedup();
    let Some(&highest) = seen.last() else { return Vec::new() };
    let top = highest.max(agreed_total(totals));
    (1..=top).filter(|n| !seen.contains(n)).map(|n| format!("{n:02}")).collect()
}

/// The total a record's tags agree on: the largest said by two tracks or more, or the one every track that says one says (a
/// single track's "/12" among "/06"s is that track's slip, not six tracks missing); 0 for none.
fn agreed_total(totals: &[u32]) -> u32 {
    let mut by: std::collections::BTreeMap<u32, usize> = std::collections::BTreeMap::new();
    for &t in totals.iter().filter(|t| **t > 0) {
        *by.entry(t).or_default() += 1;
    }
    if by.len() == 1 {
        return by.keys().next().copied().unwrap_or(0);
    }
    by.iter().rev().find(|(_, n)| **n >= 2).map_or(0, |(t, _)| *t)
}

/// A record's issues, each kind by its one function, in Health's order of kinds. Track and disc numbers off raise none (RI.7;
/// OQ-HS01-8 (a)): a wrong order's fix is a pick in Sources.
pub fn record_issues(record: &Record, known: &Known) -> Vec<Issue> {
    [
        references_missing(record, &known.references),
        no_genre(record, &known.genres),
        no_year(record, &known.year),
        no_cover(record, &known.picture),
        no_artist(record, &known.credited),
        tracks_missing(record, &known.tracks),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// What a service Cratarr asks is (HL.1): one of reach's (MusicBrainz, Discogs, Last.fm, …), a fetcher with its own requests
/// (slskd, by the same rule: T-HS01-10), Lidarr, or a media server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceKind {
    Reach,
    Fetcher,
    Lidarr,
    MediaServer,
}

/// A service's trouble as kept: since its first unanswered request (epoch s), whether it is "failing" (reach's threshold: a few
/// failures in a row, or a quarter of an hour with no answer), and its last error as reach's `plain` says it (no address, no
/// query, no account's name).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trouble {
    pub since: i64,
    pub failing: bool,
    pub error: Option<String>,
}

/// A service as its row reads it: its name (reach's, `slskd`, `lidarr`, a media server's id), its label (the wording table's),
/// its kind, whether it is switched on, and its trouble, if any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Service {
    pub name: String,
    pub label: String,
    pub kind: ServiceKind,
    pub on: bool,
    pub trouble: Option<Trouble>,
}

/// Reach's "failing" (HL.1; the sim, 2026-10-26: a busy moment, a few 503s while MusicBrainz is shared, is not): this many failures
/// in a row…
pub const FAILURES: u32 = 3;
/// …over this long at least, no answer between.
pub const FAILING_SECS: i64 = 5 * 60;

/// Whether a service that has failed `failures` times in a row since `since` (epoch s), no answer between, is "failing" at `now`
/// (HL.1's Warning threshold; T-HS01-10: Settings and Health read this one state). Below it, it is "not answering" (Info).
pub fn failing(failures: u32, since: i64, now: i64) -> bool {
    failures >= FAILURES && now - since >= FAILING_SECS
}

/// HL.1: a service in trouble is one row, from its first unanswered request. Reach's services and the fetchers: Info until
/// "failing" (no level word), then a Warning. Lidarr: a Warning, one row whatever how long (the hour's fetcher-down makes no
/// second). A media server: Critical ("broken or blind"). A switched-off service has none.
pub fn service_in_trouble(service: &Service) -> Option<Issue> {
    let trouble = service.trouble.as_ref().filter(|_| service.on)?;
    let (key, level, state, detail) = match service.kind {
        ServiceKind::Reach | ServiceKind::Fetcher if trouble.failing => ("connections", Level::Warning, "Failing", "It retries by itself."),
        ServiceKind::Reach | ServiceKind::Fetcher => ("connections", Level::Info, "Not answering", "It retries by itself."),
        ServiceKind::Lidarr => ("servers", Level::Warning, "Can't be reached", "Nothing is fetched through it until it answers."),
        ServiceKind::MediaServer => ("servers", Level::Critical, "Can't be reached", "Cratarr can't see its music."),
    };
    let line = match &trouble.error {
        Some(error) if !error.trim().is_empty() => format!("{state} · {error}"),
        _ => state.to_string(),
    };
    Some(Issue {
        key,
        level,
        title: service.label.clone(),
        line,
        detail,
        since: Some(trouble.since),
        subject: Subject::Service(service.name.clone()),
        missing: Vec::new(),
    })
}

/// A service's state word (HL.1, T-HS01-10), Health's row's and Settings › Connections' alike, from its issue: "not answering" until it
/// is failing (no level word), then "failing"; Lidarr or a media server not reached, "can't be reached".
pub fn service_state(issue: &Issue) -> &'static str {
    match (issue.key, issue.level) {
        (_, Level::Info) => "not answering",
        ("connections", _) => "failing",
        _ => "can't be reached",
    }
}

/// The services Settings › Connections names (HS01 HL.1's One state), in its order: every service Cratarr asks by itself that Health
/// may hold a connections row for, reach's and slskd. Lidarr and the media servers are Settings' own lists, with their own rows.
pub const CONNECTIONS: [&str; 11] = ["musicbrainz", "discogs", "lastfm", "listenbrainz", "coverartarchive", "bandcamp", "theaudiodb", "wikimedia", "acoustid", "spotify", "slskd"];

/// Settings › Connections' list (T-HS01-10): each service it names with the state word Health's own row for it says (`rows`: Health's
/// rows as (the service, its word)), none where Health holds no row. Settings and Health say one state, by construction.
pub fn connections<'a>(rows: &[(&str, &'a str)]) -> Vec<(&'static str, Option<&'a str>)> {
    CONNECTIONS.iter().map(|name| (*name, rows.iter().find(|(n, _)| n == name).map(|(_, said)| *said))).collect()
}

/// A count with its thousands apart, as the page shows numbers ("2,475").
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}
