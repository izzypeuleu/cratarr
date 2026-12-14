//! SCENARIOS-S3 SE4: an album matched with a MusicBrainz release, decided in one pure home (`release_match`), against
//! `tests/vectors/release_match.json`: `requests::matching`'s cases before SE4 moved its decisions here, and their edges. Every
//! section of the file is asked of the function it names; a case's answer is compared whole.

use cratarr_domain::release_match::{File, Match, Release, agrees_words, better, candidate, differing, files_of_match, fix_of, likely_words, score, settled};
use serde::Deserialize;
use serde_json::Value;

const VECTORS: &str = include_str!("vectors/release_match.json");

#[derive(Deserialize)]
struct Vectors {
    score: Vec<Scored>,
    words: Vec<Words>,
    agrees: Vec<Agrees>,
    differing: Vec<Differing>,
    candidates: Vec<Candidate>,
    better: Vec<Better>,
    settled: Vec<Settled>,
    fixes: Vec<Fixes>,
    files_of_match: Vec<FilesOf>,
}

#[derive(Deserialize)]
struct Scored {
    case: String,
    files: Vec<File>,
    release: Release,
    #[serde(rename = "match")]
    matched: Option<Match>,
}

#[derive(Deserialize)]
struct Words {
    case: String,
    title: String,
    year: Option<u32>,
    format: String,
    differ: Vec<(usize, i64, Option<i64>)>,
    several: bool,
    words: String,
}

#[derive(Deserialize)]
struct Agrees {
    title: String,
    tracks: usize,
    words: String,
}

#[derive(Deserialize)]
struct Differing {
    case: String,
    tracks: Vec<(usize, i64, Option<i64>)>,
    differing: Vec<(usize, i64, Option<i64>)>,
}

#[derive(Deserialize)]
struct Candidate {
    case: String,
    score: i64,
    tracks: Option<usize>,
    files: usize,
    read: bool,
}

#[derive(Deserialize)]
struct Better {
    case: String,
    scored: bool,
    best: Option<bool>,
    better: bool,
}

#[derive(Deserialize)]
struct Settled {
    case: String,
    #[serde(rename = "match")]
    matched: Match,
    fits: usize,
    files: Vec<File>,
    settled: Match,
}

#[derive(Deserialize)]
struct Fixes {
    case: String,
    finding: String,
    #[serde(rename = "match")]
    matched: Match,
    fix: Value,
}

#[derive(Deserialize)]
struct FilesOf {
    case: String,
    record: Vec<(String, String)>,
    written: Vec<(String, String)>,
    file: String,
    places: Vec<usize>,
}

fn vectors() -> Vectors {
    serde_json::from_str(VECTORS).expect("release_match.json reads")
}

/// A match with only what `better` reads: whether it is certain.
fn certain(certain: bool) -> Match {
    Match {
        release: String::new(),
        release_group: None,
        title: String::new(),
        artist: String::new(),
        artist_id: None,
        year: None,
        certain,
        why: String::new(),
        tracks: Vec::new(),
        lengths: Vec::new(),
        format: String::new(),
        fits: 0,
    }
}

#[test]
fn an_albums_files_meet_a_releases_tracks_as_the_cases_say() {
    let v = vectors();
    assert!(!v.score.is_empty());
    for c in v.score {
        assert_eq!(score(&c.files, &c.release), c.matched, "{}", c.case);
    }
}

#[test]
fn a_matchs_words_say_what_was_compared() {
    let v = vectors();
    for c in v.words {
        assert_eq!(likely_words(&c.title, c.year, &c.format, &c.differ, c.several), c.words, "{}", c.case);
        for word in ["likely", "within 5", "ref"] {
            assert!(!c.words.contains(word), "{}: {}", c.case, c.words);
        }
    }
    for c in v.agrees {
        assert_eq!(agrees_words(&c.title, c.tracks), c.words);
    }
    for c in v.differing {
        assert_eq!(differing(c.tracks), c.differing, "{}", c.case);
    }
}

#[test]
fn the_best_of_a_searchs_candidates_is_chosen_as_the_cases_say() {
    let v = vectors();
    for c in v.candidates {
        assert_eq!(candidate(c.score, c.tracks, c.files), c.read, "{}", c.case);
    }
    for c in v.better {
        let best = c.best.map(certain);
        assert_eq!(better(&certain(c.scored), best.as_ref()), c.better, "{}", c.case);
    }
    for c in v.settled {
        assert_eq!(settled(c.matched, c.fits, &c.files), c.settled, "{}", c.case);
    }
}

#[test]
fn a_match_fixes_a_finding_as_the_cases_say() {
    let v = vectors();
    for c in v.fixes {
        let fix = serde_json::to_value(fix_of(&c.finding, &c.matched)).unwrap();
        assert_eq!(fix, c.fix, "{}", c.case);
    }
    for c in v.files_of_match {
        assert_eq!(files_of_match(&c.record, &c.written, &c.file), c.places, "{}", c.case);
    }
}
