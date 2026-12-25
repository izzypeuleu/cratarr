//! The OpenSubsonic library (decision 0030): songs, albums and artists as the API shows them, derived from the
//! catalogue into their own SQLite file (deleting it costs a rebuild). Patterns from Navidrome
//! (https://github.com/navidrome/navidrome, GPL-3.0-or-later, Copyright the Navidrome authors), translated:
//!
//! - an album's aggregates live on its row (songs, length, size, years, discs, genres, added = its oldest song);
//! - search through contentless FTS5 tables (`unicode61 remove_diacritics 2`), each word as `(word OR word*)`, ranked
//!   by bm25 with column weights (`persistence/sql_search_fts.go`); beside them (0.12: one matcher, search in general)
//!   trigram tables over each name's letters run together (`TRIGRAMS`), for the candidates the matcher judges;
//! - paging in two phases, the page's row ids first and their details after, over covering indexes
//!   (`persistence/sql_search.go`);
//! - WAL, `synchronous=NORMAL`, a busy timeout, and `ANALYZE` after a rebuild (`db/optimize.go`).
//!
//! Changed from Navidrome: the library is rebuilt whole when the catalogue's files change (24,000 songs take seconds),
//! where Navidrome refreshes the albums a scan touched; one library; no tag tables (the catalogue keeps the tags).

use cratarr_domain::ids::{AlbumGroup, FolderKey};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};

use crate::userdata::overrides::Overrides;

use super::copies::{Copy, Kind, copy_for, in_order, keeping};
use cratarr_domain::identity::type_named;
use cratarr_library::ids;
use crate::catalogue::{FolderRules, Say, ServedRow, vote_of};
// SE2: the library's tables are the served's, made in its library crate.
use cratarr_library::schema::{LAYOUT, SCHEMA, add_trigrams, register_letters, register_various};
// The trigram tables by name: read by the tests and their helpers alone.
#[cfg(any(test, feature = "test-utils"))]
use cratarr_library::schema::TRIGRAMS;

/// The secondary types kept (MusicBrainz's names, lower case; 0.13: the ones a record can be set to).
pub const SECONDARY: [&str; 12] =
    ["compilation", "soundtrack", "spokenword", "interview", "audiobook", "audio drama", "live", "remix", "dj-mix", "mixtape/street", "demo", "field recording"];

/// A release's types as kept (0.9.6): its primary type ("album", "ep", "single", "other") and its secondary ones
/// ("compilation", "live", "remix", "soundtrack"…), lower case, from MusicBrainz's names ("Album", "EP",
/// "Broadcast" as other) or Discogs' format descriptions ("LP", "EP", "Single", "Compilation"). Words of neither kind
/// are left out.
pub fn release_words<'a>(words: impl IntoIterator<Item = &'a str>) -> (Option<String>, Vec<String>) {
    let (mut primary, mut secondary): (Option<String>, Vec<String>) = (None, Vec::new());
    for w in words {
        let w = w.trim().to_lowercase();
        let main = match w.as_str() {
            "album" | "lp" => Some("album"),
            "ep" => Some("ep"),
            "single" => Some("single"),
            "broadcast" => Some("broadcast"),
            "other" => Some("other"),
            _ => None,
        };
        match main {
            Some(m) => {
                primary.get_or_insert_with(|| m.to_string());
            }
            None if SECONDARY.contains(&w.as_str()) && !secondary.contains(&w) => secondary.push(w),
            None => {}
        }
    }
    (primary, secondary)
}

/// A release type as the axes and OpenSubsonic show it ("EP", "DJ-mix", "Compilation").
pub fn type_label(word: &str) -> String {
    match word {
        "ep" => "EP".into(),
        "dj-mix" => "DJ-mix".into(),
        w => {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        }
    }
}

/// A release's types as kept (user data `release_types`): its primary type and its secondary ones.
pub type Kept = (Option<String>, Vec<String>);

/// An album as the type rule reads it: its tracks, their length and its longest (ms), its name, whether its album
/// artist is Various Artists. Its tracks are the library's, or the whole release's where tracks were found missing
/// (`Whole`).
struct Shape<'a> {
    tracks: usize,
    duration_ms: u64,
    longest_ms: u64,
    name: &'a str,
    various: bool,
    /// Each track's title, in order, where the caller has them (VERSIONS: one song in versions); none for another server's album.
    titles: &'a [&'a str],
}

/// The whole release of an album found missing tracks (`app::incomplete`, user data `album_complete`): how many tracks
/// it has, and their length and the longest (ms) where every one's is known. The type rule reads an incomplete album
/// as this (0.13, the owner, 2026-10-31: incomplete is a fact, not a type).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Whole {
    pub tracks: usize,
    pub duration_ms: Option<u64>,
    pub longest_ms: Option<u64>,
}

impl Shape<'_> {
    /// The album as its whole release has it, where tracks were found missing: never fewer tracks or shorter than the
    /// library's.
    fn whole(self, whole: Option<&Whole>) -> Self {
        let Some(w) = whole else { return self };
        Shape {
            tracks: self.tracks.max(w.tracks),
            duration_ms: self.duration_ms.max(w.duration_ms.unwrap_or(0)),
            longest_ms: self.longest_ms.max(w.longest_ms.unwrap_or(0)),
            ..self
        }
    }
}

const MINUTE_MS: u64 = 60_000;

/// An album's release type by the owner's rule (0.13, 2026-10-31; decision 0081's second amendment), from its files alone (the
/// owner, 2026-11-21, "Files only": no service's type goes in; MusicBrainz's or Discogs' is its own version in the facts layer, and
/// a Broadcast or Other is set by hand). In order:
/// 1. The name wins: "… EP" an EP, "… LP" an album.
/// 2. One song in versions (VERSIONS, the owner 2026-11-20: every track's title one base title once its version parts are set
///    aside, at least two tracks): a single up to 30 minutes, else an EP.
/// 3. Seven tracks or more, or over 45 minutes: an album (the owner's EPs reach 44 minutes, their albums start at 47).
/// 4. Four to six tracks: an EP.
/// 5. One to three: an EP where over 15 minutes or a track is 10 minutes or longer, else a single.
///
/// An album found missing tracks is read as its whole release (`Whole`; 0.13, the owner: incomplete is no type), whose missing
/// tracks give no titles, so it is never read as one song (T-VER-1). (type, which rule: "name", "versions", "tracks", "length").
/// Its secondaries are `secondaries_of`'s.
fn release_type_of(album: &Shape) -> (Option<String>, Option<&'static str>) {
    if album.tracks == 0 {
        return (None, None);
    }
    let (kind, why) = if let Some(kind) = type_named(album.name) {
        (kind, "name")
    } else if album.titles.len() == album.tracks && one_song_in_versions(album.titles) {
        // VERSIONS: one song in versions, every track's title read (an incomplete record's missing tracks give none, T-VER-1).
        (if album.duration_ms <= 30 * MINUTE_MS { "single" } else { "ep" }, "versions")
    } else {
        let (kind, why) = if album.tracks >= 7 {
            ("album", "tracks")
        } else if album.duration_ms > 45 * MINUTE_MS {
            ("album", "length")
        } else if album.tracks >= 4 {
            ("ep", "tracks")
        } else if album.duration_ms > 15 * MINUTE_MS || album.longest_ms >= 10 * MINUTE_MS {
            ("ep", "length")
        } else {
            ("single", "tracks")
        };
        (kind, why)
    };
    (Some(kind.into()), Some(why))
}

/// A record's secondary types where no hand set them (rule 8; 2026-11-21): a set, so a union with none ranked:
/// MusicBrainz's and Discogs', in the order first heard, each once, and the rule's "compilation" for a Various Artists album last.
/// Which source said each is the facts layer's (the entity's secondaries as `Said`s).
/// The domain's one rule (`facts::secondaries`, VR49), which the record's view reads with the sources named: the same words, in the same
/// order. `various`: the rule's compilation applies (rule 8 as SPLIT narrowed it, `facts::rule_secondaries`).
fn secondaries_of(musicbrainz: Option<&Kept>, discogs: Option<&Kept>, various: bool) -> Vec<String> {
    use cratarr_domain::facts::{Said, secondaries};
    let said = |source: &str, k: Option<&Kept>| k.map(|k| Said { reference: None, source: source.to_string(), value: Some(k.1.clone()), guessed: false });
    let heard: Vec<Said<Vec<String>>> = said("musicbrainz", musicbrainz).into_iter().chain(said("discogs", discogs)).collect();
    let rule: Vec<String> = if various { vec!["compilation".to_string()] } else { Vec::new() };
    secondaries(None, &heard, &rule).into_iter().map(|s| s.word).collect()
}

/// Another server's album typed by the owner's rule (0.13, the owner: a record's type is always known): its track
/// count, length and name as its shape (its longest track not known there), nothing said of it.
pub fn type_by_rule(album: &mut crate::source::Album) {
    if album.release.kind.is_some() {
        return;
    }
    let shape = Shape {
        tracks: album.tracks as usize,
        duration_ms: album.duration_secs.map_or(0, |s| (s.max(0.0) * 1000.0) as u64),
        longest_ms: 0,
        name: &album.title,
        // T-NAMES-9: what "Various Artists" is has one test, `various()`.
        various: album.artist.as_deref().is_some_and(cratarr_rules::crates::various),
        // Another server's album: its titles aren't given, so no type is guessed from them (VER.5).
        titles: &[],
    };
    let (kind, why) = release_type_of(&shape);
    album.release.kind = kind;
    album.release.type_why = why.map(str::to_string);
    album.release.secondary = secondaries_of(None, None, shape.various);
}

/// A had record's release type by the owner's rule (`release_type_of`), nothing said of it, until a build types its album (RF1:
/// from then on the had rule reads the type its album was built with, `Catalogue::keep_types`): its name, and each of its tracks'
/// length where its files' was read (T10). None where the rule cannot say whether it is a single: its answer hangs on a length not
/// read yet (a short record whose files the walker has not read), or it has no tracks. Else its type as a build reads it, a length
/// not read as none.
pub fn type_by_files(name: &str, titles: &[&str], lengths: &[Option<u64>]) -> Option<String> {
    if lengths.is_empty() {
        return None;
    }
    // The rule with each length not read the shortest it could be, and the longest: placed where the two agree it is a single or not.
    let typed = |unread: u64| {
        let ms = || lengths.iter().map(|l| l.unwrap_or(unread));
        let shape = Shape { tracks: lengths.len(), duration_ms: ms().fold(0, u64::saturating_add), longest_ms: ms().max().unwrap_or(0), name, various: false, titles };
        release_type_of(&shape).0
    };
    let (shortest, longest) = (typed(0), typed(u64::MAX));
    let single = |t: &Option<String>| t.as_deref() == Some("single");
    if single(&shortest) == single(&longest) { shortest } else { None }
}

/// The words that make a bracketed part a version of the song (VERSIONS, the owner 2026-11-20; "original", T-VER-5), whole words.
const VERSION_WORDS: [&str; 12] = ["mix", "remix", "edit", "version", "dub", "instrumental", "extended", "radio", "vip", "rework", "live", "original"];

/// Whether a record's tracks are one song in versions (VERSIONS, the owner 2026-11-20): at least two tracks, one of them a version
/// (a bracketed part: two bare titles alike are one title twice); each title's bracketed parts (round or square) set aside where
/// each holds a version word as a whole word; the rest one base title, case-folded and its spaces as one, never empty (a title not
/// read). A title with no bracket is the base version; a dash-joined part is no bracket (T-VER-2).
pub(crate) fn one_song_in_versions(titles: &[&str]) -> bool {
    if titles.len() < 2 || !titles.iter().any(|t| t.contains(['(', '['])) {
        return false;
    }
    let mut bases = titles.iter().map(|t| base_title(t));
    let Some(Some(first)) = bases.next() else { return false };
    bases.all(|b| b.as_deref() == Some(first.as_str()))
}

/// A title with its version parts set aside, folded; none where a bracketed part holds no version word, or a bracket isn't closed.
fn base_title(title: &str) -> Option<String> {
    let (mut base, mut rest) = (String::new(), title);
    while let Some(open) = rest.find(['(', '[']) {
        let close = if rest[open..].starts_with('(') { ')' } else { ']' };
        let inside_at = open + 1;
        let end = inside_at + rest[inside_at..].find(close)?;
        let part = &rest[inside_at..end];
        if !part.split(|c: char| !c.is_alphanumeric()).any(|w| VERSION_WORDS.contains(&w.to_lowercase().as_str())) {
            return None;
        }
        base.push_str(&rest[..open]);
        rest = &rest[end + 1..];
    }
    base.push_str(rest);
    let base = base.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    // A title not read (empty) is no title: nothing to compare.
    (!base.is_empty()).then_some(base)
}

#[cfg(test)]
mod release_type_tests {
    use super::*;

    fn shape(name: &str, tracks: usize, minutes: f64, longest: f64) -> Shape<'_> {
        let ms = |m: f64| (m * MINUTE_MS as f64) as u64;
        Shape { tracks, duration_ms: ms(minutes), longest_ms: ms(longest), name, various: false, titles: &[] }
    }

    fn said(kind: &str) -> Kept {
        (Some(kind.into()), Vec::new())
    }

    /// (type, rule) for an album whatever a service says of it (`_said`: the owner's "Files only", 2026-11-21: it goes in nowhere).
    fn typed(_said: Option<&Kept>, album: Shape) -> (String, Option<&'static str>) {
        let (kind, why) = release_type_of(&album);
        (kind.unwrap_or_default(), why)
    }

    #[test]
    fn release_words_read_musicbrainz_s_and_discogs_names() {
        assert_eq!(release_words(["EP", "Live", "Remastered"]), (Some("ep".into()), vec!["live".into()]));
        assert_eq!(release_words(["LP", "Album", "Compilation"]), (Some("album".into()), vec!["compilation".into()]));
        assert_eq!(release_words(["Broadcast"]).0.as_deref(), Some("broadcast"));
        assert_eq!(release_words(["Other"]).0.as_deref(), Some("other"));
        assert_eq!(type_label("ep"), "EP");
        assert_eq!(type_label("compilation"), "Compilation");
    }

    /// A record of these titles, each track as long (minutes in all), as the build's shape has it.
    fn titled<'a>(name: &'a str, titles: &'a [&'a str], minutes: f64) -> Shape<'a> {
        let ms = |m: f64| (m * MINUTE_MS as f64) as u64;
        Shape { tracks: titles.len(), duration_ms: ms(minutes), longest_ms: ms(minutes / titles.len().max(1) as f64), name, various: false, titles }
    }

    /// N titles, one song in versions.
    fn versions_of(n: usize) -> Vec<String> {
        (0..n).map(|i| if i == 0 { "Pier".to_string() } else { format!("Pier (Mix {i})") }).collect()
    }

    const DEEP: [&str; 4] = ["Deep Harbour (Original Mix)", "Deep Harbour (Misty Bay Mix)", "Deep Harbour (Anz Safe Place Mix)", "Deep Harbour (Anz Defensive Mix)"];

    /// VER.1: one song in versions by its titles alone (the owner, 2026-11-20; T-VER-2, T-VER-5).
    #[test]
    fn one_song_in_versions_by_its_titles() {
        let rows: [(&[&str], bool, &str); 11] = [
            (&DEEP, true, "(a)"),
            (&["Deep Harbour", "deep harbour (Radio Edit)", "DEEP HARBOUR (Dub)"], true, "(b) case-folded; no bracket is the base"),
            (&["Pier (Anz Remix) [Extended]", "Pier (VIP)", "Pier (Instrumental)"], true, "(c) two brackets"),
            (&["Pier (Live)", "Pier (Rework)", "Pier (Version 2)"], true, "(d)"),
            (&["Pier (feat. Anz)", "Pier"], false, "(e) feat. is no version part"),
            (&["Intro", "Pier", "Low Water", "Intro (Reprise)"], false, "(f) Reprise is no version word"),
            (&["Symphony No. 5 (I. Allegro)", "Symphony No. 5 (II. Andante)", "Symphony No. 5 (III. Scherzo)"], false, "(g) movements"),
            (&["Pier - Anz Remix", "Pier - Radio Edit"], false, "(h) brackets only (T-VER-2)"),
            (&["Deep Harbour (Anz Remix)"], false, "(i) one track"),
            (&["Pier (Remix)", "Low Water (Remix)"], false, "(j) two base titles"),
            (&["Deep Harbour (Original)", "Deep Harbour (Misty Bay Mix)"], true, "(k) original is a version word (T-VER-5)"),
        ];
        for (titles, want, row) in rows {
            assert_eq!(one_song_in_versions(titles), want, "{row}");
        }
        // Never: a version word inside another word.
        assert!(!one_song_in_versions(&["Pier (Remixed Memories)", "Pier"]), "Remixed is no remix");
        assert!(!one_song_in_versions(&["Pier (Dubai)", "Pier"]), "Dubai is no dub");
        // Titles not read (empty), and one title twice with no version part, are no versions.
        assert!(!one_song_in_versions(&["", "", "", ""]), "titles not read");
        assert!(!one_song_in_versions(&["A", "A"]), "the same title twice, no version");
    }

    /// VER.2: one song in versions is a single up to 30 minutes (30:00 included, T-VER-3), an EP over, before the track count and
    /// the length; its `why` "versions" (T-VER-4). (e) and (g), a service's said type beside it, wait on the owner's word.
    #[test]
    fn one_song_in_versions_is_a_single_up_to_30_minutes() {
        assert_eq!(typed(None, titled("Deep Harbour", &DEEP, 16.0 + 44.0 / 60.0)), ("single".into(), Some("versions")), "(a) Deep Harbour, 16:44");
        let (seven, five, four) = (versions_of(7), versions_of(5), versions_of(4));
        let seven: Vec<&str> = seven.iter().map(String::as_str).collect();
        let five: Vec<&str> = five.iter().map(String::as_str).collect();
        let four: Vec<&str> = four.iter().map(String::as_str).collect();
        assert_eq!(typed(None, titled("Pier", &seven, 28.0)), ("single".into(), Some("versions")), "(b) 7 versions, 28:00");
        assert_eq!(typed(None, titled("Pier", &five, 40.0)), ("ep".into(), Some("versions")), "(c) 5 versions, 40:00");
        assert_eq!(typed(None, titled("Pier", &seven, 40.0)), ("ep".into(), Some("versions")), "(d) 7 versions, 40:00");
        assert_eq!(typed(None, titled("Pier", &four, 30.0)), ("single".into(), Some("versions")), "(f) 30:00 included");
        assert_eq!(typed(None, titled("Pier", &four, 30.0 + 1.0 / 60.0)), ("ep".into(), Some("versions")), "(f) 30:01");
        // (e), (g): no service's type goes in for a record you have (the owner, 2026-11-21 17:28, "Files only").
        let (six, twin) = (versions_of(6), ["A", "B", "C", "D", "E", "F"]);
        let six: Vec<&str> = six.iter().map(String::as_str).collect();
        assert_eq!(typed(Some(&said("single")), titled("Kime Ne", &six, 56.0)), ("ep".into(), Some("versions")), "(e) Kime Ne: EP by versions, over 30 min");
        assert_eq!(typed(Some(&said("single")), titled("Kime Ne", &twin, 56.0)), ("album".into(), Some("length")), "(e) its twin: album by length");
        assert_eq!(typed(Some(&said("ep")), titled("Deep Harbour", &DEEP, 16.0 + 44.0 / 60.0)), ("single".into(), Some("versions")), "(g) MB's EP is its version, not the answer");
    }

    /// VER.3 (a guard): the title first; an incomplete record not read as one song from the titles of only some of its tracks
    /// (T-VER-1); a Broadcast said stays; a type set by hand wins at the build, after the rule.
    #[test]
    fn the_versions_rule_comes_after_the_title_and_incomplete() {
        assert_eq!(typed(None, titled("Deep Harbour EP", &DEEP, 16.0 + 44.0 / 60.0)), ("ep".into(), Some("name")), "(a) the title wins");
        let whole = Whole { tracks: 4, duration_ms: Some(1_004_000), longest_ms: Some(260_000) };
        assert_eq!(typed(None, titled("Deep Harbour", &DEEP[..2], 8.0).whole(Some(&whole))), ("ep".into(), Some("tracks")), "(b) incomplete: the whole release");
        // (c) The hand's type replaces the rule's at the build, after `release_type_of`.
        let src = cratarr_test_utils::code::production(include_str!("library.rs"));
        // The build's call as it is (its old shape, `release_type_of(release.and_then(`, was found only in this test's own text
        // while the whole file was read: code-reads, 2026-12-02).
        let at = src.find("let (mut kind, mut type_why) = release_type_of(&shape);").expect("the build's rule");
        assert!(src[at..at + 400].contains("if let Some(k) = set.and_then(|o| o.kind.clone())"), "the hand after the rule");
    }

    /// VER.3 (d), revised 17:29 (the owner, "Files only"): a service's type never decides a record you have: a said Broadcast or
    /// Other is that service's version, the rule types the files; a Broadcast set by hand stays (the build's `set`, after the rule).
    #[test]
    fn a_service_type_never_decides_a_record_you_have() {
        assert_eq!(typed(Some(&said("broadcast")), titled("Deep Harbour", &DEEP, 16.0 + 44.0 / 60.0)), ("single".into(), Some("versions")), "(d) a said Broadcast");
        assert_eq!(typed(Some(&said("broadcast")), shape("Essential Mix", 1, 120.0, 120.0)), ("album".into(), Some("length")), "a said Broadcast, by its files");
        assert_eq!(typed(Some(&said("other")), shape("Odd", 12, 60.0, 6.0)), ("album".into(), Some("tracks")), "a said Other, by its files");
        let src = cratarr_test_utils::code::production(include_str!("library.rs"));
        let at = src.find("let (mut kind, mut type_why) = release_type_of(&shape);").expect("the build types by the files alone");
        assert!(src[at..at + 400].contains("if let Some(k) = set.and_then(|o| o.kind.clone())"), "a Broadcast set by hand stays");
    }

    /// VER.4 (guards and pins): what is not one song keeps its type; no `why` "versions".
    #[test]
    fn what_is_not_one_song_keeps_its_type() {
        assert_eq!(typed(None, titled("Four", &["A", "B", "C", "D"], 18.0)), ("ep".into(), Some("tracks")), "(a)");
        let symphony = ["Symphony No. 5 (I. Allegro)", "Symphony No. 5 (II. Andante)", "Symphony No. 5 (III. Scherzo)"];
        assert_eq!(typed(None, titled("Symphony No. 5", &symphony, 38.0)), ("ep".into(), Some("length")), "(b)");
        let nine = ["Intro", "B", "C", "D", "E", "F", "G", "H", "Intro (Reprise)"];
        assert_eq!(typed(None, titled("Nine", &nine, 46.0)), ("album".into(), Some("tracks")), "(c)");
        assert_eq!(typed(None, titled("Deep Harbour", &["Deep Harbour (Extended Mix)"], 9.0)), ("single".into(), Some("tracks")), "(d)");
        assert_eq!(typed(None, titled("Intro", &["Intro", "Intro (Reprise)"], 5.0)), ("single".into(), Some("tracks")), "(e)");
    }

    /// VER.5 (kind 6), the pure half: the had rule before a build (`type_by_files`) is given the tracks' titles beside their
    /// lengths, so it and the build type Deep Harbour alike; another server's album, whose titles aren't given, by count and length.
    #[test]
    fn the_had_rule_and_the_build_type_versions_alike() {
        let lengths = [Some(251_000), Some(251_000), Some(251_000), Some(251_000)];
        assert_eq!(type_by_files("Deep Harbour", &DEEP, &lengths).as_deref(), Some("single"), "the had rule, before a build");
        assert_eq!(typed(None, titled("Deep Harbour", &DEEP, 16.0 + 44.0 / 60.0)).0, "single", "the build");
        // The build gives the rule its songs' titles; another server's album none.
        let src = cratarr_test_utils::code::production(include_str!("library.rs"));
        assert!(src.contains("let titles: Vec<&str> = songs.iter().map(|s| s.title.as_str()).collect();"), "the build's titles");
        let at = src.find("pub fn type_by_rule(").unwrap();
        assert!(src[at..at + 900].contains("titles: &[],"), "another server's album: no titles given");
    }

    /// The owner's verdicts on the Library's Singles and EPs (2026-10-31).
    #[test]
    fn the_owner_s_rule_types_by_tracks_and_length_on_top_of_what_is_said() {
        let (single, ep) = (said("single"), said("ep"));
        // MusicBrainz's Singles that are EPs: long, four tracks, or named so.
        assert_eq!(typed(Some(&single), shape("Passiflora", 1, 21.7, 21.7)), ("ep".into(), Some("length")));
        assert_eq!(typed(Some(&single), shape("Take California", 4, 18.0, 6.0)), ("ep".into(), Some("tracks")));
        assert_eq!(typed(Some(&single), shape("Let's Get Down EP", 2, 9.0, 5.0)), ("ep".into(), Some("name")));
        assert_eq!(typed(Some(&single), shape("Melbourne Bolero", 2, 14.0, 10.0)), ("ep".into(), Some("length")), "a track of 10 minutes");
        // One song in versions stays an EP, however long: by its titles now (VERSIONS; 2026-11-21, keeping the
        // owner's verdict with files only), no longer by the Single MusicBrainz says.
        let (kime6, kime8) = (versions_of(6), versions_of(8));
        let kime6: Vec<&str> = kime6.iter().map(String::as_str).collect();
        let kime8: Vec<&str> = kime8.iter().map(String::as_str).collect();
        assert_eq!(typed(Some(&single), titled("Kime Ne", &kime6, 56.6)), ("ep".into(), Some("versions")));
        assert_eq!(typed(Some(&single), titled("Kime Ne", &kime8, 56.6)), ("ep".into(), Some("versions")));
        // Short ones stay singles, now by the rule's own why.
        assert_eq!(typed(Some(&single), shape("Nautiluss", 2, 11.0, 6.0)), ("single".into(), Some("tracks")));
        // EPs that are albums: seven tracks or more, however short, or over 45 minutes.
        assert_eq!(typed(Some(&ep), shape("Plantation", 10, 63.0, 8.0)), ("album".into(), Some("tracks")));
        assert_eq!(typed(Some(&ep), shape("Just Piano", 8, 20.0, 3.0)), ("album".into(), Some("tracks")));
        assert_eq!(typed(Some(&ep), shape("Flowery Rave Tales", 6, 47.1, 9.0)), ("album".into(), Some("length")));
        // The owner's longest EPs stay EPs.
        assert_eq!(typed(Some(&ep), shape("Afro Damba", 6, 43.6, 9.0)), ("ep".into(), Some("tracks")));
        assert_eq!(typed(Some(&ep), shape("Awake Into Life", 4, 42.4, 12.0)), ("ep".into(), Some("tracks")));
        // An EP of a few short tracks is a single.
        assert_eq!(typed(Some(&ep), shape("Islets In Pink Polypropylene", 2, 8.0, 4.5)), ("single".into(), Some("tracks")));
        // The name wins over the length both ways.
        assert_eq!(typed(Some(&ep), shape("Long Player LP", 3, 12.0, 4.0)), ("album".into(), Some("name")));
        assert_eq!(type_named("Epoch"), None);
        assert_eq!(type_named("Night Walks (EP)"), Some("ep"));
    }

    #[test]
    fn an_album_found_missing_tracks_is_typed_as_its_whole_release() {
        let whole = |tracks, minutes: f64, longest: f64| Whole { tracks, duration_ms: Some((minutes * MINUTE_MS as f64) as u64), longest_ms: Some((longest * MINUTE_MS as f64) as u64) };
        // Two of an eleven-track album: an album, not a single.
        assert_eq!(typed(Some(&said("album")), shape("Västertorp", 2, 9.0, 5.0).whole(Some(&whole(11, 50.0, 6.0)))), ("album".into(), Some("tracks")));
        assert_eq!(typed(None, shape("Escape Reality", 2, 9.0, 5.0).whole(Some(&whole(5, 24.0, 6.0)))), ("ep".into(), Some("tracks")));
        // The name still wins.
        assert_eq!(typed(Some(&said("ep")), shape("Outsider Music EP", 1, 7.0, 7.0).whole(Some(&whole(9, 40.0, 7.0)))), ("ep".into(), Some("name")));
        // Lengths not known: its tracks count, the library's length at least.
        let counted = Whole { tracks: 8, duration_ms: None, longest_ms: None };
        assert_eq!(typed(None, shape("Odd", 3, 12.0, 4.0).whole(Some(&counted))), ("album".into(), Some("tracks")));
        assert_eq!(typed(Some(&said("ep")), shape("Speed Dembow Vol.II", 1, 4.0, 4.0)).0, "single", "not found missing: as it is");
    }

    #[test]
    fn another_server_s_album_is_typed_by_the_rule() {
        let album = |title: &str, tracks: u32, secs: f64, artist: &str| crate::source::Album {
            id: "x".into(),
            title: title.into(),
            artist: Some(artist.into()),
            year: None,
            added: None,
            path: None,
            tracks,
            format: None,
            bitrate_kbps: None,
            duration_secs: Some(secs),
            tags: Vec::new(),
            library: None,
            copies: Vec::new(),
            artists: Vec::new(),
            editions: None,
            release: Default::default(),
        };
        let typed = |mut a: crate::source::Album| {
            type_by_rule(&mut a);
            (a.release.kind, a.release.secondary)
        };
        assert_eq!(typed(album("Odd", 10, 2700.0, "Ott")), (Some("album".into()), Vec::<String>::new()));
        assert_eq!(typed(album("Odd", 5, 1300.0, "Ott")), (Some("ep".into()), Vec::new()));
        assert_eq!(typed(album("Odd", 2, 420.0, "Ott")), (Some("single".into()), Vec::new()));
        assert_eq!(typed(album("Hits", 14, 3600.0, "Various Artists")), (Some("album".into()), vec!["compilation".to_string()]));
        let mut said = album("Odd", 2, 420.0, "Ott");
        said.release.kind = Some("album".into());
        assert_eq!(typed(said).0.as_deref(), Some("album"), "what is known stays");
    }

    #[test]
    fn where_nothing_is_said_the_same_rule_and_other_stays() {
        assert_eq!(release_type_of(&shape("Odd", 5, 22.0, 6.0)), (Some("ep".into()), Some("tracks")));
        assert_eq!(release_type_of(&shape("Odd", 2, 7.0, 4.0)), (Some("single".into()), Some("tracks")));
        // Changed by design (the owner, 2026-11-21 17:28, "Files only"): a service's type decides nothing of a record you have, and
        // names no `from`; its secondaries are a union with the rule's "compilation", none ranked (the reading).
        let dc = said("ep");
        assert_eq!((typed(None, shape("Odd", 4, 20.0, 6.0)), secondaries_of(None, Some(&dc), false)), (("ep".into(), Some("tracks")), Vec::new()));
        let mb = (Some("album".to_string()), vec!["live".to_string()]);
        assert_eq!((typed(Some(&mb), shape("Odd", 12, 50.0, 6.0)), secondaries_of(Some(&mb), Some(&dc), false)), (("album".into(), Some("tracks")), vec!["live".into()]));
        let broadcast = said("other");
        assert_eq!(typed(Some(&broadcast), shape("Radio Show", 1, 120.0, 120.0)).0, "album", "by its files, over 45 minutes");
        // MusicBrainz and Discogs giving different secondaries: both, in the order first heard.
        let dc_soundtrack = (Some("album".to_string()), vec!["soundtrack".to_string()]);
        assert_eq!(secondaries_of(Some(&mb), Some(&dc_soundtrack), false), vec!["live".to_string(), "soundtrack".to_string()], "a union, none ranked");
    }

    #[test]
    fn a_various_artists_album_is_a_compilation_besides() {
        let album = Shape { various: true, ..shape("COD3 QR 015", 9, 59.0, 8.0) };
        assert_eq!((release_type_of(&album), secondaries_of(None, None, album.various)), ((Some("album".into()), Some("tracks")), vec!["compilation".into()]));
        let soundtrack = (Some("album".to_string()), vec!["soundtrack".to_string(), "compilation".to_string()]);
        assert_eq!(secondaries_of(Some(&soundtrack), None, album.various), vec!["soundtrack".to_string(), "compilation".to_string()], "once");
    }
}


/// The meta key of the catalogue state the library was built from.
const BUILT_FROM: &str = "built_from";

/// The meta key of the catalogue's marks the library was last built from (S4.14): its `seq`; none, built before the marks began.
const BUILT_MARKS: &str = "built_marks";

/// The meta key of the words store's genres as last handed (FINDINGS-SF), as JSON.
const STORE_GENRES: &str = "store_genres";

/// What changed since the library was built: nothing, only the analyses (their gains and tempi are the songs'), or the
/// songs themselves (files, tags, the rules, the added dates).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    None,
    Analyses,
    Songs,
}

/// The parts of a print (`Library::change`'s), each by the words it begins with and its name in the log: the catalogue with its
/// folders, the added dates and the original years first, then each of the rest.
const PRINT_PARTS: [(&str, &str); 10] = [
    ("", "catalogue, folders, added or originals"),
    (" words ", GENRES_PART),
    (" kinds ", "kinds"),
    (" rules ", "rules"),
    (" files ", "files"),
    (" covers ", "covers"),
    (" credits ", "credits"),
    (" names ", "names"),
    (" ids ", "ids"),
    (" | analysis ", "analysis"),
];

/// The part of the print that is the words store's genres (`Library::set_store_genres`).
pub const GENRES_PART: &str = "the words' genres";

/// A print's parts, by name, each its text. Each found by its last occurrence: a folder's path, early in the print, may hold any word,
/// the parts after it numbers and digests alone.
fn print_parts(print: &str) -> Vec<(&'static str, &str)> {
    let mut at: Vec<(usize, &'static str)> = PRINT_PARTS.iter().filter_map(|(m, name)| if m.is_empty() { Some((0, *name)) } else { print.rfind(m).map(|i| (i, *name)) }).collect();
    at.sort_by_key(|(i, _)| *i);
    at.iter().enumerate().map(|(k, (i, name))| (*name, &print[*i..at.get(k + 1).map_or(print.len(), |n| n.0)])).collect()
}

/// The names of the parts of `now` that differ from `was` (what the library was built from): every part where it was never built.
/// What a build of no folder says in the log, so its cause is seen (0.19).
fn print_parts_differ(was: Option<&str>, now: &str) -> Vec<&'static str> {
    let Some(was) = was else { return PRINT_PARTS.iter().map(|p| p.1).collect() };
    let (was, now) = (print_parts(was), print_parts(now));
    let part = |parts: &[(&'static str, &str)], name: &str| parts.iter().find(|p| p.0 == name).map(|p| p.1.to_string());
    PRINT_PARTS.iter().map(|p| p.1).filter(|name| part(&was, name) != part(&now, name)).collect()
}

/// A build from the marks that failed (S4.14), logged: why its marks were not trusted, every row compared instead. Its own
/// function so the builds that call it keep to their complexity lines (decision 0114).
fn marks_failed(e: &anyhow::Error) -> &'static str {
    tracing::warn!(target: "library", reason = %format!("{e:#}"), "the build from the marks failed: every row compared");
    "the build from the marks failed"
}

/// The print a build notes: the one it was asked with (`asked`, `Library::change`'s), each part its own writes moved (`own`, each read
/// in its write's transaction) taken as that write left it, where the asked print held that part as the write found it. A part another
/// write moved meanwhile stays as asked, so the next check still owes a build for it (never hidden); a write of the build's own on a
/// part another moved too costs one build more, never one less. The catalogue's print reads as the library's parts from `files` on.
fn with_own_writes(asked: &str, own: &[crate::catalogue::OwnWrite]) -> String {
    let as_print = |served: &str| -> String {
        let (files, analyses) = served.split_once(" analysis ").unwrap_or((served, ""));
        format!(" files {files} | analysis {analyses}")
    };
    let mut parts: Vec<(&'static str, String)> = print_parts(asked).into_iter().map(|(name, text)| (name, text.to_string())).collect();
    for w in own {
        let (before, after) = (as_print(&w.before), as_print(&w.after));
        let (before, after) = (print_parts(&before), print_parts(&after));
        let part = |of: &[(&'static str, &str)], name: &str| of.iter().find(|p| p.0 == name).map(|p| p.1.to_string());
        for (name, text) in parts.iter_mut() {
            let name: &str = name;
            if name == PRINT_PARTS[0].1 {
                continue;
            }
            let (was, now) = (part(&before, name), part(&after, name));
            if was != now && was.as_deref() == Some(text.as_str()) && let Some(now) = now {
                *text = now;
            }
        }
    }
    parts.into_iter().map(|(_, text)| text).collect()
}

/// The change from what the library was built from (`was`) to now, and the print to note: the songs' part and the
/// analyses' part, apart. A print from before they were apart reads as the songs changed: built once more.
fn change_between(was: Option<&str>, songs: &str, analyses: &str) -> (Change, String) {
    let print = format!("{songs} | analysis {analyses}");
    let change = match was {
        Some(w) if w == print => Change::None,
        Some(w) if w.split_once(" | analysis ").is_some_and(|(s, _)| s == songs) => Change::Analyses,
        _ => Change::Songs,
    };
    (change, print)
}

/// One folder of the catalogue as the library reads it: its id there and its files.
pub struct FolderRows {
    pub folder: FolderKey,
    /// The folder as Cratarr sees it; a song's `path` is this and its place in it.
    pub root: String,
    pub rows: Vec<ServedRow>,
}

/// The words store's genres as every door shows them (FINDINGS-SF, Q-SF-c: the store the only answer): each album's and its
/// songs', by id, handed by the store's build (`base::app::words::build`). None until its first build; kept in the library's
/// own meta from then on, so a start builds with the last handed.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StoreGenres {
    pub albums: HashMap<String, AlbumGenres>,
}

/// One album's genres in the words store: its own, and each of its songs' by song id.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AlbumGenres {
    pub genres: Vec<String>,
    pub songs: BTreeMap<String, Vec<String>>,
}

impl StoreGenres {
    /// A print of them, part of what the library was built from.
    pub fn print(&self) -> String {
        use md5::Digest;
        let mut lines: Vec<String> = self.albums.iter().map(|(id, a)| format!("{id}\u{1f}{a:?}")).collect();
        lines.sort_unstable();
        format!("{:x}", md5::Md5::digest(lines.join("\n").as_bytes()))
    }

    /// A song's genres: its own, else its album's.
    fn of_song(&self, album: &str, song: &str) -> Option<&Vec<String>> {
        self.albums.get(album).map(|a| a.songs.get(song).unwrap_or(&a.genres))
    }
}

pub struct Library {
    /// Its writer and its kept readers (SCENARIOS-ST1.1).
    store: cratarr_core::db::Store,
    /// When albums were added, where known better than the catalogue's first sight of their files (imported from a
    /// media server): an album's `created` is the earlier of the two.
    added: Mutex<HashMap<String, i64>>,
    /// Albums' original years from MusicBrainz (0.9.5), by their MusicBrainz release: for an album whose files carry no
    /// original date.
    originals: Mutex<HashMap<String, u32>>,
    /// The release types found (0.9.6), by `mb:<release>` and `dc:<album id>` (user data `release_types`).
    release_types: Mutex<HashMap<String, Kept>>,
    /// The albums found missing tracks, by album id, with their whole release (user data `album_complete`; 0.13: typed
    /// as it).
    incomplete: Mutex<HashMap<String, Whole>>,
    /// A record's facts set by hand (0.13), by its id (user data `record_overrides`).
    overrides: Mutex<HashMap<String, Overrides>>,
    /// Every artist's id for life, by `ids::artist_key`: the catalogue's, as `credit` last read them.
    artists: Mutex<HashMap<String, i64>>,
    /// The records' credits by id and the MusicBrainz artist ids' holders (NAMES.25), as `credit` last read them.
    credits: Mutex<crate::catalogue::Credits>,
    /// What each catalogue folder's library is, in the libraries' order (`set_kinds`).
    kinds: Mutex<Vec<(i64, Kind)>>,
    /// Whether a build since it opened judged every search hit (SCENARIOS-RV AC1-AC11: 0.19.9's first start among them).
    hits_judged: std::sync::atomic::AtomicBool,
    /// The tracks a work names, song → title (decision 0110; user data `work_titles`, the work-titles job's).
    work_titles: Mutex<HashMap<String, String>>,
    /// Discogs' genres and styles for albums whose files carry none (0.9.5), by album id.
    extra_genres: Mutex<HashMap<String, Vec<String>>>,
    store_genres: Mutex<Option<StoreGenres>>,
    /// One build at a time (0.9.8): a check's build reads every row first, and must not write over the albums Cratarr's
    /// own write has just built again from newer rows.
    building: Mutex<()>,
    /// Of the builds, those made from the catalogue's marks (S4.14: their folders' rows read alone), since it opened.
    marked: std::sync::atomic::AtomicU64,
    /// Why its last build did not trust the marks, if it did not (S4.14).
    declined: Mutex<Option<&'static str>>,
    /// How many builds, whole or of some albums, it has ended since it opened (`builds`).
    builds: std::sync::atomic::AtomicU64,
    /// Of `builds`, those a request did (a person's own change, not a lookup's job): the facts rebuild for them at once.
    builds_by_hand: std::sync::atomic::AtomicU64,
    /// Of `builds`, those for the words store's genres alone (`built_for_genres`).
    builds_for_genres: std::sync::atomic::AtomicU64,
    /// Whether its first check since it opened has ended, built or not (`checked_now`): the crates' facts wait for it.
    checked: std::sync::atomic::AtomicBool,
    /// Woken when the words store hands genres other than the library's (FINDINGS-SF): its check looks at once.
    genres_handed: tokio::sync::Notify,
}

/// A number at the start of a tag ("3/12" is 3).
/// A song's ReplayGain (decision 0035): from its analysis once it has one (every track levelled the same way), else
/// from the file's own tags (`REPLAYGAIN_*`; Opus's `R128_*`, which count from -23 LUFS in 1/256 dB, so 5 dB more for
/// ReplayGain's -18). The album's from its tracks' analyses once all have one, else the same way from the tags.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Gains {
    pub track_gain: Option<f64>,
    pub track_peak: Option<f64>,
    pub album_gain: Option<f64>,
    pub album_peak: Option<f64>,
}

/// "-6.53 dB", "+1.2 dB", "0.988": the number at the start.
fn decibels(v: &str) -> Option<f64> {
    let t = v.trim();
    let end = t.find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.'))).unwrap_or(t.len());
    t[..end].parse::<f64>().ok().filter(|x| x.is_finite())
}

fn r128(v: &str) -> Option<f64> {
    v.trim().parse::<i32>().ok().map(|q| f64::from(q) / 256.0 + 5.0)
}

pub(super) fn gains(r: &ServedRow) -> Gains {
    let tag_track = || r.first("replaygain_track_gain").and_then(decibels).or_else(|| r.first("r128_track_gain").and_then(r128));
    let tag_album = || r.first("replaygain_album_gain").and_then(decibels).or_else(|| r.first("r128_album_gain").and_then(r128));
    let peak = |name: &str| r.first(name).and_then(decibels).filter(|p| *p > 0.0);
    let (track_gain, track_peak) = match &r.analysis {
        Some(a) => (Some(f64::from(a.track_gain_db)), Some(f64::from(a.track_peak))),
        None => (tag_track(), peak("replaygain_track_peak")),
    };
    let (album_gain, album_peak) = match r.analysis.as_ref().and_then(|a| a.album) {
        Some((g, p)) => (Some(f64::from(g)), Some(f64::from(p))),
        None => (tag_album(), peak("replaygain_album_peak")),
    };
    Gains { track_gain, track_peak, album_gain, album_peak }
}

/// A song's tempo (decision 0035): the file's own BPM tag, else its analysis' when that is sure enough.
pub(super) fn bpm_of(r: &ServedRow) -> Option<u32> {
    r.first("bpm")
        .and_then(leading_number)
        .or_else(|| r.analysis.as_ref().and_then(|a| a.bpm).map(|b| b.round()).filter(|b| *b > 0.0).map(|b| b as u32))
}

/// The record's track count a song's tags say (0.14): TRACKNUMBER's "05/06", else its total (Vorbis TRACKTOTAL or
/// TOTALTRACKS; lofty splits ID3v2's TRCK and MP4's trkn into the number and the total).
fn total_of(r: &ServedRow) -> Option<u32> {
    r.first("tracknumber").and_then(|v| v.split_once('/')).and_then(|(_, t)| leading_number(t)).or_else(|| r.first("totaltracks").and_then(leading_number))
}

pub fn leading_number(v: &str) -> Option<u32> {
    let digits: String = v.trim().chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|n| *n > 0)
}

/// The year in a date tag ("1997-05-12", "1997").
/// A song as a file of a folder knows it ([`Library::songs_by_rel`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RelSong {
    pub song: String,
    pub album: String,
    pub duration_ms: Option<i64>,
    /// When it came (epoch seconds).
    pub created: Option<i64>,
    /// Its genres, as its tags have them: what a playlist's top genres count.
    pub genres: Vec<String>,
}

/// A date's year as the pure core reads it (`hygiene::year`). `0001-01-01` is a tagger's placeholder, not a year (12 albums on
/// the real library): as a real date it would beat the original year, and a copy with it would give its record the year 1.
pub fn year_of(v: &str) -> Option<u32> {
    cratarr_rules::hygiene::year(v)
}

/// What a song shows and is grouped by.
struct Song<'a> {
    row: &'a ServedRow,
    folder: FolderKey,
    title: String,
    artist_credit: Option<String>,
    album: String,
    /// Whether a file of its folder's album names it (its ALBUM a value after the one tag rule, WM.3): one that names none says
    /// nothing of its record's title (WM.5 (b)).
    album_named: bool,
    /// Its ALBUM was a site's stamp alone (WM.16): no vote in its folder's album.
    stamped: bool,
    /// It names no album or no artist, and no MusicBrainz album id (MTC-8): gathered by its folder, and no vote in its folder's
    /// album where other files name one.
    silent: bool,
    /// Whether it speaks for its record (T-COU-1, T-COU-17): a file Cratarr placed, while as placed, has no vote in its folder's
    /// album and is no source of its record's facts or picture (COU.1, COU.3, T-COU-15).
    speaks: bool,
    album_artist: String,
    album_artists: Vec<String>,
    /// Its credit as its files give it (NAMES.20's inputs): its ARTIST line, names and ids, and its album artist where it names one
    /// (none where no ALBUMARTIST: COU.10), each as its library's rules split it.
    files_credit: cratarr_domain::credited::FilesCredit,
    album_credit: Option<cratarr_domain::credited::FilesCredit>,
    /// The track's credited artists, worked out (F54's `credit_parts` over its ordered list: a placeholder part never an artist),
    /// each with the id its file pairs it with: its served artists, by name and id.
    credited: Vec<cratarr_domain::credits::Entry>,
    /// The album artist as the raw tags give it, settled with the folder's album as `album_artist` is: what the tag hash and the
    /// persistent ids read, so no group or id moves by the tag rule (T-WM-2).
    raw_album_artist: String,
    /// The record its album is (`songs_of`) and that record's id: what most of its group's tracks hold, so a stray shows
    /// with the album its file lies in.
    record: i64,
    album_id: String,
    /// What gathers one folder's files of an album: the hash of its tags, the folder in front, its id until 0.16.
    group: AlbumGroup,
    /// The same as it is (or would be) in Music, folder 0: what the first start finds what was kept by it through (N5).
    album_base: AlbumGroup,
    genres: Vec<String>,
}

/// The album artist of a file that credits none, not even an artist of its own.
pub const UNKNOWN_ARTIST: &str = "[Unknown Artist]";

/// A fact field's first value through the one tag rule (WM.1, WM.2): a site's stamp is none, one beside a value is cut.
pub(crate) fn fact(row: &ServedRow, name: &str) -> Option<String> {
    let field = cratarr_rules::hygiene::Field::of(name)?;
    row.all(name).find_map(|v| cratarr_rules::hygiene::value(field, v).map(|v| v.trim().to_string()).filter(|v| !v.is_empty()))
}

/// An artist field's shown value: its values through the one tag rule (`fact`'s), then the spelling it shows of them (issue #4,
/// SF4, `names::shown_spelling`). What gathers and ids read stays the raw first value (T-WM-2).
fn shown_fact(row: &ServedRow, name: &str) -> Option<String> {
    let field = cratarr_rules::hygiene::Field::of(name)?;
    let values: Vec<String> =
        row.all(name).filter_map(|v| cratarr_rules::hygiene::value(field, v).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())).collect();
    cratarr_rules::names::shown_spelling(&values.iter().map(String::as_str).collect::<Vec<_>>())
}

fn song<'a>(row: &'a ServedRow, folder: FolderKey, rules: &FolderRules) -> Song<'a> {
    use cratarr_rules::hygiene::{Field, value};
    // OBJ5: a track's title by the one rule (its name, else its file's), as every surface names it; a stamp is no name (WM.2).
    let title = cratarr_rules::names::track_title(row.first("title"), &row.rel);
    // A list's values as the library splits them, each through the one tag rule: a list whose values are all stamps is a list
    // the file doesn't have (WM.3), and the next field speaks.
    let raw = |list: &str, text: &str| {
        let from = if row.all(list).next().is_some() { list } else { text };
        rules.values(folder, from, &row.all(from).map(str::to_string).collect::<Vec<_>>())
    };
    let cleaned = |name: &str| -> Vec<String> {
        let Some(field) = Field::of(name) else { return Vec::new() };
        let values = rules.values(folder, name, &row.all(name).map(str::to_string).collect::<Vec<_>>());
        values.iter().filter_map(|v| value(field, v)).map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect()
    };
    let list = |list: &str, text: &str| {
        let values = cleaned(list);
        if values.is_empty() { cleaned(text) } else { values }
    };
    // SCENARIOS-JA: the ARTISTS as every reader takes them: a join of the others no source backs, out (its ids one for one).
    let artist_ids: Vec<String> =
        row.all("musicbrainz_artistid").flat_map(|v| v.split([';', '/', ','])).map(|v| v.trim().to_lowercase()).filter(|v| !v.is_empty()).collect();
    let artists = rules.artists_listed(list("artists", "artist"), &artist_ids, &fact(row, "artist").unwrap_or_default());
    // OBJ5, NAMES.23: the credit by the one formatter over the artists the file names (`credit_text`), never its ARTIST text raw
    // ("Commodo / Alfa Mist" is two artists' credit, "Commodo & Alfa Mist").
    // CRED.27: as an ordered list, each artist with the phrase the line prints after it ("Rowan Fell feat. Oda Brenn"), a separator
    // never; the title's guest featured after them (CRED.24 (p2)); F54's placeholder featuring no one.
    let line = fact(row, "artist").unwrap_or_default();
    let keep = rules.encoding(folder).artist_keep.clone();
    let artist_credit = cratarr_domain::credits::credit_line(&line, &artists, Some(title.as_str()), &keep);
    // The album artist as the file credits it, else the song's artist.
    // Issue #4 (SF4): its plain spelling where the field gives one name two ways, a lone sort form turned round.
    let album_artist = shown_fact(row, "albumartist").or_else(|| artist_credit.clone()).unwrap_or_else(|| UNKNOWN_ARTIST.into());
    // CRED.24 (p21): the album artists joined by a bare "/", apart where their ids or their line say a list.
    let album_ids: Vec<String> =
        row.all("musicbrainz_albumartistid").flat_map(|v| v.split([';', '/', ','])).map(|v| v.trim().to_lowercase()).filter(|v| !v.is_empty()).collect();
    let mut album_artists = cratarr_domain::list_values::listed_apart(&list("albumartists", "albumartist"), &album_ids, &fact(row, "albumartist").unwrap_or_default());
    // NAMES.20's inputs: the file's credit and its album artist as it names them, and the track's credited artists by F54's rule.
    let ids_of = |field: &str| -> Vec<String> {
        row.all(field).flat_map(|v| v.split([';', '/', ','])).map(|v| v.trim().to_lowercase()).filter(|v| !v.is_empty()).collect()
    };
    let files_credit = cratarr_domain::credited::FilesCredit { line: line.clone(), names: artists.clone(), ids: ids_of("musicbrainz_artistid"), title: Some(title.clone()) };
    let album_credit = fact(row, "albumartist")
        .or_else(|| (!album_artists.is_empty()).then(|| cratarr_rules::names::credit_text(&album_artists.iter().map(|n| (n.as_str(), None)).collect::<Vec<_>>())))
        .map(|line| cratarr_domain::credited::FilesCredit { line, names: album_artists.clone(), ids: album_artist_ids(row), title: None });
    let credited = cratarr_domain::credited::worked(&files_credit, &keep, &[], None).0;
    if album_artists.is_empty() {
        album_artists = if artists.is_empty() { vec![album_artist.clone()] } else { artists.clone() };
    }
    let named_album = fact(row, "album");
    // Its ALBUM as the file holds it, raw: a stamp alone there has no vote (WM.16).
    let raw_album = row.first("album").is_some_and(|a| !a.trim().is_empty());
    let stamped = named_album.is_none() && raw_album;
    let album_named = named_album.is_some();
    let album = named_album.unwrap_or_else(|| "[Unknown Album]".into());
    // What gathers a folder's files and what persistent ids read stay the raw tags' (T-WM-2): no group or id moves by the rule.
    let raw_artists = raw("artists", "artist");
    let raw_named: Vec<&str> = raw_artists.iter().map(String::as_str).collect();
    let raw_named: Vec<(&str, Option<&str>)> = raw_named.iter().map(|n| (*n, None)).collect();
    let raw_credit = Some(cratarr_rules::names::credit_text(&raw_named)).filter(|c| !c.is_empty()).or_else(|| row.first("artist").map(str::to_string));
    let raw_album_artist = row.first("albumartist").map(str::to_string).or(raw_credit).unwrap_or_else(|| UNKNOWN_ARTIST.into());
    // A copy Cratarr placed is gathered by its placing folder, never by its tags (COU.17, T-COU-16); a file it placed into a copy, as
    // placed, by its folder, never by its tags: its folder's album takes it (`one_album_per_folder`), and alone it is its own (COU.1,
    // COU.2).
    // MTC-8: a file naming no album or no artist, and no MusicBrainz album id, says nothing that could gather it with another
    // folder's: its folder gathers it (a disc folder's parent), never what its tags leave out.
    let names_release = row.first("musicbrainz_albumid").is_some_and(|v| !v.trim().is_empty());
    let names_artist = !artists.is_empty() || fact(row, "albumartist").is_some() || !artist_ids.is_empty() || !album_artist_ids(row).is_empty();
    let silent = !names_release && (!album_named || !names_artist);
    let group = match (&row.placed, row.told) {
        (Some(dir), _) => AlbumGroup::from_raw(format!("placed:{}:{dir}", folder.number())),
        (None, Some(_)) => AlbumGroup::from_raw(format!("placed:{}:{}", folder.number(), cratarr_catalogue::dir_of(&row.rel))),
        (None, None) if silent => AlbumGroup::from_raw(format!("folder:{}:{}", folder.number(), cratarr_domain::track_place::record_folder(&row.rel))),
        (None, None) => ids::album(|t| row.first(t), &raw_album_artist, folder),
    };
    let album_base = ids::album(|t| row.first(t), &raw_album_artist, cratarr_domain::ids::FolderKey::of_row(0));
    let genres = rules.values(folder, "genre", &row.all("genre").map(str::to_string).collect::<Vec<_>>());
    Song {
        row,
        folder,
        title,
        artist_credit,
        album,
        album_named,
        stamped,
        silent,
        speaks: row.told.is_none(),
        album_artist,
        album_artists,
        files_credit,
        album_credit,
        credited,
        raw_album_artist,
        record: 0,
        album_id: String::new(),
        group,
        album_base,
        genres,
    }
}

/// What these files say, cheaply: when it differs from what the library was built from, it is built again (tests;
/// the server checks the catalogue itself, `change` and `build_from`).
#[cfg(any(test, feature = "test-utils"))]
pub fn fingerprint(folders: &[FolderRows]) -> String {
    let mut h = md5::Md5::default();
    use md5::Digest;
    for f in folders {
        h.update(f.folder.number().to_le_bytes());
        for r in &f.rows {
            h.update(r.rel.as_bytes());
            h.update(r.track.unwrap_or(0).to_le_bytes());
            h.update(r.mtime.to_le_bytes());
            h.update(r.size.to_le_bytes());
        }
    }
    format!("{:x}", h.finalize())
}

impl Library {
    /// `file`: the database; `None` keeps it in memory.
    pub fn open(file: Option<&Path>) -> Result<Self> {
        let conn = cratarr_core::db::open(file)?;
        conn.busy_timeout(Duration::from_secs(15))?;
        register_letters(&conn)?;
        register_various(&conn)?;
        // Derived data: a library from an older layout is simply built again.
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version != LAYOUT {
            let tables: Vec<String> = conn
                .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '%_fts_%'")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for t in tables {
                conn.execute_batch(&format!("DROP TABLE IF EXISTS \"{t}\""))?;
            }
        }
        conn.execute_batch(SCHEMA).context("creating the library tables")?;
        add_trigrams(&conn)?;
        conn.execute_batch(&format!("PRAGMA user_version = {LAYOUT}"))?;
        // The words store's genres as last handed (FINDINGS-SF): a start builds with them until the store's next build.
        let kept_genres: Option<StoreGenres> = conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [STORE_GENRES], |r| r.get::<_, String>(0))
            .optional()?
            .and_then(|v| serde_json::from_str(&v).ok());
        Ok(Self {
            // Its readers read as the writer does (S4.5): search's letters, the index's compilations.
            store: cratarr_core::db::Store::new(cratarr_domain::store::StoreName::Library, file, conn)?.with_reader_setup(|c| {
                register_letters(c)?;
                register_various(c)
            }),
            added: Mutex::default(),
            originals: Mutex::default(),
            work_titles: Mutex::default(),
            extra_genres: Mutex::default(),
            store_genres: Mutex::new(kept_genres),
            release_types: Mutex::default(),
            incomplete: Mutex::default(),
            overrides: Mutex::default(),
            artists: Mutex::default(),
            credits: Mutex::default(),
            kinds: Mutex::default(),
            hits_judged: std::sync::atomic::AtomicBool::new(false),
            building: Mutex::new(()),
            marked: Default::default(),
            declined: Mutex::default(),
            builds: Default::default(),
            builds_by_hand: Default::default(),
            builds_for_genres: Default::default(),
            checked: Default::default(),
            genres_handed: tokio::sync::Notify::new(),
        })
    }

    /// How many builds it has ended since it opened: what tells a reader of its credits (the crates' facts) that they changed.
    pub fn builds(&self) -> u64 {
        self.builds.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Of its builds, those a request did (a person's own change; a lookup is a job, never a request's work).
    pub fn builds_by_hand(&self) -> u64 {
        self.builds_by_hand.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Of its builds, those for the words store's genres alone: the crates' facts, whose build handed them, read no other thing anew.
    pub fn builds_for_genres(&self) -> u64 {
        self.builds_for_genres.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Its last build was for the words store's genres alone (`Serve::refresh` knows what moved).
    pub fn built_for_genres(&self) {
        self.builds_for_genres.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether its first check since it opened has ended (built or not): before it, what it serves may be empty, so facts read
    /// from it would credit no one and carry no release type.
    pub fn checked_once(&self) -> bool {
        self.checked.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Its server's check ended (`Serve::refresh`), built or not.
    pub fn checked_now(&self) {
        self.checked.store(true, std::sync::atomic::Ordering::Release);
    }

    /// Tests elsewhere: a build ended, counted as one is, with nothing built.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn built_for_tests(&self) {
        self.built_one();
    }

    /// A build ended: counted, and as a person's own where a request did it. A build is a check ended too.
    fn built_one(&self) {
        self.checked_now();
        self.builds.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if cratarr_core::run::cost::current().is_some() {
            self.builds_by_hand.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// The added dates known better than the catalogue's (by album id); a change builds the library again.
    pub fn set_added(&self, added: HashMap<String, i64>) {
        *self.added.lock().unwrap_or_else(|p| p.into_inner()) = added;
    }

    /// The artists' ids for life, by `ids::artist_key`.
    pub fn set_artists(&self, artists: HashMap<String, i64>) {
        *self.artists.lock().unwrap_or_else(|p| p.into_inner()) = artists;
    }

    /// Every name these rows credit that no id settles has its id, a new one given by the catalogue (a track's own artist the files
    /// name with nothing else: a guest's). What is kept is good for life, so the catalogue is asked only for a name not among it, and
    /// a restart, which keeps nothing, asks once. A name its MusicBrainz id or its record's credit settles is no name to give an id
    /// by (MATCH.3: no artist is made of a spelling the files pair with another's id, "Manitoba" beside Caribou's).
    fn credit<'r>(&self, cat: &crate::catalogue::Catalogue, rows: impl Iterator<Item = (FolderKey, &'r ServedRow)>, rules: &FolderRules) -> Result<()> {
        // NAMES.25: the records' credits and the MusicBrainz ids' holders, read at every build path alike, so each serves one id.
        let credits = cat.served_credits().context("reading the records' credits")?;
        let names = credited_artists(rows, rules, &credits);
        *self.credits.lock().unwrap_or_else(|p| p.into_inner()) = credits;
        let known = |artists: &HashMap<String, i64>| names.iter().all(|n| artists.contains_key(&cratarr_domain::identity::artist_key(n)));
        if !known(&self.artists.lock().unwrap_or_else(|p| p.into_inner())) {
            // Merged into what is kept (S4.14: a build where it changed credits a part of the rows, never replacing it from them).
            let given = cat.artists_for(&names).context("giving the artists their ids")?;
            self.artists.lock().unwrap_or_else(|p| p.into_inner()).extend(given);
        }
        Ok(())
    }

    /// The original years known from MusicBrainz (by MusicBrainz release); a change builds the library again.
    pub fn set_originals(&self, originals: HashMap<String, u32>) {
        *self.originals.lock().unwrap_or_else(|p| p.into_inner()) = originals;
    }

    /// The tracks a work names (decision 0110), song → title; a change builds their folders again.
    pub fn set_work_titles(&self, titles: HashMap<String, String>) {
        *self.work_titles.lock().unwrap_or_else(|p| p.into_inner()) = titles;
    }

    /// The release types found on MusicBrainz and Discogs (0.9.6); a change builds the library again.
    /// The release types kept for `key` (`mb:<release>`, `dc:<album id>`), as the build reads them (VR49's sources).
    pub fn release_types_of(&self, key: &str) -> Option<Kept> {
        self.release_types.lock().unwrap_or_else(|p| p.into_inner()).get(key).cloned()
    }

    pub fn set_release_types(&self, types: HashMap<String, Kept>) {
        *self.release_types.lock().unwrap_or_else(|p| p.into_inner()) = types;
    }

    /// Whether MusicBrainz said a type of this release, as the facts keep it (Discogs' types pass, `albums_to_type`).
    pub(crate) fn musicbrainz_typed(&self, release: &str) -> bool {
        !release.is_empty() && self.release_types.lock().unwrap_or_else(|p| p.into_inner()).get(&format!("mb:{release}")).is_some_and(|k| k.0.is_some())
    }

    /// The records' facts set by hand (by record, 0.13); a change builds the library again.
    pub fn set_overrides(&self, overrides: HashMap<String, Overrides>) {
        *self.overrides.lock().unwrap_or_else(|p| p.into_inner()) = overrides;
    }

    /// The albums found missing tracks, with their whole release (by album id, 0.13); a change builds the library again.
    /// The whole release of an album the check found missing tracks (`set_incomplete`); none for one not found so (T5, S.1).
    pub fn whole_of(&self, album: &str) -> Option<Whole> {
        self.incomplete.lock().unwrap_or_else(|p| p.into_inner()).get(album).copied()
    }

    pub fn set_incomplete(&self, albums: HashMap<String, Whole>) {
        *self.incomplete.lock().unwrap_or_else(|p| p.into_inner()) = albums;
    }

    /// Discogs' genres for albums whose files carry none (by album id); a change builds the library again.
    pub fn set_extra_genres(&self, genres: HashMap<String, Vec<String>>) {
        *self.extra_genres.lock().unwrap_or_else(|p| p.into_inner()) = genres;
    }

    /// The words store's genres, as its build made them (FINDINGS-SF): kept for the next start, and a change builds again the
    /// albums whose genres it changes (`album_src`), the library's check woken for it (`genres_handed`).
    pub fn set_store_genres(&self, genres: StoreGenres) {
        let json = {
            let mut held = self.store_genres.lock().unwrap_or_else(|p| p.into_inner());
            if held.as_ref() == Some(&genres) {
                return;
            }
            let json = serde_json::to_string(&genres);
            *held = Some(genres);
            json
        };
        let kept = json.map_err(anyhow::Error::from).and_then(|json| {
            self.store.owned::<cratarr_library::Mark>().write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![STORE_GENRES, json])?))
        });
        if let Err(e) = kept {
            tracing::warn!(target: "library", reason = %format!("{e:#}"), "the words store's genres not kept for the next start");
        }
        self.genres_handed.notify_one();
    }

    /// Until the words store hands genres other than the library's (FINDINGS-SF). A hand-over while none waits is not lost.
    pub async fn genres_handed(&self) {
        self.genres_handed.notified().await
    }

    /// A print of the words store's genres as last handed; none before its first build.
    pub fn store_genres_print(&self) -> String {
        self.store_genres.lock().unwrap_or_else(|p| p.into_inner()).as_ref().map_or_else(String::new, StoreGenres::print)
    }

    /// What each catalogue folder's library is, in the libraries' order: what a copy is judged by, so it is set before
    /// the first build (`main`) and again at each check. A change builds the whole library.
    pub fn set_kinds(&self, kinds: Vec<(i64, Kind)>) {
        *self.kinds.lock().unwrap_or_else(|p| p.into_inner()) = kinds;
    }

    pub fn kinds(&self) -> Vec<(i64, Kind)> {
        self.kinds.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// What a folder's library is, and its place in the libraries' order. With no word from the app (a test without one;
    /// `main` sets them before anything is served): the first folder is the Music folder, the others wait in Incoming.
    pub fn kind_of(&self, folder: FolderKey) -> (Kind, usize) {
        kind_in(&self.kinds.lock().unwrap_or_else(|p| p.into_inner()), folder)
    }

    /// A summary of the original years, part of what the library was built from.
    fn originals_print(&self) -> String {
        let o = self.originals.lock().unwrap_or_else(|p| p.into_inner());
        let g = self.extra_genres.lock().unwrap_or_else(|p| p.into_inner());
        // The release types too (0.9.6): without them here, types that came after a build never built the library
        // again (seen on the sim, 2026-10-26: 21 kept, none shown).
        let t = self.release_types.lock().unwrap_or_else(|p| p.into_inner());
        // The albums found missing tracks too (0.13): they are typed as their whole release.
        use md5::Digest;
        let mut i: Vec<String> = self.incomplete.lock().unwrap_or_else(|p| p.into_inner()).iter().map(|(a, w)| format!("{a} {w:?}")).collect();
        i.sort_unstable();
        // And the tracks a work names (decision 0110): none, nothing added, so a library without them reads as before.
        let titles = {
            let w = self.work_titles.lock().unwrap_or_else(|p| p.into_inner());
            let mut v: Vec<String> = w.iter().map(|(s, t)| format!("{s}\u{1f}{t}")).collect();
            v.sort_unstable();
            if v.is_empty() { String::new() } else { format!(" titles {:x}", md5::Md5::digest(v.join("\n").as_bytes())) }
        };
        // And the facts set by hand (0.13).
        let set: BTreeMap<String, Overrides> =
            self.overrides.lock().unwrap_or_else(|p| p.into_inner()).iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        format!(
            "{}/{} genres {}/{} types {}/{} incomplete {:x} set {:x}{}",
            o.len(),
            o.values().fold(0u64, |a, v| a.wrapping_add(u64::from(*v))),
            g.len(),
            g.values().map(Vec::len).sum::<usize>(),
            t.len(),
            t.values().map(|v| usize::from(v.0.is_some()) + v.1.len()).sum::<usize>(),
            md5::Md5::digest(i.join("\n").as_bytes()),
            md5::Md5::digest(serde_json::to_string(&set).unwrap_or_default().as_bytes()),
            titles
        ) + &format!(" words {}", self.store_genres_print())
    }

    /// A summary of the added dates, part of what the library was built from.
    fn added_print(&self) -> String {
        let added = self.added.lock().unwrap_or_else(|p| p.into_inner());
        format!("{}/{}", added.len(), added.values().fold(0i64, |a, v| a.wrapping_add(*v)))
    }

    /// The library's bare writer, for the tests alone (SE1: every write of the store's goes through `write_blocking`; `reader()`
    /// says what can't compile outside it).
    #[cfg(any(test, feature = "test-utils"))]
    #[track_caller]
    pub fn writer_for_tests(&self) -> cratarr_core::db::Writing<'_> {
        self.store.writer_for_tests()
    }

    /// One of its kept readers (SCENARIOS-ST1.2), for a long read beside the writer.
    ///
    /// The library's bare writer isn't reachable outside the store (SE1, SCENARIOS-S3: the writer the store's own, its writes
    /// `write_blocking(|tx| …)`; RED until then):
    ///
    /// ```compile_fail
    /// fn bare(l: &cratarr_store::serve::library::Library) {
    ///     let _w = l.db();
    /// }
    /// ```
    ///
    /// Its twin compiles today and after (the path is right): a reader.
    ///
    /// ```no_run
    /// fn read(l: &cratarr_store::serve::library::Library) {
    ///     let _r = l.reader();
    /// }
    /// ```
    #[track_caller]
    pub fn reader(&self) -> Result<cratarr_core::db::Reading<'_>> {
        self.store.reader_blocking("library")
    }

    /// A reader for a read that answers a plain value (S4.5: `roots`), none if it cannot open, said in the log: such reads answer
    /// none on any failure, as they did on the writer.
    #[track_caller]
    fn plain_reader(&self) -> Option<cratarr_core::db::Reading<'_>> {
        self.reader().inspect_err(|e| tracing::warn!(target: "store", "the library's reader: {e:#}")).ok()
    }

    /// Builds the library again from these files, unless it was built from them already. Returns whether it was
    /// built. Blocking.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn refresh(&self, folders: &[FolderRows], rules: &FolderRules) -> Result<bool> {
        // The print of the files as given: a test's rows have no records until `build` gives them theirs.
        let print = fingerprint(folders);
        if self.built_from().as_deref() == Some(print.as_str()) {
            return Ok(false);
        }
        self.build(folders, rules)?;
        self.set_built_from(&print)
    }

    /// Builds the library again from the catalogue when its files changed (a cheap check first), reading through a
    /// connection of its own so the catalogue is not held up meanwhile (a full read takes seconds). Returns whether it
    /// was built. Blocking. The server does it in its two steps (`change`, then `build_from`), to tell new analyses from
    /// changed songs; this is the timing test's.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn refresh_from(&self, cat: &crate::catalogue::Catalogue, rules: &FolderRules) -> Result<bool> {
        let (change, print) = self.change(cat, rules)?;
        if change == Change::None {
            return Ok(false);
        }
        self.build_from(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()), cat, rules, &print)?;
        Ok(true)
    }

    /// What changed since the library was built (a cheap check: the catalogue's counts and sums), and the print to
    /// build it with. Blocking.
    pub fn change(&self, cat: &crate::catalogue::Catalogue, rules: &FolderRules) -> Result<(Change, String)> {
        let served = crate::catalogue::served_fingerprint(&*cat.reader()?)?;
        // The analyses' part is the fingerprint's tail (`… analysis <count>/<sum of when>`).
        let (files, analyses) = served.split_once(" analysis ").unwrap_or((served.as_str(), ""));
        // The folders by their paths, not how many: a library renamed changes no file, and what was built lists it by the path it had.
        let songs = format!(
            "catalogue {} {:?} {} kinds {:?} rules {:x} files {}",
            cat.generation(),
            cat.folders(),
            format!("{} originals {}", self.added_print(), self.originals_print()),
            self.kinds(),
            {
                use md5::Digest;
                md5::Md5::digest(serde_json::to_string(rules)?.as_bytes())
            },
            files
        );
        Ok(change_between(self.built_from().as_deref(), &songs, analyses))
    }

    /// Brings the library up to the catalogue, `print` (from `change`) noted as what it was built from (0.9.8): only the
    /// albums of the files that changed are built again (`update_rows`), unless what it is built from besides its files
    /// changed (`context`: the rules, the folders, a new catalogue), or that fails; then the whole of it. Whether it was
    /// built whole, and how many folders were built again. A job's or a hand edit's (H2: `by`), never a request's own. Blocking.
    ///
    /// ```compile_fail
    /// fn a_request(lib: &cratarr_store::serve::library::Library, cat: &cratarr_store::catalogue::Catalogue) {
    ///     let _ = lib.build_from(cat, &Default::default(), "");
    /// }
    /// ```
    pub fn build_from(&self, _by: cratarr_core::run::job::Builder, cat: &crate::catalogue::Catalogue, rules: &FolderRules, print: &str) -> Result<(bool, usize)> {
        let _one = self.building.lock().unwrap_or_else(|p| p.into_inner());
        // SCENARIOS-JA's backings, read once for the build: every reader of a file's ARTISTS below takes them with the rules.
        let rules = &rules.clone().with_backed(cat.join_backing().context("reading what backs a joined artist")?);
        // S4.14: what changed of the files, read first, so a change made from here on is marked past `upto` and built next time.
        let marks = cat.changed_files().context("reading what changed of the files")?;
        let roots_now: Vec<(FolderKey, String)> = cat.folders().iter().map(|(folder, root)| (folder, root.display().to_string())).collect();
        let context_now = context(&cat.generation(), &roots_now, &self.kinds(), rules)?;
        // The build's own writes to the catalogue, each as it moved the print: noted with the print asked, never another's.
        let mut own: Vec<crate::catalogue::OwnWrite> = Vec::new();
        // S4.14: a build from the marks that fails is marks not trusted, every row compared below as `update_rows` failing builds
        // whole: a failure that would come again at every build (albums reaching further than it follows) never stops the library.
        let declined = match self.build_marked(cat, rules, &marks, &context_now, &roots_now, &mut own) {
            Ok(Ok(dirs)) => {
                *self.declined.lock().unwrap_or_else(|p| p.into_inner()) = None;
                self.set_built_from(&with_own_writes(print, &own))?;
                self.marks_built(cat, marks.upto)?;
                self.marked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return Ok((false, dirs));
            }
            Ok(Err(why)) => why,
            Err(e) => marks_failed(&e),
        };
        *self.declined.lock().unwrap_or_else(|p| p.into_inner()) = Some(declined);
        tracing::info!(target: "library", marked = marks.files.len(), why = declined, "built by comparing every row, not from the marks");
        // A reader for each read, never kept across the build: it gives the catalogue's records and names (its writer) in
        // between, and a store with no readers of its own (in memory) reads on that writer.
        let read = || {
            cat.folders()
                .iter()
                .map(|(folder, root)| {
                    let rows = crate::catalogue::served_rows(&*cat.reader()?, folder)?;
                    Ok(FolderRows { folder, root: root.display().to_string(), rows })
                })
                .collect::<Result<Vec<_>>>()
        };
        cat.reading_albums();
        // The marks this build clears: those its rows were read after.
        let mut upto = marks.upto;
        let mut folders = read()?;
        // New tracks get their records first, and strays their albums': what the library lists is what a record is.
        let mut copies = album_copies(&folders, rules);
        let kinds = self.kinds();
        copies.iter_mut().for_each(|a| a.rank = keeping(kind_in(&kinds, a.folder).0));
        let given = if cat.records_unsettled() || copies.iter().any(|a| a.split) {
            // A row with no record is not served, so a build going on without them would take those albums off the lists,
            // and note itself as up to date. The library stays as it is until the next pass can give them.
            let (given, moved) = cat.assign_records_own(&copies).context("giving the albums their records")?;
            own.push(moved);
            given
        } else {
            // Every record settled: what the files name and credit is still kept, so a retag shows (R4).
            own.push(cat.keep_files_names_own(&copies).context("keeping what the albums' files name")?);
            0
        };
        let tracks: Vec<i64> = copies.iter().flat_map(|a| a.tracks.iter().map(|t| t.0)).collect();
        drop(copies);
        // A row says its record, and `row_src` prints it: built from rows read before, a track given one now would
        // build without it, and build again at the next pass.
        if given > 0 {
            // The records given mark their files (`tracks.record`); read again after them, those marks are built too, or the
            // next build would find every file it gave a record marked and compare every row again (S4.14).
            upto = cat.changed_upto().context("reading how far the marks go")?;
            // The first read let go before the second: side by side they are two of every row.
            folders.clear();
            folders = read()?;
        }
        // As for records: a new name has its id before anything written names it.
        self.credit(cat, folders.iter().flat_map(|f| f.rows.iter().map(move |r| (f.folder, r))), rules)?;
        self.confirm_hits(cat, &tracks);
        let covers = crate::catalogue::cover_prints(&*cat.reader()?)?;
        let roots: Vec<(FolderKey, String)> = folders.iter().map(|f| (f.folder, f.root.clone())).collect();
        let context = context(&cat.generation(), &roots, &self.kinds(), rules)?;
        // NAMES.25: the records this build serves under other artist ids are owed to the change log, so a synced device learns of
        // each once (no reset). Only records served before: a library built afresh owes nothing.
        let served_before = self.served_artists_by_record()?;
        let (whole, dirs) = if self.built_context().as_deref() != Some(context.as_str()) {
            self.build_with(&folders, rules, &covers)?;
            (true, 0)
        } else {
            match self.update_rows(&folders, rules, &covers) {
                Ok(n) => (false, n),
                Err(e) => {
                    tracing::warn!(target: "library", reason = %format!("{e:#}"), "the changed albums could not be built alone: built whole");
                    self.build_with(&folders, rules, &covers)?;
                    (true, 0)
                }
            }
        };
        self.set_built_context(&context)?;
        self.set_built_from(&with_own_writes(print, &own))?;
        self.owe_moved(cat, &served_before)?;
        self.marks_built(cat, upto)?;
        Ok((whole, dirs))
    }

    /// The search hits the rule confirms or lets go of (SCENARIOS-RV AC1-AC11): every one at the first build since it opened (0.19.9's
    /// first start judges what was kept before), then the records of this build's copies (AC3's Keep, AC9's retag). A failure is
    /// logged and tried again at the next build; the build goes on.
    fn confirm_hits(&self, cat: &crate::catalogue::Catalogue, tracks: &[i64]) {
        use std::sync::atomic::Ordering;
        let every = !self.hits_judged.swap(true, Ordering::SeqCst);
        let over = if every { crate::catalogue::holding::ConfirmOver::Every } else { crate::catalogue::holding::ConfirmOver::Tracks(tracks) };
        if let Err(e) = cat.confirm_paired(over, &self.kinds()) {
            if every {
                self.hits_judged.store(false, Ordering::SeqCst);
            }
            tracing::warn!(target: "library", reason = %format!("{e:#}"), "the search hits could not be judged");
        }
    }

    /// NAMES.25: the records now served under other artist ids than `before`'s, owed to the change log.
    fn owe_moved(&self, cat: &crate::catalogue::Catalogue, before: &BTreeMap<i64, BTreeSet<String>>) -> Result<()> {
        let changed: Vec<i64> =
            self.served_artists_by_record()?.into_iter().filter(|(record, now)| before.get(record).is_some_and(|was| was != now)).map(|(record, _)| record).collect();
        if !changed.is_empty() {
            cat.owe_records(&changed).context("owing the records served under other artist ids")?;
        }
        Ok(())
    }

    /// S4.14: the library built from the catalogue's marks up to `upto` (noted, so the next build may trust them), and those
    /// marks cleared: a file marked since keeps its later mark.
    fn marks_built(&self, cat: &crate::catalogue::Catalogue, upto: i64) -> Result<()> {
        self.store.owned::<cratarr_library::Mark>().write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![BUILT_MARKS, upto.to_string()])?))?;
        cat.clear_changed(upto).context("clearing what changed of the files, built")
    }

    /// Whether the library was built from the catalogue's marks before (S4.14): built before they began (the first build after
    /// the upgrade, a library built afresh) it was not, and what changed in between is found by comparing every row.
    fn built_from_marks(&self) -> bool {
        self.plain_reader().and_then(|db| db.query_row("SELECT 1 FROM meta WHERE key = ?1", [BUILT_MARKS], |_| Ok(())).optional().ok().flatten()).is_some()
    }

    /// S4.14: the library built again where the catalogue's marks say its files changed, reading those folders' rows alone, not
    /// the library's every row; why not where the marks cannot be trusted, and `build_from` goes on as before (built whole, or what
    /// changed found by comparing every row): the context changed, the library not built from the marks before, a record
    /// unsettled or a stray to split (`assign_records` reads every copy), or a third of the folders or more marked. Followed
    /// first to their albums' whole reach (a record over CD1 and CD2 read whole before its copies are judged); the albums whose
    /// facts, covers or credited artists changed added as `update_rows` adds them. Blocking, `build_from`'s lock held.
    fn build_marked(
        &self,
        cat: &crate::catalogue::Catalogue,
        rules: &FolderRules,
        marks: &cratarr_catalogue::changed_files::Changed,
        context: &str,
        roots: &[(FolderKey, String)],
        own: &mut Vec<crate::catalogue::OwnWrite>,
    ) -> Result<std::result::Result<usize, &'static str>> {
        if !self.built_from_marks() {
            return Ok(Err("not built from the marks before"));
        }
        if self.built_context().as_deref() != Some(context) {
            return Ok(Err("what it is built from besides its files changed"));
        }
        if cat.records_unsettled_held() {
            return Ok(Err("a record its files hold is unsettled"));
        }
        let root_of: HashMap<FolderKey, &str> = roots.iter().map(|(folder, root)| (*folder, root.as_str())).collect();
        let mut dirs: BTreeSet<(FolderKey, String)> =
            marks.files.iter().filter(|(folder, _)| root_of.contains_key(&FolderKey::of_row(*folder))).map(|(folder, rel)| (FolderKey::of_row(*folder), cratarr_catalogue::dir_of(rel).to_string())).collect();
        let built_dirs: i64 = self.reader()?.query_row("SELECT count(*) FROM (SELECT DISTINCT folder, dir FROM copy_files)", [], |r| r.get(0))?;
        if (dirs.len() as i64).saturating_mul(3) > built_dirs {
            return Ok(Err("a third of the folders or more marked"));
        }
        // Their albums' whole reach, each folder's rows read once.
        let mut rows: BTreeMap<(FolderKey, String), Vec<ServedRow>> = BTreeMap::new();
        for _ in 0..8 {
            for (folder, dir) in dirs.iter().filter(|d| !rows.contains_key(*d)).cloned().collect::<Vec<_>>() {
                let read = cat.served_rows_in(folder, &dir)?;
                rows.insert((folder, dir), read);
            }
            let refs: Vec<(FolderKey, &ServedRow)> = rows.iter().flat_map(|((folder, _), rs)| rs.iter().map(move |r| (*folder, r))).collect();
            let mut albums: BTreeSet<String> = album_ids(&refs, rules);
            albums.extend(self.built_albums_in(&dirs)?);
            let tracks: BTreeSet<String> = refs.iter().filter_map(|(_, r)| r.track).map(cratarr_rules::ids::song).collect();
            let reach: BTreeSet<(FolderKey, String)> = self.dirs_of(&albums, &tracks)?.into_iter().filter(|(folder, _)| root_of.contains_key(folder)).collect();
            if reach.is_subset(&dirs) {
                break;
            }
            dirs.extend(reach);
        }
        // As `build_from` judges them, these copies alone: a stray to split is the whole build's (`assign_records`).
        let folders: Vec<FolderRows> = roots
            .iter()
            .map(|(folder, root)| FolderRows {
                folder: *folder,
                root: root.clone(),
                rows: rows.iter().filter(|((f, _), _)| f == folder).flat_map(|(_, rs)| rs.iter().cloned()).collect(),
            })
            .filter(|f| !f.rows.is_empty())
            .collect();
        let mut copies = album_copies(&folders, rules);
        if copies.iter().any(|a| a.split) {
            return Ok(Err("a stray to split"));
        }
        let kinds = self.kinds();
        copies.iter_mut().for_each(|a| a.rank = keeping(kind_in(&kinds, a.folder).0));
        own.push(cat.keep_files_names_own(&copies).context("keeping what the albums' files name")?);
        let tracks: Vec<i64> = copies.iter().flat_map(|a| a.tracks.iter().map(|t| t.0)).collect();
        drop(copies);
        self.credit(cat, folders.iter().flat_map(|f| f.rows.iter().map(move |r| (f.folder, r))), rules)?;
        self.confirm_hits(cat, &tracks);
        drop(folders);
        let covers = crate::catalogue::cover_prints(&*cat.reader()?)?;
        let served_before = self.served_artists_by_record()?;
        dirs.extend(self.dirs_whose_facts_changed(&covers)?);
        if dirs.is_empty() {
            return Ok(Ok(0));
        }
        let built = self.rebuild_dirs(
            dirs,
            &mut |folder, dir| match rows.get(&(folder, dir.to_string())) {
                Some(read) => Ok(read.clone()),
                // A folder not among the marks' (its album's facts, cover or reach): credited as read, as `update_files` does,
                // since a restart keeps no artist's id (NAMES.25).
                None => {
                    let read = cat.served_rows_in(folder, dir)?;
                    self.credit(cat, read.iter().map(|r| (folder, r)), rules)?;
                    Ok(read)
                }
            },
            &root_of,
            rules,
            &covers,
        )?;
        self.owe_moved(cat, &served_before)?;
        Ok(Ok(built))
    }

    /// The folders of the albums whose kept facts or cover files changed, or that credit an artist gone, moved to another
    /// MusicBrainz id or with other aliases (`update_rows`' own reasons besides their rows), from the library's own tables. Blocking.
    fn dirs_whose_facts_changed(&self, covers: &Covers) -> Result<BTreeSet<(FolderKey, String)>> {
        let facts = self.facts();
        let mut albums: BTreeSet<String> = BTreeSet::new();
        for a in self.built_albums()? {
            if album_src(&a.id, a.release.as_deref(), a.folder, &a.dir, &facts, covers) != a.src {
                albums.insert(a.id.clone());
            }
        }
        if !facts.credits.names.is_empty() {
            albums.extend(self.albums_crediting_gone(&facts.credits.names)?);
        }
        albums.extend(self.albums_crediting_moved_ids(&facts.credits.first_mbid)?);
        albums.extend(self.albums_crediting_aliased(&facts.credits.aliases)?);
        if albums.is_empty() {
            return Ok(BTreeSet::new());
        }
        self.dirs_of(&albums, &BTreeSet::new())
    }

    /// Each served record's artist ids, its album artists' and its songs' together (NAMES.25's change).
    fn served_artists_by_record(&self) -> Result<BTreeMap<i64, BTreeSet<String>>> {
        let db = self.reader()?;
        let mut st = db.prepare(
            "SELECT al.record, x.artist_id FROM (SELECT album_id, artist_id FROM album_artists
               UNION SELECT s.album_id, sa.artist_id FROM song_artists sa JOIN songs s ON s.id = sa.song_id) x
             JOIN albums al ON al.id = x.album_id WHERE al.record IS NOT NULL",
        )?;
        let mut out: BTreeMap<i64, BTreeSet<String>> = BTreeMap::new();
        for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let (record, artist) = row?;
            out.entry(record).or_default().insert(artist);
        }
        Ok(out)
    }

    /// The parts of `print` (from `change`) that moved since the library was built, by name (`print_parts_differ`): read before a build
    /// notes it. Blocking.
    pub fn print_differs(&self, print: &str) -> Vec<&'static str> {
        print_parts_differ(self.built_from().as_deref(), print)
    }

    fn built_from(&self) -> Option<String> {
        self.plain_reader().and_then(|db| db.query_row("SELECT value FROM meta WHERE key = ?1", [BUILT_FROM], |r| r.get(0)).optional().ok().flatten())
    }

    /// Whether the library has been built whole at its layout (W2): what it was built from is noted as a build ends, and one of
    /// another layout (its tables dropped at open) or a new one (library.sqlite deleted, a repair) has none until its first build
    /// ends. Kept across restarts. One that cannot be read is not. Blocking.
    pub fn built(&self) -> bool {
        self.built_from().is_some()
    }

    /// The `sizes` binary's S4.19 measurement (the gate's catch-up built 20-57 folders at a time): the first `most` album folders'
    /// files marked as built from something else, so a build comparing every row finds them changed; which (folder, dir) they were.
    /// One transaction. Measurement only.
    pub fn mark_first_folders_changed(&self, most: usize) -> Result<Vec<(FolderKey, String)>> {
        let most = i64::try_from(most)?;
        self.store.owned::<cratarr_library::Mark>().write_blocking(|tx| {
            let picked = tx
                .prepare("SELECT DISTINCT folder, dir FROM copy_files ORDER BY folder, dir LIMIT ?1")?
                .query_map([most], |r| Ok((FolderKey::of_row(r.get(0)?), r.get(1)?)))?
                .collect::<rusqlite::Result<Vec<(FolderKey, String)>>>()?;
            tx.execute(
                "UPDATE copy_files SET src = '' WHERE (folder, dir) IN (SELECT DISTINCT folder, dir FROM copy_files ORDER BY folder, dir LIMIT ?1)",
                [most],
            )?;
            Ok(picked)
        })
    }

    /// Of its builds since it opened, how many were made from the catalogue's marks (S4.14).
    pub fn marked_builds(&self) -> u64 {
        self.marked.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Why its last build did not trust the catalogue's marks (S4.14), if it did not.
    pub fn declined_marks(&self) -> Option<&'static str> {
        *self.declined.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Built again from the catalogue where it changed, as from what it was last built from (the sizing harness's partial build,
    /// S4.19: a few folders marked as built from something else, then this). Blocking.
    pub fn build_again(&self, by: cratarr_core::run::job::Builder, cat: &crate::catalogue::Catalogue, rules: &FolderRules) -> Result<(bool, usize)> {
        let print = self.built_from().unwrap_or_default();
        self.build_from(by, cat, rules, &print)
    }

    fn set_built_from(&self, print: &str) -> Result<bool> {
        self.store.owned::<cratarr_library::Mark>().write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![BUILT_FROM, print])?))?;
        Ok(true)
    }

    /// The kept facts albums are built with besides their files, as they are now.
    fn facts(&self) -> Facts {
        Facts {
            added: self.added.lock().unwrap_or_else(|p| p.into_inner()).clone(),
            originals: self.originals.lock().unwrap_or_else(|p| p.into_inner()).clone(),
            extra_genres: self.extra_genres.lock().unwrap_or_else(|p| p.into_inner()).clone(),
            store_genres: self.store_genres.lock().unwrap_or_else(|p| p.into_inner()).clone(),
            release_types: self.release_types.lock().unwrap_or_else(|p| p.into_inner()).clone(),
            incomplete: self.incomplete.lock().unwrap_or_else(|p| p.into_inner()).clone(),
            overrides: self.overrides.lock().unwrap_or_else(|p| p.into_inner()).clone(),
            artists: self.artists.lock().unwrap_or_else(|p| p.into_inner()).clone(),
            credits: self.credits.lock().unwrap_or_else(|p| p.into_inner()).clone(),
            kinds: self.kinds(),
            work_titles: self.work_titles.lock().unwrap_or_else(|p| p.into_inner()).clone(),
        }
    }

    #[cfg(any(test, feature = "test-utils"))]
    fn build(&self, folders: &[FolderRows], rules: &FolderRules) -> Result<()> {
        self.credit_in_tests(folders, rules);
        self.build_with(&with_records(folders, rules), rules, &Covers::new())
    }

    /// Stands in for `build_from` giving these rows' names their ids, in tests that write with no catalogue.
    #[cfg(any(test, feature = "test-utils"))]
    fn credit_in_tests(&self, folders: &[FolderRows], rules: &FolderRules) {
        for name in credited_artists(folders.iter().flat_map(|f| f.rows.iter().map(move |r| (f.folder, r))), rules, &crate::catalogue::Credits::default()) {
            self.artists.lock().unwrap_or_else(|p| p.into_inner()).entry(cratarr_domain::identity::artist_key(&name)).or_insert(artist_number_in_tests(&name));
        }
    }

    /// Builds the whole library from these files; `covers`, each folder's cover files (`catalogue::cover_prints`).
    fn build_with(&self, folders: &[FolderRows], rules: &FolderRules, covers: &Covers) -> Result<()> {
        let facts = self.facts();
        let roots: HashMap<FolderKey, &str> = folders.iter().map(|f| (f.folder, f.root.as_str())).collect();
        let rows: Vec<(FolderKey, &ServedRow)> = folders.iter().flat_map(|f| f.rows.iter().map(move |r| (f.folder, r))).collect();
        // Its memory and time step by step (S4.10, measured before it is cut up: the sizing harness), said at its end.
        let (mut steps, began) = (cratarr_core::memwatch::Steps::begin(), std::time::Instant::now());
        let mut said = Vec::new();
        let mut at = |steps: &mut cratarr_core::memwatch::Steps, step: &str| {
            steps.at(step);
            said.push(format!("{step} {} ms", began.elapsed().as_millis()));
        };
        // SE1 by type: the whole build in one write_blocking.
        self.store.owned::<cratarr_library::Mark>().write_blocking(|tx| {
            tx.execute_batch(
                "DELETE FROM songs; DELETE FROM song_artists; DELETE FROM albums; DELETE FROM album_artists; DELETE FROM album_extras; DELETE FROM artists;
                 DELETE FROM genres; DELETE FROM songs_fts; DELETE FROM albums_fts; DELETE FROM artists_fts; DELETE FROM artist_aliases;
                 DELETE FROM songs_tri_fts; DELETE FROM albums_tri_fts; DELETE FROM artists_tri_fts;
                 DELETE FROM copies; DELETE FROM copy_files;",
            )?;
            at(&mut steps, "deleted");
            write_albums(tx, &rows, &roots, rules, &facts, covers)?;
            at(&mut steps, "albums written");
            artists_again(tx, None, &facts.credits.names, &facts.credits.aliases, &facts.credits.first_mbid)?;
            at(&mut steps, "artists");
            albums_credited_again(tx)?;
            at(&mut steps, "credited");
            genres_again(tx)?;
            at(&mut steps, "genres");
            tx.execute_batch("UPDATE songs SET cover = (SELECT a.cover FROM albums a WHERE a.id = songs.album_id);")?;
            at(&mut steps, "covers");
            // Where each catalogue folder is, so the library can be read before the catalogue is open (decision 0032).
            let roots: Vec<(FolderKey, &str)> = folders.iter().map(|f| (f.folder, f.root.as_str())).collect();
            tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('roots', ?1)", [serde_json::to_string(&roots)?])?;
            Ok(())
        })?;
        at(&mut steps, "committed");
        self.built_one();
        self.store.owned::<cratarr_library::Mark>().write_blocking(|tx| Ok(tx.execute_batch("ANALYZE;")?))?;
        at(&mut steps, "analyzed");
        drop(at);
        tracing::info!(target: "library", times = %said.join(", "), memory = %steps.line(), "library built whole, step by step");
        Ok(())
    }

    /// Builds again only the albums of the files that changed since they were built (0.9.8, the owner: a fix, a cover,
    /// a Renumber showed only after a whole build, half a minute on the NAS): each file keeps the print of the row it
    /// was built from, each album its kept facts' and cover files'; the folders where any differs, or a file came or
    /// went, are built again, with every folder their albums reach. The number of folders built again. Blocking.
    fn update_rows(&self, folders: &[FolderRows], rules: &FolderRules, covers: &Covers) -> Result<usize> {
        let facts = self.facts();
        let now: HashMap<(FolderKey, &str), &ServedRow> =
            folders.iter().flat_map(|f| f.rows.iter().filter(|r| r.track.is_some() && r.record.is_some()).map(move |r| ((f.folder, r.rel.as_str()), r))).collect();
        let built = self.built_files()?;
        let mut dirs: BTreeSet<(FolderKey, String)> = BTreeSet::new();
        for ((folder, rel), r) in &now {
            let work_title = facts.work_titles.get(&cratarr_rules::ids::song(r.track.unwrap_or_default())).map(String::as_str);
            if built.get(&(*folder, rel.to_string())).is_none_or(|b| b.src != row_src(r, work_title)) {
                dirs.insert((*folder, cratarr_catalogue::dir_of(rel).to_string()));
            }
        }
        for ((folder, rel), b) in &built {
            if !now.contains_key(&(*folder, rel.as_str())) {
                dirs.insert((*folder, b.dir.clone()));
            }
        }
        // Albums whose kept facts or cover files changed. Only the copy that plays shows in `albums`, so only it is compared:
        // a cover changed in another copy changes nothing built.
        for a in self.built_albums()? {
            if album_src(&a.id, a.release.as_deref(), a.folder, &a.dir, &facts, covers) != a.src {
                dirs.extend(built.values().filter(|b| b.album == a.id).map(|b| (b.folder, b.dir.clone())));
            }
        }
        // Albums a song or the album credits to an artist no longer here (joined into another: MATCH.8, MATCH.3's ghosts; or
        // forgotten): built again, so nothing stays credited to it (3a-3). Only with the catalogue's artists to say who is here.
        if !facts.credits.names.is_empty() {
            let gone = self.albums_crediting_gone(&facts.credits.names)?;
            dirs.extend(built.values().filter(|b| gone.contains(&b.album)).map(|b| (b.folder, b.dir.clone())));
        }
        // Albums crediting an artist whose own MusicBrainz id was given or changed by no build (a lookup or a hand: an open by
        // Beyond's id, a list's read; 3a-4, 3a-3's open edge): built again, so the served artist holds it at once.
        let moved = self.albums_crediting_moved_ids(&facts.credits.first_mbid)?;
        dirs.extend(built.values().filter(|b| moved.contains(&b.album)).map(|b| (b.folder, b.dir.clone())));
        // Albums crediting an artist whose aliases changed by no build (REL.7: a source's read gave or took one): built again, so
        // search finds the artist by them at once.
        let aliased = self.albums_crediting_aliased(&facts.credits.aliases)?;
        dirs.extend(built.values().filter(|b| aliased.contains(&b.album)).map(|b| (b.folder, b.dir.clone())));
        if dirs.is_empty() {
            return Ok(0);
        }
        // Each folder's rows by where they lie, as references (S4.13): only the folders `rebuild_dirs` follows are cloned, a few
        // dozen of thousands, not every row again beside `folders` (the gate: ~90 MB a copy, a partial build held two).
        let by_dir: HashMap<(FolderKey, &str), Vec<&ServedRow>> = folders.iter().fold(HashMap::new(), |mut m, f| {
            for r in &f.rows {
                m.entry((f.folder, cratarr_catalogue::dir_of(&r.rel))).or_insert_with(Vec::new).push(r);
            }
            m
        });
        let roots: HashMap<FolderKey, &str> = folders.iter().map(|f| (f.folder, f.root.as_str())).collect();
        self.rebuild_dirs(dirs, &mut |folder, dir| Ok(by_dir.get(&(folder, dir)).map(|rows| rows.iter().map(|r| (*r).clone()).collect()).unwrap_or_default()), &roots, rules, covers)
    }

    /// The albums whose songs or album artists credit an artist served with another MusicBrainz id than its own first-held one
    /// (`first`, the catalogue's). Blocking.
    fn albums_crediting_moved_ids(&self, first: &HashMap<i64, String>) -> Result<BTreeSet<String>> {
        let db = self.reader()?;
        let mut moved: BTreeSet<String> = BTreeSet::new();
        {
            let mut st = db.prepare("SELECT id, mbid FROM artists")?;
            for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)))? {
                let (id, mbid) = row?;
                if let Some(own) = ids::artist_number(&id).and_then(|a| first.get(&a))
                    && mbid.as_deref() != Some(own.as_str())
                {
                    moved.insert(id);
                }
            }
        }
        if moved.is_empty() {
            return Ok(BTreeSet::new());
        }
        let mut st = db.prepare("SELECT s.album_id, sa.artist_id FROM song_artists sa JOIN songs s ON s.id = sa.song_id UNION SELECT album_id, artist_id FROM album_artists")?;
        let mut out = BTreeSet::new();
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (album, artist) = row?;
            if moved.contains(&artist) {
                out.insert(album);
            }
        }
        Ok(out)
    }

    /// The albums whose songs or album artists credit a served artist whose aliases (`aliases`, the catalogue's) are not those its
    /// search row was written with (`artist_aliases`). Blocking.
    fn albums_crediting_aliased(&self, aliases: &HashMap<i64, Vec<String>>) -> Result<BTreeSet<String>> {
        let db = self.reader()?;
        let written: HashMap<String, String> = db.prepare("SELECT artist, aliases FROM artist_aliases")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut changed: BTreeSet<String> = BTreeSet::new();
        for id in db.prepare("SELECT id FROM artists")?.query_map([], |r| r.get::<_, String>(0))? {
            let id = id?;
            let now = ids::artist_number(&id).and_then(|a| aliases.get(&a)).map(|a| a.join("\u{1f}"));
            if now.as_ref() != written.get(&id) {
                changed.insert(id);
            }
        }
        if changed.is_empty() {
            return Ok(BTreeSet::new());
        }
        let mut st = db.prepare("SELECT s.album_id, sa.artist_id FROM song_artists sa JOIN songs s ON s.id = sa.song_id UNION SELECT album_id, artist_id FROM album_artists")?;
        let mut out = BTreeSet::new();
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (album, artist) = row?;
            if changed.contains(&artist) {
                out.insert(album);
            }
        }
        Ok(out)
    }

    /// The albums whose songs or album artists are credited to an artist by an id `live` (the catalogue's live artists) does not
    /// hold, no artist's (`ar-0`) aside. Blocking.
    fn albums_crediting_gone(&self, live: &HashMap<i64, String>) -> Result<BTreeSet<String>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT s.album_id, sa.artist_id FROM song_artists sa JOIN songs s ON s.id = sa.song_id UNION SELECT album_id, artist_id FROM album_artists")?;
        let mut out = BTreeSet::new();
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (album, artist) = row?;
            if ids::artist_number(&artist).is_some_and(|a| a != 0 && !live.contains_key(&a)) {
                out.insert(album);
            }
        }
        Ok(out)
    }

    /// Builds again the albums of the folders `dirs` holds (of library folders), and of every folder those albums and their
    /// tracks reach, from their files now (`rows_of`). An album goes whole, as which copy plays can change with any of them.
    /// A track's other files are followed too, whichever album they lie in: a track has one row in `songs`, so a record left
    /// out would keep that row and the write would break `songs.id`, and what is built must be what a whole build gives.
    /// The number of folders built again. Blocking.
    fn rebuild_dirs(
        &self,
        mut dirs: BTreeSet<(FolderKey, String)>,
        rows_of: &mut dyn FnMut(FolderKey, &str) -> Result<Vec<ServedRow>>,
        roots: &HashMap<FolderKey, &str>,
        rules: &FolderRules,
        covers: &Covers,
    ) -> Result<usize> {
        // The folders' rows, and every folder their albums (as built, and as they would be now) reach.
        let mut rows: Vec<(FolderKey, ServedRow)> = Vec::new();
        let mut read: BTreeSet<(FolderKey, String)> = BTreeSet::new();
        for _ in 0..8 {
            for (folder, dir) in dirs.difference(&read).cloned().collect::<Vec<_>>() {
                rows.extend(rows_of(folder, &dir)?.into_iter().map(|r| (folder, r)));
                read.insert((folder, dir));
            }
            let refs: Vec<(FolderKey, &ServedRow)> = rows.iter().map(|(f, r)| (*f, r)).collect();
            let mut albums: BTreeSet<String> = album_ids(&refs, rules);
            albums.extend(self.built_albums_in(&dirs)?);
            let tracks: BTreeSet<String> = rows.iter().filter_map(|(_, r)| r.track).map(cratarr_rules::ids::song).collect();
            let reach = self.dirs_of(&albums, &tracks)?;
            if reach.is_subset(&dirs) {
                break;
            }
            dirs.extend(reach);
        }
        if !dirs.is_subset(&read) {
            anyhow::bail!("the albums reach further than they were followed");
        }
        // Here, not before the rows: `update_files` gives their new names ids as it reads them.
        let facts = self.facts();
        let refs: Vec<(FolderKey, &ServedRow)> = rows.iter().map(|(f, r)| (*f, r)).collect();
        // SE1 by type: what was built of them gone and built again, in one write_blocking; marked built once it commits.
        self.store.owned::<cratarr_library::Mark>().write_blocking(|tx| {
            // What was built of them: their albums, and the artists they credit, go. An album goes whole, as the folders followed
            // above are every one it reaches, and is found by its files, as a file need not be a song.
            let mut touched: BTreeSet<String> = BTreeSet::new();
            let mut gone_albums: BTreeSet<String> = BTreeSet::new();
            {
                let mut in_dir = tx.prepare("SELECT DISTINCT album FROM copy_files WHERE folder = ?1 AND dir = ?2")?;
                for (folder, dir) in &dirs {
                    for album in in_dir.query_map(params![folder.number(), dir], |r| r.get::<_, String>(0))? {
                        gone_albums.insert(album?);
                    }
                }
                let mut songs = tx.prepare("SELECT n, id FROM songs WHERE album_id = ?1")?;
                let mut credits = tx.prepare("SELECT artist_id FROM song_artists WHERE song_id = ?1")?;
                let mut del_fts = tx.prepare("DELETE FROM songs_fts WHERE rowid = ?1")?;
                let mut del_tri = tx.prepare("DELETE FROM songs_tri_fts WHERE rowid = ?1")?;
                let mut del_credits = tx.prepare("DELETE FROM song_artists WHERE song_id = ?1")?;
                let mut del_song = tx.prepare("DELETE FROM songs WHERE n = ?1")?;
                let mut album_n = tx.prepare("SELECT n FROM albums WHERE id = ?1")?;
                let mut album_credits = tx.prepare("SELECT artist_id FROM album_artists WHERE album_id = ?1")?;
                let mut del_album_fts = tx.prepare("DELETE FROM albums_fts WHERE rowid = ?1")?;
                let mut del_album_tri = tx.prepare("DELETE FROM albums_tri_fts WHERE rowid = ?1")?;
                let mut del_album_credits = tx.prepare("DELETE FROM album_artists WHERE album_id = ?1")?;
                let mut del_album_extras = tx.prepare("DELETE FROM album_extras WHERE album_id = ?1")?;
                let mut del_album = tx.prepare("DELETE FROM albums WHERE id = ?1")?;
                let mut del_copies = tx.prepare("DELETE FROM copies WHERE album = ?1")?;
                let mut del_files = tx.prepare("DELETE FROM copy_files WHERE album = ?1")?;
                for album in &gone_albums {
                    let found: Vec<(i64, String)> = songs.query_map([album], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
                    for (n, id) in found {
                        for a in credits.query_map([&id], |r| r.get::<_, String>(0))? {
                            touched.insert(a?);
                        }
                        del_fts.execute([n])?;
                        del_tri.execute([n])?;
                        del_credits.execute([&id])?;
                        del_song.execute([n])?;
                    }
                    for a in album_credits.query_map([album], |r| r.get::<_, String>(0))? {
                        touched.insert(a?);
                    }
                    if let Some(n) = album_n.query_row([album], |r| r.get::<_, i64>(0)).optional()? {
                        del_album_fts.execute([n])?;
                        del_album_tri.execute([n])?;
                    }
                    del_album_credits.execute([album])?;
                    del_album_extras.execute([album])?;
                    del_album.execute([album])?;
                    del_copies.execute([album])?;
                    del_files.execute([album])?;
                }
            }
            let (written, credited) = write_albums(tx, &refs, roots, rules, &facts, covers)?;
            touched.extend(credited);
            // A name changed in the catalogue (a source's answer, the hand's: NAMES.6, NAMES.14) touches its artist though no album did.
            {
                let mut st = tx.prepare("SELECT id, name FROM artists")?;
                for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
                    let (aid, name) = row?;
                    if ids::artist_number(&aid).and_then(|a| facts.credits.names.get(&a)).is_some_and(|n| *n != name) {
                        touched.insert(aid);
                    }
                }
            }
            artists_again(tx, Some(&touched), &facts.credits.names, &facts.credits.aliases, &facts.credits.first_mbid)?;
            albums_credited_again(tx)?;
            genres_again(tx)?;
            {
                let mut cover = tx.prepare("UPDATE songs SET cover = (SELECT a.cover FROM albums a WHERE a.id = songs.album_id) WHERE album_id = ?1")?;
                for album in &written {
                    cover.execute([album])?;
                }
            }
            Ok(())
        })?;
        self.built_one();
        Ok(dirs.len())
    }

    /// Each file as built: (folder, rel) → its folder, album and the print of its row.
    fn built_files(&self) -> Result<HashMap<(FolderKey, String), BuiltFile>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT folder, rel, dir, album, src FROM copy_files")?;
        let rows = st.query_map([], |r| Ok(((FolderKey::of_row(r.get(0)?), r.get(1)?), BuiltFile { folder: FolderKey::of_row(r.get(0)?), dir: r.get(2)?, album: r.get(3)?, src: r.get(4)? })))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Each album as built, one row a record: what its print was made from, and the copy that plays by the rule that chose it.
    fn built_albums(&self) -> Result<Vec<BuiltAlbum>> {
        let kinds = self.kinds();
        let db = self.reader()?;
        let mut copies: HashMap<String, Vec<Copy>> = HashMap::new();
        let mut st = db.prepare("SELECT album, folder, dir, format, min_kbps, bits, rate, short, added FROM copies")?;
        let rows = st.query_map([], |r| {
            let folder = FolderKey::of_row(r.get(1)?);
            let (kind, order) = kind_in(&kinds, folder);
            Ok((r.get::<_, String>(0)?, Copy { folder, dir: r.get(2)?, kind, order, format: r.get(3)?, min_kbps: r.get(4)?, bits: r.get(5)?, rate: r.get(6)?, short: r.get(7)?, added: r.get(8)? }))
        })?;
        for row in rows {
            let (album, copy) = row?;
            copies.entry(album).or_default().push(copy);
        }
        let mut st = db.prepare("SELECT id, mbid, src FROM albums")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, String>(2)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (id, release, src) = row?;
            if let Some(c) = copies.get(&id).and_then(|c| copy_for(c, None, &[])) {
                out.push(BuiltAlbum { folder: c.folder, dir: c.dir.clone(), id, release, src });
            }
        }
        Ok(out)
    }

    /// The albums with files in these folders, as built.
    fn built_albums_in(&self, dirs: &BTreeSet<(FolderKey, String)>) -> Result<BTreeSet<String>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT DISTINCT album FROM copy_files WHERE folder = ?1 AND dir = ?2")?;
        let mut out = BTreeSet::new();
        for (folder, dir) in dirs {
            for a in st.query_map(params![folder.number(), dir], |r| r.get::<_, String>(0))? {
                out.insert(a?);
            }
        }
        Ok(out)
    }

    /// The folders the files of these albums are in, as built, with those of every file of these `tracks` and of the
    /// albums' tracks: a file gone from one album still has its track in another.
    fn dirs_of(&self, albums: &BTreeSet<String>, tracks: &BTreeSet<String>) -> Result<BTreeSet<(FolderKey, String)>> {
        let db = self.reader()?;
        let mut by_album = db.prepare_cached(
            "SELECT DISTINCT folder, dir FROM copy_files WHERE album = ?1 OR song IN (SELECT song FROM copy_files WHERE album = ?1)",
        )?;
        let mut by_track = db.prepare_cached("SELECT DISTINCT folder, dir FROM copy_files WHERE song = ?1")?;
        let mut out = BTreeSet::new();
        for a in albums {
            for d in by_album.query_map([a], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
                out.insert(d.map(|(f, d)| (FolderKey::of_row(f), d))?);
            }
        }
        for t in tracks {
            for d in by_track.query_map([t], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
                out.insert(d.map(|(f, d)| (FolderKey::of_row(f), d))?);
            }
        }
        Ok(out)
    }

    /// What the library was built from besides its files (the catalogue's generation, its folders, the rules): when it
    /// changes, the whole library is built again.
    fn built_context(&self) -> Option<String> {
        self.plain_reader().and_then(|db| db.query_row("SELECT value FROM meta WHERE key = 'built_context'", [], |r| r.get(0)).optional().ok().flatten())
    }

    fn set_built_context(&self, context: &str) -> Result<()> {
        self.store.owned::<cratarr_library::Mark>().write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('built_context', ?1)", [context])?))?;
        Ok(())
    }

    /// Builds again just the albums of files Cratarr wrote itself (0.9.8: a fix, a cover, a Renumber, a tempo, a track
    /// added): read from the catalogue for their folders alone, so they show at once. Nothing where the library is not
    /// built from the catalogue as it is now in all else (its next check builds it). The number of folders built
    /// again. A job's or a hand edit's (H2: `by`). Blocking.
    pub fn update_files(&self, _by: cratarr_core::run::job::Builder, cat: &crate::catalogue::Catalogue, rules: &FolderRules, paths: &[std::path::PathBuf]) -> Result<usize> {
        let _one = self.building.lock().unwrap_or_else(|p| p.into_inner());
        let roots_now: Vec<(FolderKey, String)> = cat.folders().iter().map(|(i, p)| (i, p.display().to_string())).collect();
        if self.built_context().as_deref() != Some(context(&cat.generation(), &roots_now, &self.kinds(), rules)?.as_str()) {
            return Ok(0);
        }
        let mut dirs = BTreeSet::new();
        for path in paths {
            if let Some((folder, root)) = roots_now.iter().find(|(_, root)| path.starts_with(root))
                && let Ok(rel) = path.strip_prefix(root)
            {
                let rel = rel.components().filter_map(|c| c.as_os_str().to_str()).collect::<Vec<_>>().join("/");
                dirs.insert((*folder, cratarr_catalogue::dir_of(&rel).to_string()));
            }
        }
        if dirs.is_empty() {
            return Ok(0);
        }
        // A track added here takes its album's record, so it shows as one with the rest. By vote alone: these are a few
        // folders, and a whole record's birth is `build_from`'s, which sees every album.
        let here = dirs.iter().map(|(folder, dir)| Ok(FolderRows { folder: *folder, root: String::new(), rows: cat.served_rows_in(*folder, dir)? })).collect::<Result<Vec<_>>>()?;
        if here.iter().flat_map(|f| &f.rows).any(|r| r.track.is_some() && r.record.is_none())
            && let Err(e) = cat.join_records(&album_copies(&here, rules))
        {
            tracing::warn!(target: "library", reason = %format!("{e:#}"), "records could not be joined");
        }
        let covers = cat.cover_prints()?;
        let roots: HashMap<FolderKey, &str> = roots_now.iter().map(|(f, r)| (*f, r.as_str())).collect();
        // No `build_from` came first: a retag can bring a name no build has met, and after a restart no id is kept yet.
        let mut rows_of = |folder: FolderKey, dir: &str| -> Result<Vec<ServedRow>> {
            let rows = cat.served_rows_in(folder, dir)?;
            self.credit(cat, rows.iter().map(|r| (folder, r)), rules)?;
            Ok(rows)
        };
        self.rebuild_dirs(dirs, &mut rows_of, &roots, rules, &covers)
    }

    /// Where each catalogue folder was at the last build: (folder, path).
    /// The songs of one folder by their file: their id, album, length and when they came (the crates' cards). When a
    /// song came is its album's when that is earlier: an album's date can be imported from a media server.
    pub fn songs_by_rel(&self, folder: FolderKey) -> Result<HashMap<String, RelSong>> {
        let db = self.reader()?;
        let mut st = db.prepare(
            "SELECT c.rel, c.song, c.album, c.duration_ms, MIN(COALESCE(s.created, a.created), COALESCE(a.created, s.created)), s.genres
             FROM copy_files c JOIN songs s ON s.id = c.song LEFT JOIN albums a ON a.id = c.album WHERE c.folder = ?1",
        )?;
        let rows = st.query_map(rusqlite::params![folder.number()], |r| {
            let genres: Option<String> = r.get(5)?;
            Ok((
                r.get::<_, String>(0)?,
                RelSong {
                    song: r.get(1)?,
                    album: r.get(2)?,
                    duration_ms: r.get(3)?,
                    created: r.get(4)?,
                    genres: genres.map(|g| g.split('\u{1f}').filter(|x| !x.is_empty()).map(str::to_string).collect()).unwrap_or_default(),
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn roots(&self) -> Vec<(FolderKey, String)> {
        // On a reader (S4.5); one that cannot open says so and answers none, as a failed ask here always has.
        let v: Option<String> = self.plain_reader().and_then(|db| db.query_row("SELECT value FROM meta WHERE key = 'roots'", [], |r| r.get(0)).optional().ok().flatten());
        v.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
    }

    /// Counts, for the log and tests: (songs, albums, artists).
    /// Every copy's album, catalogue folder and when the album came (`created`), and every file's song, album, catalogue
    /// folder and place in it: Insights' overview and its period.
    #[allow(clippy::type_complexity)]
    pub fn album_arrivals(&self) -> Result<(Vec<(String, i64, Option<i64>)>, Vec<(String, String, i64, String)>)> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT c.album, c.folder, a.created FROM copies c JOIN albums a ON a.id = c.album")?;
        let albums = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut st = db.prepare("SELECT song, album, folder, rel FROM copy_files")?;
        let songs = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok((albums, songs))
    }

    /// Every artist with an album, the most albums first, with their MusicBrainz id where known: the artist store's
    /// builder works through them in this order.
    pub fn artist_names(&self) -> Result<Vec<(String, Option<String>)>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT name, mbid FROM artists WHERE album_count > 0 ORDER BY album_count DESC, order_name")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// The artists with an album of their own, the most albums first: each one's id (`ar-<n>`) and name (the artist store's
    /// builder reads them in turn by id: PIC).
    pub fn artist_ids(&self) -> Result<Vec<(String, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT id, name FROM artists WHERE album_count > 0 ORDER BY album_count DESC, order_name")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Each of these songs' catalogue folder and place in it (its file), those the library has.
    pub fn song_places(&self, ids: &[String]) -> Result<std::collections::HashMap<String, (i64, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT folder, rel FROM songs WHERE id = ?1")?;
        let mut out = std::collections::HashMap::new();
        for id in ids {
            if let Some(p) = st.query_row([id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).optional()? {
                out.insert(id.clone(), p);
            }
        }
        Ok(out)
    }

    /// An artist's name by their id (a Subsonic app's star or rating, logged by name: decision 0087).
    pub fn artist_name(&self, id: &str) -> Result<Option<String>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT name FROM artists WHERE id = ?1 LIMIT 1")?;
        Ok(st.query_row([id], |r| r.get(0)).optional()?)
    }

    /// The names of library ids (0.13, decision 0088: what a crate's conditions name), by id: an artist's (`ar-`) name,
    /// an album's (`al-`) or a track's (`tr-`) title. Ids it does not have, or of no such kind, are left out.
    pub fn names_of(&self, wanted: &[String]) -> Result<HashMap<String, String>> {
        let db = self.reader()?;
        let mut artist = db.prepare_cached("SELECT name FROM artists WHERE id = ?1 LIMIT 1")?;
        let mut album = db.prepare_cached("SELECT name FROM albums WHERE id = ?1 LIMIT 1")?;
        let mut song = db.prepare_cached("SELECT title FROM songs WHERE id = ?1 LIMIT 1")?;
        let mut out = HashMap::new();
        for id in wanted {
            let st = if id.starts_with(cratarr_rules::ids::ARTIST) {
                &mut artist
            } else if id.starts_with(cratarr_rules::ids::ALBUM) {
                &mut album
            } else if id.starts_with(cratarr_rules::ids::SONG) {
                &mut song
            } else {
                continue;
            };
            if let Some(name) = st.query_row([id], |r| r.get::<_, String>(0)).optional()? {
                out.insert(id.clone(), name);
            }
        }
        Ok(out)
    }

    /// An artist by name, as the library writes it (any case): their id and MusicBrainz id.
    pub fn artist_by_name(&self, name: &str) -> Result<Option<(String, Option<String>)>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT id, mbid FROM artists WHERE name = ?1 COLLATE NOCASE ORDER BY album_count DESC LIMIT 1")?;
        Ok(st.query_row([name], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }

    /// Every album artist's albums: (artist id, name, MusicBrainz id, album id, its copies' catalogue folders, its
    /// tracks). Home's Artists to explore.
    #[allow(clippy::type_complexity)]
    pub fn artist_albums(&self) -> Result<Vec<(String, String, Option<String>, String, Vec<i64>, i64)>> {
        let db = self.reader()?;
        let mut st = db.prepare(
            "SELECT ar.id, ar.name, ar.mbid, al.id, (SELECT group_concat(c.folder) FROM copies c WHERE c.album = al.id), al.song_count FROM album_artists aa
             JOIN albums al ON al.id = aa.album_id JOIN artists ar ON ar.id = aa.artist_id",
        )?;
        let rows = st
            .query_map([], |r| {
                let folders = r.get::<_, Option<String>>(4)?.unwrap_or_default().split(',').filter_map(|f| f.parse().ok()).collect();
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, folders, r.get(5)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Every album lacking something the library requires (the owner, 2026-10-24): its cover, year, genre, album
    /// artist, a track number, a source (`sourced`: the albums whose record holds a reference, `Catalogue::sourced_records`;
    /// issue #3), or its files' MusicBrainz release (its match offered, no word).
    pub fn lacking(&self, sourced: &std::collections::HashSet<String>) -> Result<Vec<Lacks>> {
        self.lacks_where("", None, sourced)
    }

    /// One album's lacks (0.9.8: a fix applied looks at its own album, not the whole library); none where it lacks
    /// nothing, or is not there.
    pub fn lacks_of(&self, album: &str, sourced: &std::collections::HashSet<String>) -> Result<Option<Lacks>> {
        Ok(self.lacks_where(" WHERE al.id = ?1", Some(album), sourced)?.pop())
    }

    fn lacks_where(&self, filter: &str, album: Option<&str>, sourced: &std::collections::HashSet<String>) -> Result<Vec<Lacks>> {
        let db = self.reader()?;
        let mut st = db.prepare(&format!(
            "SELECT al.id, al.name, al.artist,
                    al.cover IS NULL,
                    al.year IS NULL OR al.year = 0,
                    al.genres = '',
                    EXISTS (SELECT 1 FROM songs s WHERE s.album_id = al.id AND (s.album_artist IS NULL OR s.album_artist = '')),
                    EXISTS (SELECT 1 FROM songs s WHERE s.album_id = al.id AND (s.track_no IS NULL OR s.track_no = 0)),
                    al.mbid IS NULL OR al.mbid = ''
             FROM albums al{filter}"
        ))?;
        let params: Vec<&str> = album.into_iter().collect();
        let rows = st
            .query_map(rusqlite::params_from_iter(params), |r| {
                let id: String = r.get(0)?;
                Ok(Lacks {
                    source: !sourced.contains(&id),
                    id,
                    name: r.get(1)?,
                    artist: r.get(2)?,
                    cover: r.get(3)?,
                    year: r.get(4)?,
                    genre: r.get(5)?,
                    album_artist: r.get(6)?,
                    track_no: r.get(7)?,
                    musicbrainz: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.into_iter().filter(Lacks::any).collect())
    }

    /// Every artist a track credits (on compilations and as guests too): Discover's "New to you" is for none of them.
    pub fn track_artist_names(&self) -> Result<Vec<String>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT DISTINCT name FROM song_artists")?;
        let names = st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(names)
    }

    /// The albums without a cover: Home leaves them out (the owner, 2026-10-24).
    pub fn coverless(&self) -> Result<std::collections::HashSet<String>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT id FROM albums WHERE cover IS NULL")?;
        let ids = st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(ids)
    }

    /// Each of these songs' catalogue folders, one for each of its files (those the library has).
    pub fn song_folders(&self, ids: &[String]) -> Result<std::collections::HashMap<String, Vec<i64>>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT folder FROM copy_files WHERE song = ?1")?;
        let mut out = std::collections::HashMap::new();
        for id in ids {
            let folders = st.query_map([id], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            if !folders.is_empty() {
                out.insert(id.clone(), folders);
            }
        }
        Ok(out)
    }

    pub fn counts(&self) -> Result<(u64, u64, u64)> {
        let db = self.reader()?;
        let n = |t: &str| -> Result<u64> { Ok(db.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get::<_, i64>(0))? as u64) };
        Ok((n("songs")?, n("albums")?, n("artists")?))
    }
}

/// Each folder's cover files, as a print (`catalogue::cover_prints`): by (library folder, folder in it).
pub type Covers = HashMap<(FolderKey, String), crate::catalogue::CoverDir>;

/// The kept facts albums are built with besides their files (`Library::set_added` and the rest).
struct Facts {
    added: HashMap<String, i64>,
    originals: HashMap<String, u32>,
    extra_genres: HashMap<String, Vec<String>>,
    /// The words store's genres; none before its first build, when the files', the hand's and Discogs' stand in.
    store_genres: Option<StoreGenres>,
    release_types: HashMap<String, Kept>,
    incomplete: HashMap<String, Whole>,
    overrides: HashMap<String, Overrides>,
    artists: HashMap<String, i64>,
    credits: crate::catalogue::Credits,
    kinds: Vec<(i64, Kind)>,
    /// The tracks a work names, song → title (decision 0110).
    work_titles: HashMap<String, String>,
}

impl Facts {
    /// An artist's id as served. `credit` gave every name one, so one without is a fault there: a build that went on
    /// would serve someone under no id.
    fn artist(&self, name: &str) -> Result<String> {
        self.artists.get(&cratarr_domain::identity::artist_key(name)).map(|id| ids::artist(*id)).with_context(|| format!("{name} has no id"))
    }

    /// MusicBrainz ids a file gives for a field, lower case, in order: what it pairs its names with.
    fn ids_of(row: &ServedRow, field: &str) -> Vec<String> {
        row.all(field).flat_map(|v| v.split([';', '/', ','])).map(|v| v.trim().to_lowercase()).filter(|v| !v.is_empty()).collect()
    }

    /// The artist one of an album's artist names stands for, by id (NAMES.25, NAMES.10: namesakes apart, spellings together): the
    /// record's credited artist of that name's key (a credit by a source's id or the hand's: "Glass Mirage"); else the holder of the
    /// MusicBrainz id its file pairs that name with (one id spelled two ways: Caribou and Manitoba); none else.
    fn by_album_artist(&self, s: &Song, name: &str) -> Option<i64> {
        by_album_artist_in(&self.credits, s, name)
    }

    /// An album artist's served id (NAMES.25): its record's credit or its file's id, else the artist of its name (C55's first).
    fn album_artist(&self, s: &Song, name: &str) -> Result<String> {
        match self.by_album_artist(s, name) {
            Some(id) => Ok(ids::artist(id)),
            None => self.artist(name),
        }
    }

    /// A track's credited artist's served id (F54, CRED.24; MATCH.4's track rule, T-DC3-17, NAMES.25): the holder of the MusicBrainz id
    /// its file pairs it with (one for one, R6); else, where it is one of its file's album artists, that artist as the album's is
    /// (`by_album_artist`); else the artist whose name it is, among namesakes C55's first. Never by a name where its file pairs the name
    /// with an id.
    fn credited_artist(&self, s: &Song, e: &cratarr_domain::credits::Entry) -> Result<String> {
        match credited_by_id(&self.credits, s, e) {
            Some(id) => Ok(ids::artist(id)),
            None => self.artist(&e.name),
        }
    }

    /// A track's credited entry's artists, each with the name its row keeps (MATCH.11, MATCH.12): where its record's credit is the
    /// hand's, every hand main standing for the entry's spelling, by its one name (a split's "Commodo & Alfa Mist" is Commodo and
    /// Alfa Mist); else its one artist (`credited_artist`), as the entry names it.
    fn credited_artists(&self, s: &Song, e: &cratarr_domain::credits::Entry) -> Result<Vec<(String, String)>> {
        let by_hand = by_hand_in(&self.credits, s, &e.name);
        if !by_hand.is_empty() {
            return Ok(by_hand.into_iter().map(|a| (ids::artist(a), self.credits.names.get(&a).cloned().unwrap_or_else(|| e.name.clone()))).collect());
        }
        Ok(vec![(self.credited_artist(s, e)?, e.name.clone())])
    }
}

/// The artists a record's hand credit gives a name of its files (MATCH.11, MATCH.12): every hand main standing for its spelling.
fn by_hand_in(credits: &crate::catalogue::Credits, s: &Song, name: &str) -> Vec<i64> {
    let key = cratarr_domain::identity::artist_key(name);
    credits.hand.get(&s.record).map(|h| h.iter().filter(|(k, _)| *k == key).map(|(_, a)| *a).collect()).unwrap_or_default()
}

/// A file as built: its folder there, its album and its row's print.
struct BuiltFile {
    folder: FolderKey,
    dir: String,
    album: String,
    src: String,
}

/// A record as built: what its print was made from (`album_src`), and that print.
struct BuiltAlbum {
    id: String,
    release: Option<String>,
    /// The copy that plays.
    folder: FolderKey,
    dir: String,
    src: String,
}

/// What a folder's library is, and its place in the libraries' order. With no word from the app (a test without one;
/// `main` sets them before anything is served): the first folder is the Music folder, the others wait in Incoming.
pub fn kind_in(kinds: &[(i64, Kind)], folder: FolderKey) -> (Kind, usize) {
    match kinds.iter().position(|(f, _)| *f == folder.number()) {
        Some(i) => (kinds[i].1, i),
        None if folder == FolderKey::of_row(0) && kinds.is_empty() => (Kind::Main, 0),
        None => (Kind::Incoming, kinds.len() + folder.number().max(0) as usize),
    }
}

/// A record's Discogs types.
fn discogs_types<'a>(facts: &'a Facts, album: &str) -> Option<&'a Kept> {
    facts.release_types.get(&format!("dc:{album}"))
}

/// The print of the row a song is built from: everything in it (its tags, its file, its analysis); another print, a
/// song to build again.
fn row_src(r: &ServedRow, work_title: Option<&str>) -> String {
    use md5::Digest;
    // A track a work names (decision 0110) is built again when that name changes, as when its row does.
    match work_title {
        None => format!("{:x}", md5::Md5::digest(format!("{r:?}").as_bytes())),
        Some(t) => format!("{:x}", md5::Md5::digest(format!("{r:?}\u{1f}{t}").as_bytes())),
    }
}

/// The print of a folder's cover file as the catalogue's walk kept it (`catalogue::CoverDir`): the best-named one
/// (`covers::candidate_rank`, as `art::cover_file` picks on disk), its print as `art::print_of` makes it. None where it has none.
fn kept_cover_print(covers: &Covers, folder: FolderKey, root: &str, dir: &str) -> KeptCover {
    let Some(kept) = covers.get(&(folder, dir.to_string())) else { return KeptCover::None };
    let Some((_, (name, size, at))) = kept.files.iter().filter(|f| f.1 > 0).filter_map(|f| cratarr_media::covers::candidate_rank(&f.0).map(|rank| (rank, f))).min_by_key(|(rank, _)| *rank) else {
        return KeptCover::None;
    };
    if *at < KEPT_IN_NANOS {
        return KeptCover::Ask;
    }
    KeptCover::Print(cratarr_media::serve::art::print_from(&Path::new(root).join(dir).join(name), *size, u128::try_from(*at).unwrap_or(0)))
}

/// What the catalogue's walk kept of a folder's cover file (`kept_cover_print`).
enum KeptCover {
    /// Its print, made from what was kept.
    Print(String),
    /// No cover file beside the album.
    None,
    /// Kept before 0.18 (its time in seconds): the disk is asked, as before, until the walk keeps it anew.
    Ask,
}

/// A cover's kept time at or past this is nanoseconds (0.18's walk); below it, seconds (before): 10^12 s lies some 30,000 years
/// ahead, 10^12 ns in 1970.
const KEPT_IN_NANOS: i64 = 1_000_000_000_000;

/// The print of what an album is built from besides its songs' rows: its kept facts (added date, original year,
/// Discogs' genres, release types, missing tracks, what is set by hand), each by the record, and the cover files of the
/// folder of the copy that plays.
fn album_src(album: &str, release: Option<&str>, folder: FolderKey, dir: &str, facts: &Facts, covers: &Covers) -> String {
    use md5::Digest;
    let said = format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        facts.added.get(album),
        release.and_then(|m| facts.originals.get(m)),
        facts.extra_genres.get(album),
        release.and_then(|m| facts.release_types.get(&format!("mb:{m}"))),
        discogs_types(facts, album),
        covers.get(&(folder, dir.to_string())).map(|c| &c.stamp),
        facts.incomplete.get(album),
        facts.overrides.get(album),
        ids::record_number(album).and_then(|r| facts.credits.records.get(&r)),
        ids::record_number(album).and_then(|r| facts.credits.titles.get(&r)),
        ids::record_number(album).and_then(|r| facts.credits.pictures.get(&r)),
        // DC3a: the record's credit as it prints: its phrases and what it prints beside its artists.
        ids::record_number(album).and_then(|r| facts.credits.phrases.get(&r)),
        ids::record_number(album).and_then(|r| facts.credits.extras.get(&r)),
        // FINDINGS-SF: its genres and its songs' in the words store.
        facts.store_genres.as_ref().and_then(|g| g.albums.get(album)),
    );
    format!("{:x}", md5::Md5::digest(said.as_bytes()))
}

/// What the library is built from besides its files: the catalogue's generation, its folders and their kinds, the rules.
fn context(generation: &str, roots: &[(FolderKey, String)], kinds: &[(i64, Kind)], rules: &FolderRules) -> Result<String> {
    use md5::Digest;
    Ok(format!("{LAYOUT} {generation} {} {} {:x}", serde_json::to_string(roots)?, serde_json::to_string(kinds)?, md5::Md5::digest(serde_json::to_string(rules)?.as_bytes())))
}

/// The files these rows make, each folder one album (`one_album_per_folder`): the library's own grouping, records or not.
fn grouped<'a>(rows: &[(FolderKey, &'a ServedRow)], rules: &FolderRules) -> Vec<Song<'a>> {
    let mut songs: Vec<Song> = rows.iter().filter(|(_, r)| r.track.is_some()).map(|(folder, r)| song(r, *folder, rules)).collect();
    one_album_per_folder(&mut songs);
    songs
}

/// The record a group's rows say it is: the catalogue's own vote, so a list serves an album as what `assign_records` gave it.
/// Where that has no answer the group has yet to be settled, or holds nothing but other albums' tracks: the record most of
/// them hold, the lowest on a tie. A row with no record has no say here.
fn group_vote<'a>(rows: impl Iterator<Item = &'a ServedRow>) -> Option<i64> {
    let said: Vec<Say> = rows.map(|r| Say { record: r.record, free: !r.shared, back: false }).collect();
    vote_of(&said, &|_| 0).or_else(|| {
        let mut held: BTreeMap<i64, usize> = BTreeMap::new();
        said.iter().filter_map(|s| s.record).for_each(|record| *held.entry(record).or_default() += 1);
        held.into_iter().max_by_key(|(record, n)| (*n, std::cmp::Reverse(*record))).map(|(record, _)| record)
    })
}

/// The songs these rows serve, each with its record (`group_vote`). A row with no record yet is not served, and it still had
/// its say in the grouping, as `album_copies` must find the same albums.
fn songs_of<'a>(rows: &[(FolderKey, &'a ServedRow)], rules: &FolderRules) -> Vec<Song<'a>> {
    let mut songs = grouped(rows, rules);
    let mut groups: HashMap<&AlbumGroup, Vec<&ServedRow>> = HashMap::new();
    for s in &songs {
        groups.entry(&s.group).or_default().push(s.row);
    }
    let records: HashMap<AlbumGroup, i64> = groups.into_iter().filter_map(|(group, rows)| Some((group.clone(), group_vote(rows.into_iter())?))).collect();
    songs.retain_mut(|s| {
        let held = s.row.record.is_some();
        if let Some(record) = records.get(&s.group).filter(|_| held) {
            s.record = *record;
            s.album_id = ids::record(*record);
        }
        held
    });
    songs
}

/// A copy of a record as a write gathers it: the files of one folder that share a `dir`, as `copy_for` reads them.
struct Gathered<'s, 'r> {
    copy: Copy,
    /// By path.
    songs: Vec<&'s Song<'r>>,
    size: i64,
}

/// Each record's copies among these songs: a group's files are one copy, at the folder they share. So an album over CD1
/// and CD2 is one, and two groups of one record at one place are one too, as a copy's key says.
fn gather<'s, 'r>(songs: &'s [Song<'r>], kinds: &[(i64, Kind)]) -> BTreeMap<String, Vec<Gathered<'s, 'r>>> {
    let mut groups: BTreeMap<(&str, &str), Vec<&'s Song<'r>>> = BTreeMap::new();
    for s in songs {
        groups.entry((s.album_id.as_str(), s.group.as_str())).or_default().push(s);
    }
    let mut records: BTreeMap<String, BTreeMap<(FolderKey, String), Vec<&'s Song<'r>>>> = BTreeMap::new();
    for ((album, _), list) in groups {
        let dirs: Vec<&str> = list.iter().map(|s| s.row.rel.rsplit_once('/').map_or("", |(d, _)| d)).collect();
        records.entry(album.to_string()).or_default().entry((list[0].folder, common_dir(&dirs))).or_default().extend(list);
    }
    records
        .into_iter()
        .map(|(album, copies)| {
            let mut gathered: Vec<Gathered> = copies.into_iter().map(|((folder, dir), mut songs)| {
                songs.sort_by(|a, b| a.row.rel.cmp(&b.row.rel));
                // One format for the whole copy, else none (mixed).
                let formats: BTreeSet<&str> = songs.iter().filter_map(|s| s.row.format.as_deref()).collect();
                let format = (formats.len() == 1).then(|| formats.iter().next().map(|f| f.to_string())).flatten();
                let (kind, order) = kind_in(kinds, folder);
                // A copy is as good as its worst file. `None` sorts first, so one file the reader has not reached leaves the
                // copy unread, and an unread copy ranks last until it gets there.
                let copy = Copy {
                    folder,
                    dir,
                    kind,
                    order,
                    format,
                    min_kbps: songs.iter().filter_map(|s| s.row.kbps).min().map(i64::from),
                    bits: songs.iter().map(|s| s.row.bits).min().flatten().map(i64::from),
                    rate: songs.iter().map(|s| s.row.rate).min().flatten().map(i64::from),
                    short: false,
                    added: songs.iter().filter_map(|s| s.row.came).min(),
                };
                let size = songs.iter().map(|s| s.row.size).sum::<u64>() as i64;
                Gathered { copy, songs, size }
            }).collect();
            // What a record lists is every copy's.
            let tracks = |c: &Gathered| c.songs.iter().filter_map(|s| s.row.track).collect::<BTreeSet<i64>>();
            let all = gathered.iter().flat_map(tracks).collect::<BTreeSet<i64>>().len();
            gathered.iter_mut().for_each(|c| c.copy.short = tracks(c).len() < all);
            (album, gathered)
        })
        .collect()
}

/// The indexes of these copies in the order they play for most people: the row copy first, then what would play were it
/// gone. Copies given, one always does (`copy_for`, with nothing off).
fn row_order(copies: &[Gathered]) -> Vec<usize> {
    let plain: Vec<Copy> = copies.iter().map(|c| c.copy.clone()).collect();
    in_order(&plain, None).iter().filter_map(|c| plain.iter().position(|p| p == c)).collect()
}

/// Which of a track's files a build writes into `songs`: the lowest wins. The one in the record the track holds, whichever
/// album a file of it was moved into; then the first of its record's copies in `row_order` (`place`) that holds it, so the row
/// copy's where it has one, and a copy lacking the file leaves the record's list as it was; then by place, so a whole build
/// and a build of some folders write the same one.
fn written_first<'a>(s: &'a Song, place: usize) -> (bool, i64, usize, i64, &'a str) {
    (s.row.record != Some(s.record), s.record, place, s.folder.number(), s.row.rel.as_str())
}

/// Every name these rows credit, as a song reads them. One song at a time: at a real library's size a list of them is not
/// worth holding for this. A song's album artists are never settled to a name no song of that folder credits, so this holds
/// what `one_album_per_folder` leaves too.
fn credited_artists<'r>(rows: impl Iterator<Item = (FolderKey, &'r ServedRow)>, rules: &FolderRules, credits: &crate::catalogue::Credits) -> BTreeSet<String> {
    rows.filter(|(_, r)| r.track.is_some())
        .flat_map(|(folder, r)| {
            let s = song(r, folder, rules);
            let mut unsettled: Vec<String> = s.credited.iter().filter(|e| credited_by_id(credits, &s, e).is_none()).map(|e| e.name.clone()).collect();
            unsettled.extend(s.album_artists.iter().filter(|a| by_album_artist_in(credits, &s, a).is_none()).cloned());
            unsettled
        })
        .collect()
}

/// A track's credited entry settled by an id (NAMES.25, MATCH.4): its MusicBrainz id's holder; else, where its own file names it as
/// album artist too (T-DC3-17), the album artist it is (`by_album_artist_in`); none: its name's artist.
fn credited_by_id(credits: &crate::catalogue::Credits, s: &Song, e: &cratarr_domain::credits::Entry) -> Option<i64> {
    // The hand's credit first (F2.9-hand: hand > files).
    if let Some(&id) = by_hand_in(credits, s, &e.name).first() {
        return Some(id);
    }
    if let Some(id) = e.person.as_ref().filter(|p| p.source == "musicbrainz").and_then(|p| credits.musicbrainz.get(&p.id.trim().to_lowercase())) {
        return Some(*id);
    }
    // T-DC3-17: a name pairs only with what its own file says of it as album artist; a record's credit worked out from its other
    // files' tracks (NAMES.20's rows 3 and 4) names no one for this one by a name.
    let key = cratarr_domain::identity::artist_key(&e.name);
    let own = s.album_artists.iter().any(|a| cratarr_domain::identity::artist_key(a) == key);
    by_album_artist_in(credits, s, &e.name).filter(|_| own)
}

/// The artist one of an album's artist names stands for, by id (NAMES.25, NAMES.10: namesakes apart, spellings together): the
/// record's credited artist of that name's key (a credit by a source's id or the hand's: "Glass Mirage"); else the holder of the
/// MusicBrainz id its file pairs that name with (one id spelled two ways: Caribou and Manitoba); none else.
fn by_album_artist_in(credits: &crate::catalogue::Credits, s: &Song, name: &str) -> Option<i64> {
    if let Some(&id) = by_hand_in(credits, s, name).first() {
        return Some(id);
    }
    let key = cratarr_domain::identity::artist_key(name);
    if let Some((id, _)) = credits.records.get(&s.record).and_then(|c| c.iter().find(|(_, k)| *k == key)) {
        return Some(*id);
    }
    let mbids = Facts::ids_of(s.row, "musicbrainz_albumartistid");
    let at = s.album_artists.iter().position(|n| cratarr_domain::identity::artist_key(n) == key)?;
    (mbids.len() == s.album_artists.len()).then(|| mbids.get(at).and_then(|m| credits.musicbrainz.get(m)).copied()).flatten()
}

/// Stands in for the catalogue's artists in tests with no catalogue, as `with_records` does for records: a stable number from
/// the name.
#[cfg(any(test, feature = "test-utils"))]
pub fn artist_number_in_tests(name: &str) -> i64 {
    use md5::Digest;
    let hash = md5::Md5::digest(cratarr_domain::identity::artist_key(name).as_bytes());
    (u64::from_le_bytes(hash[..8].try_into().unwrap_or_default()) >> 2) as i64
}

/// An album's labels as its first file that names any names them (Vorbis LABEL, MP4's, ID3v2 TPUB read as "label"), several
/// in one value split as the crates split them, the catalogue number going with the first. Each through the one tag rule: a site's
/// stamp names no label (WM.5 (d)).
fn labels_of_album(list: &[&Song]) -> Vec<(String, String)> {
    use cratarr_rules::hygiene::{Field, value};
    let labels = |s: &Song| -> Vec<String> { s.row.all("label").filter_map(|v| value(Field::Label, v)).flat_map(|v| cratarr_rules::crates::labels_of(&v)).collect() };
    // T-COU-12: the labels most of its files name, a tie to the first in track order (COU.3: nine to one keep "Harbour Tapes").
    let Some(most) = majority(list.iter().map(|s| labels(s)).filter(|l| !l.is_empty())) else { return Vec::new() };
    let Some(s) = list.iter().find(|s| labels(s) == most) else { return Vec::new() };
    let mut names: Vec<String> = Vec::new();
    // MATCH.10 (L11): a copy's labels are one by identity's label key, not by ASCII case.
    for l in labels(s) {
        if !names.iter().any(|n| cratarr_domain::identity::same_label(n, &l)) {
            names.push(l);
        }
    }
    let catno = fact(s.row, "catalognumber").unwrap_or_default();
    names.into_iter().enumerate().map(|(i, name)| (name, if i == 0 { catno.clone() } else { String::new() })).collect()
}

/// Stands in for `assign_records` in tests with no catalogue: each group a record of its own, from a stable hash of it,
/// unless the test named one. So hand-made rows mean what they meant, and production has no fallback.
#[cfg(any(test, feature = "test-utils"))]
fn with_records(folders: &[FolderRows], rules: &FolderRules) -> Vec<FolderRows> {
    use md5::Digest;
    let rows: Vec<(FolderKey, &ServedRow)> = folders.iter().flat_map(|f| f.rows.iter().map(move |r| (f.folder, r))).collect();
    let groups: HashMap<(FolderKey, String), AlbumGroup> = grouped(&rows, rules).into_iter().map(|s| ((s.folder, s.row.rel.clone()), s.group)).collect();
    let record = |group: &AlbumGroup| {
        let hash = md5::Md5::digest(group.as_str().as_bytes());
        (u64::from_le_bytes(hash[..8].try_into().unwrap_or_default()) >> 2) as i64
    };
    let of = |f: &FolderRows, r: &ServedRow| ServedRow { record: r.record.or_else(|| groups.get(&(f.folder, r.rel.clone())).map(record)), ..r.clone() };
    folders.iter().map(|f| FolderRows { folder: f.folder, root: f.root.clone(), rows: f.rows.iter().map(|r| of(f, r)).collect() }).collect()
}

/// A file's place as every door shows it (FINDINGS-SF, `track_place`): its track's in its record, else its tags', else its
/// name's.
fn place_of(row: &ServedRow) -> cratarr_domain::track_place::TrackPlace {
    use cratarr_domain::track_place::{TrackPlace, shown_place};
    let (disc, number) = cratarr_rules::hygiene::file_place(&row.rel);
    shown_place(
        row.place.map(|(disc, number)| TrackPlace { disc, number }),
        TrackPlace { disc: row.first("discnumber").and_then(leading_number), number: row.first("tracknumber").and_then(leading_number) },
        TrackPlace { disc, number },
    )
}

/// A file's place in the one order (T-COU-4): the place shown; one with no number after those with one, by path.
fn track_order(row: &ServedRow) -> (u32, bool, Option<u32>, String) {
    let place = place_of(row);
    (place.disc.unwrap_or(1), place.number.is_none(), place.number, row.rel.clone())
}

/// The value most of these name, a tie to the first named (T-COU-12: by majority, a tie to the first in track order).
/// The album artist's MusicBrainz id a record's first credited artist (`name`) is given (the owner, 2026-12-08, the Bach fix's class 2):
/// by majority of its files that speak (T-COU-3), each counting only where the album-artist name it wrote the id beside is that
/// artist's (an artist's key alike). A compilation's first credited artist is no album artist: Various Artists' id was given to
/// "Rodion & Local Suicide". `said`: each file's (album-artist id, first album-artist name). Pure.
pub(crate) fn album_artist_mbid(name: &str, said: &[(Option<&str>, Option<&str>)]) -> Option<String> {
    let key = cratarr_domain::identity::artist_key(name);
    let beside = |n: &Option<&str>| n.is_some_and(|n| cratarr_domain::identity::artist_key(n) == key);
    majority(said.iter().filter(|(_, n)| beside(n)).filter_map(|(id, _)| *id)).map(str::to_string)
}

#[cfg(test)]
mod album_artist_mbid_tests {
    use super::album_artist_mbid;

    const VA: &str = "89ad4ac3-39f7-470e-963a-56509c546377";

    #[test]
    fn the_album_artists_id_is_given_only_to_the_artist_named_beside_it() {
        let va = [(Some(VA), Some("Various Artists")); 3];
        assert_eq!(album_artist_mbid("Rodion & Local Suicide", &va), None, "a compilation's first track artist");
        assert_eq!(album_artist_mbid("Various Artists", &va).as_deref(), Some(VA), "Various Artists itself");
        let own = [(Some("id-gh"), Some("Glass Harbour")), (Some("id-gh"), Some("Glass Harbour")), (Some("id-x"), Some("Salt Meridian"))];
        assert_eq!(album_artist_mbid("Glass Harbour", &own).as_deref(), Some("id-gh"), "beside its name, by majority of those");
        assert_eq!(album_artist_mbid("glass harbour", &own).as_deref(), Some("id-gh"), "its key alike");
        assert_eq!(album_artist_mbid("Glass Harbour", &[(Some("id-gh"), None)]), None, "an id beside no name stands beside no one");
        assert_eq!(album_artist_mbid("Glass Harbour", &[(None, Some("Glass Harbour"))]), None, "no id");
    }
}

fn majority<T: PartialEq + Clone>(values: impl Iterator<Item = T>) -> Option<T> {
    let mut counted: Vec<(T, usize)> = Vec::new();
    for v in values {
        match counted.iter_mut().find(|(c, _)| *c == v) {
            Some(c) => c.1 += 1,
            None => counted.push((v, 1)),
        }
    }
    let most = counted.iter().map(|(_, n)| *n).max()?;
    counted.into_iter().find(|(_, n)| *n == most).map(|(v, _)| v)
}

/// A file's album artists' MusicBrainz ids, lower case, in its order.
fn album_artist_ids(row: &ServedRow) -> Vec<String> {
    row.all("musicbrainz_albumartistid").flat_map(|v| v.split([';', '/', ','])).map(|v| v.trim().to_lowercase()).filter(|v| !v.is_empty()).collect()
}

/// The albums these folders make, each as the catalogue gives it a record: the library's own grouping, so a record is
/// what a list shows. Pure.
pub fn album_copies(folders: &[FolderRows], rules: &FolderRules) -> Vec<crate::catalogue::AlbumCopy> {
    use crate::catalogue::identity::{Listed, RecordFacts, fold};
    let rows: Vec<(FolderKey, &ServedRow)> = folders.iter().flat_map(|f| f.rows.iter().map(move |r| (f.folder, r))).collect();
    let songs = grouped(&rows, rules);
    let mut albums: BTreeMap<&AlbumGroup, Vec<&Song>> = BTreeMap::new();
    for s in &songs {
        albums.entry(&s.group).or_default().push(s);
    }
    let place = |s: &Song| (s.row.first("discnumber").and_then(leading_number), s.row.first("tracknumber").and_then(leading_number));
    let mut holding: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
    let mut copies: Vec<crate::catalogue::AlbumCopy> = albums
        .into_values()
        .enumerate()
        .map(|(at, mut list)| {
            let record = group_vote(list.iter().map(|s| s.row));
            if let Some(record) = record {
                holding.entry(record).or_default().push(at);
            }
            list.sort_by(|a, b| {
                let ((ad, an), (bd, bn)) = (place(*a), place(*b));
                (ad.unwrap_or(1), an.unwrap_or(u32::MAX), &a.row.rel).cmp(&(bd.unwrap_or(1), bn.unwrap_or(u32::MAX), &b.row.rel))
            });
            // What its record's facts are read from (T-COU-1, T-COU-12): the files that speak, by majority, a tie to the first in track
            // order; a file Cratarr placed, as placed, says nothing.
            let speak: Vec<&Song> = list.iter().copied().filter(|s| s.speaks).collect();
            let first = speak.first().copied().unwrap_or(list[0]);
            // The file that named the album: one of a folder's that disagrees was settled to it, and its own tags say another.
            let named = speak.iter().copied().find(|s| ids::album(|t| s.row.first(t), &s.raw_album_artist, s.folder) == s.group).unwrap_or(first);
            crate::catalogue::AlbumCopy {
                facts: RecordFacts {
                    release: majority(speak.iter().filter_map(|s| s.row.first("musicbrainz_albumid")).map(|v| v.trim().to_lowercase()).filter(|v| !v.is_empty())),
                    artist: fold(&first.album_artist),
                    // A copy whose files name no album says nothing of its title (WM.5, WM.15: a stamp is no title key).
                    title: majority(speak.iter().filter(|s| s.album_named).map(|s| fold(&s.album))).unwrap_or_default(),
                    tracks: list.iter().map(|s| Listed::of(&s.title, s.row.duration_ms.unwrap_or(0) as i64)).collect(),
                },
                group: majority(speak.iter().filter_map(|s| s.row.first("musicbrainz_releasegroupid")).map(|v| v.trim().to_lowercase()).filter(|v| !v.is_empty())),
                artists: first.album_artists.clone(),
                // T-COU-3: the credit's ids are the files' by majority, never the first file's alone; a file naming none says nothing.
                artist_ids: majority(speak.iter().map(|s| album_artist_ids(s.row)).filter(|ids| !ids.is_empty())).unwrap_or_default(),
                album_credit: first.album_credit.clone().map(|c| cratarr_domain::credited::FilesCredit {
                    ids: majority(speak.iter().map(|s| album_artist_ids(s.row)).filter(|ids| !ids.is_empty())).unwrap_or_default(),
                    ..c
                }),
                track_credits: speak.iter().map(|s| s.files_credit.clone()).collect(),
                keep: rules.encoding(first.folder).artist_keep.clone(),
                labels: labels_of_album(&speak),
                title: speak.iter().find(|s| s.album_named).unwrap_or(&first).album.clone(),
                artist: first.album_artist.clone(),
                // What a record not yet had is born with (a had record's year is read through the rule, never this): its
                // files' year by the one rule, MusicBrainz's original the build's to add.
                year: cratarr_domain::year::original_year(
                    None,
                    speak.iter().filter_map(|s| s.row.first("originaldate").and_then(year_of)).min(),
                    None,
                    majority(speak.iter().filter_map(|s| s.row.first("date").and_then(year_of))),
                )
                .shown,
                tracks: list
                    .iter()
                    .filter_map(|s| {
                        let (disc, number) = place(*s);
                        Some((s.row.track?, disc, number))
                    })
                    .collect(),
                files: list.iter().filter(|s| s.row.track.is_some()).map(|s| (s.folder.number(), s.row.rel.clone())).collect(),
                // A shared track stays with its record, wherever a file of it lies: that settles nothing.
                split: list.iter().any(|s| s.row.record.is_none() || (s.row.record != record && !s.row.shared)),
                // The build's to give: it knows the libraries' kinds.
                rank: 0,
                folder: first.folder,
                old_id: first.group.clone(),
                old_base: first.album_base.clone(),
                pid: ids::album_pid(|t| named.row.first(t), &named.raw_album_artist),
                silent: speak.is_empty(),
            }
        })
        .collect();
    // Albums holding one record are its copies, and copies hold the same tracks. Ids apart are a track to take, or a copy that
    // no longer is one: one disc of a double album retagged, each unanimous on the record, or a track added to one of two. Of the very
    // same release one short of the longest is as it should be, and left to say otherwise every build would read it all again.
    let held = |copies: &[crate::catalogue::AlbumCopy], i: usize| copies[i].tracks.iter().map(|t| t.0).collect::<BTreeSet<i64>>();
    for albums in holding.values().filter(|a| a.len() > 1) {
        let Some(longest) = albums.iter().copied().max_by_key(|i| copies[*i].tracks.len()) else { continue };
        let all = held(&copies, longest);
        let settled = |i: usize| {
            let mine = held(&copies, i);
            mine == all || (mine.is_subset(&all) && crate::catalogue::identity::same_release(&copies[i].facts, &copies[longest].facts))
        };
        if !albums.iter().all(|i| settled(*i)) {
            albums.iter().for_each(|i| copies[*i].split = true);
        }
    }
    copies
}

/// Every album the first start gives a record to, read from the catalogue: what the libraries list, what no list shows and can
/// come back, and every name either credits. No build has run, and 0.15's `library.sqlite` has gone with the layout. Blocking.
pub fn first_albums(cat: &crate::catalogue::Catalogue, rules: &FolderRules) -> Result<crate::catalogue::FirstAlbums> {
    let folders = cat.folders().iter().map(|(folder, root)| Ok(FolderRows { folder, root: root.display().to_string(), rows: cat.served_rows(folder)? })).collect::<Result<Vec<_>>>()?;
    // No credit kept yet at a first start: every name the files credit.
    let none = crate::catalogue::Credits::default();
    let mut names = credited_artists(folders.iter().flat_map(|f| f.rows.iter().map(move |r| (f.folder, r))), rules, &none);
    let served = album_copies(&folders, rules);
    drop(folders);
    let mut unserved = Vec::new();
    for (folder, id, rows) in cat.unserved_rows()? {
        // By the id it was served under, so its hash is the one it had. A parked folder's rows lie under another now.
        let away = [FolderRows { folder: FolderKey::of_row(id), root: String::new(), rows }];
        names.extend(credited_artists(away[0].rows.iter().map(|r| (FolderKey::of_row(id), r)), rules, &none));
        for mut album in album_copies(&away, rules) {
            album.files.iter_mut().for_each(|place| place.0 = folder);
            unserved.push(album);
        }
    }
    Ok(crate::catalogue::FirstAlbums { served, unserved, names })
}

/// The albums these rows make.
fn album_ids(rows: &[(FolderKey, &ServedRow)], rules: &FolderRules) -> BTreeSet<String> {
    songs_of(rows, rules).into_iter().map(|s| s.album_id).collect()
}

/// Writes the songs and albums these rows make (their artists counted apart, `artists_again`): what a whole build
/// and a build of some folders share. A record is one row in `albums` and a row in `songs` for each of its tracks, the file
/// of the copy that plays for most people where it has one; every file of every copy has its row in `copy_files`. The albums
/// written, and every artist they credit.
fn write_albums(
    tx: &Connection,
    rows: &[(FolderKey, &ServedRow)],
    roots: &HashMap<FolderKey, &str>,
    rules: &FolderRules,
    facts: &Facts,
    covers: &Covers,
) -> Result<(Vec<String>, BTreeSet<String>)> {
    // SE2: the rows are written by the served's writer, in its library crate.
    let mut out = cratarr_library::build::Rows::new(tx)?;
    let mut songs = songs_of(rows, rules);
    // A song's genres are the words store's (FINDINGS-SF, Q-SF-c): its own, else its album's. Before the store's first build, or
    // for an album it has not built yet, the hand's (0.13) over its files'.
    for s in songs.iter_mut() {
        let id = cratarr_rules::ids::song(s.row.track.unwrap_or_default());
        let stored = facts.store_genres.as_ref().and_then(|g| g.of_song(&s.album_id, &id));
        if let Some(g) = stored.cloned().or_else(|| facts.overrides.get(&s.album_id).and_then(|o| o.genres.clone())) {
            s.genres = g;
        }
    }
    let records = gather(&songs, &facts.kinds);
    let orders: HashMap<&str, Vec<usize>> = records.iter().map(|(album, copies)| (album.as_str(), row_order(copies))).collect();
    // The album a song's persistent key reads (COU.9, T-COU-18): its folder's, as the files that speak and name one give it most, a
    // tie to the first by path; a file naming none, or one Cratarr placed while as placed, says nothing of it (WM.5 (b), T-COU-1).
    // Read the same way at a fresh start, where no placement is known any more.
    let key_albums: HashMap<(FolderKey, &str), (String, String)> = {
        let mut by_path: Vec<&Song> = songs.iter().collect();
        by_path.sort_by(|a, b| (a.folder, &a.row.rel).cmp(&(b.folder, &b.row.rel)));
        let mut named: HashMap<(FolderKey, &str), Vec<(String, String)>> = HashMap::new();
        for s in by_path.into_iter().filter(|s| s.row.told.is_none()) {
            let Some(album) = fact(s.row, "album") else { continue };
            let artist = fact(s.row, "albumartist").or_else(|| fact(s.row, "artist")).unwrap_or_else(|| UNKNOWN_ARTIST.to_string());
            named.entry((s.folder, cratarr_catalogue::dir_of(&s.row.rel))).or_default().push((album, artist));
        }
        named.into_iter().filter_map(|(at, said)| majority(said.into_iter()).map(|m| (at, m))).collect()
    };
    // A track has one row in `songs`, whichever records its files lie in: keyed by track across the whole write, not record
    // by record, or one file moved into another album stops the library building for good. Every copy's tracks, so a copy
    // lacking a file for now takes nothing from the record's list. With each the place of its copy in `row_order`.
    let mut lead: HashMap<i64, (usize, &Song)> = HashMap::new();
    for (album, copies) in &records {
        for (place, copy) in orders[album.as_str()].iter().enumerate() {
            for s in copies[*copy].songs.iter().copied() {
                let held = lead.entry(s.row.track.unwrap_or_default()).or_insert((place, s));
                if written_first(s, place) < written_first(held.1, held.0) {
                    *held = (place, s);
                }
            }
        }
    }
    let mut credited: BTreeSet<String> = BTreeSet::new();
    let mut albums: BTreeMap<String, Vec<&Song>> = BTreeMap::new();
    {
        // In the order of the rows, as every file is one of these: `n` is the library's order, and it must not turn on how a
        // record's number happens to sort.
        for s in &songs {
            let r = s.row;
            let id = cratarr_rules::ids::song(r.track.unwrap_or_default());
            let suffix = r.rel.rsplit_once('.').map(|(_, e)| e.to_lowercase());
            let g = gains(r);
            let work_title = facts.work_titles.get(&id).map(String::as_str);
            let (dir, src, bpm, length) = (cratarr_catalogue::dir_of(&r.rel), row_src(r, work_title), bpm_of(r), r.duration_ms.map(|d| d as i64));
            out.file(params![
                s.folder.number(),
                r.rel,
                dir,
                id,
                s.album_id,
                src,
                r.size as i64,
                suffix,
                r.kbps,
                length,
                bpm,
                g.track_gain,
                g.track_peak,
                g.album_gain,
                g.album_peak,
            ])?;
            if !lead.get(&r.track.unwrap_or_default()).is_some_and(|l| std::ptr::eq(l.1, s)) {
                continue;
            }
            // A file that names no album shows its record's (WM.3), as a file Cratarr placed, as placed, does (T-COU-1); a title set by
            // hand wins (COU.13 (d)).
            let album = if s.album_named && s.speaks { s.album.as_str() } else { facts.credits.titles.get(&s.record).map_or(s.album.as_str(), String::as_str) };
            let album = facts.overrides.get(&s.album_id).and_then(|o| o.title.as_deref()).unwrap_or(album);
            // Its name (decision 0110, SCENARIOS-MN MN.1): the work it's linked to names it, else its file; chosen here once, what
            // every reader reads. Its key keeps the file's title, so its identity never moves with a name.
            let title = cratarr_domain::titles::shown_title(work_title, &s.title);
            // Its persistent key: its record's settled album and its paired track (COU.9, T-COU-18), never a placed file's own tags.
            let place = place_of(r);
            let at = (place.disc, place.number);
            // A folder none of whose files speaks and names an album (all placed and as placed): its record's stored title and credit,
            // never a placed file's own tags.
            let credit = facts.credits.records.get(&s.record).map(|names| cratarr_rules::names::credit_text(&names.iter().map(|(_, n)| (n.as_str(), None)).collect::<Vec<_>>()));
            let (key_album, key_artist) = match (key_albums.get(&(s.folder, cratarr_catalogue::dir_of(&r.rel))), facts.credits.titles.get(&s.record), credit.as_deref()) {
                (Some((a, b)), ..) => (a.as_str(), b.as_str()),
                (None, Some(title), Some(credit)) if !credit.is_empty() => (title.as_str(), credit),
                _ => (s.album.as_str(), s.raw_album_artist.as_str()),
            };
            let n = out.song(params![
                id,
                ids::song_key(key_artist, key_album, at, &s.title),
                s.folder.number(),
                r.rel,
                s.album_id,
                title,
                s.artist_credit,
                album,
                s.album_artist,
                // Its place, the one shown at every door (FINDINGS-SF): the key's own.
                place.number,
                place.disc,
                r.first("date").and_then(year_of),
                s.genres.first(),
                bpm,
                length,
                r.size as i64,
                suffix,
                r.kbps,
                r.born,
                r.first("musicbrainz_trackid"),
                order_name(title),
                format!("{}/{}", roots.get(&s.folder).map_or("", |r| r.trim_end_matches('/')), r.rel),
                g.track_gain,
                g.track_peak,
                g.album_gain,
                g.album_peak,
                s.genres.join("\u{1f}"),
                dir,
                src,
                total_of(r),
            ])?;
            // Found by either title (MN.4): the shown one, and the file's where it differs.
            let words = if title == s.title.as_str() { title.to_string() } else { format!("{title} {}", s.title) };
            out.song_fts(params![n, words, s.artist_credit.as_deref().unwrap_or(""), album])?;
            out.song_tri(params![n, words])?;
            // The track's credited artists by F54's rule (a placeholder part never an artist), its featured ones too (CRED.24).
            // An entry the hand split is each artist it stands for (MATCH.11).
            let mut i = 0i64;
            for e in &s.credited {
                for (aid, name) in facts.credited_artists(s, e)? {
                    out.song_artist(params![id, aid, name, i, e.role == cratarr_domain::credits::ListRole::Featuring])?;
                    credited.insert(aid);
                    i += 1;
                }
            }
            albums.entry(s.album_id.clone()).or_default().push(s);
        }
    }
    // The copy that plays for most people first, then by path: rows come in the order of a whole read or of the folders a
    // build reached, and an album's first song names it.
    let place = |s: &Song| lead.get(&s.row.track.unwrap_or_default()).map_or(0, |l| l.0);
    albums.values_mut().for_each(|list| list.sort_by(|a, b| (place(a), &a.row.rel).cmp(&(place(b), &b.row.rel))));
    for (album_id, copies) in &records {
        for c in copies {
            let tracks: BTreeSet<i64> = c.songs.iter().filter_map(|s| s.row.track).collect();
            out.copy(params![
                album_id,
                c.copy.folder.number(),
                c.copy.dir,
                c.copy.format,
                c.copy.min_kbps,
                c.size,
                c.songs.iter().filter_map(|s| s.row.came).min(),
                tracks.len() as i64,
                c.copy.bits,
                c.copy.rate,
                c.copy.short,
            ])?;
        }
    }
    for (album_id, songs) in &albums {
        let first = songs[0];
        // Its name: the first song's that names one (a copy whose files name none, or only a site's stamp, says nothing: WM.3).
        // None names it: the record's stored title (WM.3, WM.12: "Long Pier" by the rule), never "[Unknown Album]" for a record that has one.
        let album_name = facts
            .overrides
            .get(album_id)
            .and_then(|o| o.title.as_deref())
            .or_else(|| songs.iter().find(|s| s.album_named && s.speaks).map(|s| s.album.as_str()))
            .or_else(|| facts.credits.titles.get(&first.record).map(String::as_str))
            .unwrap_or(first.album.as_str());
        let copies = &records[album_id];
        let row = &copies[orders[album_id.as_str()][0]];
        // What the record is: what the copy that plays for most people says, and where it says nothing, any other's, as a record must
        // not lack a year or a release because that copy came without one. Never someone's own: what one person holds changes nothing
        // others see (the owner, 2026-11-07), so a record in a main library goes by that, and one only in people's own music by the
        // first copy added, which alone speaks there.
        let only_own = copies.iter().all(|c| c.copy.kind == Kind::Own);
        let speaks = |s: &Song| s.speaks && if only_own { s.folder == row.copy.folder } else { kind_in(&facts.kinds, s.folder).0 != Kind::Own };
        let said: Vec<&Song> = songs.iter().copied().filter(|s| speaks(s)).collect();
        let spoken: Vec<&Song> = said.iter().copied().chain(copies.iter().flat_map(|c| c.songs.iter().copied()).filter(|s| speaks(s))).collect();
        let every = || spoken.iter().copied();
        // T-COU-12: the release and the year most of the files that speak name, a tie to the first in track order (COU.3).
        let release = majority(said.iter().filter_map(|s| s.row.first("musicbrainz_albumid"))).or_else(|| majority(every().filter_map(|s| s.row.first("musicbrainz_albumid"))));
        let mut years: Vec<u32> = majority(said.iter().filter_map(|s| s.row.first("date").and_then(year_of))).into_iter().collect();
        if years.is_empty() {
            years = majority(every().filter_map(|s| s.row.first("date").and_then(year_of))).into_iter().collect();
        }
        // Its year by the one rule (FINDINGS-SF, "original year, edition as detail"): the hand's (0.13), else the earliest of its
        // files' original date, its release group's first as MusicBrainz says it (0.9.5) and its files' own date; the edition's
        // own year (its files' date) kept beside it as detail. `original`: the hand's, else the earlier of the two originals.
        let files_original = every().filter_map(|s| s.row.first("originaldate").and_then(year_of)).min();
        let group_first = release.and_then(|m| facts.originals.get(m)).copied();
        let set = facts.overrides.get(album_id);
        let hand_year = set.and_then(|o| o.year);
        let years_of = cratarr_domain::year::original_year(hand_year, files_original, group_first, years.iter().max().copied());
        let (album_year, edition_year) = (years_of.shown, years_of.edition);
        let original = hand_year.or([files_original, group_first].into_iter().flatten().min());
        // Its genres are the words store's (FINDINGS-SF, Q-SF-c). Before the store's first build, or for an album it has not built
        // yet: its files' (its songs', the hand's over them), else Discogs' where they were asked (0.9.5; the files never written).
        let stored = facts.store_genres.as_ref().and_then(|g| g.albums.get(album_id)).map(|a| a.genres.clone());
        let mut genres = stored.clone().unwrap_or_else(|| genres_of(said.iter().copied()));
        if genres.is_empty() && stored.is_none() {
            genres = genres_of(every());
        }
        if genres.is_empty()
            && stored.is_none()
            && let Some(g) = facts.extra_genres.get(album_id)
        {
            genres = g.clone();
        }
        let dir = &row.copy.dir;
        // Its disc count from its record's places, the ones that order it (one rule per shown fact; T-COU-4): a list's place over
        // the disc tag, every song of it, the placed ones too.
        let discs = songs.iter().filter_map(|s| place_of(s.row).disc).max().unwrap_or(1);
        // NAMES.20 (DC3a): the album's artists are its record's credit, decided by the record pass (`record_artists`), each named as
        // the catalogue keeps them, with the phrases its credit prints; a record not yet credited (a build with no catalogue), its
        // first file's album artists.
        let credit: Vec<(String, String, Option<String>)> = match facts.credits.records.get(&first.record).filter(|c| !c.is_empty()) {
            Some(credited) => {
                let phrases = facts.credits.phrases.get(&first.record);
                credited
                    .iter()
                    .enumerate()
                    .map(|(i, (artist, _))| {
                        let name = facts.credits.names.get(artist).cloned().unwrap_or_default();
                        (ids::artist(*artist), name, phrases.and_then(|p| p.get(i).cloned()).flatten())
                    })
                    .collect()
            }
            None => first.album_artists.iter().map(|name| Ok((facts.album_artist(first, name)?, name.clone(), None))).collect::<Result<_>>()?,
        };
        let extras: &[crate::catalogue::records::Extra] = facts.credits.extras.get(&first.record).map_or(&[], Vec::as_slice);
        let line = printed(
            &credit.iter().map(|(_, name, phrase)| (name.clone(), phrase.clone())).collect::<Vec<_>>(),
            &extras.iter().map(|x| (x.after, x.role.clone(), x.name.clone(), x.phrase.clone())).collect::<Vec<_>>(),
        );
        let artist_id = credit.first().map(|(id, _, _)| id.clone()).unwrap_or_else(|| ids::artist(0));
        // Rule 8 as SPLIT narrowed it (NAMES.20's rows 3 and 4, T-NAMES-9's one test): a record credited to Various Artists over five or
        // more main track artists is a compilation; a split (one to four) is none.
        let credited_various = credit.len() == 1 && cratarr_rules::crates::various(&credit[0].1);
        let main_track_artists =
            songs.iter().flat_map(|s| s.credited.iter().filter(|e| e.role == cratarr_domain::credits::ListRole::Main).map(|e| cratarr_domain::identity::artist_key(&e.name))).collect::<BTreeSet<String>>().len();
        // The art's id: the album's, with a fingerprint of its picture (see `art`).
        let root = roots.get(&row.copy.folder).copied().unwrap_or("");
        // The record's one picture resolver (COU.11, FA14): its kept cover where chosen, else its files' (T-COU-22: a cover file, else
        // the picture inside its files that speak, in track order: a file Cratarr placed, as placed, says nothing), else a service's
        // first kept: the stamp every surface and the device's covers feed go by.
        let mut speaking: Vec<&Song> = row.songs.iter().copied().filter(|s| s.speaks).collect();
        speaking.sort_by_key(|s| track_order(s.row));
        // The folder's cover file as the catalogue's walk kept it (S4.10): the best-named one's print, the disk not read again (a whole
        // build listed every album's folder over the music's mount: 126 of its 128 s); with none beside it, the picture inside its
        // files that speak, in track order (a track opened only then: rare, as the library's rule keeps covers in and beside them).
        let files_print = match kept_cover_print(covers, row.copy.folder, root, dir) {
            KeptCover::Print(print) => Some(print),
            KeptCover::None => speaking.iter().find_map(|s| cratarr_media::serve::art::embedded_print(&Path::new(root).join(&s.row.rel))),
            // Kept in seconds, before 0.18's first walk: asked of the disk as before, once, so no print changes and changes back.
            KeptCover::Ask => {
                let at = Path::new(root).join(dir);
                speaking.iter().find_map(|s| cratarr_media::serve::art::album_print(&at, Some(&Path::new(root).join(&s.row.rel)))).or_else(|| cratarr_media::serve::art::album_print(&at, None))
            }
        };
        let kept = facts.credits.pictures.get(&first.record);
        let picture = cratarr_domain::picture::resolve(kept.map(|(_, chosen)| (if *chosen { "hand" } else { cratarr_domain::picture::FIRST }, "")), files_print.as_ref().map(|_| "files"));
        let cover = match picture.shows {
            cratarr_domain::picture::Shows::Kept => kept.map(|(p, _)| p.clone()),
            cratarr_domain::picture::Shows::Files => files_print,
            cratarr_domain::picture::Shows::None => None,
        }
        .map(|p| format!("{album_id}_{p}"));
        let duration_ms = songs.iter().filter_map(|s| s.row.duration_ms).sum::<u64>();
        let whole = facts.incomplete.get(album_id);
        let titles: Vec<&str> = songs.iter().map(|s| s.title.as_str()).collect();
        let shape = Shape {
            tracks: songs.len(),
            duration_ms,
            longest_ms: songs.iter().filter_map(|s| s.row.duration_ms).max().unwrap_or(0),
            name: album_name,
            // Rule 8 as SPLIT narrowed it (VR49 (b), (f); NAMES.20's rows 3 and 4): Various Artists over five or more track artists is
            // a compilation; a split (one to four) is none.
            various: !cratarr_domain::facts::rule_secondaries(credited_various, main_track_artists).is_empty(),
            titles: &titles,
        }
        .whole(whole);
        // The files alone type a record you have (the owner, 2026-11-21, "Files only"): a service's type is its own version in the
        // facts layer, never the answer; its secondaries join the set (`secondaries_of`).
        let (mut kind, mut type_why) = release_type_of(&shape);
        let mut type_from: Option<&str> = None;
        let mut secondary = secondaries_of(release.and_then(|m| facts.release_types.get(&format!("mb:{m}"))), discogs_types(facts, album_id), shape.various);
        if let Some(k) = set.and_then(|o| o.kind.clone()) {
            (kind, type_from, type_why) = (Some(k), Some("set"), None);
        }
        if let Some(s) = set.and_then(|o| o.secondary.clone()) {
            secondary = s;
        }
        // COU.10 (d): one compilation fact, the type's secondary, read by every surface; never a file's COMPILATION=1 alone.
        let compilation = secondary.iter().any(|s| s == "compilation");
        let n = out.album(params![
            album_id,
            album_name,
            line,
            artist_id,
            album_year,
            original,
            genres.first(),
            genres.join("\u{1f}"),
            songs.len() as i64,
            duration_ms as i64,
            row.size,
            discs,
            every().filter_map(|s| s.row.born).chain(facts.added.get(album_id).copied()).min(),
            release,
            compilation,
            order_name(album_name),
            row.copy.format,
            row.copy.min_kbps,
            cover,
            kind,
            type_from,
            secondary.join("\u{1f}"),
            album_src(album_id, release, row.copy.folder, dir, facts, covers),
            type_why,
            set.map(|o| o.fields().join("\u{1f}")).unwrap_or_default(),
            whole.map(|w| w.tracks).filter(|t| *t > songs.len()).map(|t| t as i64),
            first.record,
            edition_year,
        ])?;
        out.album_fts(params![n, album_name, line])?;
        out.album_tri(params![n, album_name])?;
        // T-COU-3: the album artist's MusicBrainz id the files that speak give by majority, never the first file's alone; and only to
        // the artist named beside it (`album_artist_mbid`: never Various Artists' to a compilation's first track artist).
        let ids_said: Vec<(Option<&str>, Option<&str>)> = said.iter().map(|s| (s.row.first("musicbrainz_albumartistid"), s.album_artists.first().map(String::as_str))).collect();
        for (i, (aid, name, phrase)) in credit.into_iter().enumerate() {
            let mbid = if i == 0 { album_artist_mbid(&name, &ids_said) } else { None };
            out.album_artist(params![album_id, aid, name, i as i64, mbid, phrase])?;
            credited.insert(aid);
        }
        for (n, x) in extras.iter().enumerate() {
            out.album_extra(params![album_id, n as i64, x.after, x.role, x.name, x.artist.map(|a| ids::artist(a.number())), x.phrase])?;
        }
    }
    Ok((albums.into_keys().collect(), credited))
}

/// These songs' genres, each once, as the first to name it spells it.
fn genres_of<'s, 'r: 's>(songs: impl Iterator<Item = &'s Song<'r>>) -> Vec<String> {
    let mut genres: Vec<String> = Vec::new();
    for s in songs {
        for g in &s.genres {
            if !genres.iter().any(|x| x.eq_ignore_ascii_case(g)) {
                genres.push(g.clone());
            }
        }
    }
    genres
}

// SE2: the build's parts on the served's own tables, in its library crate.
use cratarr_library::build::{albums_credited_again, artists_again, genres_again, order_name, printed};

/// One album per folder (Cratarr's music layout, decision 0016; gonic's model): songs of one folder whose tags disagree
/// (a date or an album artist on some tracks only) would otherwise split it into several albums. The folder's album is
/// the one most of its songs name, the first in path order on a tie, so its id still comes from the tags and survives
/// a move.
fn one_album_per_folder(songs: &mut [Song]) {
    let dir = |s: &Song| (s.folder, s.row.rel.rsplit_once('/').map_or(String::new(), |(d, _)| d.to_string()));
    // (real votes, files, group, stamped alone): a file whose ALBUM is a site's stamp has no vote (WM.16, T-WM-10), so it never
    // wins a tie; a folder of nothing but stamped files votes as before, a file a vote.
    let mut votes: HashMap<(FolderKey, String), Vec<(usize, usize, &AlbumGroup, bool)>> = HashMap::new();
    let mut order: Vec<usize> = (0..songs.len()).collect();
    order.sort_by(|a, b| songs[*a].row.rel.cmp(&songs[*b].row.rel));
    for &i in &order {
        let s = &songs[i];
        let list = votes.entry(dir(s)).or_default();
        // A stamp has no vote (WM.16), nor a file naming no album or no artist (MTC-8), nor a file Cratarr placed, as placed
        // (COU.1, T-COU-1).
        let silent = s.stamped || s.silent || !s.speaks;
        let real = usize::from(!silent);
        match list.iter_mut().find(|(_, _, id, _)| **id == s.group) {
            Some(v) => {
                v.0 += real;
                v.1 += 1;
                v.3 &= silent;
            }
            None => list.push((real, 1, &s.group, silent)),
        }
    }
    let chosen: HashMap<(FolderKey, String), (AlbumGroup, usize)> = votes
        .into_iter()
        .map(|(d, list)| {
            let any_real = list.iter().any(|v| !v.3);
            let weight = |v: &(usize, usize, &AlbumGroup, bool)| if any_real { v.0 } else { v.1 };
            let best = list.iter().filter(|v| !any_real || !v.3).max_by(|a, b| weight(a).cmp(&weight(b)).then(std::cmp::Ordering::Greater)).map(|v| v.2.clone()).unwrap_or_default();
            (d, (best, list.len()))
        })
        .collect();
    // The album's own name and artist come from a song that named it.
    type Lead = (String, bool, String, Vec<String>, AlbumGroup, String);
    let mut lead: HashMap<AlbumGroup, Lead> = HashMap::new();
    for s in songs.iter() {
        if let Some((id, _)) = chosen.get(&dir(s))
            && *id == s.group
        {
            lead.entry(id.clone())
                .or_insert_with(|| (s.album.clone(), s.album_named, s.album_artist.clone(), s.album_artists.clone(), s.album_base.clone(), s.raw_album_artist.clone()));
        }
    }
    for s in songs.iter_mut() {
        let Some((id, kinds)) = chosen.get(&dir(s)) else { continue };
        if *kinds > 1
            && let Some((album, named, artist, artists, base, raw)) = lead.get(id)
        {
            s.group = id.clone();
            s.album_base = base.clone();
            s.album = album.clone();
            s.album_named = *named;
            s.album_artist = artist.clone();
            s.album_artists = artists.clone();
            s.raw_album_artist = raw.clone();
        }
    }
}

/// The folder several paths share ("" when none).
fn common_dir(dirs: &[&str]) -> String {
    let mut common: Option<Vec<&str>> = None;
    for d in dirs {
        let parts: Vec<&str> = d.split('/').filter(|p| !p.is_empty()).collect();
        common = Some(match common {
            None => parts,
            Some(c) => c.iter().zip(&parts).take_while(|(a, b)| a == b).map(|(a, _)| *a).collect(),
        });
    }
    common.unwrap_or_default().join("/")
}

/// An FTS5 query from what a user typed: each word as `(word OR word*)`, as Navidrome's; quotes and FTS operators
/// cannot leak in. `None` when nothing is left to search for.
pub fn fts_query(typed: &str) -> Option<String> {
    let words: Vec<String> = typed
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("(\"{w}\" OR \"{w}\"*)"))
        .collect();
    (!words.is_empty()).then(|| words.join(" AND "))
}

/// Test helpers, for this module's tests and those moved up to the crates above (SPLIT-PLAN 3.2).
#[cfg(any(test, feature = "test-utils"))]
pub mod testing {
    use super::*;

    /// Every table as rows of text, without the row numbers (a build of some folders numbers its rows anew), sorted; and
    /// what each search index finds for a few words, as ids.
    pub fn dump(lib: &Library) -> Vec<String> {
        let db = lib.writer_for_tests();
        let mut out = Vec::new();
        for (table, skip_n) in
            [("songs", true), ("song_artists", false), ("albums", true), ("album_artists", false), ("artists", true), ("genres", false), ("copies", false), ("copy_files", false)]
        {
            let mut st = db.prepare(&format!("SELECT * FROM {table}")).unwrap();
            let cols = st.column_count();
            let mut rows: Vec<String> = st
                .query_map([], |r| {
                    let mut line = format!("{table}:");
                    for i in usize::from(skip_n)..cols {
                        let v: rusqlite::types::Value = r.get(i)?;
                        line.push_str(&format!(" {v:?}"));
                    }
                    Ok(line)
                })
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            rows.sort();
            out.extend(rows);
        }
        for word in ["björk", "orb", "hunter", "clouds", "homogenic", "new", "move"] {
            for (fts, table) in [("songs_fts", "songs"), ("albums_fts", "albums"), ("artists_fts", "artists")] {
                let mut st = db.prepare(&format!("SELECT t.id FROM {fts} f JOIN {table} t ON t.n = f.rowid WHERE {fts} MATCH ?1")).unwrap();
                let mut ids: Vec<String> = st.query_map([format!("\"{word}\"*")], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
                ids.sort();
                out.push(format!("{fts} {word}: {ids:?}"));
            }
        }
        // The trigram tables (0.12) as well: what each finds by letters, and how many rows in all it finds (a row left
        // behind would count where the join hides it).
        for letters in ["bjork", "orb", "hunter", "fluffyclouds", "homogenic", "orbital", "joga", "triphop"] {
            for (tri, table, _) in TRIGRAMS {
                let q = format!("\"{letters}\"");
                let mut st = db.prepare(&format!("SELECT t.id FROM {tri} f JOIN {table} t ON t.n = f.rowid WHERE {tri} MATCH ?1")).unwrap();
                let mut ids: Vec<String> = st.query_map([&q], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
                ids.sort();
                let all: i64 = db.query_row(&format!("SELECT count(*) FROM {tri} WHERE {tri} MATCH ?1"), [&q], |r| r.get(0)).unwrap();
                out.push(format!("{tri} {letters}: {ids:?} of {all}"));
            }
        }
        out
    }

    pub fn tag(r: &mut ServedRow, name: &str, value: &str) {
        r.tags.retain(|(n, _)| n != name);
        r.tags.push((name.into(), value.into()));
        r.mtime += 1;
    }

    /// A catalogue on two folders of their own, both kept, and a library of them.
    pub fn two_kept(name: &str) -> ([std::path::PathBuf; 2], crate::catalogue::Catalogue, Library) {
        let roots = [0, 1].map(|n| std::env::temp_dir().join(format!("cratarr-records-{name}-{n}-{}", std::process::id())));
        for root in &roots {
            std::fs::remove_dir_all(root).ok();
            std::fs::create_dir_all(root).unwrap();
        }
        let cat = crate::catalogue::Catalogue::open(None, roots.to_vec()).unwrap();
        let lib = Library::open(None).unwrap();
        lib.set_kinds(TWO_KEPT.to_vec());
        (roots, cat, lib)
    }

    /// `add_files` in one of a catalogue's folders.
    pub fn add_files_to(cat: &crate::catalogue::Catalogue, folder: i64, root: &Path, files: &[(&str, &str, &str)]) {
        for (rel, _, _) in files {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, rel).unwrap();
        }
        cat.walk_all();
        cat.pretend_read_for_tests();
        for (rel, album, title) in files {
            cat.tag_for_tests(FolderKey::of_row(folder), rel, &[("album", album), ("albumartist", "Artist"), ("title", title)]);
        }
        cat.identify().unwrap();
    }

    pub const ONE_TWO: [(&str, &str, &str); 2] = [("A/01 One.flac", "A", "One"), ("A/02 Two.flac", "A", "Two")];

    /// These files of one release in `folder`, read and identified, tagged as a tagger leaves them.
    pub fn add_release_to(cat: &crate::catalogue::Catalogue, folder: i64, root: &Path, files: &[(&str, &str)]) {
        for (rel, _) in files {
            std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
            std::fs::write(root.join(rel), rel).unwrap();
        }
        cat.walk_all();
        cat.pretend_read_for_tests();
        for (rel, title) in files {
            cat.tag_for_tests(FolderKey::of_row(folder), rel, &[("album", "A"), ("albumartist", "Artist"), ("title", title), ("musicbrainz_albumid", "release-1")]);
        }
        cat.identify().unwrap();
    }

    /// One record of three tracks in Music, its copy in the other library holding the last alone: a folder that has only just begun.
    pub fn a_copy_begun(name: &str, kind: Kind) -> ([std::path::PathBuf; 2], crate::catalogue::Catalogue, Library, String) {
        let (roots, cat, lib) = two_kept(name);
        lib.set_kinds(vec![(0, Kind::Main), (1, kind)]);
        add_release_to(&cat, 0, &roots[0], &[("A/01 One.flac", "One"), ("A/02 Two.flac", "Two"), ("A/03 Three.flac", "Three")]);
        build_now(&lib, &cat);
        let album = lib.album_in(FolderKey::of_row(0), "A").unwrap().expect("in Music");
        add_release_to(&cat, 1, &roots[1], &[("A/03 Three.flac", "Three")]);
        build_now(&lib, &cat);
        (roots, cat, lib, album)
    }

    /// A record in the first folder, then a copy of it in the second: what the take leaves. The album's id.
    pub fn taken(roots: &[std::path::PathBuf; 2], cat: &crate::catalogue::Catalogue, lib: &Library) -> String {
        add_files_to(cat, 0, &roots[0], &ONE_TWO);
        build_now(lib, cat);
        add_files_to(cat, 1, &roots[1], &ONE_TWO);
        build_now(lib, cat);
        lib.writer_for_tests().query_row("SELECT id FROM albums", [], |r| r.get(0)).unwrap()
    }

    pub fn build_now(lib: &Library, cat: &crate::catalogue::Catalogue) -> (bool, usize) {
        let (_, print) = lib.change(cat, &FolderRules::default()).unwrap();
        lib.build_from(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()), cat, &FolderRules::default(), &print).unwrap()
    }

    /// A copy of a record: two tracks numbered from `first`, in `dir`, with the same tags as any other copy's.
    pub fn copy_rows(first: i64, dir: &str, record: i64, format: &str, kbps: u32) -> Vec<ServedRow> {
        let lossless = format == "FLAC";
        [("One", "01"), ("Two", "02")]
            .into_iter()
            .zip(first..)
            .map(|((title, n), track)| ServedRow {
                format: Some(format.into()),
                kbps: Some(kbps),
                bits: lossless.then_some(16),
                rate: Some(44_100),
                record: Some(record),
                came: Some(1_800_000_000 + track),
                ..row(track, &format!("{dir}/{n} {title}.{}", format.to_lowercase()), &[("title", title), ("artist", "Artist"), ("albumartist", "Artist"), ("album", "Album"), ("tracknumber", n)])
            })
            .collect()
    }

    pub fn in_folder(folder: i64, rows: Vec<ServedRow>) -> FolderRows {
        FolderRows { folder: FolderKey::of_row(folder), root: format!("/library{folder}"), rows }
    }

    /// `rows` as a copy's after the take: each file's track has another file.
    pub fn shared(rows: Vec<ServedRow>) -> Vec<ServedRow> {
        rows.into_iter().map(|r| ServedRow { shared: true, ..r }).collect()
    }

    pub const TWO_KEPT: [(i64, Kind); 2] = [(0, Kind::Main), (1, Kind::Main)];

    pub fn built_with(kinds: &[(i64, Kind)], folders: &[FolderRows]) -> Library {
        let lib = Library::open(None).unwrap();
        lib.set_kinds(kinds.to_vec());
        lib.build(folders, &FolderRules::default()).unwrap();
        lib
    }

    pub fn one_number(lib: &Library, sql: &str) -> i64 {
        lib.writer_for_tests().query_row(sql, [], |r| r.get(0)).unwrap()
    }

    /// `same_as_whole` where it matters what each folder's library is.
    pub fn same_as_whole_in(kinds: &[(i64, Kind)], before: &[FolderRows], after: &[FolderRows]) -> usize {
        let rules = FolderRules::default();
        let step = built_with(kinds, before);
        step.credit_in_tests(after, &rules);
        let n = step.update_rows(&with_records(after, &rules), &rules, &Covers::new()).unwrap();
        let whole = built_with(kinds, after);
        let (a, b) = (dump(&step), dump(&whole));
        for (x, y) in a.iter().zip(&b) {
            assert_eq!(x, y, "built again where it changed, against built whole");
        }
        assert_eq!(a.len(), b.len());
        n
    }

    pub fn row(track: i64, rel: &str, tags: &[(&str, &str)]) -> ServedRow {
        ServedRow {
            rel: rel.into(),
            track: Some(track),
            born: Some(1_700_000_000 + track),
            format: Some("FLAC".into()),
            kbps: Some(900),
            duration_ms: Some(200_000),
            size: 20_000_000,
            mtime: 1,
            tags: tags.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(),
            analysis: None,
            ..ServedRow::default()
        }
    }

    pub fn sample() -> Vec<FolderRows> {
        let homogenic = |t: i64, n: &str, title: &str| {
            row(t, &format!("Björk/Homogenic (1997)/{n} {title}.flac"), &[
                ("title", title),
                ("artist", "Björk"),
                ("albumartist", "Björk"),
                ("album", "Homogenic"),
                ("tracknumber", n),
                ("date", "1997-09-22"),
                ("genre", "Electronic; Art Pop"),
            ])
        };
        vec![FolderRows {
            folder: FolderKey::of_row(0),
            root: "/music".into(),
            rows: vec![
                homogenic(1, "01", "Hunter"),
                homogenic(2, "02", "Jóga"),
                row(3, "The Orb/Adventures (1991)/01 Little Fluffy Clouds.mp3", &[
                    ("title", "Little Fluffy Clouds"),
                    ("artist", "The Orb"),
                    ("album", "Adventures Beyond the Ultraworld"),
                    ("tracknumber", "1/10"),
                    ("discnumber", "2/2"),
                ]),
            ],
        }]
    }
}

#[cfg(test)]
mod tests {
    use cratarr_domain::ids::AccountId;
    use super::*;
    use super::testing::*;

    /// SCENARIOS-MN MN.1, MN.4 (decision 0110): a song's title in the read model is the shown title, the work title handed over
    /// where there is one, else the file's; a work title handed over later is a change, built in; search finds either title.
    #[test]
    fn every_song_title_is_the_shown_title() {
        let (file, part) = ("Piano Concerto no. 2 in B-flat major, op. 83: III. Andante", "Concerto for Piano and Orchestra no. 2 in B-flat major, op. 83: III. Andante – Più adagio");
        let tags = |title: &'static str, n: &'static str| [("title", title), ("artist", "Emil Gilels"), ("album", "Piano Concertos"), ("tracknumber", n)];
        let rows = vec![row(1, "Gilels/03 Andante.flac", &tags(file, "3")), row(2, "Gilels/04 Allegretto.flac", &tags("Allegretto grazioso", "4"))];
        let folders = vec![FolderRows { folder: FolderKey::of_row(0), root: "/music".into(), rows }];
        let lib = Library::open(None).unwrap();
        lib.build(&folders, &FolderRules::default()).unwrap();
        let title = |lib: &Library, id: &str| -> String { lib.writer_for_tests().query_row("SELECT title FROM songs WHERE id = ?1", [id], |r| r.get(0)).unwrap() };
        assert_eq!(title(&lib, "tr-1"), file, "no work title handed over: the file's");
        let print = lib.originals_print();
        lib.set_work_titles([("tr-1".to_string(), part.to_string())].into());
        assert_ne!(lib.originals_print(), print, "a work title handed over is a change the library is built for");
        lib.build(&folders, &FolderRules::default()).unwrap();
        assert_eq!(title(&lib, "tr-1"), part);
        assert_eq!(title(&lib, "tr-2"), "Allegretto grazioso", "a song without one keeps its file's");
        assert_eq!(lib.songs_by_id(&["tr-1".to_string()]).unwrap()[0].title, part, "as every reader reads it");
        let found = |q: &str| -> i64 { lib.writer_for_tests().query_row("SELECT count(*) FROM songs_fts WHERE songs_fts MATCH ?1", [q], |r| r.get(0)).unwrap() };
        assert_eq!(found("title:adagio"), 1, "by the work's words");
        assert_eq!(found("title:\"piano concerto\""), 1, "and by the file's");
        // The served check hands them over with the other kept facts.
        let served = cratarr_test_utils::code::production(include_str!("../../../served/src/serve/mod.rs"));
        assert_eq!(served.matches(["self.library.set_work", "_titles("].concat().as_str()).count(), 1);
    }

    /// `before` built whole, then brought to `after` where it changed; against `after` built whole. The folders built
    /// again.
    fn same_as_whole(before: &[FolderRows], after: &[FolderRows], facts: impl Fn(&Library)) -> usize {
        let rules = FolderRules::default();
        let step = Library::open(None).unwrap();
        step.build(before, &rules).unwrap();
        facts(&step);
        step.credit_in_tests(after, &rules);
        let n = step.update_rows(&with_records(after, &rules), &rules, &Covers::new()).unwrap();
        let whole = Library::open(None).unwrap();
        facts(&whole);
        whole.build(after, &rules).unwrap();
        let (a, b) = (dump(&step), dump(&whole));
        for (x, y) in a.iter().zip(&b) {
            assert_eq!(x, y, "built again where it changed, against built whole");
        }
        assert_eq!(a.len(), b.len());
        n
    }

    fn with(mut f: Vec<FolderRows>, change: impl FnOnce(&mut Vec<ServedRow>)) -> Vec<FolderRows> {
        change(&mut f[0].rows);
        f
    }

    #[test]
    fn nothing_changed_builds_nothing_again() {
        assert_eq!(same_as_whole(&sample(), &sample(), |_| {}), 0);
    }

    #[test]
    fn a_retagged_track_builds_its_album_again_and_nothing_else() {
        let after = with(sample(), |rows| tag(&mut rows[1], "genre", "Electronic; Trip Hop"));
        assert_eq!(same_as_whole(&sample(), &after, |_| {}), 1);
        // A new album artist: the old artist gone.
        let after = with(sample(), |rows| {
            tag(&mut rows[2], "artist", "Orbital");
            tag(&mut rows[2], "albumartist", "Orbital");
        });
        assert_eq!(same_as_whole(&sample(), &after, |_| {}), 1);
    }

    /// As the catalogue has it, a retag changes an album's group and its record stays: `with_records` alone would give it
    /// another by hash, and these two retags would never meet a group new to a known record.
    #[test]
    fn a_retag_keeps_its_record_and_builds_as_a_whole_build_would() {
        let kinds = [(0, Kind::Main)];
        let before = || vec![in_folder(0, copy_rows(1, "A/Album", 5, "FLAC", 900))];
        let genre = with(before(), |rows| tag(&mut rows[1], "genre", "Electronic; Trip Hop"));
        assert_eq!(same_as_whole_in(&kinds, &before(), &genre), 1);
        let renamed = with(before(), |rows| {
            for r in rows.iter_mut() {
                tag(r, "artist", "Orbital");
                tag(r, "albumartist", "Orbital");
            }
        });
        assert_eq!(same_as_whole_in(&kinds, &before(), &renamed), 1);
        let lib = built_with(&kinds, &renamed);
        assert_eq!(lib.writer_for_tests().query_row("SELECT id FROM albums", [], |r| r.get::<_, String>(0)).unwrap(), "al-5", "a new group, the same record");
    }

    #[test]
    fn files_that_come_go_or_move_are_built_as_a_whole_build_would() {
        let new_one = |rows: &mut Vec<ServedRow>| {
            rows.push(row(4, "Björk/Homogenic (1997)/03 Unravel.flac", &[
                ("title", "Unravel"),
                ("artist", "Björk"),
                ("albumartist", "Björk"),
                ("album", "Homogenic"),
                ("tracknumber", "03"),
                ("genre", "Electronic"),
            ]))
        };
        assert_eq!(same_as_whole(&sample(), &with(sample(), new_one), |_| {}), 1);
        assert_eq!(same_as_whole(&sample(), &with(sample(), |rows| drop(rows.remove(0))), |_| {}), 1);
        // The Orb's album moved to another folder: the old one empty, the new one new.
        let moved = with(sample(), |rows| rows[2].rel = "The Orb/Adventures Beyond (1991)/01 Little Fluffy Clouds.mp3".into());
        assert_eq!(same_as_whole(&sample(), &moved, |_| {}), 2);
        // A whole album gone, and its artist with it; a new album by a new artist.
        let swapped = with(sample(), |rows| {
            rows.remove(2);
            rows.push(row(9, "New Order/Movement (1981)/01 Dreams Never End.flac", &[("title", "Dreams Never End"), ("artist", "New Order"), ("album", "Movement")]));
        });
        assert_eq!(same_as_whole(&sample(), &swapped, |_| {}), 2);
    }

    #[test]
    fn an_album_over_two_folders_is_built_again_whole() {
        let two_discs = |disc2: &str| {
            with(sample(), |rows| {
                for (t, d, title) in [(5, "CD1", "Hunter"), (6, "CD2", disc2)] {
                    rows.push(row(t, &format!("Björk/Live Box/{d}/01 {title}.flac"), &[
                        ("title", title),
                        ("artist", "Björk"),
                        ("albumartist", "Björk"),
                        ("album", "Live Box"),
                        ("discnumber", if d == "CD1" { "1" } else { "2" }),
                    ]));
                }
            })
        };
        // One file of the second disc changed: both discs' folders built again (the album's songs are in both).
        assert_eq!(same_as_whole(&two_discs("Jóga"), &two_discs("Jóga (Live)"), |_| {}), 2);
    }

    #[test]
    fn an_albums_kept_facts_build_it_again() {
        let none = with(sample(), |rows| rows[2].tags.retain(|(n, _)| n != "genre"));
        let orb = || {
            let lib = Library::open(None).unwrap();
            lib.build(&none, &FolderRules::default()).unwrap();
            let db = lib.writer_for_tests();
            db.query_row("SELECT id FROM albums WHERE name LIKE 'Adventures%'", [], |r| r.get::<_, String>(0)).unwrap()
        };
        let key = orb();
        let step = Library::open(None).unwrap();
        step.build(&none, &FolderRules::default()).unwrap();
        // Discogs' genres for it came, and an earlier added date.
        step.set_extra_genres(HashMap::from([(key.clone(), vec!["Ambient House".to_string()])]));
        step.set_added(HashMap::from([(key.clone(), 1_600_000_000)]));
        assert_eq!(step.update_rows(&with_records(&none, &FolderRules::default()), &FolderRules::default(), &Covers::new()).unwrap(), 1, "{key}");
        let whole = Library::open(None).unwrap();
        whole.set_extra_genres(HashMap::from([(key.clone(), vec!["Ambient House".to_string()])]));
        whole.set_added(HashMap::from([(key, 1_600_000_000)]));
        whole.build(&none, &FolderRules::default()).unwrap();
        assert_eq!(dump(&step), dump(&whole));
    }

    /// FINDINGS-SF: the words store's genres, handed after a build, build again the albums whose genres they change (theirs and
    /// their songs'), a step's build as a whole one's: no wait for a build of the whole library (a library added) to show them.
    #[test]
    fn the_words_stores_genres_build_their_albums_again() {
        let lib = Library::open(None).unwrap();
        lib.build(&sample(), &FolderRules::default()).unwrap();
        let key: String = lib.writer_for_tests().query_row("SELECT id FROM albums WHERE name LIKE 'Adventures%'", [], |r| r.get(0)).unwrap();
        let song: String = lib.writer_for_tests().query_row("SELECT id FROM songs WHERE album_id = ?1 ORDER BY id LIMIT 1", [&key], |r| r.get(0)).unwrap();
        let genres = |lib: &Library| {
            lib.set_store_genres(StoreGenres {
                albums: HashMap::from([(key.clone(), AlbumGenres { genres: vec!["Electronic".to_string()], songs: BTreeMap::from([(song.clone(), vec!["Ambient".to_string()])]) })]),
            })
        };
        assert_eq!(same_as_whole(&sample(), &sample(), genres), 1, "that album alone");
        genres(&lib);
        lib.update_rows(&with_records(&sample(), &FolderRules::default()), &FolderRules::default(), &Covers::new()).unwrap();
        let db = lib.writer_for_tests();
        let album: String = db.query_row("SELECT genres FROM albums WHERE id = ?1", [&key], |r| r.get(0)).unwrap();
        let first: String = db.query_row("SELECT genres FROM songs WHERE id = ?1", [&song], |r| r.get(0)).unwrap();
        assert!(album.contains("Electronic") && first.contains("Ambient"), "the store's: {album} / {first}");
    }

    /// FINDINGS-SF: the words store's genres as last handed are the library's own across a start, so the builds before the store's
    /// next build keep them: never the files' for a while, every album built again twice, at each start.
    #[test]
    fn the_words_stores_genres_are_kept_across_a_start() {
        let d = std::env::temp_dir().join(format!("cratarr-store-genres-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("library.sqlite");
        let handed = StoreGenres { albums: HashMap::from([("al-1".to_string(), AlbumGenres { genres: vec!["Dance".to_string()], ..AlbumGenres::default() })]) };
        let lib = Library::open(Some(&file)).unwrap();
        lib.build(&sample(), &FolderRules::default()).unwrap();
        lib.set_store_genres(handed.clone());
        drop(lib);
        let lib = Library::open(Some(&file)).unwrap();
        assert_eq!(lib.store_genres_print(), handed.print(), "kept from before the start");
        drop(lib);
        std::fs::remove_dir_all(&d).ok();
    }

    /// C32: a build of some folders and a whole one read every kept fact by the record, so a fact set between them builds the same
    /// album both ways, for each kind of fact: an old hash left behind would show in one and not the other.
    #[test]
    fn same_as_whole_with_every_fact_by_the_record() {
        let none = with(sample(), |rows| rows[2].tags.retain(|(n, _)| n != "genre"));
        let lib = Library::open(None).unwrap();
        lib.build(&none, &FolderRules::default()).unwrap();
        let key: String = lib.writer_for_tests().query_row("SELECT id FROM albums WHERE name LIKE 'Adventures%'", [], |r| r.get(0)).unwrap();
        let facts = |lib: &Library| {
            lib.set_extra_genres(HashMap::from([(key.clone(), vec!["Ambient House".to_string()])]));
            lib.set_added(HashMap::from([(key.clone(), 1_600_000_000)]));
            lib.set_release_types(HashMap::from([(format!("dc:{key}"), (Some("album".to_string()), vec!["live".to_string()]))]));
            lib.set_incomplete(HashMap::from([(key.clone(), Whole { tracks: 9, duration_ms: None, longest_ms: None })]));
            lib.set_overrides(HashMap::from([(key.clone(), Overrides { year: Some(1991), ..Overrides::default() })]));
        };
        assert_eq!(same_as_whole(&none, &none, facts), 1, "that album alone");
        facts(&lib);
        lib.build(&none, &FolderRules::default()).unwrap();
        let (year, kind, whole): (i64, String, i64) = lib.writer_for_tests().query_row("SELECT year, secondary, whole_tracks FROM albums WHERE id = ?1", [&key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!((year, kind.as_str(), whole), (1991, "live", 9), "each of them read");
    }

    #[test]
    fn new_analyses_build_their_albums_again() {
        let analysed = with(sample(), |rows| {
            rows[0].analysis = Some(crate::catalogue::RowAnalysis { track_gain_db: -7.5, track_peak: 0.98, bpm: Some(92.0), album: Some((-7.0, 0.99)) })
        });
        assert_eq!(same_as_whole(&sample(), &analysed, |_| {}), 1);
    }

    /// A catalogue on a folder of its own, for a test named `name`.
    fn catalogue_in(name: &str) -> (std::path::PathBuf, crate::catalogue::Catalogue) {
        let root = std::env::temp_dir().join(format!("cratarr-records-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        std::fs::create_dir_all(&root).unwrap();
        let cat = crate::catalogue::Catalogue::open(None, vec![root.clone()]).unwrap();
        (root, cat)
    }

    /// These files, (path, album, title), as the catalogue holds them once read and identified.
    fn add_files(cat: &crate::catalogue::Catalogue, root: &Path, files: &[(&str, &str, &str)]) {
        add_files_to(cat, 0, root, files);
    }

    /// SCENARIOS-S4 S4.14 (red first): built from the catalogue's marks, only the folders that changed read, the library is the
    /// library built whole, one kind of change each: a tag edited, a file added, one gone, an analysis read, a placing made, a
    /// track's copy given to a file in the other folder (whether another holds it); each a build from the marks but the new file's
    /// (its track has no record yet: `assign_records` reads every copy, so that build compares every row as before) and the
    /// track's copy's (its album another release holding G's record, a stray to split, `assign_records`' too).
    #[test]
    fn built_from_the_marks_is_built_whole() {
        let (root, _) = catalogue_in("s414-a");
        let (other, _) = catalogue_in("s414-b");
        let cat = crate::catalogue::Catalogue::open(None, vec![root.clone(), other.clone()]).unwrap();
        let albums = ["A", "B", "C", "D", "E", "F", "G", "H"];
        let files: Vec<(String, String, String)> =
            albums.iter().flat_map(|a| [(format!("{a}/01 One.flac"), a.to_string(), "One".to_string()), (format!("{a}/02 Two.flac"), a.to_string(), "Two".to_string())]).collect();
        let refs: Vec<(&str, &str, &str)> = files.iter().map(|(r, a, t)| (r.as_str(), a.as_str(), t.as_str())).collect();
        add_files(&cat, &root, &refs);
        add_files_to(&cat, 1, &other, &[("Z/01 One.flac", "Z", "One")]);
        let lib = Library::open(None).unwrap();
        build_now(&lib, &cat);
        // What a build from the marks asks before it trusts them, each on its own.
        let roots: Vec<(cratarr_domain::ids::FolderKey, String)> = cat.folders().iter().map(|(folder, root)| (folder, root.display().to_string())).collect();
        let now = context(&cat.generation(), &roots, &lib.kinds(), &FolderRules::default()).unwrap();
        assert!(lib.built_from_marks(), "built once, from the marks on");
        assert_eq!(lib.built_context(), Some(now), "the context it was built at");
        assert!(!cat.records_unsettled_held(), "every record its files hold settled by the first build");
        assert_eq!(cat.changed_files().unwrap().files, Vec::<(i64, String)>::new(), "what the first build wrote itself built, its marks cleared");
        let same_as_whole = |what: &str, from_marks: bool| {
            let before = lib.marked_builds();
            build_now(&lib, &cat);
            assert_eq!(lib.marked_builds(), before + u64::from(from_marks), "{what}: built from the marks: {from_marks} ({:?})", lib.declined_marks());
            let whole = Library::open(None).unwrap();
            build_now(&whole, &cat);
            let (a, b) = (dump(&lib), dump(&whole));
            assert_eq!(a.len(), b.len(), "{what}");
            for (x, y) in a.iter().zip(&b) {
                assert_eq!(x, y, "{what}: built from the marks, against built whole");
            }
        };
        cat.tag_for_tests(FolderKey::of_row(0), "B/01 One.flac", &[("album", "B"), ("albumartist", "Artist"), ("title", "Uno")]);
        same_as_whole("a tag edited", true);
        add_files(&cat, &root, &[("C/03 Three.flac", "C", "Three")]);
        same_as_whole("a file added", false);
        std::fs::remove_file(root.join("D/02 Two.flac")).unwrap();
        cat.walk_all();
        same_as_whole("a file gone", true);
        cat.execute_for_tests(
            "INSERT INTO analysis (folder, rel, size, mtime, version, track_gain_db, track_peak, bpm, duration_secs, analysed_at)
             SELECT folder, rel, size, mtime, 1, -6.5, 0.9, 120.0, 200.0, 0 FROM files WHERE folder = 0 AND rel = 'E/01 One.flac'",
        );
        same_as_whole("an analysis read", true);
        cat.execute_for_tests(
            "INSERT INTO placements (folder, path, record, at) SELECT 0, 'F', record, 0 FROM tracks t JOIN files f ON f.track = t.id WHERE f.folder = 0 AND f.rel = 'F/01 One.flac'",
        );
        same_as_whole("a placing made", true);
        // What a build reads of a record besides its rows, written outside one (a lookup, a hand): its files marked.
        let record_of = |rel: &str| -> i64 {
            cat.db_for_tests().query_row("SELECT t.record FROM tracks t JOIN files f ON f.track = t.id WHERE f.folder = 0 AND f.rel = ?1", [rel], |r| r.get(0)).unwrap()
        };
        let h = record_of("H/01 One.flac");
        cat.execute_for_tests(&format!("INSERT INTO credits (record, source, ref, n, name, word, at) VALUES ({h}, 'musicbrainz', 'release:x', 0, 'Someone', 'performer', 0)"));
        same_as_whole("a source's credit kept", true);
        cat.execute_for_tests(&format!(
            "INSERT INTO record_credit_hand (record, position, artist, phrase, replaces, at) SELECT {h}, 0, id, NULL, '', 0 FROM artists ORDER BY id LIMIT 1"
        ));
        same_as_whole("a credit set by hand", true);
        let a = record_of("A/01 One.flac");
        cat.execute_for_tests(&format!(
            "INSERT INTO \"references\" (subject, source, kind, value, at, how) VALUES ('al-{a}', 'musicbrainz', 'release', 'c0000000-0000-4000-8000-000000000001', 0, 'hand')"
        ));
        same_as_whole("a release picked by hand", true);
        same_as_whole("nothing changed", true);
        assert_eq!(cat.changed_files().unwrap().files, Vec::<(i64, String)>::new(), "a build marks nothing of what it built");
        let track: i64 = cat.db_for_tests().query_row("SELECT track FROM files WHERE folder = 0 AND rel = 'G/01 One.flac'", [], |r| r.get(0)).unwrap();
        cat.give_track_for_tests(FolderKey::of_row(1), "Z/01 One.flac", track);
        same_as_whole("a track's copy in the other folder", false);
        assert_eq!(lib.declined_marks(), Some("a stray to split"), "Z, another release, holds G's record: assign_records' to settle");
        std::fs::remove_dir_all(&root).ok();
        std::fs::remove_dir_all(&other).ok();
    }

    /// S4.14's fallback (0.19.3's list, red first): albums joined by copies of one another's tracks, a chain longer than a build
    /// from the marks follows (compilations, a deluxe edition beside its standard). One changed at the chain's end is built by
    /// comparing every row instead, as an album that cannot be built alone is built whole; never a failed build that keeps its
    /// marks and fails the same way at every build after.
    #[test]
    fn a_build_from_the_marks_past_their_reach_compares_every_row() {
        let (root, cat) = catalogue_in("s414-chain");
        let albums: Vec<String> = (1..=20).map(|n| format!("X{n:02}")).collect();
        let files: Vec<(String, String, String)> = albums
            .iter()
            .flat_map(|a| ["One", "Two", "Three", "Four"].into_iter().zip(1..).map(move |(t, n)| (format!("{a}/0{n} {t}.flac"), a.clone(), t.to_string())))
            .collect();
        let refs: Vec<(&str, &str, &str)> = files.iter().map(|(r, a, t)| (r.as_str(), a.as_str(), t.as_str())).collect();
        add_files(&cat, &root, &refs);
        let lib = Library::open(None).unwrap();
        build_now(&lib, &cat);
        // Each album's third or fourth file, by turns, a copy of the album before's at the same place: a chain of shared tracks,
        // each album its own record by its other three files. At one place in both, so no build moves the track (`record_places`).
        let track_of = |rel: &str| -> i64 { cat.db_for_tests().query_row("SELECT track FROM files WHERE folder = 0 AND rel = ?1", [rel], |r| r.get(0)).unwrap() };
        for (i, pair) in albums.windows(2).enumerate() {
            let file = ["03 Three.flac", "04 Four.flac"][i % 2];
            let copied = track_of(&format!("{}/{file}", pair[0]));
            cat.give_track_for_tests(FolderKey::of_row(0), &format!("{}/{file}", pair[1]), copied);
        }
        build_now(&lib, &cat);
        assert_eq!(cat.changed_files().unwrap().files, Vec::<(i64, String)>::new(), "the chain built, nothing of it left marked");
        cat.tag_for_tests(FolderKey::of_row(0), "X01/02 Two.flac", &[("album", "X01"), ("albumartist", "Artist"), ("title", "Dos")]);
        let (_, print) = lib.change(&cat, &FolderRules::default()).unwrap();
        let built = lib.build_from(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()), &cat, &FolderRules::default(), &print);
        assert!(built.is_ok(), "built by comparing every row: {built:?}");
        assert_eq!(lib.declined_marks(), Some("the build from the marks failed"));
        assert_eq!(cat.changed_files().unwrap().files, Vec::<(i64, String)>::new(), "its marks cleared, so the next build does not fail the same way");
        let whole = Library::open(None).unwrap();
        build_now(&whole, &cat);
        let (a, b) = (dump(&lib), dump(&whole));
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(&b) {
            assert_eq!(x, y, "built by comparing every row, against built whole");
        }
        std::fs::remove_dir_all(&root).ok();
    }

    /// Every album's folders as the catalogue reads them now: what a build gives `assign_records`.
    fn albums_now(cat: &crate::catalogue::Catalogue) -> Vec<crate::catalogue::AlbumCopy> {
        let folders: Vec<FolderRows> = cat.folders().iter().map(|(folder, root)| FolderRows { folder, root: root.display().to_string(), rows: cat.served_rows(folder).unwrap() }).collect();
        album_copies(&folders, &FolderRules::default())
    }

    /// An album knows the hashes 0.15 served it by, and of a folder that disagrees, the one the folder was settled to: the map is
    /// made of nothing else, so a wrong one reads as an old row that matched nothing.
    #[test]
    fn an_album_knows_the_ids_it_had_whatever_its_files_disagree_on() {
        let (roots, cat, _) = two_kept("old-ids");
        add_files_to(&cat, 1, &roots[1], &[("A/01 One.flac", "Most", "One"), ("A/02 Two.flac", "Most", "Two"), ("A/03 Odd.flac", "Odd", "Three")]);
        let albums = albums_now(&cat);
        let album = &albums[0];
        assert_eq!(albums.len(), 1, "one folder, one album");
        let by = album_pid_for_tests("Most", "Artist");
        assert_eq!((album.folder.number(), album.pid.as_str()), (1, by.as_str()), "the first track by place says Most, and so does the album");
        assert_eq!(album.old_id, ids::album_at(&by, cratarr_domain::ids::FolderKey::of_row(1)));
        assert_eq!(album.old_base, ids::album_at(&by, cratarr_domain::ids::FolderKey::of_row(0)));

        // The first by place is the odd one out: the pid is still the album's.
        cat.tag_for_tests(FolderKey::of_row(1), "A/01 One.flac", &[("album", "Odd"), ("albumartist", "Artist"), ("title", "One")]);
        cat.tag_for_tests(FolderKey::of_row(1), "A/03 Odd.flac", &[("album", "Most"), ("albumartist", "Artist"), ("title", "Three")]);
        cat.tag_for_tests(FolderKey::of_row(1), "A/02 Two.flac", &[("album", "Most"), ("albumartist", "Artist"), ("title", "Two")]);
        let albums = albums_now(&cat);
        assert_eq!((albums[0].pid.as_str(), albums[0].old_id.as_str()), (by.as_str(), ids::album_at(&by, cratarr_domain::ids::FolderKey::of_row(1)).as_str()));
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// What `ids::album` hashes, from an album's title and artist alone.
    fn album_pid_for_tests(album: &str, artist: &str) -> String {
        let file = row(1, "A/01.flac", &[("album", album)]);
        ids::album_pid(|t| file.first(t), artist)
    }

    /// CR13, read from a real catalogue: what no list shows comes under the id it was served by, its files named as they lie.
    #[test]
    fn the_first_albums_are_what_the_lists_show_and_what_can_come_back() {
        let (roots, cat, _) = two_kept("first-albums");
        add_files_to(&cat, 0, &roots[0], &[("Here/01 One.flac", "Here", "One")]);
        add_files_to(&cat, 1, &roots[1], &[("Away/01 One.flac", "Away", "One")]);
        cat.mark_trashed(FolderKey::of_row(1), "Away", "token").unwrap();
        let found = first_albums(&cat, &FolderRules::default()).unwrap();
        assert_eq!(found.served.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Here"]);
        assert_eq!(found.unserved.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Away"]);
        let away = &found.unserved[0];
        let by = album_pid_for_tests("Away", "Artist");
        assert_eq!((away.folder.number(), away.old_id.as_str(), away.old_base.as_str()), (1, ids::album_at(&by, cratarr_domain::ids::FolderKey::of_row(1)).as_str(), ids::album_at(&by, cratarr_domain::ids::FolderKey::of_row(0)).as_str()));
        assert_eq!(away.files, [(1, ".cratarr-trash/token/01 One.flac".to_string())]);
        assert!(found.names.contains("Artist"));

        // A folder out of use: its rows lie under a negative id, and its albums were known by the one it had.
        let track = cat.track_of(FolderKey::of_row(0), "Here/01 One.flac");
        cat.set_folders(vec![roots[1].clone()]).unwrap();
        let found = first_albums(&cat, &FolderRules::default()).unwrap();
        let parked = found.unserved.iter().find(|a| a.title == "Here").expect("what a parked folder held");
        let by = album_pid_for_tests("Here", "Artist");
        assert_eq!((parked.folder.number(), parked.old_id.as_str()), (0, ids::album_at(&by, cratarr_domain::ids::FolderKey::of_row(0)).as_str()), "by the id it had");
        assert!(parked.files[0].0 < 0, "and it lies where the catalogue keeps it: {:?}", parked.files);
        assert_eq!(parked.tracks[0].0, track.unwrap());
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// CR13, through: an album in a trash at the first start has its record, and its Undo brings it back to it, so what names the
    /// album still does. With none it would come back as new, and all that stayed under its old id for good.
    #[test]
    fn an_album_undone_from_a_trash_comes_back_to_its_record() {
        let (roots, cat, lib) = two_kept("first-trash");
        add_files_to(&cat, 0, &roots[0], &[("Away/01 One.flac", "Away", "One"), ("Here/01 Two.flac", "Here", "Two")]);
        cat.mark_trashed(FolderKey::of_row(0), "Away", "token").unwrap();
        cat.first_records(first_albums(&cat, &FolderRules::default()).unwrap(), &TWO_KEPT).unwrap();
        let old = ids::album_at(&album_pid_for_tests("Away", "Artist"), cratarr_domain::ids::FolderKey::of_row(0));
        let record = cat.named_now(old.as_str()).expect("the id it was served by leads to a record");
        build_now(&lib, &cat);
        assert!(lib.album(&record).unwrap().is_none(), "in a trash, it is listed nowhere");
        cat.unmark_trashed(FolderKey::of_row(0), "Away", "token").unwrap();
        build_now(&lib, &cat);
        assert_eq!(lib.album(&record).unwrap().map(|a| a.name).as_deref(), Some("Away"), "back on its record");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// `taken` on two libraries of these kinds: the two folders, the catalogue, the library, the album and Music's first track.
    fn a_record_in(name: &str, second: Kind) -> ([std::path::PathBuf; 2], crate::catalogue::Catalogue, Library, String, Option<i64>) {
        let (roots, cat, lib) = two_kept(name);
        lib.set_kinds(vec![(0, Kind::Main), (1, second)]);
        let album = taken(&roots, &cat, &lib);
        let track = cat.track_of(FolderKey::of_row(0), "A/01 One.flac");
        assert_eq!(track, cat.track_of(FolderKey::of_row(1), "A/01 One.flac"), "one set of tracks");
        (roots, cat, lib, album, track)
    }

    /// Music holds what it held: its id, its tracks and all that names them.
    fn stays_with_music(cat: &crate::catalogue::Catalogue, lib: &Library, album: &str, track: Option<i64>) {
        assert_eq!(cat.track_of(FolderKey::of_row(0), "A/01 One.flac"), track, "Music's file on its track");
        assert_eq!(lib.album_in(FolderKey::of_row(0), "A").unwrap().as_deref(), Some(album), "and Music's copy the record");
        assert_ne!(cat.track_of(FolderKey::of_row(1), "A/01 One.flac"), track, "the other copy left");
        assert_ne!(lib.album_in(FolderKey::of_row(1), "A").unwrap().as_deref(), Some(album));
    }

    /// CR18, the owner: who keeps a record goes by kind first, and track count decides only between copies of one kind. Nobody
    /// has checked an Incoming copy: with a track more it leaves, and what names the record stays on Music's files.
    #[test]
    fn a_kept_copy_keeps_its_record_from_an_incoming_copy_with_a_track_more() {
        let (roots, cat, lib, album, track) = a_record_in("kept-more", Kind::Incoming);
        add_files_to(&cat, 1, &roots[1], &[("A/03 Three.flac", "A", "Three")]);
        build_now(&lib, &cat);
        stays_with_music(&cat, &lib, &album, track);
    }

    /// CR18: one bad track removed from Music must not hand the album to Incoming.
    #[test]
    fn a_kept_copy_keeps_its_record_from_an_incoming_copy_when_a_file_left_it() {
        let (roots, cat, lib, album, track) = a_record_in("kept-less", Kind::Incoming);
        std::fs::remove_file(roots[0].join("A/02 Two.flac")).unwrap();
        cat.walk_all();
        cat.gone_long_ago_for_tests();
        cat.identify().unwrap();
        build_now(&lib, &cat);
        stays_with_music(&cat, &lib, &album, track);
    }

    /// CR18: Music gaining more than it held is no majority for it, and the Incoming copy still holding the record's files must
    /// not stop it being the record's by what is kept.
    #[test]
    fn a_kept_copy_that_gained_more_than_it_held_keeps_its_record_from_an_incoming_copy() {
        let (roots, cat, lib, album, track) = a_record_in("kept-grown", Kind::Incoming);
        add_files_to(&cat, 0, &roots[0], &[("A/03 Three.flac", "A", "Three"), ("A/04 Four.flac", "A", "Four"), ("A/05 Five.flac", "A", "Five")]);
        build_now(&lib, &cat);
        stays_with_music(&cat, &lib, &album, track);
    }

    /// CR18: one account's act must not rewrite what every account has.
    #[test]
    fn someones_own_copy_never_takes_a_record_from_music() {
        let (roots, cat, lib, album, track) = a_record_in("own-more", Kind::Own);
        add_files_to(&cat, 1, &roots[1], &[("A/03 Three.flac", "A", "Three")]);
        build_now(&lib, &cat);
        stays_with_music(&cat, &lib, &album, track);
    }

    /// Between copies of one kind the track count decides, as Q8 said, and CR18 leaves that as it was.
    #[test]
    fn of_two_copies_of_one_kind_the_one_with_more_keeps_the_record() {
        let (roots, cat, lib, album, track) = a_record_in("main-more", Kind::Main);
        add_files_to(&cat, 1, &roots[1], &[("A/03 Three.flac", "A", "Three")]);
        build_now(&lib, &cat);
        assert_eq!(cat.track_of(FolderKey::of_row(1), "A/01 One.flac"), track);
        assert_eq!(lib.album_in(FolderKey::of_row(1), "A").unwrap().as_deref(), Some(album.as_str()));
        assert_ne!(cat.track_of(FolderKey::of_row(0), "A/01 One.flac"), track);
    }

    /// The owner, 2026-11-07, on real rows: one record, one card, three tracks, the copy saying it holds one of them, and nothing for
    /// the next build to read.
    #[test]
    fn a_folder_of_the_very_same_release_is_a_copy_from_its_first_file() {
        let (roots, cat, lib, album) = a_copy_begun("begun", Kind::Incoming);
        assert_eq!(cat.track_of(FolderKey::of_row(1), "A/03 Three.flac"), cat.track_of(FolderKey::of_row(0), "A/03 Three.flac"), "the track it is");
        assert_eq!(lib.album_in(FolderKey::of_row(1), "A").unwrap().as_deref(), Some(album.as_str()), "a copy of the record");
        assert_eq!(one_number(&lib, "SELECT count(*) FROM albums"), 1, "one card");
        assert_eq!(lib.album(&album).unwrap().expect("the record").song_count, 3, "listing what it lists");
        let short: Vec<(i64, i64, bool)> = lib.writer_for_tests().prepare("SELECT folder, tracks, short FROM copies ORDER BY folder").unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect();
        assert_eq!(short, [(0, 3, false), (1, 1, true)]);
        assert!(albums_now(&cat).iter().all(|a| !a.split), "nothing left to settle");
        assert_eq!(build_now(&lib, &cat), (false, 0));
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// Its last file in, it is a copy like any other: whole, and on the record's tracks, each its own.
    #[test]
    fn a_copy_all_there_counts_as_whole() {
        let (roots, cat, lib, album) = a_copy_begun("whole", Kind::Main);
        add_release_to(&cat, 1, &roots[1], &[("A/01 One.flac", "One")]);
        build_now(&lib, &cat);
        add_release_to(&cat, 1, &roots[1], &[("A/02 Two.flac", "Two")]);
        build_now(&lib, &cat);
        for rel in ["A/01 One.flac", "A/02 Two.flac", "A/03 Three.flac"] {
            assert_eq!(cat.track_of(FolderKey::of_row(1), rel), cat.track_of(FolderKey::of_row(0), rel), "{rel}");
        }
        assert_eq!(lib.copies_of(&album).unwrap().iter().map(|c| c.short).collect::<Vec<_>>(), [false, false]);
        assert_eq!(one_number(&lib, "SELECT count(*) FROM albums"), 1);
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// A build of some folders writes what a whole build writes: a copy's word on itself goes with the record, as every copy of it is written.
    #[test]
    fn a_copy_says_it_is_short_however_it_was_built() {
        let (roots, cat, lib, album) = a_copy_begun("built", Kind::Incoming);
        let whole = Library::open(None).unwrap();
        whole.set_kinds(lib.kinds());
        build_now(&whole, &cat);
        let read = |l: &Library| l.copies_of(&album).unwrap().iter().map(|c| (c.folder, c.short)).collect::<Vec<_>>();
        assert_eq!(read(&lib), read(&whole));
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// What a record says, as every list reads it: (year, genre, release).
    fn says(lib: &Library, album: &str) -> (Option<u32>, Option<String>, Option<String>) {
        let a = lib.album(album).unwrap().expect("the record");
        (a.year, a.genre, a.music_brainz_id)
    }

    /// These tags on the files of `folder`, as `add_files_to` left them but for what is added.
    fn tagged(cat: &crate::catalogue::Catalogue, folder: i64, tags: &[(&str, &str)]) {
        for (rel, album, title) in ONE_TWO {
            let tags: Vec<(&str, &str)> = [("album", album), ("albumartist", "Artist"), ("title", title)].into_iter().chain(tags.iter().copied()).collect();
            cat.tag_for_tests(FolderKey::of_row(folder), rel, &tags);
        }
    }

    /// The owner, 2026-11-07: a person's own copy never changes what others see. Saying more than Music's, a year, a genre, a release,
    /// it says none of it for the record, and the record reads as it did before that copy came.
    #[test]
    fn someones_own_copy_says_nothing_of_a_record_in_a_main_library() {
        let (roots, cat, lib, album, _) = a_record_in("own-says", Kind::Own);
        let before = says(&lib, &album);
        assert_eq!(before, (None, None, None), "Music's says none of it");
        tagged(&cat, 1, &[("date", "1999"), ("genre", "Own Word"), ("musicbrainz_albumid", "own-release")]);
        build_now(&lib, &cat);
        assert_eq!(says(&lib, &album), before);
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// R4: a retag shows in the record's references at the next build, its tracks settled as they were (no album needs a
    /// record, so `assign_records` does not run): the release its files name now is its `files` reference, and the one they
    /// named before is let go of.
    #[test]
    fn a_retagged_album_lets_go_of_its_old_release() {
        let (roots, cat, lib, album, _) = a_record_in("retagged", Kind::Incoming);
        let (old, new) = ("00000000-0000-4000-8000-000000000001", "00000000-0000-4000-8000-000000000002");
        let refs = || -> Vec<(String, String, String)> { cat.references_of(&album).unwrap().into_iter().map(|(r, row)| (r.kind, r.value, row.how)).collect() };
        let release = |id: &str| vec![("release".to_string(), id.to_string(), "files".to_string())];
        for folder in [0, 1] {
            tagged(&cat, folder, &[("musicbrainz_albumid", old)]);
        }
        build_now(&lib, &cat);
        assert!(!cat.records_unsettled() && albums_now(&cat).iter().all(|a| !a.split), "no album needs a record");
        assert_eq!(refs(), release(old), "tagged after its record was given");
        for folder in [0, 1] {
            tagged(&cat, folder, &[("musicbrainz_albumid", new)]);
        }
        build_now(&lib, &cat);
        assert_eq!(refs(), release(new), "the release named before let go of");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// What a main library says stands over anything else's.
    #[test]
    fn a_main_library_decides_over_every_other_copy() {
        for second in [Kind::Own, Kind::Incoming] {
            let (roots, cat, lib, album, _) = a_record_in("main-says", second);
            tagged(&cat, 0, &[("date", "2001"), ("genre", "Music's Word"), ("musicbrainz_albumid", "music-release")]);
            tagged(&cat, 1, &[("date", "1999"), ("genre", "Other Word"), ("musicbrainz_albumid", "other-release")]);
            build_now(&lib, &cat);
            assert_eq!(says(&lib, &album), (Some(2001), Some("Music's Word".to_string()), Some("music-release".to_string())), "{second:?}");
            roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
        }
    }

    /// Incoming is nobody's own: where Music says nothing its copy still fills in, as a record must not lack a year for that.
    #[test]
    fn an_incoming_copy_still_fills_in_what_a_main_library_does_not_say() {
        let (roots, cat, lib, album, _) = a_record_in("incoming-says", Kind::Incoming);
        tagged(&cat, 1, &[("date", "1999"), ("genre", "Its Word"), ("musicbrainz_albumid", "its-release")]);
        build_now(&lib, &cat);
        assert_eq!(says(&lib, &album), (Some(1999), Some("Its Word".to_string()), Some("its-release".to_string())));
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// Only in people's own music the first copy added decides: the second person's, better or saying more, changes nothing, in the
    /// later library or the earlier one, as the libraries' order is not when a copy came.
    #[test]
    fn of_a_record_only_in_peoples_own_music_the_first_copy_added_decides() {
        for (first, second) in [(0, 1), (1, 0)] {
            let (roots, cat, lib) = two_kept("first-says");
            lib.set_kinds(vec![(0, Kind::Own), (1, Kind::Own)]);
            add_files_to(&cat, first, &roots[first as usize], &ONE_TWO);
            cat.came_for_tests(FolderKey::of_row(first), 100);
            tagged(&cat, first, &[("date", "2001")]);
            build_now(&lib, &cat);
            let album = lib.album_in(FolderKey::of_row(first), "A").unwrap().expect("a record");
            add_files_to(&cat, second, &roots[second as usize], &ONE_TWO);
            cat.came_for_tests(FolderKey::of_row(second), 200);
            tagged(&cat, second, &[("date", "1999"), ("genre", "Later Word"), ("musicbrainz_albumid", "later-release")]);
            build_now(&lib, &cat);
            assert_eq!(lib.album_in(FolderKey::of_row(second), "A").unwrap().as_deref(), Some(album.as_str()), "one record");
            assert_eq!(says(&lib, &album), (Some(2001), None, None), "first folder {first}");
            roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
        }
    }

    #[test]
    fn a_copy_takes_its_records_tracks_and_the_record_lists_them_once() {
        let (roots, cat, lib) = two_kept("take");
        let album = taken(&roots, &cat, &lib);
        assert_eq!(cat.track_of(FolderKey::of_row(1), "A/02 Two.flac"), cat.track_of(FolderKey::of_row(0), "A/02 Two.flac"), "the second copy's file on the first's track");
        assert_eq!(lib.counts().unwrap().0, 2, "no track twice");
        assert_eq!(lib.album(&album).unwrap().expect("one album").song_count, 2);
        assert_eq!(one_number(&lib, "SELECT count(*) FROM copies"), 2);
        assert_eq!(one_number(&lib, "SELECT count(*) FROM copy_files"), 4);
        assert!(albums_now(&cat).iter().all(|a| !a.split), "settled: nothing for the next build to read");
        assert_eq!(build_now(&lib, &cat), (false, 0), "built with its tracks: nothing to build again");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// N3 where the file joined its album's record first, as a track Cratarr wrote does: nothing lacks a record, and only the
    /// two copies' ids say there is a track to take. Left alone the record lists a track more.
    #[test]
    fn a_fresh_file_in_a_copy_is_taken_at_the_next_build() {
        let (roots, cat, lib) = two_kept("fresh");
        let three = [("A/01 One.flac", "A", "One"), ("A/02 Two.flac", "A", "Two"), ("A/03 Three.flac", "A", "Three")];
        add_files_to(&cat, 0, &roots[0], &three);
        build_now(&lib, &cat);
        add_files_to(&cat, 1, &roots[1], &three);
        build_now(&lib, &cat);
        let track = cat.track_of(FolderKey::of_row(0), "A/03 Three.flac");
        assert_eq!(cat.track_of(FolderKey::of_row(1), "A/03 Three.flac"), track);
        // Replaced under another name, with no artist to pair the two by: a fresh id.
        std::fs::remove_file(roots[1].join("A/03 Three.flac")).unwrap();
        add_files_to(&cat, 1, &roots[1], &[("A/03 Replaced.flac", "A", "Three")]);
        assert_ne!(cat.track_of(FolderKey::of_row(1), "A/03 Replaced.flac"), track);
        lib.update_files(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()), &cat, &FolderRules::default(), &[roots[1].join("A/03 Replaced.flac")]).unwrap();
        assert!(!cat.records_unsettled(), "it joined its album's record");
        build_now(&lib, &cat);
        assert_eq!(cat.track_of(FolderKey::of_row(1), "A/03 Replaced.flac"), track);
        assert_eq!(lib.counts().unwrap().0, 3, "not a track more");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// Q8 on a real build: two albums, the one with the track added under the record's id, every track served, and a pass
    /// with nothing left to settle.
    #[test]
    fn a_track_added_to_one_of_two_copies_is_two_records() {
        let (roots, cat, lib) = two_kept("added");
        let album = taken(&roots, &cat, &lib);
        let first = cat.track_of(FolderKey::of_row(0), "A/01 One.flac");
        add_files_to(&cat, 1, &roots[1], &[("A/03 Three.flac", "A", "Three")]);
        build_now(&lib, &cat);
        assert_eq!(one_number(&lib, "SELECT count(*) FROM albums"), 2);
        assert_eq!(lib.album(&album).unwrap().expect("the copy with more tracks keeps it").song_count, 3);
        assert_eq!(lib.album_in(FolderKey::of_row(1), "A").unwrap().as_deref(), Some(album.as_str()));
        assert_eq!(cat.track_of(FolderKey::of_row(1), "A/01 One.flac"), first, "and its tracks");
        assert_ne!(cat.track_of(FolderKey::of_row(0), "A/01 One.flac"), first, "the other takes tracks of its own");
        assert_ne!(lib.album_in(FolderKey::of_row(0), "A").unwrap().as_deref(), Some(album.as_str()));
        assert_eq!(lib.counts().unwrap().0, 5, "every file served");
        assert!(albums_now(&cat).iter().all(|a| !a.split));
        assert_eq!(build_now(&lib, &cat), (false, 0));
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// m1: t1, t2 shared with an album of the lower record, t3, t4 free on the higher. The catalogue gave the album the higher
    /// record, and a list must serve it so, or `split` would stay true and every build read it all again.
    #[test]
    fn an_album_is_served_as_the_record_the_catalogue_gave_it() {
        let (root, cat) = catalogue_in("one-vote");
        add_files(&cat, &root, &[("Low/01 One.flac", "Low", "One"), ("Low/02 Two.flac", "Low", "Two")]);
        add_files(&cat, &root, &[("High/03 Three.flac", "High", "Three"), ("High/04 Four.flac", "High", "Four")]);
        let lib = Library::open(None).unwrap();
        build_now(&lib, &cat);
        let (low, high) = (record_at(&cat, "Low/01 One.flac").unwrap(), record_at(&cat, "High/03 Three.flac").unwrap());
        assert!(low < high, "the lower record would win a tie");
        // Two of the higher's files moved into a folder with two of the lower's, those being another file of its tracks.
        std::fs::create_dir_all(root.join("Mix")).unwrap();
        for name in ["03 Three.flac", "04 Four.flac"] {
            std::fs::rename(root.join("High").join(name), root.join("Mix").join(name)).unwrap();
        }
        add_files(&cat, &root, &[("Mix/01 Again.flac", "Mix", "One"), ("Mix/02 Again.flac", "Mix", "Two")]);
        for (name, title) in [("03 Three.flac", "Three"), ("04 Four.flac", "Four")] {
            cat.tag_for_tests(FolderKey::of_row(0), &format!("Mix/{name}"), &[("album", "Mix"), ("albumartist", "Artist"), ("title", title)]);
        }
        let shared = ["Low/01 One.flac", "Low/02 Two.flac"].map(|rel| cat.track_of(FolderKey::of_row(0), rel));
        cat.set_tracks(&[((0, "Mix/01 Again.flac".to_string()), shared[0]), ((0, "Mix/02 Again.flac".to_string()), shared[1])]).unwrap();
        build_now(&lib, &cat);
        let served: Vec<String> = lib.albums_of_files(&[(0, "Mix/03 Three.flac".to_string())]).unwrap();
        assert_eq!(served, [ids::record(high)], "what `Held::vote` says, not the lower of a tie");
        assert!(albums_now(&cat).iter().all(|a| !a.split), "nothing left to settle");
        std::fs::remove_dir_all(&root).ok();
    }

    /// A file's artist tags as a person's tagger leaves them, read back by the next pass.
    fn credit(cat: &crate::catalogue::Catalogue, rel: &str, album: &str, artist: &str, title: &str) {
        cat.tag_for_tests(FolderKey::of_row(0), rel, &[("album", album), ("albumartist", artist), ("artist", artist), ("title", title)]);
    }

    fn served_artists(lib: &Library) -> Vec<(String, String)> {
        lib.writer_for_tests().prepare("SELECT id, name FROM artists ORDER BY name").unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
    }

    /// An id for life (0.16): nothing a name goes through without becoming another name moves it. Spelt in capitals by a
    /// tagger, gone from the library, back again: what the user data holds under it still finds them.
    #[test]
    fn an_artist_keeps_its_id_across_a_rename_of_nothing() {
        let d = std::env::temp_dir().join(format!("cratarr-artist-for-life-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        let cat = crate::catalogue::Catalogue::open(None, vec![d.clone()]).unwrap();
        let lib = Library::open(None).unwrap();
        add_files(&cat, &d, &[("A/01 a.flac", "Early", "One"), ("B/01 b.flac", "Later", "Two")]);
        credit(&cat, "A/01 a.flac", "Early", "Salt Meridian", "One");
        credit(&cat, "B/01 b.flac", "Later", "Orbit Lane", "Two");
        build_now(&lib, &cat);
        let id = cat.artist_of("Salt Meridian").unwrap().expect("an id, given by the build");
        assert_eq!(id, cat.artist_of("salt meridian").unwrap().unwrap());
        let served = ids::artist(id);
        assert!(served.starts_with("ar-") && served[3..].parse::<i64>().is_ok(), "{served}");
        assert!(served_artists(&lib).contains(&(served.clone(), "Salt Meridian".to_string())));

        credit(&cat, "A/01 a.flac", "Early", "SALT MERIDIAN", "One");
        build_now(&lib, &cat);
        assert!(served_artists(&lib).contains(&(served.clone(), "SALT MERIDIAN".to_string())), "the same id, as the files now spell them");

        credit(&cat, "A/01 a.flac", "Early", "Orbit Lane", "One");
        build_now(&lib, &cat);
        assert!(!served_artists(&lib).iter().any(|(a, _)| *a == served), "no file credits them");
        credit(&cat, "A/01 a.flac", "Early", "Salt Meridian", "One");
        build_now(&lib, &cat);
        assert!(served_artists(&lib).contains(&(served, "Salt Meridian".to_string())), "back on their id");
        std::fs::remove_dir_all(&d).ok();
    }

    /// A name first met in a build of some folders is given its id like any other, and what that build writes names it: songs,
    /// the album's artist and the artist's own row all agree, as a whole build would have them.
    #[test]
    fn a_new_name_in_a_build_of_one_folder_is_served_by_its_id() {
        let d = std::env::temp_dir().join(format!("cratarr-artist-partial-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        let cat = crate::catalogue::Catalogue::open(None, vec![d.clone()]).unwrap();
        let lib = Library::open(None).unwrap();
        add_files(&cat, &d, &[("A/01 a.flac", "Early", "One")]);
        build_now(&lib, &cat);
        add_files(&cat, &d, &[("A/01 a.flac", "Early", "One"), ("B/01 b.flac", "Later", "Two")]);
        credit(&cat, "B/01 b.flac", "Later", "Orbit Lane", "Two");
        let (whole, _) = build_now(&lib, &cat);
        assert!(!whole, "a build of the folder that came");
        let orbit = ids::artist(cat.artist_of("Orbit Lane").unwrap().unwrap());
        let of = |sql: &str| -> String { lib.writer_for_tests().query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(of("SELECT artist_id FROM albums WHERE name = 'Later'"), orbit);
        assert_eq!(of("SELECT artist_id FROM song_artists WHERE name = 'Orbit Lane'"), orbit);
        assert_eq!(of("SELECT artist_id FROM album_artists WHERE name = 'Orbit Lane'"), orbit);
        assert_eq!(of("SELECT id FROM artists WHERE name = 'Orbit Lane'"), orbit);
        std::fs::remove_dir_all(&d).ok();
    }

    /// Cratarr's own write builds at once by `update_files`, with no `build_from` before it: after a restart no id has been
    /// read yet, and a retag can bring a name no build has met. Either would stop the write from showing until the next pass.
    #[test]
    fn a_write_after_a_restart_finds_its_artists_and_gives_a_new_name_its_id() {
        let d = std::env::temp_dir().join(format!("cratarr-artist-write-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        let (root, file, rel) = (d.join("music"), d.join("library.sqlite"), "A/01 a.flac");
        let cat = crate::catalogue::Catalogue::open(None, vec![root.clone()]).unwrap();
        let lib = Library::open(Some(&file)).unwrap();
        add_files(&cat, &root, &[(rel, "Early", "One")]);
        build_now(&lib, &cat);
        drop(lib);

        let lib = Library::open(Some(&file)).unwrap();
        let wrote = |lib: &Library| lib.update_files(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()), &cat, &FolderRules::default(), &[root.join(rel)]).unwrap();
        cat.tag_for_tests(FolderKey::of_row(0), rel, &[("album", "Early"), ("albumartist", "Artist"), ("title", "One again")]);
        assert_eq!(wrote(&lib), 1, "a name built before");
        credit(&cat, rel, "Early", "Orbit Lane", "One again");
        assert_eq!(wrote(&lib), 1, "a name no build has met");
        let orbit = ids::artist(cat.artist_of("Orbit Lane").unwrap().unwrap());
        assert!(served_artists(&lib).contains(&(orbit, "Orbit Lane".to_string())));
        std::fs::remove_dir_all(&d).ok();
    }

    /// An album built again for a kept fact alone after a restart (`dirs_whose_facts_changed`, no file of it marked): its rows
    /// are read for that build, not among the marks', and a restart keeps no artist's id, so they are credited as they are read,
    /// as `update_files` credits its own (NAMES.25). A track artist of a compilation is settled by that id alone (its record's
    /// credit settles the album artist), so it was refused with "<name> has no id", and an Undo of a cover with it.
    #[test]
    fn an_album_built_again_for_a_fact_after_a_restart_has_its_artists_ids() {
        let d = std::env::temp_dir().join(format!("cratarr-fact-restart-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        let (root, file) = (d.join("music"), d.join("library.sqlite"));
        let cat = crate::catalogue::Catalogue::open(None, vec![root.clone()]).unwrap();
        let lib = Library::open(Some(&file)).unwrap();
        add_files(&cat, &root, &[("A/01 One.flac", "A", "One"), ("B/01 One.flac", "B", "One")]);
        cat.tag_for_tests(FolderKey::of_row(0), "A/01 One.flac", &[("album", "A"), ("albumartist", "Various Artists"), ("artist", "Tape Club"), ("title", "One")]);
        build_now(&lib, &cat);
        assert!(served_artists(&lib).iter().any(|(_, name)| name == "Tape Club"), "the track's own artist served, by its id");
        drop(lib);

        let lib = Library::open(Some(&file)).unwrap();
        let a: String = lib.writer_for_tests().query_row("SELECT id FROM albums WHERE name = 'A'", [], |r| r.get(0)).unwrap();
        lib.set_added(HashMap::from([(a, 1)]));
        let (_, print) = lib.change(&cat, &FolderRules::default()).unwrap();
        let built = lib.build_from(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()), &cat, &FolderRules::default(), &print);
        assert!(built.is_ok(), "{built:?}");
        assert_eq!(lib.marked_builds(), 1, "built from the marks: {:?}", lib.declined_marks());
        assert_eq!(built.unwrap().1, 1, "A's folder alone");
        std::fs::remove_dir_all(&d).ok();
    }

    /// `build_from` gives every name its id: one without is a fault there, and must stop the write, not reach the lists.
    #[test]
    fn a_build_refuses_a_name_with_no_id() {
        let facts = Library::open(None).unwrap().facts();
        assert!(facts.artist("Nobody").unwrap_err().to_string().contains("Nobody"));
    }

    fn record_at(cat: &crate::catalogue::Catalogue, rel: &str) -> Option<i64> {
        cat.served_rows(FolderKey::of_row(0)).unwrap().iter().find(|r| r.rel == rel).expect("served").record
    }

    /// Built from rows read before the records were given, a new track would have none, and its row would print otherwise
    /// at the next pass and build again.
    #[test]
    fn a_retag_of_one_disc_keeps_every_track() {
        let (root, cat) = catalogue_in("one-disc");
        let files = [("X/Album/CD1/01 One.flac", "Album", "One"), ("X/Album/CD1/02 Two.flac", "Album", "Two"), ("X/Album/CD2/01 Three.flac", "Album", "Three"), ("X/Album/CD2/02 Four.flac", "Album", "Four")];
        add_files(&cat, &root, &files);
        let lib = Library::open(None).unwrap();
        build_now(&lib, &cat);
        assert_eq!((lib.counts().unwrap().0, one_number(&lib, "SELECT count(*) FROM albums")), (4, 1), "one album over two folders");
        for (rel, album, title) in &files[2..] {
            cat.tag_for_tests(FolderKey::of_row(0), rel, &[("album", album), ("albumartist", "Artist"), ("title", title), ("date", "1999")]);
        }
        cat.changed_outside_pass();
        build_now(&lib, &cat);
        assert_eq!((lib.counts().unwrap().0, one_number(&lib, "SELECT count(*) FROM albums")), (4, 2), "two albums again, as before records, every track served");
        assert_ne!(record_at(&cat, files[0].0), record_at(&cat, files[2].0));
        build_now(&lib, &cat);
        assert_eq!(lib.counts().unwrap().0, 4, "and it stays so");
        std::fs::remove_dir_all(&root).ok();
    }

    /// The other way to come by it, with one disc moved outside Cratarr: what is left and what moved are not the same tracks.
    #[test]
    fn two_groups_of_one_record_that_are_other_tracks_are_two_records() {
        use crate::catalogue::identity::same_record;
        let rows = |first: i64, titles: [&str; 2], date: &str| -> Vec<ServedRow> {
            titles.iter().zip(first..).map(|(title, track)| ServedRow { record: Some(7), ..row(track, &format!("X/{date}/{track} {title}.flac"), &[("title", title), ("albumartist", "Artist"), ("album", "Album"), ("date", date)]) }).collect()
        };
        let copies = album_copies(&[in_folder(0, rows(1, ["One", "Two"], "1998")), in_folder(1, rows(3, ["Three", "Four"], "1999"))], &FolderRules::default());
        assert_eq!(copies.len(), 2);
        assert!(!same_record(&copies[0].facts, &copies[1].facts));
        assert!(copies.iter().all(|a| a.split), "worth the catalogue's reading, each held by one record though its tracks are unanimous");
        let copies = album_copies(&two_copies(), &FolderRules::default());
        assert!(copies.iter().all(|a| !a.split), "two copies of one record are as they should be");
    }

    #[test]
    fn a_new_track_has_its_record_in_the_same_build() {
        let (root, cat) = catalogue_in("same-build");
        add_files(&cat, &root, &[("A/01 One.flac", "A", "One"), ("A/02 Two.flac", "A", "Two")]);
        let lib = Library::open(None).unwrap();
        assert_eq!(build_now(&lib, &cat), (true, 0));
        assert!(record_at(&cat, "A/01 One.flac").is_some());
        assert_eq!(build_now(&lib, &cat), (false, 0), "built with its record: nothing to build again");
        add_files(&cat, &root, &[("A/03 Three.flac", "A", "Three")]);
        assert_eq!(build_now(&lib, &cat), (false, 1));
        assert_eq!(record_at(&cat, "A/03 Three.flac"), record_at(&cat, "A/01 One.flac"));
        assert_eq!(build_now(&lib, &cat), (false, 0), "built with its record: nothing to build again");
        std::fs::remove_dir_all(&root).ok();
    }

    /// m5 on a real build: a favourite names `al-<record>`, so more files added at once than it had must leave that id served.
    #[test]
    fn a_record_stays_served_under_its_id_when_more_came_in_than_it_had() {
        let (root, cat) = catalogue_in("came-in");
        add_files(&cat, &root, &[("A/01 One.flac", "A", "One"), ("A/02 Two.flac", "A", "Two"), ("A/03 Three.flac", "A", "Three")]);
        let lib = Library::open(None).unwrap();
        build_now(&lib, &cat);
        let id: String = lib.writer_for_tests().query_row("SELECT id FROM albums", [], |r| r.get(0)).unwrap();
        let more: Vec<(String, String)> = (4..=10).map(|n| (format!("A/{n:02} More.flac"), format!("More {n}"))).collect();
        let more: Vec<(&str, &str, &str)> = more.iter().map(|(rel, title)| (rel.as_str(), "A", title.as_str())).collect();
        add_files(&cat, &root, &more);
        build_now(&lib, &cat);
        assert_eq!(lib.counts().unwrap().0, 10);
        assert_eq!(one_number(&lib, "SELECT count(*) FROM albums"), 1);
        assert_eq!(lib.album(&id).unwrap().expect("still served").song_count, 10);
        std::fs::remove_dir_all(&root).ok();
    }

    /// A build of no folder says why in the log (0.19's chain: Songs judged after an empty folder pass, the cause unseen): the parts of
    /// the print that moved since the library was built, by name; every part where it was never built, or its print is from before.
    #[test]
    fn the_prints_parts_that_moved_are_named() {
        let print = |names: &str, analysis: &str| {
            format!("catalogue 3 [(0, \"/music\")] 10 originals 0 words 1/ab kinds [(0, Main)] rules ab files 2/30/40/3/0 covers 1/2/3/0/0 credits 0/0/0 names {names} ids d41d | analysis {analysis}")
        };
        let was = print("1/1000/5", "4/99");
        assert_eq!(print_parts_differ(Some(&was), &was), Vec::<&str>::new(), "nothing moved");
        assert_eq!(print_parts_differ(Some(&was), &print("1/2000/5", "4/99")), ["names"], "an artist's said time");
        assert_eq!(print_parts_differ(Some(&was), &print("1/2000/5", "5/120")), ["names", "analysis"]);
        assert_eq!(print_parts_differ(Some(&was), &was.replace("words 1/", "words 2/")), [GENRES_PART], "the words store's genres alone");
        assert_eq!(print_parts_differ(None, &was).len(), 10, "never built: every part");
        assert!(print_parts_differ(Some("catalogue 3 files 2/30"), &was).contains(&"analysis"), "a print from before");
    }

    /// The print a build notes: the one asked with, each part its own writes moved as they left it, where the asked print held it as
    /// they found it; a part another write moved first stays as asked (it still owes a build).
    #[test]
    fn a_build_notes_its_own_writes_and_no_other() {
        let print = |files: &str, ids: &str, analysis: &str| {
            format!("catalogue 3 [(0, \"/music\")] 10 originals 0 kinds [(0, Main)] rules ab files {files} covers 1/2/3/0/0 credits 0/0/0 names 1/1000/5 ids {ids} | analysis {analysis}")
        };
        let served = |files: &str, ids: &str| format!("{files} covers 1/2/3/0/0 credits 0/0/0 names 1/1000/5 ids {ids} analysis 4/99/2");
        let take = crate::catalogue::OwnWrite { before: served("2/30/40/3/0", "d41d"), after: served("2/30/40/7/0", "d41d") };
        let asked = print("2/30/40/3/0", "d41d", "4/99/2");
        assert_eq!(with_own_writes(&asked, &[]), asked, "no write of its own: as asked");
        assert_eq!(with_own_writes(&asked, std::slice::from_ref(&take)), print("2/30/40/7/0", "d41d", "4/99/2"), "a copy's tracks taken: the files' part as the take left it");
        let others = print("3/45/60/3/0", "d41d", "4/99/2");
        assert_eq!(with_own_writes(&others, std::slice::from_ref(&take)), others, "a file another wrote first: the files' part as asked, a build still owed");
        let names = crate::catalogue::OwnWrite { before: served("2/30/40/3/0", "d41d"), after: served("2/30/40/3/0", "beef") };
        assert_eq!(with_own_writes(&asked, &[take, names]), print("2/30/40/7/0", "beef", "4/99/2"), "two writes, two parts");
    }

    /// The build's own writes owe it no build (0.19, after the folder pass's chain): the print a build notes is the catalogue's as
    /// the build leaves it, so the next check with no other write reads no change. Built whole, built from the marks, and with a copy
    /// taken: the records given, the files' references, credits and names kept, tracks taken. A guard; were it red, every folder pass
    /// after a build would be followed by a build of no folder.
    #[test]
    fn a_build_owes_no_build_by_its_own_writes() {
        let none_after = |lib: &Library, cat: &crate::catalogue::Catalogue, what: &str| {
            assert_eq!(lib.change(cat, &FolderRules::default()).unwrap().0, Change::None, "{what}: the print noted is the catalogue's after the build");
        };
        // Each change first moves the print, or the build after it proves nothing (a tag written alone moves none).
        let moved = |lib: &Library, cat: &crate::catalogue::Catalogue, what: &str| {
            assert_eq!(lib.change(cat, &FolderRules::default()).unwrap().0, Change::Songs, "{what}: the change moved the print");
        };
        let (root, cat) = catalogue_in("own-writes");
        add_files(&cat, &root, &[("A/01 One.flac", "A", "One"), ("A/02 Two.flac", "A", "Two"), ("B/01 Uno.flac", "B", "Uno")]);
        cat.tag_for_tests(
            FolderKey::of_row(0),
            "A/01 One.flac",
            &[
                ("album", "A"),
                ("albumartist", "Artist"),
                ("artist", "Artist feat. Guest"),
                ("title", "One"),
                ("musicbrainz_albumid", "00000000-0000-4000-8000-000000000001"),
                ("musicbrainz_releasegroupid", "00000000-0000-4000-8000-000000000002"),
                ("musicbrainz_albumartistid", "00000000-0000-4000-8000-000000000003"),
            ],
        );
        cat.tag_for_tests(FolderKey::of_row(0), "B/01 Uno.flac", &[("album", "B"), ("albumartist", "Various Artists"), ("artist", "Tape Club"), ("title", "Uno")]);
        let lib = Library::open(None).unwrap();
        moved(&lib, &cat, "built whole");
        build_now(&lib, &cat);
        none_after(&lib, &cat, "built whole");
        // A retag as a pass leaves it: the tags, and the file's size and time moved (`rewrite_for_tests`, its read carried over).
        cat.tag_for_tests(FolderKey::of_row(0), "A/02 Two.flac", &[("album", "A"), ("albumartist", "Artist"), ("title", "Dos")]);
        cat.rewrite_for_tests(FolderKey::of_row(0), "A/02 Two.flac", 9_999, 2_000_000_000);
        moved(&lib, &cat, "built from the marks");
        build_now(&lib, &cat);
        none_after(&lib, &cat, "built from the marks");
        std::fs::remove_dir_all(&root).ok();

        let (roots, cat, lib, _) = a_copy_begun("own-writes-take", Kind::Main);
        none_after(&lib, &cat, "a copy taken");
        for r in &roots {
            std::fs::remove_dir_all(r).ok();
        }
    }

    /// The other half of the guard above: a write to the catalogue by anyone but the build, after the print the build was asked with,
    /// still owes a build however the build notes its own (a picture kept by hand while a build of a file come in runs). The build notes the
    /// print it was asked with and the parts its own writes moved, never the catalogue's whole print after it: a change missed would
    /// be hidden until something else moved the print.
    #[test]
    fn a_write_by_another_during_a_build_still_owes_a_build() {
        let (root, cat) = catalogue_in("others-writes");
        add_files(&cat, &root, &[("A/01 One.flac", "A", "One"), ("A/02 Two.flac", "A", "Two")]);
        let lib = Library::open(None).unwrap();
        build_now(&lib, &cat);
        // A file come in (a tag written alone moves no print: `tag_for_tests` writes the tags, not the file's size or time).
        add_files(&cat, &root, &[("A/03 Three.flac", "A", "Three")]);
        let (change, asked) = lib.change(&cat, &FolderRules::default()).unwrap();
        assert_eq!(change, Change::Songs, "the file come in");
        // Another's write meanwhile: no build writes a kept picture.
        let record = record_at(&cat, "A/01 One.flac").expect("a record");
        let picture = crate::catalogue::covers::Cover { bytes: vec![1, 2, 3], mime: "image/png".into(), source: "hand".into(), who: None, at: 1_000, how: "hand".into(), run: None, change: None };
        cat.keep_cover(record, &picture).unwrap();
        lib.build_from(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()), &cat, &FolderRules::default(), &asked).unwrap();
        assert_eq!(lib.change(&cat, &FolderRules::default()).unwrap().0, Change::Songs, "the picture kept meanwhile still owes its build");
        build_now(&lib, &cat);
        assert_eq!(lib.change(&cat, &FolderRules::default()).unwrap().0, Change::None, "built with it: nothing owed");
        std::fs::remove_dir_all(&root).ok();
    }

    /// A copy's kind decides which copy `songs` holds, so a library that changes kind leaves no album as it was.
    #[test]
    fn a_changed_kind_builds_whole() {
        let (root, cat) = catalogue_in("kinds");
        add_files(&cat, &root, &[("A/01 One.flac", "A", "One")]);
        let lib = Library::open(None).unwrap();
        lib.set_kinds(vec![(0, Kind::Main)]);
        assert_eq!(build_now(&lib, &cat), (true, 0));
        assert_eq!(lib.change(&cat, &FolderRules::default()).unwrap().0, Change::None);
        lib.set_kinds(vec![(0, Kind::Incoming)]);
        assert_eq!(lib.change(&cat, &FolderRules::default()).unwrap().0, Change::Songs, "a check sees it with no file changed");
        assert_eq!(build_now(&lib, &cat), (true, 0));
        assert_eq!(lib.change(&cat, &FolderRules::default()).unwrap().0, Change::None);
        std::fs::remove_dir_all(&root).ok();
    }

    /// Folders have their ids for life: a second main library or someone's own music has an id above 0, and Incoming can
    /// have the lowest.
    #[test]
    fn a_later_folder_can_be_kept() {
        let lib = Library::open(None).unwrap();
        let mut folders = sample();
        let orb = folders[0].rows.pop().unwrap();
        folders.push(FolderRows { folder: FolderKey::of_row(3), root: "/more".into(), rows: vec![orb] });
        lib.refresh(&folders, &FolderRules::default()).unwrap();
        let waiting = |lib: &Library| lib.incoming_albums().unwrap().into_iter().map(|a| a.name).collect::<Vec<_>>();
        assert_eq!(waiting(&lib), ["Adventures Beyond the Ultraworld"], "with no word from the app, as it was");
        let orb: String = lib.writer_for_tests().query_row("SELECT album FROM copies WHERE folder = 3", [], |r| r.get(0)).unwrap();
        let bjork: String = lib.writer_for_tests().query_row("SELECT album FROM copies WHERE folder = 0", [], |r| r.get(0)).unwrap();
        for kept in [Kind::Main, Kind::Own] {
            lib.set_kinds(vec![(0, Kind::Main), (3, kept)]);
            assert!(waiting(&lib).is_empty(), "{kept:?}");
            assert!(!lib.in_incoming(&orb).unwrap(), "{kept:?}");
        }
        lib.set_kinds(vec![(3, Kind::Main), (0, Kind::Incoming)]);
        assert_eq!(waiting(&lib), ["Homogenic"], "the first folder is no longer kept");
        assert!(lib.in_incoming(&bjork).unwrap());
        assert_eq!(lib.kind_of(FolderKey::of_row(3)), (Kind::Main, 0), "its place in the libraries' order, not its id");
    }

    /// `covers::place`, `record_health` and `place_track` write where a record plays for most people, not in the lowest
    /// folder id.
    #[test]
    fn the_row_copy_is_the_best_kept_one_not_the_lowest_folder() {
        let lib = Library::open(None).unwrap();
        lib.refresh(&sample(), &FolderRules::default()).unwrap();
        let album: String = lib.writer_for_tests().query_row("SELECT id FROM albums WHERE name = 'Homogenic'", [], |r| r.get(0)).unwrap();
        lib.writer_for_tests()
            .execute_batch(
                "UPDATE copies SET format = 'MP3', min_kbps = 192, bits = NULL WHERE dir = 'Björk/Homogenic (1997)';
                 INSERT INTO copies SELECT album, 1, 'Better', 'FLAC', 900, size, added, tracks, 16, 44100, 0 FROM copies WHERE dir = 'Björk/Homogenic (1997)';
                 INSERT INTO copies SELECT album, 2, 'Waiting', 'FLAC', 900, size, added, tracks, 24, 96000, 0 FROM copies WHERE dir = 'Björk/Homogenic (1997)';",
            )
            .unwrap();
        lib.set_kinds(vec![(0, Kind::Main), (1, Kind::Main), (2, Kind::Incoming)]);
        assert_eq!(lib.row_copy(&album).unwrap().map(|c| (c.folder.number(), c.dir)), Some((1, "Better".to_string())));
        let copy = lib.copies_of(&album).unwrap().remove(1);
        assert_eq!((copy.kind, copy.order, copy.format.as_deref(), copy.min_kbps, copy.bits, copy.rate), (Kind::Main, 1, Some("FLAC"), Some(900), Some(16), Some(44_100)));
        assert_eq!(lib.row_copy("al-nothing").unwrap(), None);
    }

    /// A track Cratarr added shows at once, so it takes its album's record there and then. A new folder must wait: held
    /// against these few albums it would be a record of its own for life.
    #[test]
    fn update_files_joins_and_never_gives_birth() {
        let (root, cat) = catalogue_in("join");
        let rules = FolderRules::default();
        add_files(&cat, &root, &[("A/01 One.flac", "A", "One"), ("A/02 Two.flac", "A", "Two")]);
        let lib = Library::open(None).unwrap();
        build_now(&lib, &cat);
        add_files(&cat, &root, &[("A/03 Three.flac", "A", "Three")]);
        assert_eq!(lib.update_files(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()), &cat, &rules, &[root.join("A/03 Three.flac")]).unwrap(), 1);
        assert_eq!(record_at(&cat, "A/03 Three.flac"), record_at(&cat, "A/01 One.flac"), "joined by its album's tracks");
        assert_eq!(build_now(&lib, &cat), (false, 0), "and built with it");
        add_files(&cat, &root, &[("B/01 Alone.flac", "B", "Alone")]);
        assert_eq!(lib.update_files(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()), &cat, &rules, &[root.join("B/01 Alone.flac")]).unwrap(), 1);
        assert_eq!(record_at(&cat, "B/01 Alone.flac"), None, "no album to join, and no birth");
        assert!(cat.records_unsettled(), "the next build's to give");
        build_now(&lib, &cat);
        let alone = record_at(&cat, "B/01 Alone.flac");
        assert!(alone.is_some() && alone != record_at(&cat, "A/01 One.flac"));
        std::fs::remove_dir_all(&root).ok();
    }

    /// No track lacks a record here, and still one is wrong: the build must look at its albums to know.
    #[test]
    fn a_build_moves_a_stray_to_the_album_it_sits_in() {
        let (root, cat) = catalogue_in("stray");
        let a = [("A/01 One.flac", "A", "One"), ("A/02 Two.flac", "A", "Two"), ("A/03 Three.flac", "A", "Three")];
        let b = [("B/01 Uno.flac", "B", "Uno"), ("B/02 Dos.flac", "B", "Dos"), ("B/03 Tres.flac", "B", "Tres")];
        add_files(&cat, &root, &a);
        add_files(&cat, &root, &b);
        let lib = Library::open(None).unwrap();
        build_now(&lib, &cat);
        let (first, second) = (record_at(&cat, "A/01 One.flac"), record_at(&cat, "B/01 Uno.flac"));
        assert_ne!(first, second);
        let track = cat.track_of(FolderKey::of_row(0), "A/03 Three.flac");
        std::fs::rename(root.join("A/03 Three.flac"), root.join("B/03 Three.flac")).unwrap();
        cat.walk_all();
        cat.pretend_read_for_tests();
        cat.tag_for_tests(FolderKey::of_row(0), "B/03 Three.flac", &[("album", "A"), ("albumartist", "Artist"), ("title", "Three")]);
        cat.identify().unwrap();
        assert_eq!(cat.track_of(FolderKey::of_row(0), "B/03 Three.flac"), track, "moved outside Cratarr, it keeps its track");
        assert!(!cat.records_unsettled());
        build_now(&lib, &cat);
        assert_eq!(record_at(&cat, "B/03 Three.flac"), second, "its only file is in that record's album");
        assert_eq!(build_now(&lib, &cat), (false, 0), "built with it");
        std::fs::remove_dir_all(&root).ok();
    }

    /// The library's own grouping is what gets a record: tracks in disc and number order, whatever the paths say.
    #[test]
    fn an_album_goes_to_its_record_in_order() {
        let mut one = row(1, "A/2-01 Late.flac", &[("album", "Album"), ("albumartist", "Artist"), ("title", "Late"), ("discnumber", "2"), ("tracknumber", "1"), ("date", "2001-02-03")]);
        let mut two = row(2, "A/1-02 Early.flac", &[("album", "Album"), ("albumartist", "Artist"), ("title", "Early"), ("discnumber", "1"), ("tracknumber", "2"), ("musicbrainz_albumid", "ABC")]);
        one.duration_ms = Some(100_000);
        two.duration_ms = Some(200_000);
        let folders = [FolderRows { folder: FolderKey::of_row(0), root: "/music".into(), rows: vec![one, two] }];
        let copies = album_copies(&folders, &FolderRules::default());
        let [album] = &copies[..] else { panic!("one album: {copies:?}") };
        assert_eq!(album.tracks, [(2, Some(1), Some(2)), (1, Some(2), Some(1))]);
        assert_eq!((album.title.as_str(), album.artist.as_str(), album.year), ("Album", "Artist", Some(2001)));
        assert_eq!(album.facts.release.as_deref(), Some("abc"));
        assert_eq!(album.facts.tracks[0].title, "early");
        assert_eq!(album.facts.tracks[0].duration_ms, 200_000);
    }

    /// Music's MP3 and a second main library's FLAC of record 5, on one set of tracks.
    fn two_copies() -> Vec<FolderRows> {
        vec![in_folder(0, shared(copy_rows(1, "A/Album", 5, "MP3", 192))), in_folder(1, shared(copy_rows(1, "A/Album", 5, "FLAC", 900)))]
    }

    /// `n` is the library's order: `all_song_ids`, a server's listing and the radio proof's accounts all read it. It follows
    /// the rows, never how record numbers sort as text.
    #[test]
    fn songs_are_numbered_in_the_order_of_the_rows_whatever_their_records() {
        // Record 9's rows first: as text "al-10" sorts before "al-9", so numbered by record these would swap.
        let mut rows = [copy_rows(1, "A/Album", 9, "FLAC", 900), copy_rows(3, "B/Album", 10, "FLAC", 900)].concat();
        rows[2..].iter_mut().for_each(|r| tag(r, "album", "Other"));
        let lib = built_with(&[(0, Kind::Main)], &[in_folder(0, rows)]);
        assert_eq!(lib.all_song_ids().unwrap(), ["tr-1", "tr-2", "tr-3", "tr-4"]);
    }

    /// A retag can put two copies of one folder in one group, so two files of one track reach one group, and `songs.id` must
    /// hold for any input: a failed insert here stops the library updating for good.
    #[test]
    fn two_files_of_one_track_make_one_song() {
        let mut once = copy_rows(1, "A/Album", 5, "FLAC", 900);
        let mut twice = once.clone();
        twice.push(ServedRow { rel: "A/Album/01 One (again).flac".into(), ..once[0].clone() });
        let lib = built_with(&[(0, Kind::Main)], &[in_folder(0, twice.clone())]);
        assert_eq!(lib.counts().unwrap().0, 2, "two tracks, one of them with two files");
        assert_eq!(one_number(&lib, "SELECT count(*) FROM copy_files"), 3, "every file is built");
        assert_eq!(one_number(&lib, "SELECT tracks FROM copies"), 2);
        assert_eq!(one_number(&lib, "SELECT count(*) FROM song_artists WHERE song_id = 'tr-1'"), 1);
        assert_eq!(lib.file_of("tr-1").unwrap(), Some((0, "A/Album/01 One (again).flac".to_string())), "the first by path, however they came");
        twice.reverse();
        assert_eq!(built_with(&[(0, Kind::Main)], &[in_folder(0, twice.clone())]).file_of("tr-1").unwrap(), lib.file_of("tr-1").unwrap());
        same_as_whole_in(&[(0, Kind::Main)], &[in_folder(0, once.clone())], &[in_folder(0, twice.clone())]);
        same_as_whole_in(&[(0, Kind::Main)], &[in_folder(0, twice)], &[in_folder(0, once.clone())]);
        // Over two folders of one group, as a copy over CD1 and CD2 can be.
        once[1].rel = "A/Album/CD2/02 Two.flac".into();
        once.push(ServedRow { rel: "A/Album/CD1/01 One.flac".into(), ..once[0].clone() });
        once[0].rel = "A/Album/CD2/01 One.flac".into();
        assert_eq!(built_with(&[(0, Kind::Main)], &[in_folder(0, once)]).counts().unwrap().0, 2);
    }

    /// A library's list says each copy as it is there, and goes by when that copy came: a new copy of an old record is news
    /// in Incoming, and with a limit it would otherwise be the first to fall off.
    #[test]
    fn a_library_lists_its_own_copy_of_a_record_by_when_it_came() {
        let mut old = copy_rows(1, "A/Album", 5, "MP3", 192);
        old.iter_mut().for_each(|r| r.born = Some(100));
        let mut other = copy_rows(21, "B/Other", 6, "FLAC", 900);
        other.iter_mut().for_each(|r| {
            r.born = Some(5_000);
            r.came = Some(5_000);
            tag(r, "album", "Other");
        });
        let mut new = copy_rows(1, "A/Album", 5, "FLAC", 900);
        new.iter_mut().for_each(|r| {
            r.born = Some(100);
            r.came = Some(9_000);
        });
        let lib = built_with(&[(0, Kind::Main), (1, Kind::Incoming)], &[in_folder(0, old), in_folder(1, [new, other].concat())]);
        let listed = lib.albums_in(FolderKey::of_row(1), 1).unwrap();
        assert_eq!(listed.len(), 1);
        let c = &listed[0];
        assert_eq!((c.album.id.as_str(), c.dir.as_str(), c.format.as_deref(), c.kbps, c.bits, c.rate, c.added), ("al-5", "A/Album", Some("FLAC"), Some(900), Some(16), Some(44_100), Some(9_000)));
        assert_eq!(c.size, 40_000_000, "its two files' bytes");
        assert_eq!(lib.albums_in(FolderKey::of_row(0), 10).unwrap()[0].format.as_deref(), Some("MP3"), "the other library's is its own");
    }

    /// Copies hold one set of tracks, so a record shows them once, each from the copy that plays.
    #[test]
    fn two_copies_are_one_album_with_one_set_of_songs() {
        let lib = built_with(&TWO_KEPT, &two_copies());
        assert_eq!(lib.counts().unwrap().0, 2);
        assert_eq!(lib.counts().unwrap().1, 1);
        assert_eq!(one_number(&lib, "SELECT record FROM albums"), 5);
        let album = lib.album("al-5").unwrap().expect("the record's id");
        assert_eq!(album.song_count, 2);
        assert_eq!(one_number(&lib, "SELECT count(*) FROM copy_files"), 4);
        assert_eq!(one_number(&lib, "SELECT count(*) FROM copies"), 2);
        let (format, kbps): (String, i64) = lib.writer_for_tests().query_row("SELECT format, min_kbps FROM albums", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((format.as_str(), kbps), ("FLAC", 900), "the copy that plays");
        assert_eq!(lib.file_of("tr-1").unwrap(), Some((1, "A/Album/01 One.flac".to_string())), "the row copy's file: `file_for` falls back on it");
        assert_eq!(lib.albums_of_files(&[(0, "A/Album/01 One.mp3".to_string())]).unwrap(), ["al-5"], "and the other copy's file says its record");
        let (folder, dir, _, first) = lib.album_art("al-5").unwrap().unwrap();
        assert_eq!((folder.number(), dir.as_str(), first.as_deref()), (1, "A/Album", Some("A/Album/01 One.flac")));
    }

    /// A track the copy that plays lacks is listed all the same, from the next copy that holds it, and a build where it changed
    /// must come to the same. `albums`' row stays that of the copy that plays, whichever file sorts first: a path from another
    /// library joined to its folder finds no cover, and its tags would name the record. Each copy lacks a track here, as a whole one
    /// would be the one that plays.
    #[test]
    fn a_record_lists_every_track_the_row_copys_file_first() {
        let mut lacking = two_copies();
        lacking[0].rows.remove(1);
        lacking[1].rows.remove(0);
        lacking[1].rows.iter_mut().for_each(|r| tag(r, "album", "Album (the one that plays)"));
        let lib = built_with(&TWO_KEPT, &lacking);
        assert_eq!(lib.file_of("tr-2").unwrap(), Some((1, "A/Album/02 Two.flac".to_string())), "the row copy's");
        assert_eq!(lib.file_of("tr-1").unwrap(), Some((0, "A/Album/01 One.mp3".to_string())), "the other copy's, as the row copy lacks it");
        assert_eq!(lib.album("al-5").unwrap().expect("one album").song_count, 2);
        assert_eq!(one_number(&lib, "SELECT count(*) FROM copy_files"), 2);
        let name: String = lib.writer_for_tests().query_row("SELECT name FROM albums", [], |r| r.get(0)).unwrap();
        assert_eq!(name, "Album (the one that plays)", "though the other copy's file sorts first");
        let ranked: i64 = lib.writer_for_tests().query_row("SELECT count(*) FROM copies WHERE tracks = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(ranked, 2, "each copy counts what it holds");
        same_as_whole_in(&TWO_KEPT, &two_copies(), &lacking);
        same_as_whole_in(&TWO_KEPT, &lacking, &two_copies());
    }

    /// A record's picture is found by the copy that plays, its print made from that copy's first file. Two copies can lie in one
    /// folder, and `songs` lists a track the row copy lacks from the other: that file sorts first, and is not its picture. The other
    /// lacks one too, as a whole copy would be the one that plays.
    #[test]
    fn a_records_art_is_its_row_copys_though_the_other_lies_beside_it() {
        let (mut plain, mut better) = (copy_rows(1, "B/Other", 5, "MP3", 192), copy_rows(1, "C/Row", 5, "FLAC", 900));
        plain.iter_mut().for_each(|r| tag(r, "date", "1999"));
        plain.remove(1);
        better.remove(0);
        let lib = built_with(&[(0, Kind::Main)], &[in_folder(0, [shared(plain), shared(better)].concat())]);
        assert_eq!(one_number(&lib, "SELECT count(*) FROM copies"), 2, "two copies in one library, or this proves nothing");
        assert_eq!(lib.file_of("tr-1").unwrap(), Some((0, "B/Other/01 One.mp3".to_string())), "the track the row copy lacks");
        let (folder, dir, _, first) = lib.album_art("al-5").unwrap().unwrap();
        assert_eq!((folder.number(), dir.as_str(), first.as_deref()), (0, "C/Row", Some("C/Row/02 Two.flac")));
        // A copy at the top of its library has no folder to go by.
        let lib = built_with(&[(0, Kind::Main)], &[in_folder(0, copy_rows(1, "x", 5, "FLAC", 900).into_iter().map(|r| ServedRow { rel: r.rel.trim_start_matches("x/").to_string(), ..r }).collect())]);
        assert_eq!(lib.album_art("al-5").unwrap().unwrap().3.as_deref(), Some("01 One.flac"));
    }

    /// Copies share their tracks, so two songs of one persistent key are two tracks alike. Changed by design (COU.9, T-COU-18): every
    /// song's key is listed, each song's rows carry it, and what follows a fresh start moves no row to either (`follow_pids`, counted).
    #[test]
    fn a_persistent_id_on_two_tracks_says_neither() {
        let lib = built_with(&TWO_KEPT, &[in_folder(0, copy_rows(1, "A/Album", 5, "FLAC", 900)), in_folder(1, copy_rows(3, "A/Album", 6, "FLAC", 900))]);
        assert_eq!(lib.counts().unwrap().0, 4, "two records, or this proves nothing");
        let keys = lib.pids().unwrap();
        assert_eq!(keys.len(), 4, "every song's key, a key on two songs among them: {keys:?}");
        let ud = crate::userdata::UserData::open(None).unwrap();
        ud.count_play(&AccountId::from_raw("me"), ("tr-9", &keys[0].0), "al-5", &[], 100).unwrap();
        let followed = ud.follow_pids(&keys, &Default::default()).unwrap();
        assert_eq!((followed.moved, followed.apart), (0, 2), "says neither: its annotation and its play history stay, each counted");
        assert_eq!(built_with(&TWO_KEPT, &two_copies()).pids().unwrap().len(), 2, "two files of one track are one song");
    }

    /// An Incoming copy plays only when named, though it is the better, and it is no album of its own beside the kept one.
    #[test]
    fn an_incoming_copy_of_a_kept_record_is_a_copy_not_an_album() {
        let kinds = [(0, Kind::Main), (1, Kind::Incoming)];
        let lib = built_with(&kinds, &two_copies());
        assert_eq!(lib.counts().unwrap().1, 1);
        assert_eq!(lib.file_of("tr-1").unwrap(), Some((0, "A/Album/01 One.mp3".to_string())));
        assert_eq!(lib.incoming_albums().unwrap().iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["al-5"], "it waits to be looked at");
        assert!(!lib.in_incoming("al-5").unwrap(), "the record is kept: not \"unreviewed\"");
        assert_eq!(lib.album_in(FolderKey::of_row(1), "A/Album").unwrap().as_deref(), Some("al-5"));
        let only = built_with(&kinds, &[in_folder(1, copy_rows(11, "A/Album", 5, "FLAC", 900))]);
        assert!(only.in_incoming("al-5").unwrap(), "nothing else holds it");
        assert_eq!(only.file_of("tr-11").unwrap(), Some((1, "A/Album/01 One.flac".to_string())), "its one copy plays");
    }

    /// One rule per shown fact (FINDINGS-SF gap 5, red first): an album's disc count is counted from its record's places, the same
    /// ones that order it, not its files' disc tags. Red: a record its list places on two discs, its files tagged with none,
    /// counted one.
    #[test]
    fn the_disc_count_is_counted_from_the_records_places() {
        let mut rows = copy_rows(1, "A/Album", 5, "FLAC", 900);
        rows[0].place = Some((Some(1), Some(1)));
        rows[1].place = Some((Some(2), Some(1)));
        let lib = built_with(&[(0, Kind::Main)], &[in_folder(0, rows)]);
        assert_eq!(one_number(&lib, "SELECT discs FROM albums"), 2, "two discs, as the record's places say");
    }

    #[test]
    fn a_cd1_cd2_album_stays_one_copy() {
        let discs = |first: i64, record: i64| {
            let mut rows = copy_rows(first, "A/Album", record, "FLAC", 900);
            rows[0].rel = "A/Album/CD1/01 One.flac".into();
            rows[1].rel = "A/Album/CD2/02 Two.flac".into();
            rows
        };
        let lib = built_with(&[(0, Kind::Main)], &[in_folder(0, discs(1, 5))]);
        let dirs: Vec<(String, i64)> = lib.writer_for_tests().prepare("SELECT dir, tracks FROM copies").unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
        assert_eq!(dirs, [("A/Album".to_string(), 2)]);
        assert_eq!(one_number(&lib, "SELECT count(DISTINCT dir) FROM copy_files"), 2);
        let lib = built_with(&[(0, Kind::Main), (1, Kind::Main)], &[in_folder(0, discs(1, 5)), in_folder(1, copy_rows(1, "Elsewhere", 5, "MP3", 192))]);
        assert_eq!(one_number(&lib, "SELECT count(*) FROM copies"), 2, "and a second copy beside it");
        assert_eq!(lib.counts().unwrap().0, 2);
    }

    /// A copy's key is (album, folder, dir), and a group's `dir` is only what its files share: two groups of one record can
    /// meet at one, where each was its own album before the flip.
    #[test]
    fn two_groups_of_one_record_at_one_place_are_one_copy() {
        let dated = |track: i64, rel: &str, date: &str| ServedRow {
            record: Some(5),
            ..row(track, rel, &[("title", "T"), ("artist", "Artist"), ("albumartist", "Artist"), ("album", "Album"), ("date", date)])
        };
        let rows = vec![dated(1, "P/a/1.flac", "2001"), dated(2, "P/b/2.flac", "2001"), dated(3, "P/c/3.flac", "2002"), dated(4, "P/d/4.flac", "2002")];
        let lib = built_with(&[(0, Kind::Main)], &[in_folder(0, rows)]);
        assert_eq!(one_number(&lib, "SELECT count(*) FROM copies"), 1);
        assert_eq!(one_number(&lib, "SELECT tracks FROM copies"), 4);
        assert_eq!(lib.counts().unwrap().0, 4);
    }

    /// Which copy plays can change with any of them, so a record goes whole: built where it changed must still be what a
    /// whole build gives.
    #[test]
    fn a_record_of_two_copies_is_built_again_as_a_whole_build_would() {
        let retagged = |mut f: Vec<FolderRows>, folder: usize| {
            tag(&mut f[folder].rows[0], "genre", "Dub");
            f
        };
        assert_eq!(same_as_whole_in(&TWO_KEPT, &two_copies(), &two_copies()), 0);
        assert_eq!(same_as_whole_in(&TWO_KEPT, &two_copies(), &retagged(two_copies(), 0)), 2, "a copy that does not play: both are built");
        assert_eq!(same_as_whole_in(&TWO_KEPT, &two_copies(), &retagged(two_copies(), 1)), 2, "the copy that plays");
        // A better copy comes, and the other goes: what plays, and with it every song, changes hands.
        let first = two_copies().swap_remove(0);
        let alone = || vec![in_folder(0, first.rows.clone())];
        assert_eq!(same_as_whole_in(&TWO_KEPT, &alone(), &two_copies()), 2);
        let second = two_copies().swap_remove(1);
        assert_eq!(same_as_whole_in(&TWO_KEPT, &two_copies(), &alone()), 2, "the copy that played goes");
        assert_eq!(same_as_whole_in(&TWO_KEPT, &two_copies(), &[in_folder(1, second.rows.clone())]), 2, "the one that did not");
        // One file of the copy that plays goes, and a copy with a track fewer is still the better.
        let mut short = two_copies();
        short[1].rows.pop();
        assert_eq!(same_as_whole_in(&TWO_KEPT, &two_copies(), &short), 2);
    }

    /// The same through the catalogue: a real build, built where it changed, where a failed insert would stop `Serve::refresh`.
    #[test]
    fn a_track_of_two_albums_builds_and_settles() {
        let (root, cat) = catalogue_in("two-albums");
        add_files(&cat, &root, &[("A/01 One.flac", "A", "One"), ("A/02 Two.flac", "A", "Two"), ("A/03 Three.flac", "A", "Three")]);
        add_files(&cat, &root, &[("B/01 Uno.flac", "B", "Uno"), ("B/02 Dos.flac", "B", "Dos"), ("B/03 Tres.flac", "B", "Tres")]);
        let lib = Library::open(None).unwrap();
        build_now(&lib, &cat);
        let (first, second) = (record_at(&cat, "A/01 One.flac"), record_at(&cat, "B/01 Uno.flac"));
        assert_ne!(first, second);
        let three = cat.track_of(FolderKey::of_row(0), "A/03 Three.flac");
        cat.set_tracks(&[((0, "B/03 Tres.flac".to_string()), three)]).unwrap();
        assert_eq!(build_now(&lib, &cat), (false, 2), "built where it changed, both albums");
        assert_eq!(lib.counts().unwrap().0, 5);
        assert_eq!((record_at(&cat, "A/03 Three.flac"), record_at(&cat, "B/03 Tres.flac")), (first, first), "a shared track stays with its record");
        assert_eq!(lib.file_of(&cratarr_rules::ids::song(three.unwrap())).unwrap(), Some((0, "A/03 Three.flac".to_string())));
        assert_eq!(build_now(&lib, &cat), (false, 0), "and it settles");
        std::fs::remove_dir_all(&root).ok();
    }

    /// A row with no record is not served, or an album would be built under an id nothing keeps. Every track of one album
    /// shared and none holding a record: nothing else would ever give them one, and the album would never show.
    #[test]
    fn two_files_of_one_track_with_no_record_yet_are_served() {
        let (root, cat) = catalogue_in("no-record");
        add_files(&cat, &root, &[("A/01 One.flac", "A", "One"), ("A/01 Again.flac", "A", "One")]);
        cat.set_tracks(&[((0, "A/01 Again.flac".to_string()), cat.track_of(FolderKey::of_row(0), "A/01 One.flac"))]).unwrap();
        let lib = Library::open(None).unwrap();
        build_now(&lib, &cat);
        assert!(record_at(&cat, "A/01 One.flac").is_some());
        assert_eq!(lib.counts().unwrap().0, 1);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_row_with_no_record_is_not_served() {
        let rules = FolderRules::default();
        let lib = Library::open(None).unwrap();
        lib.build_with(&sample(), &rules, &Covers::new()).unwrap();
        assert_eq!(lib.counts().unwrap(), (0, 0, 0));
        // One of a folder's files has none yet: it had its say in the grouping, and it waits. Nothing to build again for it.
        let mut rows = copy_rows(1, "A/Album", 5, "FLAC", 900);
        rows[1].record = None;
        let folders = [in_folder(0, rows)];
        lib.credit_in_tests(&folders, &rules);
        lib.build_with(&folders, &rules, &Covers::new()).unwrap();
        assert_eq!(lib.counts().unwrap().0, 1);
        assert_eq!(one_number(&lib, "SELECT count(*) FROM copy_files"), 1);
        assert_eq!(lib.update_rows(&folders, &rules, &Covers::new()).unwrap(), 0);
    }

    /// `update_rows` once looked at each copy with a print made from the one that plays. What shows of a record's cover is
    /// the copy that plays, so only its files count.
    #[test]
    fn a_cover_changed_in_a_copy_that_does_not_play_builds_nothing() {
        let rules = FolderRules::default();
        let folders = with_records(&two_copies(), &rules);
        let stamp = |print: &str| crate::catalogue::CoverDir { stamp: print.to_string(), files: Vec::new() };
        let covers = |at: i64, print: &str| Covers::from([((cratarr_domain::ids::FolderKey::of_row(at), "A/Album".to_string()), stamp(print))]);
        let lib = Library::open(None).unwrap();
        lib.set_kinds(TWO_KEPT.to_vec());
        lib.credit_in_tests(&folders, &rules);
        lib.build_with(&folders, &rules, &covers(1, "a")).unwrap();
        assert_eq!(lib.update_rows(&folders, &rules, &covers(1, "a")).unwrap(), 0);
        let both = Covers::from([((cratarr_domain::ids::FolderKey::of_row(0), "A/Album".to_string()), stamp("b")), ((cratarr_domain::ids::FolderKey::of_row(1), "A/Album".to_string()), stamp("a"))]);
        assert_eq!(lib.update_rows(&folders, &rules, &both).unwrap(), 0, "the other copy's");
        assert_eq!(lib.update_rows(&folders, &rules, &covers(1, "c")).unwrap(), 2, "the one that plays: the record goes whole");
    }

    /// S4.10: an album's cover print is made from what the catalogue's walk kept of its folder's cover files, the disk not read
    /// again (a whole build listed every album's folder over the music's mount: 126 of its 128 s on production's data). Red first:
    /// the folder not on this disk, the build found no cover.
    #[test]
    fn the_cover_is_the_catalogues_not_the_disks() {
        let rules = FolderRules::default();
        let folders = with_records(&[in_folder(0, copy_rows(1, "A/Album", 3, "FLAC", 900))], &rules);
        let lib = Library::open(None).unwrap();
        lib.credit_in_tests(&folders, &rules);
        let ns: i64 = 1_795_000_000_123_456_789;
        let kept = |at: i64| Covers::from([((cratarr_domain::ids::FolderKey::of_row(0), "A/Album".to_string()), crate::catalogue::CoverDir { stamp: format!("cover.jpg:1200:{at};"), files: vec![("cover.jpg".into(), 1200, at)] })]);
        let cover = |lib: &Library| -> Option<String> { lib.writer_for_tests().query_row("SELECT cover FROM albums", [], |r| r.get(0)).unwrap() };
        lib.build_with(&folders, &rules, &kept(ns)).unwrap();
        let at = Path::new(&folders[0].root).join("A/Album").join("cover.jpg");
        let print = cratarr_media::serve::art::print_from(&at, 1200, ns as u128);
        assert!(cover(&lib).is_some_and(|c| c.ends_with(&format!("_{print}"))), "the kept cover's print, from the catalogue: {:?}", cover(&lib));
        // Kept before 0.18 (seconds): the disk asked as before; the folder is not on this one, so no cover, as a build gave then.
        lib.build_with(&folders, &rules, &kept(1_795_000_000)).unwrap();
        assert_eq!(cover(&lib), None, "kept in seconds: asked of the disk");
    }

    /// A fact is the record's: the first start moved what was kept under a hash, and a row it could not move is no fact of
    /// any album, or two albums could read one.
    #[test]
    fn a_fact_is_found_under_the_records_id_and_nowhere_else() {
        let genreless = || {
            let mut rows = copy_rows(1, "A/Album", 5, "FLAC", 900);
            rows.iter_mut().for_each(|r| r.tags.retain(|(n, _)| n != "genre"));
            vec![in_folder(0, rows)]
        };
        let genres = |key: String| {
            let lib = Library::open(None).unwrap();
            lib.set_extra_genres(HashMap::from([(key, vec!["Dub".to_string()])]));
            lib.build(&genreless(), &FolderRules::default()).unwrap();
            let genres: String = lib.writer_for_tests().query_row("SELECT genres FROM albums", [], |r| r.get(0)).unwrap();
            genres
        };
        assert_eq!(genres("al-5".to_string()), "Dub");
        let rows = genreless();
        let hash = ids::album(|t| rows[0].rows[0].first(t), "Artist", cratarr_domain::ids::FolderKey::of_row(0));
        assert_eq!(genres(hash.as_str().to_string()), "", "the hash it had");
    }

    /// A record must not read as lacking what one of its copies has: staging's Trym has no year on the copy a list could show.
    #[test]
    fn a_record_takes_what_its_copy_that_plays_lacks_from_another() {
        let mut plain = copy_rows(1, "A/Album", 5, "MP3", 192);
        plain.iter_mut().for_each(|r| r.tags.retain(|(n, _)| n != "date"));
        let mut tagged = copy_rows(1, "A/Album", 5, "MP3", 128);
        for r in &mut tagged {
            r.tags.push(("date".into(), "2023".into()));
            r.tags.push(("musicbrainz_albumid".into(), "abc".into()));
            r.tags.push(("genre".into(), "Dub".into()));
        }
        let lib = built_with(&[(0, Kind::Main), (1, Kind::Incoming)], &[in_folder(0, plain), in_folder(1, tagged)]);
        let (mbid, year, genres): (String, i64, String) = lib.writer_for_tests().query_row("SELECT mbid, year, genres FROM albums", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!((mbid.as_str(), year, genres.as_str()), ("abc", 2023, "Dub"));
    }

    /// 12 albums on the real library have the date `0001-01-01`: L.A. Woman says 1971 in its original date, and the year 1
    /// beat it.
    #[test]
    fn a_placeholder_date_is_no_year() {
        assert_eq!(year_of("0001-01-01"), None);
        assert_eq!(year_of("0000"), None);
        assert_eq!(year_of("1971-04-19"), Some(1971));
        let mut rows = copy_rows(1, "A/Album", 5, "FLAC", 900);
        for r in &mut rows {
            r.tags.push(("date".into(), "0001-01-01".into()));
            r.tags.push(("originaldate".into(), "1971".into()));
        }
        let folders = [in_folder(0, rows)];
        // The copy and the album say one year, by the one rule (the original year): the placeholder date is none, its original 1971.
        assert_eq!(album_copies(&folders, &FolderRules::default())[0].year, Some(1971));
        assert_eq!(one_number(&built_with(&[(0, Kind::Main)], &folders), "SELECT year FROM albums"), 1971);
    }

    /// Two folders under one album id, as staging's Stellar - Tunnel: one group, one copy at what they share, every file built.
    #[test]
    fn one_group_in_two_artists_folders_is_one_copy_at_their_root() {
        let mut rows = copy_rows(1, "x", 5, "FLAC", 900);
        rows[0].rel = "One Artist/Album/01 One.flac".into();
        rows[1].rel = "Other Artist/Album/02 Two.flac".into();
        let lib = built_with(&[(0, Kind::Main)], &[in_folder(0, rows.clone())]);
        let dir: String = lib.writer_for_tests().query_row("SELECT dir FROM copies", [], |r| r.get(0)).unwrap();
        assert_eq!(dir, "", "the library's root");
        assert_eq!(one_number(&lib, "SELECT count(DISTINCT dir) FROM copy_files"), 2);
        let mut changed = rows.clone();
        tag(&mut changed[1], "genre", "Dub");
        assert_eq!(same_as_whole_in(&[(0, Kind::Main)], &[in_folder(0, rows)], &[in_folder(0, changed)]), 2, "both its folders");
    }

    #[test]
    fn songs_albums_and_artists_come_from_the_tags() {
        let lib = Library::open(None).unwrap();
        assert!(lib.refresh(&sample(), &FolderRules::default()).unwrap());
        assert_eq!(lib.counts().unwrap(), (3, 2, 2));
        let db = lib.writer_for_tests();
        let (count, genres, dir, year, created): (i64, String, String, i64, i64) = db
            .query_row("SELECT a.song_count, a.genres, c.dir, a.year, a.created FROM albums a JOIN copies c ON c.album = a.id WHERE a.name = 'Homogenic'", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .unwrap();
        assert_eq!((count, genres.as_str(), dir.as_str(), year, created), (2, "Electronic\u{1f}Art Pop", "Björk/Homogenic (1997)", 1997, 1_700_000_001));
        let (track, disc): (i64, i64) =
            db.query_row("SELECT track_no, disc_no FROM songs WHERE title = 'Little Fluffy Clouds'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((track, disc), (1, 2));
        let order: String = db.query_row("SELECT order_name FROM artists WHERE name = 'The Orb'", [], |r| r.get(0)).unwrap();
        assert_eq!(order, "orb");
    }

    /// What a copy says of its files, and of each one apart. A file with no track yet serves nothing, so it is in neither.
    #[test]
    fn a_copy_is_one_folders_files() {
        let tags = |disc: &'static str| [("title", "t"), ("artist", "Björk"), ("albumartist", "Björk"), ("album", "Live Box"), ("discnumber", disc)];
        let mut one = row(1, "Björk/Live Box/CD1/01 Hunter.flac", &tags("1"));
        let mut two = row(2, "Björk/Live Box/CD2/01 Jóga.flac", &tags("2"));
        (one.size, one.kbps, one.came, one.bits, one.rate, one.record) = (30, Some(900), Some(200), Some(24), Some(96_000), Some(5));
        (two.size, two.kbps, two.came, two.bits, two.rate, two.record) = (20, Some(700), Some(100), Some(16), Some(44_100), Some(5));
        one.analysis = Some(crate::catalogue::RowAnalysis { track_gain_db: -4.0, track_peak: 0.5, bpm: Some(120.0), album: Some((-5.0, 0.75)) });
        let mut trackless = row(3, "Björk/Live Box/CD2/02 New.flac", &tags("2"));
        trackless.track = None;
        let lib = Library::open(None).unwrap();
        lib.refresh(&[FolderRows { folder: FolderKey::of_row(4), root: "/music".into(), rows: vec![one.clone(), two.clone(), trackless] }], &FolderRules::default()).unwrap();
        let db = lib.writer_for_tests();
        let album: String = db.query_row("SELECT id FROM albums", [], |r| r.get(0)).unwrap();
        type Copy = (String, i64, String, Option<String>, Option<i64>, i64, Option<i64>, i64, Option<i64>, Option<i64>);
        let copies: Vec<Copy> = db
            .prepare("SELECT album, folder, dir, format, min_kbps, size, added, tracks, bits, rate FROM copies")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(copies, [(album.clone(), 4, "Björk/Live Box".to_string(), Some("FLAC".to_string()), Some(700), 50, Some(100), 2, Some(16), Some(44_100))], "two discs, one copy");
        type File = (String, String, String, String, i64, Option<String>, Option<i64>, Option<i64>, Option<i64>);
        let files: Vec<File> = db
            .prepare("SELECT rel, dir, song, src, size, suffix, kbps, duration_ms, bpm FROM copy_files WHERE folder = 4 AND album = ?1 ORDER BY rel")
            .unwrap()
            .query_map([&album], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let flac = || Some("flac".to_string());
        assert_eq!(files, [
            (one.rel.clone(), "Björk/Live Box/CD1".to_string(), cratarr_rules::ids::song(1), row_src(&one, None), 30, flac(), Some(900), Some(200_000), Some(120)),
            (two.rel.clone(), "Björk/Live Box/CD2".to_string(), cratarr_rules::ids::song(2), row_src(&two, None), 20, flac(), Some(700), Some(200_000), None),
        ]);
        let rg: (Option<f64>, Option<f64>, Option<f64>, Option<f64>) = db
            .query_row("SELECT rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak FROM copy_files WHERE rel = ?1", [&one.rel], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap();
        assert_eq!(rg, (Some(-4.0), Some(0.5), Some(-5.0), Some(0.75)));
    }

    /// `None` sorts first: this is the line between a copy read and one that ranks last until the reader gets there.
    #[test]
    fn one_unread_file_leaves_its_copy_unread() {
        let read = |r: ServedRow| ServedRow { bits: Some(16), rate: Some(44_100), ..r };
        let tags = [("title", "t"), ("artist", "A"), ("album", "X")];
        let (one, two) = (read(row(1, "A/X/01 t.flac", &tags)), row(2, "A/X/02 t.flac", &tags));
        let lib = Library::open(None).unwrap();
        lib.refresh(&[FolderRows { folder: FolderKey::of_row(0), root: "/music".into(), rows: vec![one, two] }], &FolderRules::default()).unwrap();
        let copy: (Option<i64>, Option<i64>) = lib.writer_for_tests().query_row("SELECT bits, rate FROM copies", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(copy, (None, None));
    }

    /// The same tags in two folders with tracks of their own are two records until something says otherwise: a file of one
    /// changing is that record's alone.
    #[test]
    fn the_same_album_in_two_folders_is_built_again_where_it_changed() {
        let second = |mut f: Vec<FolderRows>| {
            let rows = f[0].rows.iter().map(|r| ServedRow { track: r.track.map(|t| t + 10), ..r.clone() }).collect();
            f.push(FolderRows { folder: FolderKey::of_row(1), root: "/incoming".into(), rows });
            f
        };
        let before = second(sample());
        let lib = Library::open(None).unwrap();
        lib.build(&before, &FolderRules::default()).unwrap();
        let copies: i64 = lib.writer_for_tests().query_row("SELECT count(*) FROM copies", [], |r| r.get(0)).unwrap();
        assert_eq!(copies, 4);
        let mut after = second(sample());
        tag(&mut after[1].rows[1], "genre", "Electronic; Trip Hop");
        assert_eq!(same_as_whole(&before, &after, |_| {}), 1);
    }

    /// What the flip does to a file of a copy that does not play: its row in `copy_files` stays, it has none in `songs`.
    fn off_the_songs(lib: &Library, rel: &str) {
        let db = lib.writer_for_tests();
        let (n, id): (i64, String) = db.query_row("SELECT n, id FROM songs WHERE rel = ?1", [rel], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        db.execute("DELETE FROM songs_fts WHERE rowid = ?1", [n]).unwrap();
        db.execute("DELETE FROM songs_tri_fts WHERE rowid = ?1", [n]).unwrap();
        db.execute("DELETE FROM song_artists WHERE song_id = ?1", [&id]).unwrap();
        db.execute("DELETE FROM songs WHERE n = ?1", [n]).unwrap();
    }

    /// Compared with `songs`, such a file would look new at every pass, and a folder of nothing else would have nothing
    /// to clear: its album would still stand, and writing it again would break `albums.id`.
    #[test]
    fn a_file_with_no_row_in_songs_is_neither_new_nor_left_behind() {
        let rules = FolderRules::default();
        let lib = Library::open(None).unwrap();
        lib.build(&sample(), &rules).unwrap();
        off_the_songs(&lib, &sample()[0].rows[2].rel);
        assert_eq!(lib.update_rows(&with_records(&sample(), &rules), &rules, &Covers::new()).unwrap(), 0, "as it was built");
        let changed = with(sample(), |rows| tag(&mut rows[2], "genre", "Ambient"));
        assert_eq!(lib.update_rows(&with_records(&changed, &rules), &rules, &Covers::new()).unwrap(), 1);
        let whole = Library::open(None).unwrap();
        whole.build(&changed, &rules).unwrap();
        assert_eq!(dump(&lib), dump(&whole));
    }

    /// Once a copy holds the record's track, `songs` names the other file. The lookups by place read the file's own row,
    /// or Health's and a playlist's files in that copy would go blind.
    #[test]
    fn a_file_of_a_copy_that_does_not_play_is_found_by_its_place() {
        let lib = Library::open(None).unwrap();
        lib.refresh(&sample(), &FolderRules::default()).unwrap();
        let (rel, other) = ("Björk/Homogenic (1997)/01 Hunter.flac", "Elsewhere/01 Hunter.flac");
        lib.writer_for_tests()
            .execute_batch(&format!(
                "INSERT INTO copy_files SELECT 1, '{other}', 'Elsewhere', song, album, src, size, suffix, kbps, duration_ms, bpm,
                   rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak FROM copy_files WHERE rel = '{rel}';
                 INSERT INTO copies SELECT album, 1, 'Elsewhere', format, min_kbps, size, added, tracks, bits, rate, short FROM copies WHERE dir = 'Björk/Homogenic (1997)';"
            ))
            .unwrap();
        let (song, album): (String, String) = lib.writer_for_tests().query_row("SELECT song, album FROM copy_files WHERE rel = ?1", [other], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(song, cratarr_rules::ids::song(1));
        assert_eq!(lib.song_at(FolderKey::of_row(1), other).unwrap(), Some((song.clone(), album.clone(), "Hunter".to_string())));
        assert_eq!(lib.albums_of_files(&[(1, other.to_string())]).unwrap(), [album.clone()]);
        let by_rel = lib.songs_by_rel(FolderKey::of_row(1)).unwrap();
        assert_eq!((by_rel.len(), by_rel[other].song.as_str(), by_rel[other].album.as_str()), (1, song.as_str(), album.as_str()));
        assert_eq!(by_rel[other].genres, ["Electronic", "Art Pop"], "its track's");
        assert_eq!(lib.songs_by_rel(FolderKey::of_row(0)).unwrap().len(), 3, "the other folder's as they were");
        let (copies, files) = lib.album_arrivals().unwrap();
        assert!(copies.contains(&(album.clone(), 1, Some(1_700_000_001))), "{copies:?}");
        assert!(files.contains(&(song, album, 1, other.to_string())), "{files:?}");
    }

    /// `album_arrivals` gives a row per copy and per file, where Insights once had a row per album and per song. The same
    /// record in a second folder, under the ids it will share, is what Insights must still read as one album.
    #[test]
    fn insights_reads_the_arrivals_of_an_album_in_two_folders_as_one_album() {
        let lib = Library::open(None).unwrap();
        lib.refresh(&sample(), &FolderRules::default()).unwrap();
        lib.writer_for_tests()
            .execute_batch(
                "INSERT INTO copy_files SELECT 1, 'Elsewhere/' || rel, 'Elsewhere', song, album, src, size, suffix, kbps, duration_ms, bpm,
                   rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak FROM copy_files WHERE dir = 'Björk/Homogenic (1997)';
                 INSERT INTO copies SELECT album, 1, 'Elsewhere', format, min_kbps, size, added, tracks, bits, rate, short FROM copies WHERE dir = 'Björk/Homogenic (1997)';",
            )
            .unwrap();
        let (copies, files) = lib.album_arrivals().unwrap();
        assert_eq!((copies.len(), files.len()), (3, 5), "a row each");
        let figures = |shown: &[i64]| {
            let shown = shown.iter().copied().collect();
            let o = crate::insights::overview(
                &copies,
                &files,
                &shown,
                &Default::default(),
                &Default::default(),
                &Default::default(),
                None,
                (crate::insights::Step::Year, None),
                1_792_800_000,
                0,
            );
            (o.albums, o.tracks, o.added.iter().map(|c| c.n).sum::<usize>())
        };
        assert_eq!(figures(&[0, 1]), (2, 3, 2), "as if the other folder were not there");
        assert_eq!(figures(&[0]), (2, 3, 2));
        assert_eq!(figures(&[1]), (1, 2, 1), "Homogenic alone");
    }

    /// A library from before these tables is built again, as any of another layout is: nothing carries over to go wrong.
    #[test]
    fn a_library_of_the_layout_before_is_built_again_with_its_copies() {
        let dir = std::env::temp_dir().join(format!("cratarr-layout-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("library.sqlite");
        let _ = std::fs::remove_file(&file);
        {
            let lib = Library::open(Some(file.as_path())).unwrap();
            assert!(lib.refresh(&sample(), &FolderRules::default()).unwrap());
            lib.writer_for_tests().execute_batch(&format!("DROP TABLE copies; DROP TABLE copy_files; PRAGMA user_version = {}", LAYOUT - 1)).unwrap();
        }
        let lib = Library::open(Some(file.as_path())).unwrap();
        assert_eq!(lib.counts().unwrap(), (0, 0, 0), "emptied, not read as it was");
        assert!(lib.refresh(&sample(), &FolderRules::default()).unwrap(), "and built");
        assert_eq!(lib.writer_for_tests().query_row("SELECT count(*) FROM copies", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
        drop(lib);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_songs_tagged_total_is_kept_from_its_number_or_its_total_tag() {
        // The Orb's "1/10"; Homogenic's second track with TOTALTRACKS, its first with none.
        let tagged = with(sample(), |rows| rows[1].tags.push(("totaltracks".into(), "10".into())));
        let lib = Library::open(None).unwrap();
        lib.refresh(&tagged, &FolderRules::default()).unwrap();
        let mut totals: Vec<Vec<u32>> = lib.track_totals().unwrap().into_values().collect();
        totals.sort();
        assert_eq!(totals, [vec![10], vec![10]]);
    }

    #[test]
    fn an_albums_length_is_its_songs_summed_and_unknown_when_one_is() {
        let lib = Library::open(None).unwrap();
        lib.refresh(&sample(), &FolderRules::default()).unwrap();
        let listed = lib.albums_in(FolderKey::of_row(0), 10).unwrap();
        let homogenic = listed.iter().find(|c| c.album.name == "Homogenic").unwrap();
        assert_eq!(homogenic.secs, Some(400.0), "two songs of 200 s");
        assert_eq!(lib.album_facts(&homogenic.album.id).unwrap().unwrap().3, Some(400.0));
        let untimed = with(sample(), |rows| rows[1].duration_ms = None);
        let lib = Library::open(None).unwrap();
        lib.refresh(&untimed, &FolderRules::default()).unwrap();
        let listed = lib.albums_in(FolderKey::of_row(0), 10).unwrap();
        let homogenic = listed.iter().find(|c| c.album.name == "Homogenic").unwrap();
        assert_eq!(homogenic.secs, None, "one song's length unknown: the album's is");
        assert_eq!(lib.album_facts(&homogenic.album.id).unwrap().unwrap().3, None);
        let orb = listed.iter().find(|c| c.album.name == "Adventures Beyond the Ultraworld").unwrap();
        assert_eq!(orb.secs, Some(200.0), "another album's is its own");
    }

    #[test]
    fn a_crates_ids_are_named_as_the_library_has_them_and_one_it_lacks_left_out() {
        // 0.13, decision 0088: an artist's name, an album's and a track's title.
        let lib = Library::open(None).unwrap();
        lib.refresh(&sample(), &FolderRules::default()).unwrap();
        let homogenic: String = lib.writer_for_tests().query_row("SELECT id FROM albums WHERE name = 'Homogenic'", [], |r| r.get(0)).unwrap();
        let (bjork, hunter) = (ids::artist(artist_number_in_tests("Björk")), cratarr_rules::ids::song(1));
        let asked = [bjork.clone(), homogenic.clone(), hunter.clone(), "tr-999".to_string(), "ar-nobody".to_string(), "al-none".to_string(), "Björk".to_string()];
        let names = lib.names_of(&asked).unwrap();
        assert_eq!(names.len(), 3, "{names:?}");
        assert_eq!((names[&bjork].as_str(), names[&homogenic].as_str(), names[&hunter].as_str()), ("Björk", "Homogenic", "Hunter"));
    }

    #[test]
    fn a_songs_album_is_found_by_the_songs_id() {
        let lib = Library::open(None).unwrap();
        lib.refresh(&sample(), &FolderRules::default()).unwrap();
        let all: HashMap<String, String> = {
            let db = lib.writer_for_tests();
            let mut st = db.prepare("SELECT id, album_id FROM songs").unwrap();
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap()
        };
        assert_eq!(all.values().collect::<std::collections::HashSet<_>>().len(), 2);
        let asked: Vec<String> = all.keys().cloned().chain(["tr-none".to_string()]).collect();
        assert_eq!(lib.albums_of(&asked).unwrap(), all, "each song with its album; one not in the library left out");
    }

    #[test]
    fn gains_come_from_the_analysis_once_there_else_from_the_files_tags() {
        let tagged = row(1, "A/X/01 t.flac", &[("replaygain_track_gain", "-6.53 dB"), ("replaygain_track_peak", "0.988123"), ("replaygain_album_gain", "-7 dB")]);
        assert_eq!(gains(&tagged), Gains { track_gain: Some(-6.53), track_peak: Some(0.988123), album_gain: Some(-7.0), album_peak: None });
        // Opus counts from -23 LUFS in 1/256 dB: 5 dB more for ReplayGain's -18.
        let opus = row(2, "A/X/02 t.opus", &[("r128_track_gain", "-512")]);
        assert_eq!(gains(&opus).track_gain, Some(3.0));
        let mut analysed = tagged.clone();
        analysed.analysis = Some(crate::catalogue::RowAnalysis { track_gain_db: -4.0, track_peak: 0.5, bpm: Some(127.6), album: None });
        let g = gains(&analysed);
        assert_eq!((g.track_gain, g.track_peak, g.album_gain), (Some(-4.0), Some(0.5), Some(-7.0)), "the album's waits for all its tracks");
        analysed.analysis.as_mut().unwrap().album = Some((-5.0, 0.9));
        assert_eq!((gains(&analysed).album_gain, gains(&analysed).album_peak), (Some(-5.0), Some(0.8999999761581421)));
        // Tempo: the file's own tag first, then the analysis'.
        assert_eq!(bpm_of(&analysed), Some(128));
        let mut tagged_bpm = analysed.clone();
        tagged_bpm.tags.push(("bpm".into(), "90".into()));
        assert_eq!(bpm_of(&tagged_bpm), Some(90));
    }

    #[test]
    fn a_song_carries_its_replay_gain() {
        let lib = Library::open(None).unwrap();
        let mut r = row(1, "A/X (2001)/01 t.flac", &[("title", "t"), ("artist", "A"), ("album", "X"), ("replaygain_track_gain", "-6.5 dB")]);
        r.analysis = Some(crate::catalogue::RowAnalysis { track_gain_db: -4.25, track_peak: 0.75, bpm: Some(120.0), album: Some((-5.0, 0.9)) });
        lib.refresh(&[FolderRows { folder: FolderKey::of_row(0), root: "/music".into(), rows: vec![r] }], &FolderRules::default()).unwrap();
        let id = cratarr_rules::ids::song(1);
        let song = lib.songs_by_id(&[id]).unwrap().pop().unwrap();
        let rg = song.replay_gain.unwrap();
        assert_eq!((rg.track_gain, rg.track_peak, rg.album_gain), (Some(-4.25), Some(0.75), Some(-5.0)));
        assert_eq!(song.bpm, Some(120));
        let json = serde_json::to_value(lib.songs_by_id(&[cratarr_rules::ids::song(1)]).unwrap().pop().unwrap()).unwrap();
        assert_eq!(json["replayGain"]["trackGain"], -4.25);
    }

    #[test]
    fn a_folder_is_one_album_even_when_its_tags_disagree() {
        let lib = Library::open(None).unwrap();
        let t = |n: i64, date: &str| row(n, &format!("A/X (2013)/0{n} t.flac"), &[("title", "t"), ("artist", "A"), ("album", "X"), ("date", date)]);
        let folders = vec![FolderRows { folder: FolderKey::of_row(0), root: "/music".into(), rows: vec![t(1, "2013"), t(2, "2013"), t(3, "2015")] }];
        lib.refresh(&folders, &FolderRules::default()).unwrap();
        assert_eq!(lib.counts().unwrap().1, 1);
        let year: i64 = lib.writer_for_tests().query_row("SELECT year FROM albums", [], |r| r.get(0)).unwrap();
        // Changed by design (T-COU-12, COU.3): a record fact is its files' by majority, a tie to the first in track order; was the
        // latest date of any file, 2015.
        assert_eq!(year, 2013, "the year most of its files name");
    }

    /// SIM.21: one year, the record's as the library resolves it, for every reader of a song's year: the catalogue's facts and the
    /// radio's index made of them, a crate's year condition, and Radio and Autoplay by era.
    #[test]
    fn similarity_reads_the_records_resolved_year() {
        use cratarr_rules::radio::{Ask, Index, Mode, Song, choose};
        let record = |t0: i64, name: &str, tags: &[(&str, &str)]| -> Vec<ServedRow> {
            (0..3)
                .map(|n| {
                    let mut all = vec![("title", "T"), ("artist", name), ("albumartist", name), ("album", name)];
                    all.extend_from_slice(tags);
                    row(t0 + n, &format!("{name}/0{n} T.mp3"), &all)
                })
                .collect()
        };
        // (a) MusicBrainz's original year 1998; (b) a year set by hand, 1999; (c) its files' original date, 1994; all dated 2026.
        // Beside them, a record of 1996 and one of 2025.
        let mut rows = record(1, "Alpha", &[("date", "2026"), ("musicbrainz_albumid", "rel-alpha")]);
        rows.extend(record(11, "Beta", &[("date", "2026")]));
        rows.extend(record(21, "Gamma", &[("date", "2026"), ("originaldate", "1994-05-01")]));
        rows.extend(record(31, "Delta", &[("date", "1996")]));
        rows.extend(record(41, "Echo", &[("date", "2025")]));
        let folders = vec![FolderRows { folder: FolderKey::of_row(0), root: "/music".into(), rows: rows.clone() }];
        let lib = Library::open(None).unwrap();
        lib.set_originals([("rel-alpha".into(), 1998)].into());
        lib.build(&folders, &FolderRules::default()).unwrap();
        let beta: String = lib.writer_for_tests().query_row("SELECT id FROM albums WHERE name = 'Beta'", [], |r| r.get(0)).unwrap();
        lib.set_overrides([(beta, Overrides { year: Some(1999), ..Overrides::default() })].into());
        lib.build(&folders, &FolderRules::default()).unwrap();
        let shown: Vec<(String, i64)> = {
            let db = lib.writer_for_tests();
            let mut st = db.prepare("SELECT name, year FROM albums ORDER BY name").unwrap();
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
        };
        let years = [("Alpha", 1998), ("Beta", 1999), ("Delta", 1996), ("Echo", 2025), ("Gamma", 1994)];
        assert_eq!(shown, years.map(|(n, y)| (n.to_string(), y)), "the library's record years");

        // The catalogue's facts of each file, as `crate_facts` reads them, its year then its record's.
        let mut facts: Vec<cratarr_rules::crates::Facts> = rows
            .iter()
            .map(|r| {
                let tags: BTreeMap<&str, &str> = r.tags.iter().rev().collect();
                cratarr_rules::crates::Facts { rel: r.rel.clone(), track: r.track, folders: vec![0], year: cratarr_rules::crates::year_of(&tags), ..cratarr_rules::crates::Facts::default() }
            })
            .collect();
        crate::catalogue::Catalogue::with_record_years(&mut facts, &lib.song_years().unwrap());
        let of = |name: &str| -> Vec<&cratarr_rules::crates::Facts> { facts.iter().filter(|f| f.rel.starts_with(name)).collect() };
        for (name, year) in years {
            assert!(of(name).iter().all(|f| f.year == Some(year as f64)), "{name}: {:?}", of(name).iter().map(|f| f.year).collect::<Vec<_>>());
        }

        // (1) The radio's index, made of them, as `index()` makes it.
        let names = ["Alpha", "Beta", "Gamma", "Delta", "Echo"];
        let songs: Vec<Song> = facts
            .iter()
            .map(|f| {
                let album = &f.rel[..f.rel.find('/').unwrap()];
                let album_n = names.iter().position(|n| *n == album).unwrap() as u32;
                Song { id: cratarr_rules::ids::song(f.track.unwrap()), album_id: album.to_string(), album_n, folders: vec![0], ..Song::default() }
            })
            .collect();
        let index = Index::new(songs).with_facts(&facts);
        let year_of = |name: &str| index.songs.iter().filter(|s| s.album_id == name).map(|s| s.like.year).collect::<Vec<_>>();
        assert_eq!((year_of("Alpha"), year_of("Beta"), year_of("Gamma")), (vec![Some(1998); 3], vec![Some(1999); 3], vec![Some(1994); 3]));

        // (2) A crate's year condition (a change by design): a reissue, a year set by hand and an original date are of the 1990s.
        let membership = HashMap::new();
        let w = cratarr_rules::crates::World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let nineties = [cratarr_rules::crates::Condition::new("year", false, cratarr_rules::crates::Value::Range { min: Some(1990.0), max: Some(1999.0) })];
        let mut held: Vec<&str> = cratarr_rules::crates::select(&facts, &nineties, &w).into_iter().map(|r| &r[..r.find('/').unwrap()]).collect();
        held.sort_unstable();
        held.dedup();
        assert_eq!(held, ["Alpha", "Beta", "Delta", "Gamma"]);

        // (3) Autoplay by era, and Radio by era, after a song of (a): within five years of 1998 (a change by design).
        let first = index.songs.iter().position(|s| s.album_id == "Alpha").unwrap();
        let after = index.songs[first].id.clone();
        for (mode, by) in [(Mode::Era, cratarr_rules::radio::RadioBy::Track), (Mode::Radio, cratarr_rules::radio::RadioBy::Era)] {
            for n in 0..10 {
                let ask = Ask { mode, by, seed: vec![after.clone()], exclude: vec![after.clone()], last: Some(after.clone()), count: Some(5), ..Ask::default() };
                let picks = choose(&index, &ask, &HashMap::new(), None, &mut cratarr_rules::Rng::seeded(n));
                assert!(!picks.is_empty() && picks.iter().all(|&i| index.songs[i].like.year.is_some_and(|y| y.abs_diff(1998) <= 5)), "{mode:?} {by:?}: {:?}", picks.iter().map(|&i| &index.songs[i].album_id).collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn an_album_shows_its_original_year_from_its_files_else_musicbrainz() {
        let album = |t: i64, name: &str, tags: &[(&str, &str)]| {
            let mut all = vec![("title", "A"), ("artist", "Ott"), ("albumartist", "Ott"), ("album", name)];
            all.extend_from_slice(tags);
            row(t, &format!("Ott/{name}/01 A.flac"), &all)
        };
        let folders = || {
            vec![FolderRows {
                folder: FolderKey::of_row(0),
                root: "/music".into(),
                rows: vec![
                    album(1, "Skylon", &[("date", "2012-09-24"), ("musicbrainz_albumid", "rel-skylon")]),
                    album(2, "Mir", &[("date", "2015"), ("originaldate", "2011-03-01"), ("musicbrainz_albumid", "rel-mir")]),
                    album(3, "Odd", &[("date", "2005"), ("musicbrainz_albumid", "rel-odd")]),
                ],
            }]
        };
        let years = |lib: &Library| -> Vec<(String, Option<i64>, Option<i64>)> {
            let db = lib.writer_for_tests();
            let mut st = db.prepare("SELECT name, year, original_year FROM albums ORDER BY name").unwrap();
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect()
        };
        let lib = Library::open(None).unwrap();
        lib.refresh(&folders(), &FolderRules::default()).unwrap();
        assert_eq!(years(&lib)[2], ("Skylon".into(), Some(2012), None), "a reissue's year without anything better");
        let editions: Vec<Option<i64>> = lib.writer_for_tests().prepare("SELECT edition_year FROM albums ORDER BY name").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(editions, [Some(2015), Some(2005), Some(2012)], "each album's edition's year kept beside, as detail");
        let lib = Library::open(None).unwrap();
        lib.set_originals([("rel-skylon".into(), 2008), ("rel-mir".into(), 1999), ("rel-odd".into(), 2009)].into());
        lib.refresh(&folders(), &FolderRules::default()).unwrap();
        assert_eq!(
            years(&lib),
            [("Mir".into(), Some(1999), Some(1999)), ("Odd".into(), Some(2005), Some(2009)), ("Skylon".into(), Some(2008), Some(2008))],
            "the earliest of the files' original date, MusicBrainz's and the release's own (FINDINGS-SF: Mir's 1999 before its files' 2011)"
        );
        // Release types that come after a build build it again (0.9.6: on the sim they never showed).
        let before = lib.originals_print();
        lib.set_release_types([("mb:rel-odd".into(), (Some("ep".into()), vec!["live".into()]))].into());
        assert_ne!(lib.originals_print(), before, "new types change what the library was built from (`change`)");
        let odd: String = lib.writer_for_tests().query_row("SELECT id FROM albums WHERE name = 'Odd'", [], |r| r.get(0)).unwrap();
        let before = lib.originals_print();
        lib.set_incomplete([(odd, Whole { tracks: 12, duration_ms: None, longest_ms: None })].into());
        assert_ne!(lib.originals_print(), before, "an album found missing tracks too");
        lib.build(&folders(), &FolderRules::default()).unwrap();
        let t: (Option<String>, Option<String>, String, Option<String>) = lib
            .writer_for_tests()
            .query_row("SELECT release_type, type_from, secondary, type_why FROM albums WHERE name = 'Odd'", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .unwrap();
        // Changed by design (the owner, 2026-11-21, "Files only"): MusicBrainz's EP goes in nowhere, so no `type_from`; its "live" joins
        // the secondaries.
        assert_eq!(t, (Some("album".into()), None, "live".into(), Some("tracks".into())), "found missing tracks: typed as its twelve-track release");
        // Discogs' types pass asks the same albums as before (by the facts kept, not `type_from`): Odd, MusicBrainz-typed, not.
        assert!(lib.albums_to_type().unwrap().iter().all(|a| a.3 != "Odd"), "a MusicBrainz-typed album isn't asked of Discogs");
    }

    /// Discogs' types pass asks the albums it asked before "Files only" (2026-11-21): by the facts kept, not by
    /// `type_from`, which names no service now. A MusicBrainz-typed album isn't asked, an untyped and a Discogs-typed one are, and a
    /// hand-typed one isn't; so Discogs is asked no more than it was.
    #[test]
    fn discogs_types_pass_asks_the_albums_it_asked_before() {
        let one = |t: i64, name: &str, release: &str| {
            let mut tags = vec![("title", "A"), ("artist", "Ott"), ("albumartist", "Ott"), ("album", name)];
            if !release.is_empty() {
                tags.push(("musicbrainz_albumid", release));
            }
            row(t, &format!("Ott/{name}/01 A.flac"), &tags)
        };
        let folders = || vec![FolderRows { folder: FolderKey::of_row(0), root: "/music".into(), rows: vec![one(1, "Typed", "rel-typed"), one(2, "Untyped", ""), one(3, "Discogs", "rel-dc"), one(4, "Hand", "")] }];
        let lib = Library::open(None).unwrap();
        lib.refresh(&folders(), &FolderRules::default()).unwrap();
        let id = |name: &str| -> String { lib.writer_for_tests().query_row("SELECT id FROM albums WHERE name = ?1", [name], |r| r.get(0)).unwrap() };
        let (discogs, hand) = (id("Discogs"), id("Hand"));
        lib.set_release_types(
            [("mb:rel-typed".into(), (Some("album".into()), Vec::new())), (format!("dc:{discogs}"), (Some("ep".into()), Vec::new())), ("mb:rel-dc".into(), (None, vec!["live".into()]))].into(),
        );
        lib.set_overrides([(hand, Overrides { kind: Some("ep".into()), ..Overrides::default() })].into());
        lib.build(&folders(), &FolderRules::default()).unwrap();
        let mut asked: Vec<String> = lib.albums_to_type().unwrap().into_iter().map(|a| a.3).collect();
        asked.sort();
        assert_eq!(asked, ["Discogs", "Untyped"], "MusicBrainz-typed and hand-typed left out, as before");
    }

    #[test]
    fn facts_set_by_hand_win_over_the_files_and_the_rule() {
        let track = |t: i64| {
            let tags = [("title", "A"), ("artist", "Ott"), ("albumartist", "Ott"), ("album", "Skylon"), ("date", "2012"), ("genre", "Dub")];
            row(t, &format!("Ott/Skylon/0{t} A.flac"), &tags)
        };
        let folders = || vec![FolderRows { folder: FolderKey::of_row(0), root: "/music".into(), rows: vec![track(1), track(2)] }];
        let lib = Library::open(None).unwrap();
        lib.refresh(&folders(), &FolderRules::default()).unwrap();
        let base: String = lib.writer_for_tests().query_row("SELECT id FROM albums", [], |r| r.get(0)).unwrap();
        let set = Overrides {
            kind: Some("album".into()),
            secondary: Some(vec!["live".into()]),
            year: Some(2008),
            genres: Some(vec!["Psybient".into()]),
            ..Overrides::default()
        };
        let before = lib.originals_print();
        lib.set_overrides([(base, set)].into());
        assert_ne!(lib.originals_print(), before, "what is set builds the library again");
        lib.build(&folders(), &FolderRules::default()).unwrap();
        let album: (String, Option<String>, Option<String>, String, i64, i64, String, String) = lib
            .writer_for_tests()
            .query_row("SELECT release_type, type_from, type_why, secondary, year, original_year, genres, set_fields FROM albums", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?))
            })
            .unwrap();
        let f = '\u{1f}';
        assert_eq!(album, ("album".into(), Some("set".into()), None, "live".into(), 2008, 2008, "Psybient".into(), format!("type{f}secondary{f}year{f}genres")));
        let songs: Vec<String> = lib.writer_for_tests().prepare("SELECT genres FROM songs").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(songs, ["Psybient", "Psybient"], "its tracks' genres too");
        lib.set_overrides(HashMap::new());
        lib.build(&folders(), &FolderRules::default()).unwrap();
        let kind: (String, Option<String>) = lib.writer_for_tests().query_row("SELECT release_type, type_why FROM albums", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(kind, ("single".into(), Some("tracks".into())), "reset: as the rule finds it");
    }

    #[test]
    fn an_imported_added_date_comes_first_when_earlier() {
        let lib = Library::open(None).unwrap();
        lib.refresh(&sample(), &FolderRules::default()).unwrap();
        let id: String = lib.writer_for_tests().query_row("SELECT id FROM albums WHERE name = 'Homogenic'", [], |r| r.get(0)).unwrap();
        lib.set_added([(id.clone(), 5)].into());
        lib.build(&sample(), &FolderRules::default()).unwrap();
        let created: i64 = lib.writer_for_tests().query_row("SELECT created FROM albums WHERE id = ?1", [&id], |r| r.get(0)).unwrap();
        assert_eq!(created, 5);
        lib.set_added([(id.clone(), 9_999_999_999)].into());
        lib.build(&sample(), &FolderRules::default()).unwrap();
        let created: i64 = lib.writer_for_tests().query_row("SELECT created FROM albums WHERE id = ?1", [&id], |r| r.get(0)).unwrap();
        assert_eq!(created, 1_700_000_001, "a later one does not move it");
    }

    #[test]
    fn a_song_has_all_its_genres_and_is_found_by_each() {
        let lib = Library::open(None).unwrap();
        assert!(lib.refresh(&sample(), &FolderRules::default()).unwrap());
        let found = lib.songs_by_genre("Art Pop", 10, 0, None).unwrap();
        assert_eq!(found.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["Hunter", "Jóga"], "found by its second genre too");
        assert_eq!(found[0].genres.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Electronic", "Art Pop"]);
        assert_eq!(found[0].genre.as_deref(), Some("Electronic"), "the one-genre field keeps the first");
        assert_eq!(lib.songs_by_genre("art pop", 10, 0, None).unwrap().len(), 2, "regardless of capitals");
        assert_eq!(lib.random_songs(10, Some("Art Pop"), (None, None), None).unwrap().len(), 2);
        assert!(lib.songs_by_genre("Art", 10, 0, None).unwrap().is_empty(), "a whole genre, not a part of one");
        assert_eq!(lib.songs_by_rel(FolderKey::of_row(0)).unwrap()["Björk/Homogenic (1997)/01 Hunter.flac"].genres, ["Electronic", "Art Pop"]);
    }

    #[test]
    fn a_genre_is_found_by_its_aliases_in_search() {
        // 0.12: one matcher, genre aliases (the rules crate's hand-kept list).
        let lib = Library::open(None).unwrap();
        lib.refresh(&sample(), &FolderRules::default()).unwrap();
        lib.writer_for_tests().execute("INSERT INTO genres (name, song_count, album_count) VALUES ('Drum and Bass', 4, 1), ('Dub', 9, 2), ('R&B', 2, 1)", []).unwrap();
        let words = |q: &str| cratarr_core::search::words(q);
        let f = lib.find(&words("dnb"), 10).unwrap();
        assert_eq!((f.genres, f.totals.genres), (vec![("Drum and Bass".to_string(), 4)], 1), "by its alias, Dub not by its letters");
        assert_eq!(lib.find(&words("rnb"), 10).unwrap().genres, [("R&B".to_string(), 2)]);
        assert!(lib.find(&words("jungle"), 10).unwrap().genres.is_empty());
    }

    #[test]
    fn new_analyses_alone_are_told_apart_from_changed_songs() {
        let (first, print) = change_between(None, "catalogue 1 2 a rules f files 10/5", "3/99");
        assert_eq!(first, Change::Songs, "never built");
        assert_eq!(change_between(Some(&print), "catalogue 1 2 a rules f files 10/5", "3/99").0, Change::None);
        assert_eq!(change_between(Some(&print), "catalogue 1 2 a rules f files 10/5", "4/120").0, Change::Analyses);
        assert_eq!(change_between(Some(&print), "catalogue 1 2 a rules f files 11/6", "4/120").0, Change::Songs);
        assert_eq!(change_between(Some("catalogue 1 2 a rules f added 10/5 analysis 3/99"), "catalogue 1 2 a rules f files 10/5", "3/99").0, Change::Songs, "a print from before");
    }

    #[test]
    fn built_again_only_when_the_files_change() {
        let lib = Library::open(None).unwrap();
        let mut folders = sample();
        assert!(lib.refresh(&folders, &FolderRules::default()).unwrap());
        assert!(!lib.refresh(&folders, &FolderRules::default()).unwrap());
        folders[0].rows[0].mtime = 2;
        assert!(lib.refresh(&folders, &FolderRules::default()).unwrap());
    }

    #[test]
    fn a_search_for_more_than_the_index_is_widened_to_finds_them_all() {
        // Show all's fifth page of 50 asks for 250: past `WIDEST`, where the release build's panic stopped the server.
        let lib = Library::open(None).unwrap();
        let cloud = |n: i64| row(n, &format!("The Orb/Adventures (1991)/{n:03} Cloud.flac"), &[("title", &format!("Cloud {n}")), ("artist", "The Orb"), ("album", "Adventures"), ("tracknumber", &n.to_string())]);
        lib.refresh(&[FolderRows { folder: FolderKey::of_row(0), root: "/music".into(), rows: (1..=260).map(cloud).collect() }], &FolderRules::default()).unwrap();
        let f = lib.find(&cratarr_core::search::words("cloud"), 250).unwrap();
        assert_eq!((f.tracks.len(), f.totals.tracks), (250, 260));
    }

    #[test]
    fn search_finds_words_and_their_beginnings_without_accents() {
        let lib = Library::open(None).unwrap();
        lib.refresh(&sample(), &FolderRules::default()).unwrap();
        let db = lib.writer_for_tests();
        let found = |table: &str, q: &str| -> i64 {
            let q = fts_query(q).unwrap();
            db.query_row(&format!("SELECT count(*) FROM {table} WHERE {table} MATCH ?1"), [q], |r| r.get(0)).unwrap()
        };
        assert_eq!(found("songs_fts", "joga"), 1, "diacritics are ignored");
        assert_eq!(found("songs_fts", "fluff"), 1, "a word's beginning finds it");
        assert_eq!(found("albums_fts", "bjork homo"), 1);
        assert_eq!(found("artists_fts", "orb"), 1);
        assert_eq!(fts_query("\" *"), None, "nothing left to search for");
        drop(db);
        // Each kind counted in all, beyond the one shown: an album by its own name or by a track's title, an artist by
        // their name or an album's.
        let words = |q: &str| cratarr_core::search::words(q);
        let f = lib.find(&words("bjork"), 1).unwrap();
        assert_eq!((f.tracks.len(), f.totals.tracks, f.totals.albums, f.totals.artists), (1, 2, 1, 1));
        assert_eq!(lib.find(&words("hunter"), 1).unwrap().totals.albums, 1, "by a track's title");
        assert_eq!(lib.find(&words("homogenic"), 1).unwrap().totals.artists, 1, "by an album's name");
        assert_eq!(lib.find(&words("art"), 1).unwrap().totals.genres, 1);
        // Several albums' tracks: the albums in the order asked for, each one's in its own; one asked twice once.
        let albums = lib.album_list(&crate::serve::read::AlbumOrder::ByName, 10, 0, None).unwrap();
        let id_of = |album: &str| albums.iter().find(|a| a.name == album).unwrap().id.clone();
        let (homogenic, orb) = (id_of("Homogenic"), id_of("Adventures Beyond the Ultraworld"));
        let songs = lib.songs_of_albums(&[orb.clone(), homogenic.clone(), "nothing".into(), orb]).unwrap();
        assert_eq!(songs.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["Little Fluffy Clouds", "Hunter", "Jóga"]);
        assert_eq!(fts_query("a OR b").as_deref(), Some("(\"a\" OR \"a\"*) AND (\"OR\" OR \"OR\"*) AND (\"b\" OR \"b\"*)"), "quoted: a word, not an operator");
    }

    /// How many rows of a trigram table hold these letters.
    fn tri_found(lib: &Library, tri: &str, letters: &str) -> i64 {
        lib.writer_for_tests().query_row(&format!("SELECT count(*) FROM {tri} WHERE {tri} MATCH ?1"), [format!("\"{letters}\"")], |r| r.get(0)).unwrap()
    }

    /// Every name of the library found in its trigram table by its own letters, at its own row.
    fn tri_in_step(lib: &Library) {
        let db = lib.writer_for_tests();
        for (tri, table, column) in TRIGRAMS {
            let rows: Vec<(i64, String)> =
                db.prepare(&format!("SELECT n, {column} FROM {table}")).unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
            assert!(!rows.is_empty(), "{table}");
            for (n, name) in rows {
                let letters = cratarr_rules::matcher::letters(&name);
                if letters.chars().count() < 3 {
                    continue;
                }
                let at: i64 = db
                    .query_row(&format!("SELECT count(*) FROM {tri} WHERE {tri} MATCH ?1 AND rowid = ?2"), params![format!("\"{letters}\""), n], |r| r.get(0))
                    .unwrap();
                assert_eq!(at, 1, "{table} {name:?}");
            }
        }
    }

    #[test]
    fn cratarr_letters_is_the_matchers_letters() {
        let lib = Library::open(None).unwrap();
        let db = lib.writer_for_tests();
        for t in ["Hip-Hop", "Björk", "Sigur Rós", "ﬁre Ⅳ", "ＡＢＣ", "Lo-Fi Beats", "AC/DC", "Motörhead", "", "  "] {
            let got: String = db.query_row("SELECT cratarr_letters(?1)", [t], |r| r.get(0)).unwrap();
            assert_eq!(got, cratarr_rules::matcher::letters(t), "{t:?}");
        }
        let hip: String = db.query_row("SELECT cratarr_letters('Hip-Hop')", [], |r| r.get(0)).unwrap();
        assert_eq!(hip, "hiphop");
        let none: Option<String> = db.query_row("SELECT cratarr_letters(NULL)", [], |r| r.get(0)).unwrap();
        assert_eq!(none, None);
    }

    #[test]
    fn the_trigram_tables_keep_in_step_with_the_names() {
        let rules = FolderRules::default();
        let lib = Library::open(None).unwrap();
        lib.build(&sample(), &rules).unwrap();
        tri_in_step(&lib);
        assert_eq!(tri_found(&lib, "songs_tri_fts", "littlefluffyclouds"), 1);
        assert_eq!(tri_found(&lib, "albums_tri_fts", "adventuresbeyondtheultraworld"), 1);
        assert_eq!(tri_found(&lib, "artists_tri_fts", "theorb"), 1);
        // A title and an artist changed: the new letters in, the old out.
        let changed = with(sample(), |rows| {
            tag(&mut rows[2], "title", "Perpetual Dawn");
            tag(&mut rows[2], "artist", "Orbital");
        });
        lib.credit_in_tests(&changed, &rules);
        lib.update_rows(&with_records(&changed, &rules), &rules, &Covers::new()).unwrap();
        tri_in_step(&lib);
        assert_eq!((tri_found(&lib, "songs_tri_fts", "littlefluffyclouds"), tri_found(&lib, "songs_tri_fts", "perpetualdawn")), (0, 1));
        assert_eq!((tri_found(&lib, "artists_tri_fts", "theorb"), tri_found(&lib, "artists_tri_fts", "orbital")), (0, 1));
        assert_eq!(tri_found(&lib, "albums_tri_fts", "adventuresbeyondtheultraworld"), 1, "built again, once");
        // The file gone: its song, album and artist out.
        let gone = with(changed, |rows| {
            rows.remove(2);
        });
        lib.update_rows(&with_records(&gone, &rules), &rules, &Covers::new()).unwrap();
        tri_in_step(&lib);
        assert_eq!(tri_found(&lib, "songs_tri_fts", "perpetualdawn"), 0);
        assert_eq!(tri_found(&lib, "albums_tri_fts", "adventuresbeyondtheultraworld"), 0);
        assert_eq!(tri_found(&lib, "artists_tri_fts", "orbital"), 0);
        assert_eq!(tri_found(&lib, "artists_tri_fts", "bjork"), 1);
        // Built whole again: nothing left over.
        lib.build(&sample(), &rules).unwrap();
        tri_in_step(&lib);
        assert_eq!((tri_found(&lib, "songs_tri_fts", "littlefluffyclouds"), tri_found(&lib, "songs_tri_fts", "perpetualdawn")), (1, 0));
    }

    #[test]
    fn a_library_from_before_the_trigram_tables_gets_them_on_open() {
        let dir = std::env::temp_dir().join(format!("cratarr-trigram-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("library.sqlite");
        let _ = std::fs::remove_file(&file);
        {
            let lib = Library::open(Some(file.as_path())).unwrap();
            assert!(lib.refresh(&sample(), &FolderRules::default()).unwrap());
            lib.writer_for_tests().execute_batch("DROP TABLE songs_tri_fts; DROP TABLE albums_tri_fts; DROP TABLE artists_tri_fts;").unwrap();
        }
        let lib = Library::open(Some(file.as_path())).unwrap();
        assert!(!lib.refresh(&sample(), &FolderRules::default()).unwrap(), "filled where it stood, not built again");
        tri_in_step(&lib);
        assert_eq!(tri_found(&lib, "songs_tri_fts", "littlefluffyclouds"), 1);
        assert_eq!(tri_found(&lib, "albums_tri_fts", "homogenic"), 1);
        assert_eq!(tri_found(&lib, "artists_tri_fts", "bjork"), 1);
        drop(lib);
        // Opened again: made once, left as they are.
        let lib = Library::open(Some(file.as_path())).unwrap();
        assert_eq!(tri_found(&lib, "artists_tri_fts", "bjork"), 1);
        drop(lib);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn search_finds_names_however_spelled_or_spaced() {
        let t = |n: i64, artist: &str, album: &str, title: &str| {
            row(n, &format!("{artist}/{album}/{n:02} {title}.flac"), &[("title", title), ("artist", artist), ("albumartist", artist), ("album", album), ("tracknumber", "1")])
        };
        let folders = vec![FolderRows {
            folder: FolderKey::of_row(0),
            root: "/music".into(),
            rows: vec![
                t(1, "Hip Hop Orchestra", "Big Band Nights", "Opening"),
                t(2, "Trip Hop Express", "Downtempo Sessions", "Night Train"),
                t(3, "Radiohead", "OK Computer", "Airbag"),
                t(4, "Night Owls", "Lo-Fi Beats", "Rainy Window"),
            ],
        }];
        let lib = Library::open(None).unwrap();
        lib.refresh(&folders, &FolderRules::default()).unwrap();
        let words = |q: &str| cratarr_core::search::words(q);
        let artists = |q: &str| lib.find(&words(q), 10).unwrap().artists.into_iter().map(|(a, _)| a.name).collect::<Vec<_>>();
        let albums = |q: &str| lib.find(&words(q), 10).unwrap().albums.into_iter().map(|(a, h)| (a.name, h.on)).collect::<Vec<_>>();
        // Separators don't count: the words run together find the name (no FTS term holds "hiphop").
        assert_eq!(artists("hiphop"), ["Hip Hop Orchestra"]);
        assert_eq!(lib.find(&words("hiphop"), 10).unwrap().totals.artists, 1);
        // Trip Hop Express is a candidate (it shares hip hop's trigrams) the matcher keeps out: below its floor.
        let tq = cratarr_core::search::trigram_query(&words("hiphop")).unwrap();
        let candidates: Vec<String> = lib
            .writer_for_tests()
            .prepare("SELECT a.name FROM artists_tri_fts f JOIN artists a ON a.n = f.rowid WHERE artists_tri_fts MATCH ?1")
            .unwrap()
            .query_map([&tq], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert!(candidates.iter().any(|c| c == "Trip Hop Express"), "{candidates:?}");
        assert_eq!(cratarr_rules::matcher::score("hiphop", "Trip Hop Express"), None);
        // A typo: the FTS's typo terms find it already, once; a wrong first letter only the trigrams.
        assert_eq!(artists("radiohed"), ["Radiohead"]);
        assert_eq!(artists("xadiohead"), ["Radiohead"]);
        // Spaced or run together, the album by its name.
        assert_eq!(albums("lo fi"), [("Lo-Fi Beats".to_string(), "name")]);
        assert_eq!(albums("lofi"), [("Lo-Fi Beats".to_string(), "name")]);
        let f = lib.find(&words("lofi"), 10).unwrap();
        assert_eq!((f.totals.albums, f.totals.artists, f.totals.tracks), (1, 0, 0));
        // A track by its title, run together.
        let f = lib.find(&words("rainywindow"), 10).unwrap();
        assert_eq!((f.tracks.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), f.totals.tracks), (vec!["Rainy Window"], 1));
        // Under three letters the trigram tables are not asked: what the FTS finds only.
        assert!(lib.find(&words("lf"), 10).unwrap().albums.is_empty());
    }

    /// A real catalogue, built into a library: `CRATARR_REAL_CATALOGUE=<copy of catalogue.sqlite> cargo test
    /// real_catalogue -- --ignored --nocapture`. Prints the time taken and what came out.
    #[test]
    #[ignore]
    fn real_catalogue() {
        let Ok(file) = std::env::var("CRATARR_REAL_CATALOGUE") else { return };
        let cat = crate::catalogue::Catalogue::open(Some(Path::new(&file)), vec!["/media/Music".into(), "/media/lidarr-music".into()]).unwrap();
        let lib = Library::open(None).unwrap();
        let t = std::time::Instant::now();
        assert!(lib.refresh_from(&cat, &FolderRules::default()).unwrap());
        let first = t.elapsed();
        assert!(!lib.refresh_from(&cat, &FolderRules::default()).unwrap(), "nothing changed");
        println!("read and built {:?}, checked again {:?}, (songs, albums, artists) {:?}", first, t.elapsed() - first, lib.counts().unwrap());
        // One album's files written by Cratarr (0.9.8): only its folder built again.
        let (folder, rel): (i64, String) = lib
            .writer_for_tests()
            .query_row("SELECT folder, rel FROM songs WHERE album_id = (SELECT id FROM albums ORDER BY song_count DESC LIMIT 1) LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        let path = cat.folders().get(FolderKey::of_row(folder)).unwrap().join(&rel);
        let t = std::time::Instant::now();
        let n = lib.update_files(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()), &cat, &FolderRules::default(), &[path]).unwrap();
        println!("one album's folder built again: {n} folders in {:?}", t.elapsed());
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        println!("memory: {}", status.lines().filter(|l| l.starts_with("VmHWM") || l.starts_with("VmRSS")).collect::<Vec<_>>().join(", "));
        let db = lib.writer_for_tests();
        let per_folder: Vec<(i64, i64)> =
            db.prepare("SELECT folder, count(*) FROM copies GROUP BY folder").unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
        println!("albums per folder {per_folder:?}");
        let dirs: i64 = db.query_row("SELECT count(DISTINCT folder || '/' || dir) FROM copies", [], |r| r.get(0)).unwrap();
        println!("distinct album folders {dirs}");
        // Albums whose songs lie in more than one folder, and folders split into several albums: grouping by tags vs folders.
        let split: Vec<(String, i64)> = db
            .prepare("SELECT folder || '/' || substr(rel, 1, length(rel) - length(replace(rel, rtrim(rel, replace(rel, '/', '')), ''))) d, count(DISTINCT album_id) n FROM songs GROUP BY d HAVING n > 1 ORDER BY n DESC LIMIT 8")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        println!("folders split over several albums (first 8): {split:#?}");
    }

    #[test]
    fn articles_do_not_decide_the_order() {
        assert_eq!(order_name("The Beatles"), "beatles");
        assert_eq!(order_name("A Tribe Called Quest"), "tribe called quest");
        assert_eq!(order_name("Theatre"), "theatre");
        assert_eq!(year_of("1997-09-22"), Some(1997));
        assert_eq!(leading_number("03/12"), Some(3));
    }
}

#[cfg(test)]
#[path = "library_wm_tests.rs"]
mod wm_tests;

#[cfg(test)]
#[path = "library_mtc_tests.rs"]
mod mtc_tests;

#[cfg(test)]
#[path = "library_ja_tests.rs"]
mod ja_tests;

#[cfg(test)]
mod lacks_words_tests {
    use super::Lacks;

    /// Issue #3 (the owner): an album shows "No source" where its record has no reference at any source, and nothing for a
    /// MusicBrainz id alone: a record Discogs or Bandcamp knows lacks nothing there. Red first: the word was "MusicBrainz id".
    #[test]
    fn an_album_lacks_a_source_not_a_musicbrainz_id() {
        let only_musicbrainz = Lacks { musicbrainz: true, ..Lacks::default() };
        assert!(only_musicbrainz.words().is_empty(), "no word for a MusicBrainz id alone");
        assert!(only_musicbrainz.any(), "its MusicBrainz match is still offered");
        let no_source = Lacks { musicbrainz: true, source: true, year: true, ..Lacks::default() };
        assert_eq!(no_source.words(), ["year", "source"]);
    }
}

/// What an album lacks of what the library requires (`Library::lacking`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lacks {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub cover: bool,
    pub year: bool,
    pub genre: bool,
    pub album_artist: bool,
    pub track_no: bool,
    /// Its files name no MusicBrainz release: what the MusicBrainz match is offered for, no word of its own (issue #3).
    pub musicbrainz: bool,
    /// Its record holds no reference of its own at any source, a search's included (issue #3: the word is "source", the card's
    /// "No source", lib/lacksLine).
    pub source: bool,
}

impl Lacks {
    pub fn any(&self) -> bool {
        self.cover || self.year || self.genre || self.album_artist || self.track_no || self.musicbrainz || self.source
    }

    /// What it lacks, in words (Incoming's marks).
    pub fn words(&self) -> Vec<&'static str> {
        [
            (self.cover, "cover"),
            (self.year, "year"),
            (self.genre, "genre"),
            (self.album_artist, "album artist"),
            (self.track_no, "track numbers"),
            (self.source, "source"),
        ]
        .into_iter()
        .filter_map(|(lacks, word)| lacks.then_some(word))
        .collect()
    }
}
