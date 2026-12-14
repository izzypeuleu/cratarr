//! A crate shown as records (0.18.5, the owner 2026-12-02: "Server groups records"): its tracks, in the crate's order, grouped by
//! record and the records ordered, so a page of records holds every one of its tracks the crate has, and the crate says how many
//! records it holds. Before, the page grouped the rows it had loaded (200 at a time): Origins "1 of 14 tracks" with three of its
//! tracks in the crate. One rule for the server and a device's index. Pure.
//!
//! - **A record** is its album's id, else its album's name and album artist, loosely (`recordKey`'s rule in lib/crateRecords).
//! - **Its facts** are its tracks': the first's album and album artist (else its artist), the earliest year, the latest added,
//!   the length of them all.
//! - **The order**: the crate's (its tracks' order, Best match or its own: the first track of each), turned round with `down`;
//!   or by a field in the one collation (`lists::collate`, numbers in number order), unknowns last both ways, equals in the
//!   crate's order.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

/// How a crate's records are ordered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "RecordsAsked"))]
#[serde(rename_all = "camelCase")]
pub enum RecordOrder {
    /// As its tracks come (Best match, or the crate's own order).
    #[default]
    Crate,
    Artist,
    Title,
    Year,
    Added,
    /// How many of its tracks the crate holds.
    Tracks,
    Length,
}

/// One track of the crate, as its row says it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track<'a> {
    pub album_id: Option<&'a str>,
    pub album: Option<&'a str>,
    pub album_artist: Option<&'a str>,
    pub artist: Option<&'a str>,
    pub year: Option<i64>,
    pub added: Option<i64>,
    pub secs: Option<f64>,
}

/// A record of the crate: its tracks' places in the crate's order, and its facts.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub at: Vec<usize>,
    pub title: String,
    pub artist: String,
    pub year: Option<i64>,
    pub added: Option<i64>,
    pub secs: f64,
}

/// A record's key: its album's id, else its album's name and album artist (else artist), loosely.
fn key(t: &Track) -> String {
    match t.album_id {
        Some(id) if !id.is_empty() => format!("id:{id}"),
        _ => {
            // Accents (the collation's fold) and case aside, as everywhere the crate's records are read.
            let loose = |s: Option<&str>| s.unwrap_or("").trim().chars().map(crate::names::fold).flat_map(char::to_lowercase).collect::<String>();
            format!("name:{}\n{}", loose(t.album), loose(t.album_artist.or(t.artist)))
        }
    }
}

/// The crate's tracks (in its order) as records, in `by`'s order, turned round with `down`.
pub fn records(tracks: &[Track], by: RecordOrder, down: bool) -> Vec<Record> {
    let mut out: Vec<Record> = Vec::new();
    let mut of_key: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (i, t) in tracks.iter().enumerate() {
        let at = *of_key.entry(key(t)).or_insert_with(|| {
            out.push(Record { at: Vec::new(), title: t.album.unwrap_or("").to_string(), artist: t.album_artist.or(t.artist).unwrap_or("").to_string(), year: None, added: None, secs: 0.0 });
            out.len() - 1
        });
        let r = &mut out[at];
        r.at.push(i);
        r.secs += t.secs.unwrap_or(0.0);
        if let Some(y) = t.year {
            r.year = Some(r.year.map_or(y, |x| x.min(y)));
        }
        if let Some(a) = t.added {
            r.added = Some(r.added.map_or(a, |x| x.max(a)));
        }
    }
    if by == RecordOrder::Crate {
        if down {
            out.reverse();
        }
        return out;
    }
    // Unknowns last both ways; known ones turned round with `down`; equals keep the crate's order (a stable sort).
    out.sort_by(|a, b| match by {
        RecordOrder::Artist => last(text(&a.artist), text(&b.artist), down, crate::lists::collate).then_with(|| last(text(&a.title), text(&b.title), down, crate::lists::collate)),
        RecordOrder::Title => last(text(&a.title), text(&b.title), down, crate::lists::collate),
        RecordOrder::Year => last(a.year, b.year, down, |x, y| x.cmp(&y)),
        RecordOrder::Added => last(a.added, b.added, down, |x, y| x.cmp(&y)),
        RecordOrder::Tracks => last(Some(a.at.len()), Some(b.at.len()), down, |x, y| x.cmp(&y)),
        RecordOrder::Length => last(Some(a.secs), Some(b.secs), down, |x, y| x.total_cmp(&y)),
        RecordOrder::Crate => Ordering::Equal,
    });
    out
}

/// Page `offset`, `limit` records long: its records' tracks' places, record by record, each record's in the crate's order.
pub fn page(records: &[Record], offset: usize, limit: usize) -> Vec<usize> {
    records.iter().skip(offset).take(limit).flat_map(|r| r.at.iter().copied()).collect()
}

/// Two values, an unknown after every known one whichever way round; known ones by `cmp`, turned round with `down`.
fn last<T>(a: Option<T>, b: Option<T>, down: bool, cmp: impl Fn(T, T) -> Ordering) -> Ordering {
    match (a, b) {
        (Some(x), Some(y)) => {
            let o = cmp(x, y);
            if down { o.reverse() } else { o }
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// A text, or none when it is blank.
fn text(s: &str) -> Option<&str> {
    (!s.trim().is_empty()).then_some(s)
}
