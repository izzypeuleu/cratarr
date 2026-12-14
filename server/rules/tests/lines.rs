//! A playlist's lines as tracks (SCENARIOS-DC1b TK4): the one membership rule against its shared cases (tests/vectors/lines.json),
//! which any other build of it (the page's, the device's) checks too.

use cratarr_rules::lines::{Line, first_of_each, first_of_each_shown, holds, not_held, shown, with_hidden, without};
use serde::Deserialize;

#[derive(Deserialize)]
struct Said {
    text: String,
    track: Option<String>,
}

impl Said {
    fn line(&self) -> Line<'_> {
        Line { text: &self.text, track: self.track.as_deref() }
    }
}

#[derive(Deserialize)]
struct Membership {
    name: String,
    lines: Vec<Said>,
    asked: Said,
    holds: bool,
    without: Vec<usize>,
}

#[derive(Deserialize)]
struct Repeats {
    name: String,
    lines: Vec<Said>,
    kept: Vec<usize>,
}

#[derive(Deserialize)]
struct NotHeld {
    name: String,
    lines: Vec<Said>,
    asked: Vec<Said>,
    new: Vec<usize>,
}

#[derive(Deserialize)]
struct Shown {
    name: String,
    copies: Vec<Option<Vec<String>>>,
    off: Vec<String>,
    shown: Vec<bool>,
}

#[derive(Deserialize)]
struct Hidden {
    name: String,
    lines: Vec<String>,
    shown: Vec<bool>,
    edited: Vec<String>,
    after: Vec<String>,
}

#[derive(Deserialize)]
struct RepeatsShown {
    name: String,
    lines: Vec<Said>,
    shown: Vec<bool>,
    kept: Vec<usize>,
}

#[derive(Deserialize)]
struct Vectors {
    about: String,
    membership: Vec<Membership>,
    repeats: Vec<Repeats>,
    not_held: Vec<NotHeld>,
    shown: Vec<Shown>,
    hidden: Vec<Hidden>,
    repeats_shown: Vec<RepeatsShown>,
}

const LINES: &str = include_str!("vectors/lines.json");

/// TK4 (T-DC1b-2): membership is by track, whatever copy a line names; Remove repeats and Add's "only the new ones" by track too.
#[test]
fn a_playlists_lines_are_its_tracks() {
    let v: Vectors = serde_json::from_str(LINES).unwrap();
    assert!(v.about.contains("TK4"));
    for c in &v.membership {
        let lines: Vec<Line<'_>> = c.lines.iter().map(Said::line).collect();
        assert_eq!(holds(&lines, &c.asked.line()), c.holds, "{}: holds", c.name);
        assert_eq!(without(&lines, &c.asked.line()), c.without, "{}: without", c.name);
    }
    for c in &v.repeats {
        let lines: Vec<Line<'_>> = c.lines.iter().map(Said::line).collect();
        assert_eq!(first_of_each(&lines), c.kept, "{}", c.name);
    }
    for c in &v.not_held {
        let (lines, asked): (Vec<Line<'_>>, Vec<Line<'_>>) = (c.lines.iter().map(Said::line).collect(), c.asked.iter().map(Said::line).collect());
        assert_eq!(not_held(&lines, &asked), c.new, "{}", c.name);
    }
}

/// LC11: a playlist follows the switch and its lines never change because a library is off. (a) A line shows while its track is on
/// (the one record-on rule); one with no track or no copy is no library's. (b), (c) An edit of what showed puts each hidden line
/// back after the shown line it followed (the one before that where it went, at the head where it followed none); Remove repeats
/// keeps every hidden line. Red first: every line showed, and an edit took what showed as every line.
#[test]
fn a_hidden_line_keeps_its_place() {
    let v: Vectors = serde_json::from_str(LINES).unwrap();
    assert!(!v.shown.is_empty() && !v.hidden.is_empty() && !v.repeats_shown.is_empty());
    for c in &v.shown {
        assert_eq!(shown(&c.copies, |l: &String| !c.off.contains(l)), c.shown, "{}", c.name);
    }
    for c in &v.hidden {
        let (lines, edited): (Vec<&str>, Vec<&str>) = (c.lines.iter().map(String::as_str).collect(), c.edited.iter().map(String::as_str).collect());
        assert_eq!(with_hidden(&lines, &c.shown, &edited), c.after, "{}", c.name);
    }
    for c in &v.repeats_shown {
        let lines: Vec<Line<'_>> = c.lines.iter().map(Said::line).collect();
        assert_eq!(first_of_each_shown(&lines, &c.shown), c.kept, "{}", c.name);
    }
}
