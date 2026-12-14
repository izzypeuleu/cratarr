//! An artist's list rows (SCENARIOS-DC3 ENT.14 (e), the cut of 2026-11-25, run 3a-5): the rows an artist's lists at
//! MusicBrainz, Discogs and Bandcamp name are kept as list rows, as a label's `label_rows` are (C56, Q33), never as records: a list read
//! (the artist's open's job, retention's paced re-read, the Discogs typing pass) makes no `listing` record, no credit and no `references`
//! row. A record is made of a row only by an open of it (C56), a request, a hand, or a copy. Pure: the store hands it what it keeps.
//!
//! - **What a row is** ([`row_of`]): a list row's one reference at its list's source (the first of that source it names, else its first;
//!   its other references and what its source says it is elsewhere, its `also`); a row naming no reference is no row.
//! - **Which rows "Not in your library" shows** ([`shown_kind`]): albums, EPs, and rows of no type yet (a list that gives none, Q32),
//!   as the records not had were.
//! - **One album, one row** ([`one_list`], A2.3, X8): a row is the record not had of the artist's that shares a reference with it,
//!   else the one of its title's key whose references say no second album; else an earlier row of its album by the same; else its own.
//! - **Which listing records were a list's alone** ([`list_only`], the 0.18 step's part `rows`): a record not had, credited to an
//!   artist by a list and nothing else, holding only what a list found, that no request, hand, copy, open or join made or keeps.

/// A reference as (source, kind, value), the value as kept.
pub type Key = (String, String, String);

/// The lists' table's place an artist's list rows are (LISTS, DEL.5; shared/lists.json's `artist_records`, kind `record`), as a label's
/// sections are its place `label`.
pub const LIST_PLACE: (&str, &str) = ("artist_records", "record");

/// A list row's one reference at its list's `source` (else its first) and the rest it names (its own others first, then what its
/// source says it is elsewhere), each once; none where it names no reference of its own (no row).
pub fn row_of(source: &str, refs: &[Key], says: &[Key]) -> Option<(Key, Vec<Key>)> {
    let main = refs.iter().find(|(s, ..)| s == source).or_else(|| refs.first())?.clone();
    let mut also: Vec<Key> = Vec::new();
    for r in refs.iter().chain(says) {
        if *r != main && !also.contains(r) {
            also.push(r.clone());
        }
    }
    Some((main, also))
}

/// Whether "Not in your library" shows a row of this type: an album, an EP, or one of no type yet (Q32).
pub fn shown_kind(kind: Option<&str>) -> bool {
    matches!(kind, None | Some("album" | "ep"))
}

/// An album as [`one_list`] weighs it: its references (lower-cased values) and its title's key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Album {
    pub refs: Vec<Key>,
    pub key: String,
}

/// Where a row goes in the one list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placed {
    /// The record (its index among those handed in) is its row.
    Record(usize),
    /// The row (its index among the rows) is its row: an earlier row of its album.
    Row(usize),
    /// A row of its own.
    Own,
}

/// Whether two albums' references say two albums (A2.3, X8): two release groups, or two Discogs masters. Discogs releases and Bandcamp
/// pages are editions or pages: two of them say nothing.
pub fn two_albums(a: &[Key], b: &[Key]) -> bool {
    [("musicbrainz", "release-group"), ("discogs", "master")].iter().any(|(s, k)| {
        let of = |x: &[Key]| x.iter().filter(|(xs, xk, _)| xs == s && xk == k).map(|(.., v)| v.to_ascii_lowercase()).collect::<Vec<_>>();
        let (x, y) = (of(a), of(b));
        !x.is_empty() && !y.is_empty() && !x.iter().any(|v| y.contains(v))
    })
}

fn shares(a: &[Key], b: &[Key]) -> bool {
    a.iter().any(|(s, k, v)| b.iter().any(|(bs, bk, bv)| bs == s && bk == k && bv.eq_ignore_ascii_case(v)))
}

