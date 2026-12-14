//! A playlist's lines as tracks (SCENARIOS-DC1b TK4, T-DC1b-2): a line holds its track whatever copy it names, so a playlist holds
//! a track when any of its lines' track is that track; a line with no track (not matched yet) is what its text says. And a
//! playlist under the libraries' switch (LC11): what shows is the one record-on rule's (`lists::record_on`), and an edit of what
//! showed puts the lines that did not show back where they were, so a line never changes because its library is off.
//!
//! Pure: the caller hands each line's text and its track (`playlist_item.track`), and keeps the lines.

use std::collections::{HashMap, HashSet};

/// One line: its text, and the track it holds where it holds one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line<'a> {
    pub text: &'a str,
    pub track: Option<&'a str>,
}

/// Whether two lines hold one thing: two tracks the same track, whatever copies their texts name; else the same text.
pub fn same(a: &Line<'_>, b: &Line<'_>) -> bool {
    match (a.track, b.track) {
        (Some(x), Some(y)) => x == y,
        _ => a.text == b.text,
    }
}

/// Whether `lines` hold what `asked` holds (a membership's tick, read by track).
pub fn holds(lines: &[Line<'_>], asked: &Line<'_>) -> bool {
    lines.iter().any(|l| same(l, asked))
}

/// The places of the lines kept when what `asked` holds is taken out: every line of its track, whatever copy each names, and no
/// other.
pub fn without(lines: &[Line<'_>], asked: &Line<'_>) -> Vec<usize> {
    (0..lines.len()).filter(|&i| !same(&lines[i], asked)).collect()
}

/// The places of `asked` that `lines` do not hold yet, each track once: Add's "only the new ones" (TK4, by track).
pub fn not_held(lines: &[Line<'_>], asked: &[Line<'_>]) -> Vec<usize> {
    let mut held: Vec<Line<'_>> = lines.to_vec();
    let mut out = Vec::new();
    for (i, a) in asked.iter().enumerate() {
        if !holds(&held, a) {
            out.push(i);
            held.push(*a);
        }
    }
    out
}

/// The places of the lines Remove repeats keeps: the first line of each track, whatever copies the others name; lines with no
/// track by their text.
pub fn first_of_each(lines: &[Line<'_>]) -> Vec<usize> {
    let (mut tracks, mut untracked, mut texts) = (HashSet::new(), HashSet::new(), HashSet::new());
    let mut kept = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let repeat = match l.track {
            Some(t) => tracks.contains(t) || untracked.contains(l.text),
            None => texts.contains(l.text),
        };
        if repeat {
            continue;
        }
        match l.track {
            Some(t) => {
                tracks.insert(t);
            }
            None => {
                untracked.insert(l.text);
            }
        }
        texts.insert(l.text);
        kept.push(i);
    }
    kept
}

/// Which lines show with the libraries `on` says are switched on (LC11): each line's track's copies (`None`: a line with no track),
/// by the one record-on rule (`lists::record_on`). A line with no track, or whose track has no copy now (not matched yet, missing),
/// lies in no library and shows.
pub fn shown<L>(copies: &[Option<Vec<L>>], on: impl Fn(&L) -> bool) -> Vec<bool> {
    copies.iter().map(|c| crate::lists::record_on(c.as_deref().filter(|c| !c.is_empty()), &on)).collect()
}

/// The places of the lines Remove repeats keeps where only some show (LC11): every line that does not show, and the first line of
/// each track among those that do.
pub fn first_of_each_shown(lines: &[Line<'_>], shown: &[bool]) -> Vec<usize> {
    let shows = |i: usize| shown.get(i).copied().unwrap_or(true);
    let at: Vec<usize> = (0..lines.len()).filter(|&i| shows(i)).collect();
    let showing: Vec<Line<'_>> = at.iter().map(|&i| lines[i]).collect();
    let mut kept: Vec<usize> = first_of_each(&showing).into_iter().map(|k| at[k]).chain((0..lines.len()).filter(|&i| !shows(i))).collect();
    kept.sort_unstable();
    kept
}

/// Every line once an edit of what showed is put back among them (LC11): `shown` says which of `lines` showed, `edited` is what
/// showed, reordered or with some left out. The shown lines come as edited; each line that did not show keeps its place after
/// the shown line it followed (the one before that where it was left out, and so on), at the head where it followed none.
pub fn with_hidden<'a>(lines: &[&'a str], shown: &[bool], edited: &[&'a str]) -> Vec<&'a str> {
    let shows = |i: usize| shown.get(i).copied().unwrap_or(true);
    let at: HashMap<(&str, usize), usize> = times(edited.iter().copied()).into_iter().enumerate().map(|(p, k)| (k, p)).collect();
    let mut keys = times((0..lines.len()).filter(|&i| shows(i)).map(|i| lines[i])).into_iter();
    // Where each line that did not show goes: 0 the head, p + 1 after the edit's p-th line.
    let mut after: Vec<Vec<&'a str>> = vec![Vec::new(); edited.len() + 1];
    let mut anchor = 0;
    for (i, &line) in lines.iter().enumerate() {
        if !shows(i) {
            after[anchor].push(line);
        } else if let Some(p) = keys.next().and_then(|k| at.get(&k)) {
            anchor = p + 1;
        }
    }
    let mut out: Vec<&'a str> = after[0].clone();
    for (p, &line) in edited.iter().enumerate() {
        out.push(line);
        out.extend(after[p + 1].iter().copied());
    }
    out
}

/// Each text with which of its times it is: a line told from another of the same text by its place among them.
fn times<'a>(texts: impl Iterator<Item = &'a str>) -> Vec<(&'a str, usize)> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    texts
        .map(|t| {
            let n = seen.entry(t).or_default();
            *n += 1;
            (t, *n - 1)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line<'a>(text: &'a str, track: Option<&'a str>) -> Line<'a> {
        Line { text, track }
    }

    /// TK4: Drive holds tr-423 by its MORE line; asked by its MUSIC line, it holds it, and taking it out takes that line.
    #[test]
    fn a_line_holds_its_track_whatever_copy_it_names() {
        let drive = [line("../more/3.flac", Some("tr-423")), line("5.flac", Some("tr-425")), line("5.flac", Some("tr-425")), line("X/never.mp3", None)];
        let music = line("3.flac", Some("tr-423"));
        assert!(holds(&drive, &music));
        assert_eq!(without(&drive, &music), [1, 2, 3]);
        assert_eq!(without(&drive, &line("5.flac", Some("tr-425"))), [0, 3], "both of its lines");
        assert!(holds(&drive, &line("X/never.mp3", None)), "a line with no track by its text");
        assert!(!holds(&drive, &line("X/other.mp3", None)));
        assert_eq!(first_of_each(&[music, drive[0], drive[3], drive[3]]), [0, 2], "two copies of one track are repeats");
        assert_eq!(not_held(&drive, &[music, line("7.flac", Some("tr-427")), line("../more/7.flac", Some("tr-427"))]), [1], "only the new, each once");
    }
}