/// The one list of an artist's records not had and their list rows (A2.3, X8, F2): each row, in order, is the record that shares a
/// reference with it, else the one record of its title's key whose references say no second album; else the earlier row (its own,
/// not one placed on a record) that shares a reference with it, else the one such of its title's key that says no second album; else
/// its own. A title of no key joins nothing by its name.
pub fn one_list(records: &[Album], rows: &[Album]) -> Vec<Placed> {
    let mut out: Vec<Placed> = Vec::with_capacity(rows.len());
    // The rows of their own so far, each with the references of every row placed on it.
    let mut own: Vec<(usize, Vec<Key>, String)> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let by_name = |key: &str, refs: &[Key]| !row.key.is_empty() && key == row.key && !two_albums(refs, &row.refs);
        let record = records.iter().position(|r| shares(&r.refs, &row.refs)).or_else(|| {
            let named: Vec<usize> = records.iter().enumerate().filter(|(_, r)| by_name(&r.key, &r.refs)).map(|(i, _)| i).collect();
            match named[..] {
                [one] => Some(one),
                _ => None,
            }
        });
        if let Some(r) = record {
            out.push(Placed::Record(r));
            continue;
        }
        let earlier = own.iter().position(|(_, refs, _)| shares(refs, &row.refs)).or_else(|| {
            let named: Vec<usize> = own.iter().enumerate().filter(|(_, (_, refs, key))| by_name(key, refs)).map(|(i, _)| i).collect();
            match named[..] {
                [one] => Some(one),
                _ => None,
            }
        });
        match earlier {
            Some(at) => {
                own[at].1.extend(row.refs.iter().cloned());
                out.push(Placed::Row(own[at].0));
            }
            None => {
                own.push((i, row.refs.clone(), row.key.clone()));
                out.push(Placed::Own);
            }
        }
    }
    out
}

/// What the 0.18 step's part `rows` knows of a record credited to an artist by a list (`record_artists.how = 'listing'`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    /// Every credit on it is a list's (`listing`).
    pub credits_listing_only: bool,
    /// Every reference it holds was found by a list (`link`, `search`), none by hand or by its files, none confirmed.
    pub refs_found_only: bool,
    /// A track holds it, live or retired (a copy: its files, or a file once).
    pub tracks: bool,
    /// The user data names it: a request, a Soulseek item, a crate, a playlist (retention's `protected_of`).
    pub named: bool,
    /// A hand set its count, its check, its cover or its facts.
    pub hand: bool,
    /// Its page was opened (C56: an open makes a record).
    pub opened: bool,
    /// It is merged into another, or another into it.
    pub merged: bool,
    /// A label is tied to it (a label's open, or its release's read).
    pub labels: bool,
    /// What else keeps it as retention judges it (expected, moved, shared by name, an edition link).
    pub kept: bool,
}

/// Why a listing record is kept as a record (the step's report lists each by it).
pub mod kept {
    pub const CREDITED: &str = "credited by more than a list";
    pub const REFERENCES: &str = "a reference by hand, by its files, or confirmed";
    pub const COPY: &str = "a copy: a track holds it";
    pub const NAMED: &str = "a request or the user data names it";
    pub const HAND: &str = "a hand edit";
    pub const OPENED: &str = "opened";
    pub const MERGED: &str = "merged";
    pub const LABELS: &str = "a label tied";
    pub const KEPT: &str = "kept otherwise (expected, moved, shared by name, an edition)";
}

/// Whether a listing record was a list's alone (the step's part `rows`): `Ok` to be carried as list rows, else why it stays a record,
/// the first reason in [`kept`]'s order.
pub fn list_only(l: &Listing) -> Result<(), &'static str> {
    let why = [
        (l.named, kept::NAMED),
        (l.hand, kept::HAND),
        (l.tracks, kept::COPY),
        (!l.credits_listing_only, kept::CREDITED),
        (!l.refs_found_only, kept::REFERENCES),
        (l.opened, kept::OPENED),
        (l.merged, kept::MERGED),
        (l.labels, kept::LABELS),
        (l.kept, kept::KEPT),
    ];
    match why.iter().find(|(is, _)| *is) {
        Some((_, w)) => Err(w),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(s: &str, kind: &str, v: &str) -> Key {
        (s.into(), kind.into(), v.into())
    }

    fn album(refs: &[Key], key: &str) -> Album {
        Album { refs: refs.to_vec(), key: key.into() }
    }

    #[test]
    fn a_row_is_its_one_reference_at_its_source() {
        let (rg, master, page) = (k("musicbrainz", "release-group", "g1"), k("discogs", "master", "10"), k("bandcamp", "album", "https://x.bandcamp.com/album/a"));
        // (source, refs, says) → row
        let table: Vec<(&str, Vec<Key>, Vec<Key>, Option<(Key, Vec<Key>)>)> = vec![
            ("musicbrainz", vec![rg.clone()], vec![], Some((rg.clone(), vec![]))),
            ("musicbrainz", vec![rg.clone()], vec![master.clone()], Some((rg.clone(), vec![master.clone()]))),
            ("discogs", vec![master.clone(), k("discogs", "release", "7")], vec![], Some((master.clone(), vec![k("discogs", "release", "7")]))),
            ("bandcamp", vec![page.clone()], vec![page.clone()], Some((page.clone(), vec![]))),
            ("discogs", vec![rg.clone()], vec![], Some((rg.clone(), vec![]))),
            ("discogs", vec![rg.clone(), master.clone()], vec![], Some((master.clone(), vec![rg.clone()]))),
            ("musicbrainz", vec![], vec![rg.clone()], None),
        ];
        for (source, refs, says, row) in table {
            assert_eq!(row_of(source, &refs, &says), row, "{source} {refs:?} {says:?}");
        }
    }

    #[test]
    fn not_in_your_library_shows_albums_eps_and_the_untyped() {
        for (kind, shown) in [(None, true), (Some("album"), true), (Some("ep"), true), (Some("single"), false), (Some("compilation"), false), (Some("live"), false)] {
            assert_eq!(shown_kind(kind), shown, "{kind:?}");
        }
    }

    #[test]
    fn one_album_one_row() {
        let (g1, g2, m1) = (k("musicbrainz", "release-group", "g1"), k("musicbrainz", "release-group", "g2"), k("discogs", "master", "10"));
        let records = [album(&[g1.clone()], "night walks")];
        // (rows, placed)
        let table: Vec<(Vec<Album>, Vec<Placed>)> = vec![
            // by a shared reference, whatever the title
            (vec![album(&[g1.clone()], "other")], vec![Placed::Record(0)]),
            // by the title's key where nothing says two albums
            (vec![album(&[m1.clone()], "night walks")], vec![Placed::Record(0)]),
            // two release groups: two albums
            (vec![album(&[g2.clone()], "night walks")], vec![Placed::Own]),
            // a row's second source joins its first by what its source says (shared reference)
            (vec![album(&[g2.clone()], "tides"), album(&[m1.clone(), g2.clone()], "tides")], vec![Placed::Own, Placed::Row(0)]),
            // two rows of one name and no contradiction: one
            (vec![album(&[g2.clone()], "tides"), album(&[m1.clone()], "tides")], vec![Placed::Own, Placed::Row(0)]),
            // a name two rows of their own share is no one album's (X8)
            (
                vec![album(&[g2.clone()], "tides"), album(&[k("musicbrainz", "release-group", "g3")], "tides"), album(&[m1.clone()], "tides")],
                vec![Placed::Own, Placed::Own, Placed::Own],
            ),
            // no key joins nothing by a name
            (vec![album(&[g2.clone()], ""), album(&[m1.clone()], "")], vec![Placed::Own, Placed::Own]),
        ];
        for (rows, placed) in table {
            assert_eq!(one_list(&records, &rows), placed, "{rows:?}");
        }
    }

    #[test]
    fn a_listing_record_is_a_lists_alone_only_where_nothing_else_made_or_keeps_it() {
        let bare = Listing { credits_listing_only: true, refs_found_only: true, ..Listing::default() };
        let table: Vec<(Listing, Result<(), &str>)> = vec![
            (bare.clone(), Ok(())),
            (Listing { named: true, ..bare.clone() }, Err(kept::NAMED)),
            (Listing { hand: true, ..bare.clone() }, Err(kept::HAND)),
            (Listing { tracks: true, ..bare.clone() }, Err(kept::COPY)),
            (Listing { credits_listing_only: false, ..bare.clone() }, Err(kept::CREDITED)),
            (Listing { refs_found_only: false, ..bare.clone() }, Err(kept::REFERENCES)),
            (Listing { opened: true, ..bare.clone() }, Err(kept::OPENED)),
            (Listing { merged: true, ..bare.clone() }, Err(kept::MERGED)),
            (Listing { labels: true, ..bare.clone() }, Err(kept::LABELS)),
            (Listing { kept: true, ..bare.clone() }, Err(kept::KEPT)),
            // the first reason in the order
            (Listing { named: true, tracks: true, opened: true, ..bare.clone() }, Err(kept::NAMED)),
        ];
        for (l, out) in table {
            assert_eq!(list_only(&l), out, "{l:?}");
        }
    }
}
