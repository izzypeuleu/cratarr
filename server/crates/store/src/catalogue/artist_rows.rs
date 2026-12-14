//! An artist's list rows (SCENARIOS-DC3 ENT.14 (e), run 3a-5): the rows of an artist's lists at MusicBrainz, Discogs and Bandcamp kept
//! as list rows, as a label's `label_rows` are (C56, Q33), never as records. A list read (the artist's open's job, retention's paced
//! re-read, the Discogs typing pass) writes here alone: no `listing` record, no credit, no `references` row. The id a list was found
//! by now is kept beside its rows (`artist_list_ids`), and when each list was read (`artist_list_reads`). A record is made of a row only
//! by an open of it (C56), a request, a hand or a copy; a record a row names is seen by each read of it (RT01).
//!
//! "Not in your library" ([`Catalogue::not_had_of`]) and Insights' Missing albums ([`Catalogue::missing_everywhere`]) read the records
//! not had credited to the artist and these rows, one album one row (`cratarr_domain::artist_rows::one_list`); a row a record holds is
//! that record's, a row the house has by its names is had.
//!
//! The 0.18 step's part `rows` ([`Catalogue::step_018_rows`]) carries every listing record only an artist's list made into rows, once,
//! with its mark (`cratarr_domain::artist_rows::list_only`); one a request, a hand, a copy, an open or a join made or keeps stays.

use cratarr_domain::ids::ArtistId;
use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

use super::records::{Listing, Ref, ReferenceRow, Requested};
use super::step_018::FactsReport;
use super::{Catalogue, now};
use cratarr_library::ids;
use cratarr_domain::artist_rows as rules;

pub(super) const SCHEMA: &str = "
-- ENT.14 (e): an artist's list rows as its lists name them, a cache and not records: no record is made of one until it is opened.
-- `source`, `ref_kind`, `ref_value`: the row's reference at its list's source (a release group; a master or a release; an album
-- page); `also` its other references and what its source says it is elsewhere (JSON [[source, kind, value], ...]). `at`: when its
-- list last named it. Let go of by RT01's daily pass six months on, and with its artist.
CREATE TABLE IF NOT EXISTS artist_rows (
  artist INTEGER NOT NULL, source TEXT NOT NULL, ref_kind TEXT NOT NULL, ref_value TEXT NOT NULL,
  title TEXT NOT NULL, year INTEGER, kind TEXT, released TEXT, genres TEXT, cover TEXT, also TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL,
  PRIMARY KEY (artist, source, ref_kind, ref_value)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS artist_rows_by_ref ON artist_rows (source, ref_kind, ref_value);
-- ENT.14: the id each of an artist's lists was found by now (a search, MusicBrainz's link), kept with its rows, not as a reference.
CREATE TABLE IF NOT EXISTS artist_list_ids (
  artist INTEGER NOT NULL, source TEXT NOT NULL, kind TEXT NOT NULL, value TEXT NOT NULL, how TEXT NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (artist, source, kind, value)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS artist_list_ids_by_value ON artist_list_ids (source, kind, value);
-- C53a: when an artist's list at a source was last read, so it is read again only once old.
CREATE TABLE IF NOT EXISTS artist_list_reads (artist INTEGER NOT NULL, source TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (artist, source)) WITHOUT ROWID;
";

/// The triggers that owe an artist's view its rows' changes (LVA.1), as `artists::triggers` owe the rest.
fn triggers() -> String {
    let owed = |at: &str| {
        format!(
            "DELETE FROM artist_owed WHERE artist = {at}.artist; INSERT INTO artist_owed (artist) VALUES ({at}.artist);"
        )
    };
    [("rows_insert", "INSERT", owed("NEW")), ("rows_delete", "DELETE", owed("OLD"))]
        .iter()
        .map(|(name, when, body)| format!("DROP TRIGGER IF EXISTS artist_owed_{name}; CREATE TRIGGER artist_owed_{name} AFTER {when} ON artist_rows BEGIN {body} END;"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The rows' tables and their triggers, as the catalogue opens, after the artists' (`artist_owed`).
pub(super) fn start(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA)?;
    conn.execute_batch(&format!("BEGIN; {} COMMIT;", triggers()))?;
    Ok(())
}

/// How long a row stays after its list last named it (RT01: six months, as a record not had nobody saw).
pub const ROWS_KEPT: i64 = super::records::KEPT_UNSEEN;

/// The rows a part of `forget_quiet_rows` lets go of (H3): small enough that a part is well inside a turn.
const FORGET_SLICE: i64 = 500;

/// The 0.18 step's part `rows`' mark in `meta`, holding its report.
pub const ROWS: &str = "018:rows";

/// A row of an artist's list, as kept.
#[derive(Debug, Clone, PartialEq)]
pub struct ArtistRow {
    pub artist: ArtistId,
    /// Its reference at its list's source.
    pub reference: Ref,
    pub title: String,
    pub year: Option<i32>,
    pub kind: Option<String>,
    pub released: Option<String>,
    pub genres: Vec<String>,
    pub cover: Option<String>,
    /// Its other references, and what its source says it is elsewhere.
    pub also: Vec<Ref>,
    pub at: i64,
}

impl ArtistRow {
    /// Every reference it names, its own first.
    pub fn refs(&self) -> Vec<Ref> {
        std::iter::once(self.reference.clone()).chain(self.also.iter().cloned()).collect()
    }
}

/// What "Not in your library" lists: a record not had, or a row no record holds.
#[derive(Debug, Clone, PartialEq)]
pub enum NotHad {
    Record(Requested),
    Row(ArtistRow),
}

impl NotHad {
    /// Its title, as the list shows it.
    pub fn title(&self) -> &str {
        match self {
            NotHad::Record(q) => &q.row.title,
            NotHad::Row(r) => &r.title,
        }
    }

    /// The record it is, where one holds it.
    pub fn record(&self) -> Option<i64> {
        match self {
            NotHad::Record(q) => Some(q.row.id),
            NotHad::Row(_) => None,
        }
    }
}

fn key(r: &Ref) -> rules::Key {
    (r.source.clone(), r.kind.clone(), r.value.clone())
}

fn also_text(also: &[Ref]) -> Result<String> {
    if also.is_empty() {
        return Ok(String::new());
    }
    Ok(serde_json::to_string(&also.iter().map(|r| [r.source.as_str(), r.kind.as_str(), r.value.as_str()]).collect::<Vec<_>>())?)
}

fn also_of(text: &str) -> Vec<Ref> {
    if text.is_empty() {
        return Vec::new();
    }
    serde_json::from_str::<Vec<[String; 3]>>(text).unwrap_or_default().into_iter().map(|[s, k, v]| Ref::new(&s, &k, &v)).collect()
}

/// Genres as a column holds them (as `records.genres`).
const GENRES_APART: char = '\u{1f}';

const ROW_COLUMNS: &str = "artist, source, ref_kind, ref_value, title, year, kind, released, genres, cover, also, at";

fn row_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<ArtistRow> {
    let genres: Option<String> = r.get(8)?;
    let also: String = r.get(10)?;
    Ok(ArtistRow {
        artist: ArtistId::from_raw(r.get(0)?),
        reference: Ref { source: r.get(1)?, kind: r.get(2)?, value: r.get(3)? },
        title: r.get(4)?,
        year: r.get(5)?,
        kind: r.get(6)?,
        released: r.get(7)?,
        genres: genres.map(|g| g.split(GENRES_APART).map(str::to_string).collect()).unwrap_or_default(),
        cover: r.get(9)?,
        also: also_of(&also),
        at: r.get(11)?,
    })
}

/// An artist's rows, by source in the lists' order (MusicBrainz, Discogs, Bandcamp: the first of an album's rows names it, as the
/// records these rows replace were named before 3a-5), then by reference.
fn rows_in(db: &Connection, artist: ArtistId) -> Result<Vec<ArtistRow>> {
    // SE2: the records' tables read here, made as the records.
    let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    let mut st = db.prepare_cached(&format!("SELECT {ROW_COLUMNS} FROM artist_rows WHERE artist = ?1
         ORDER BY CASE source WHEN 'musicbrainz' THEN 0 WHEN 'discogs' THEN 1 WHEN 'bandcamp' THEN 2 ELSE 3 END, source, ref_kind, ref_value"))?;
    Ok(st.query_map([artist.number()], row_of)?.collect::<rusqlite::Result<_>>()?)
}

/// A list's row as kept at `source` (`rules::row_of`): none where it names no reference there.
fn kept_of(artist: ArtistId, source: &str, l: &Listing, at: i64) -> Option<ArtistRow> {
    let refs: Vec<rules::Key> = l.refs.iter().map(key).collect();
    let says: Vec<rules::Key> = l.says.iter().map(key).collect();
    let (main, also) = rules::row_of(source, &refs, &says)?;
    Some(ArtistRow {
        artist,
        reference: Ref::new(&main.0, &main.1, &main.2),
        title: l.title.clone(),
        year: l.year,
        kind: l.kind.clone(),
        released: l.released.clone(),
        genres: l.genres.clone(),
        cover: l.cover.clone(),
        also: also.iter().map(|(s, k, v)| Ref::new(s, k, v)).collect(),
        at,
    })
}

/// A row written as kept, in the caller's transaction.
fn put_row_in(tx: &Connection, r: &ArtistRow) -> Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    let genres = (!r.genres.is_empty()).then(|| r.genres.join(&GENRES_APART.to_string()));
    tx.prepare_cached(&format!("INSERT INTO artist_rows ({ROW_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)"))?.execute(params![
        r.artist.number(),
        r.reference.source,
        r.reference.kind,
        r.reference.value,
        r.title,
        r.year,
        r.kind,
        r.released,
        genres,
        r.cover,
        also_text(&r.also)?,
        r.at
    ])?;
    Ok(())
}

/// The records `refs` name, seen at `at` (RT01: each list sees what it lists, Bandcamp's too, Z4), never earlier than they were. In
/// the caller's transaction.
fn see_in(tx: &Connection, refs: &[Ref], at: i64) -> Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    for r in refs {
        for subject in super::records::subjects_in(tx, r)? {
            if let Some(record) = ids::record_number(&subject).and_then(|id| super::records::merged_end(tx, id).ok().flatten()) {
                tx.prepare_cached(super::records::SEEN)?.execute(params![record, at])?;
            }
        }
    }
    Ok(())
}

/// `source`'s list of `artist` kept as their rows at `at`, in the caller's transaction: rows it no longer names gone, rows that
/// changed written anew, the rest only dated (so the change log hears only what changed); a row of no reference at its source left
/// out, a reference listed twice kept once. `whole`: the list is the whole of it (else, another id's list of the artist at the source,
/// MATCH.8 (f), its rows join those kept). The records the rows name seen. How many rows.
pub(super) fn keep_rows_in(tx: &Connection, artist: ArtistId, source: &str, list: &[Listing], whole: bool, at: i64) -> Result<usize> {
    // SE2: the records' tables written here, made as the records.
    let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    let mut new: BTreeMap<rules::Key, ArtistRow> = BTreeMap::new();
    for l in list {
        if let Some(row) = kept_of(artist, source, l, at) {
            new.entry(key(&row.reference)).or_insert(row);
        }
    }
    let old: BTreeMap<rules::Key, ArtistRow> = {
        let mut st = tx.prepare_cached(&format!("SELECT {ROW_COLUMNS} FROM artist_rows WHERE artist = ?1 AND source = ?2"))?;
        st.query_map(params![artist.number(), source], row_of)?.collect::<rusqlite::Result<Vec<_>>>()?.into_iter().map(|r| (key(&r.reference), r)).collect()
    };
    let delete = "DELETE FROM artist_rows WHERE artist = ?1 AND source = ?2 AND ref_kind = ?3 AND ref_value = ?4";
    for (k, _) in old.iter().filter(|(k, _)| whole && !new.contains_key(*k)) {
        tx.prepare_cached(delete)?.execute(params![artist.number(), k.0, k.1, k.2])?;
    }
    for (k, row) in &new {
        match old.get(k) {
            Some(was) if ArtistRow { at, ..was.clone() } == *row => {
                tx.prepare_cached("UPDATE artist_rows SET at = ?5 WHERE artist = ?1 AND source = ?2 AND ref_kind = ?3 AND ref_value = ?4")?.execute(params![artist.number(), k.0, k.1, k.2, at])?;
            }
            Some(_) => {
                tx.prepare_cached(delete)?.execute(params![artist.number(), k.0, k.1, k.2])?;
                put_row_in(tx, row)?;
            }
            None => put_row_in(tx, row)?,
        }
        see_in(tx, &row.refs(), at)?;
    }
    Ok(new.len())
}

/// One row of `artist`'s list at `source` kept at `at` (the Discogs typing pass's: a master typed an album or an EP of theirs), beside
/// the others, in the caller's transaction; the records it names seen.
pub(super) fn keep_row_in(tx: &Connection, artist: ArtistId, source: &str, l: &Listing, at: i64) -> Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    let Some(row) = kept_of(artist, source, l, at) else { return Ok(()) };
    tx.prepare_cached("DELETE FROM artist_rows WHERE artist = ?1 AND source = ?2 AND ref_kind = ?3 AND ref_value = ?4")?.execute(params![
        artist.number(),
        row.reference.source,
        row.reference.kind,
        row.reference.value
    ])?;
    put_row_in(tx, &row)?;
    see_in(tx, &row.refs(), at)
}

/// An artist's rows, the ids their lists were found by and their read times gone (RT01b: the artist forgotten), in the caller's
/// transaction.
pub(super) fn forget_artist_in(tx: &Connection, artist: ArtistId) -> Result<()> {
    for table in ["artist_rows", "artist_list_ids", "artist_list_reads"] {
        tx.prepare_cached(&format!("DELETE FROM {table} WHERE artist = ?1"))?.execute([artist.number()])?;
    }
    Ok(())
}

/// The ids `artist`'s lists were found by, as references, and each list's read time on the ids it is read by (its source's: the lists'
/// reads keep them, never the references): what `Catalogue::artist_known` adds to what the references keep. On the caller's connection.
pub(super) fn list_known_in(db: &Connection, artist: ArtistId, refs: &mut Vec<(Ref, ReferenceRow)>) -> Result<()> {
    // SE2: the records' tables read here, made as the records.
    let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    let reads: BTreeMap<String, i64> = db.prepare_cached("SELECT source, at FROM artist_list_reads WHERE artist = ?1")?.query_map([artist.number()], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let found: Vec<(Ref, String, i64)> = db
        .prepare_cached("SELECT source, kind, value, how, at FROM artist_list_ids WHERE artist = ?1 ORDER BY source, kind, value")?
        .query_map([artist.number()], |r| Ok((Ref { source: r.get(0)?, kind: r.get(1)?, value: r.get(2)? }, r.get(3)?, r.get(4)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (r, row) in refs.iter_mut() {
        row.read_at = if r.kind == "artist" { reads.get(&r.source).copied() } else { None };
    }
    for (r, how, at) in found {
        if refs.iter().any(|(held, _)| *held == r) {
            continue;
        }
        let read_at = reads.get(&r.source).copied();
        refs.push((r, ReferenceRow { at, how, confirmed: false, read_at }));
    }
    refs.sort_by(|(a, _), (b, _)| (&a.source, &a.kind, &a.value).cmp(&(&b.source, &b.kind, &b.value)));
    Ok(())
}

/// The records not had of an artist and their rows no record holds, one album one row (`rules::one_list`): `records` the records not
/// had credited to them (`missing_of`'s rule); each row a record holds by a reference is that record's (shown where it is not had and of
/// a kind shown), one the house has by its names (`held_by_names_in`, Z6) is had and not shown, any other its own row. `names` read
/// once for every call that passes it. On the caller's connection.
pub(super) fn not_had_in(db: &Connection, artist: ArtistId, records: Vec<Requested>, names: &mut super::records::FoldedNames) -> Result<Vec<NotHad>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    use super::identity::title_key;
    let rows: Vec<ArtistRow> = rows_in(db, artist)?.into_iter().filter(|r| rules::shown_kind(r.kind.as_deref())).collect();
    let mut shown: BTreeSet<i64> = records.iter().map(|q| q.row.id).collect();
    if rows.is_empty() {
        return Ok(records.into_iter().map(NotHad::Record).collect());
    }
    // SCENARIOS-CI CI.6: the record holding a row's reference is that row's, credited or not: it joins the records the rows are
    // placed on, so no row goes by its title to another record while one holds its release group.
    let mut records = records;
    for row in &rows {
        let Some(record) = super::records::found_by_reference(db, &Listing { refs: row.refs(), ..Listing::default() })? else { continue };
        if shown.contains(&record) {
            continue;
        }
        let Some(q) = super::records::read_records_in(db, &[record], names)?.into_iter().next() else { continue };
        if q.holder.is_none() && q.row.retired_at.is_none() && rules::shown_kind(q.row.kind.as_deref()) {
            shown.insert(record);
            records.push(q);
        }
    }
    let lower = |refs: &[(String, String, String)]| refs.iter().map(|(s, k, v)| (s.clone(), k.clone(), v.to_ascii_lowercase())).collect::<Vec<_>>();
    let albums_of_records: Vec<rules::Album> = records.iter().map(|q| rules::Album { refs: lower(&q.refs), key: title_key(&q.row.title) }).collect();
    let albums_of_rows: Vec<rules::Album> = rows.iter().map(|r| rules::Album { refs: lower(&r.refs().iter().map(key).collect::<Vec<_>>()), key: title_key(&r.title) }).collect();
    let placed = rules::one_list(&albums_of_records, &albums_of_rows);
    // A record a row is (by a reference, or by its names: F2) shows what the row adds: its album page, its release group (A2.3).
    for (i, p) in placed.iter().enumerate() {
        if let rules::Placed::Record(r) = p {
            let q = &mut records[*r];
            for x in rows[i].refs() {
                match (x.source.as_str(), x.kind.as_str()) {
                    ("bandcamp", "album") if q.bandcamp.is_none() => q.bandcamp = Some(x.value.clone()),
                    ("musicbrainz", "release-group") if q.groups.is_empty() => q.groups.push(x.value.clone()),
                    _ => {}
                }
            }
        }
    }
    let mut out: Vec<NotHad> = records.iter().cloned().map(NotHad::Record).collect();
    // Each row of its own with the references of every row placed on it.
    let mut groups: BTreeMap<usize, Vec<Ref>> = BTreeMap::new();
    for (i, p) in placed.iter().enumerate() {
        match p {
            rules::Placed::Own => groups.entry(i).or_default().extend(rows[i].refs()),
            rules::Placed::Row(at) => groups.entry(*at).or_default().extend(rows[i].refs()),
            rules::Placed::Record(_) => {}
        }
    }
    let name: String = db.prepare_cached("SELECT name FROM artists WHERE id = ?1")?.query_row([artist.number()], |r| r.get(0)).optional()?.unwrap_or_default();
    for (i, refs) in groups {
        let row = &rows[i];
        match super::records::found_by_reference(db, &Listing { refs, ..Listing::default() })? {
            Some(record) => {
                if !shown.insert(record) {
                    continue;
                }
                let Some(q) = super::records::read_records_in(db, &[record], names)?.into_iter().next() else { continue };
                if q.holder.is_none() && q.row.retired_at.is_none() && rules::shown_kind(q.row.kind.as_deref()) {
                    out.push(NotHad::Record(q));
                }
            }
            None => {
                let held = super::records::held_by_names_in(db, &[(row.reference.clone(), name.as_str(), row.title.as_str())], names)?;
                if held.first().copied().flatten().is_none() {
                    // One album, one row: it names what every row of its album names, and takes the facts it lacks from them.
                    let mut shown = row.clone();
                    for (j, p) in placed.iter().enumerate() {
                        if *p != rules::Placed::Row(i) {
                            continue;
                        }
                        for r in rows[j].refs() {
                            if !shown.refs().contains(&r) {
                                shown.also.push(r);
                            }
                        }
                        shown.year = shown.year.or(rows[j].year);
                        shown.kind = shown.kind.clone().or(rows[j].kind.clone());
                        shown.cover = shown.cover.clone().or(rows[j].cover.clone());
                    }
                    out.push(NotHad::Row(shown));
                }
            }
        }
    }
    Ok(out)
}

impl Catalogue {
    /// `source`'s list of `artist` read now and kept as their rows (`keep_rows_in`, ENT.14 (e)), and when it was read: no record, no
    /// credit, no reference. `whole`: as `keep_rows_in` takes it. How many rows. Blocking.
    pub fn keep_artist_rows(&self, artist: ArtistId, source: &str, list: &[Listing], whole: bool) -> Result<usize> {
        // SE2: the records' tables written here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| {
            let at = now();
            let n = keep_rows_in(tx, artist, source, list, whole, at)?;
            tx.prepare_cached("INSERT INTO artist_list_reads (artist, source, at) VALUES (?1, ?2, ?3) ON CONFLICT (artist, source) DO UPDATE SET at = max(at, excluded.at)")?
                .execute(params![artist.number(), source, at])?;
            Ok(n)
        })
    }

    /// An artist's rows, by source in the lists' order, then by reference. On a reader. Blocking.
    pub fn artist_rows(&self, artist: ArtistId) -> Result<Vec<ArtistRow>> {
        rows_in(&*self.reader()?, artist)
    }

    /// The id `artist`'s list was found by now (`how`: a search, MusicBrainz's link), kept with their rows (ENT.14: not a reference),
    /// where no other artist holds it, as a reference or as the id a list of theirs was found by (A2.1.3, A2.2.2): else that artist,
    /// and nothing kept. Blocking.
    pub fn list_found(&self, artist: ArtistId, known: &Ref, how: &str) -> Result<Option<i64>> {
        // SE2: the records' tables written here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| {
            let by_reference = super::records::subjects_in(tx, known)?.iter().filter_map(|s| ids::artist_number(s)).find(|h| *h != artist.number());
            let by_list: Option<i64> = tx
                .prepare_cached("SELECT artist FROM artist_list_ids WHERE source = ?1 AND kind = ?2 AND value = ?3 AND artist <> ?4 ORDER BY at LIMIT 1")?
                .query_row(params![known.source, known.kind, known.value, artist.number()], |r| r.get(0))
                .optional()?;
            if let Some(holder) = by_reference.or(by_list) {
                return Ok(Some(holder));
            }
            tx.prepare_cached(
                "INSERT INTO artist_list_ids (artist, source, kind, value, how, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (artist, source, kind, value) DO UPDATE SET how = excluded.how, at = excluded.at",
            )?
            .execute(params![artist.number(), known.source, known.kind, known.value, how, now()])?;
            Ok(None)
        })
    }

    /// `artist`'s rows of the album one of `refs` names (a row of their list opened from their page, C56): the row naming it, first by
    /// `refs`' order, and the rows one album with it (`rules::one_list`, A2.3), it first; none where no row names it. On a reader.
    /// Blocking.
    pub fn artist_rows_naming(&self, artist: ArtistId, refs: &[Ref]) -> Result<Vec<ArtistRow>> {
        use super::identity::title_key;
        let rows = self.artist_rows(artist)?;
        let names = |row: &ArtistRow, r: &Ref| row.refs().iter().any(|x| x.source == r.source && x.kind == r.kind && x.value.eq_ignore_ascii_case(&r.value));
        let Some(at) = refs.iter().find_map(|r| rows.iter().position(|row| names(row, r))) else { return Ok(Vec::new()) };
        let albums: Vec<rules::Album> = rows.iter().map(|r| rules::Album { refs: r.refs().iter().map(|x| (x.source.clone(), x.kind.clone(), x.value.to_ascii_lowercase())).collect(), key: title_key(&r.title) }).collect();
        let placed = rules::one_list(&[], &albums);
        let lead = |i: usize| match placed[i] {
            rules::Placed::Row(j) => j,
            _ => i,
        };
        let group = lead(at);
        let mut out = vec![rows[at].clone()];
        out.extend((0..rows.len()).filter(|&i| i != at && lead(i) == group).map(|i| rows[i].clone()));
        Ok(out)
    }

    /// A record opened from a row of `artist`'s list credited to them (`listing`), where nobody is credited on it yet (Z3). Whether it
    /// was. Blocking.
    pub fn credit_listed(&self, record: i64, artist: ArtistId) -> Result<bool> {
        // SE2: the records' tables written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| {
            let Some(record) = super::records::merged_end(tx, record)? else { return Ok(false) };
            let credited = tx
                .prepare_cached("INSERT INTO record_artists (record, artist, position, how) SELECT ?1, ?2, 0, 'listing' WHERE NOT EXISTS (SELECT 1 FROM record_artists WHERE record = ?1)")?
                .execute(params![record, artist.number()])?
                > 0;
            if credited {
                super::records::mains_changed(tx, record)?;
            }
            Ok(credited)
        })
    }

    /// An artist's records not had and their rows no record holds, as their page lists them (`not_had_in` over `missing_of`). On one
    /// reader. Blocking.
    pub fn not_had_of(&self, artist: ArtistId) -> Result<Vec<NotHad>> {
        let records = self.missing_of(artist)?;
        let read = |db: &Connection| -> Result<Vec<NotHad>> {
            let mut names = None;
            not_had_in(db, artist, records.clone(), &mut names)
        };
        read(&*self.reader()?)
    }

    /// The rows their lists last named six months ago or more, let go of at `now` (RT01, as a record not had nobody saw). How many.
    /// A job's, in turns (H3: one delete held the writer 25 s on production): `FORGET_SLICE` rows a part, so a request's write
    /// waits one turn at most. Blocking.
    pub fn forget_quiet_rows(&self, now: i64, job: &cratarr_core::run::job::Job) -> Result<usize> {
        // SE2: the records' tables written here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let mut gone = 0;
        self.store.write_in_turns(job, |tx| {
            let n = tx.execute(
                "DELETE FROM artist_rows WHERE (artist, source, ref_kind, ref_value) IN
                   (SELECT artist, source, ref_kind, ref_value FROM artist_rows WHERE at < ?1 LIMIT ?2)",
                rusqlite::params![now - ROWS_KEPT, FORGET_SLICE],
            )?;
            gone += n;
            Ok(i64::try_from(n).is_ok_and(|n| n == FORGET_SLICE))
        })?;
        Ok(gone)
    }

    /// The 0.18 step's part `rows` (ENT.14 (e), run 3a-5), once: every record credited by an artist's list that the list alone made
    /// (`rules::list_only`; `protected` the records the user data names: a request's, a Soulseek item's, a crate's) carried into that
    /// artist's rows, one a source of its references (`rules::row_of`), and forgotten (its tombstone left, its id never given again);
    /// every other listing record kept, listed by why. The read times kept on the artists' references carried to their lists' reads.
    /// One IMMEDIATE transaction whose last write is its mark; `after` heard after its writes and before its mark. Done before: none.
    /// Blocking.
    pub fn step_018_rows(&self, protected: &BTreeSet<i64>, after: &dyn Fn() -> Result<()>) -> Result<Option<FactsReport>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let report = match self.store.write_blocking(|tx| {
            // SE2: catalogue.meta made as the catalogue, its file's owner.
            let meta_marked = crate::catalogue::as_catalogue(|| tx.query_row("SELECT 1 FROM meta WHERE key = ?1", [ROWS], |_| Ok(())).optional())?.is_some();
            if meta_marked {
                return Ok(std::ops::ControlFlow::Break(None));
            }
            let at = now();
            let mut report = FactsReport::default();
            let listing: Vec<(i64, i64, rules::Listing)> = tx
                .prepare(
                    "SELECT r.id,
                            (SELECT a.artist FROM record_artists a WHERE a.record = r.id AND a.how = 'listing' ORDER BY a.position, a.artist LIMIT 1),
                            NOT EXISTS (SELECT 1 FROM record_artists a WHERE a.record = r.id AND a.how <> 'listing'),
                            NOT EXISTS (SELECT 1 FROM \"references\" f WHERE f.subject = 'al-' || r.id AND (f.how NOT IN ('link', 'search') OR f.confirmed = 1)),
                            EXISTS (SELECT 1 FROM tracks t WHERE t.record = r.id),
                            r.counted_by_hand <> 0 OR r.checked_by_hand <> 0 OR EXISTS (SELECT 1 FROM record_credit_hand h WHERE h.record = r.id),
                            r.opened_at IS NOT NULL,
                            r.merged_into IS NOT NULL OR EXISTS (SELECT 1 FROM records m WHERE m.merged_into = r.id),
                            EXISTS (SELECT 1 FROM record_labels l WHERE l.record = r.id),
                            r.id IN (SELECT record FROM expected) OR r.id IN (SELECT record FROM album_moved) OR r.id IN (SELECT record FROM shared_name_records)
                              OR r.id IN (SELECT record FROM edition_links) OR r.id IN (SELECT of FROM edition_links)
                     FROM records r WHERE EXISTS (SELECT 1 FROM record_artists a WHERE a.record = r.id AND a.how = 'listing') ORDER BY r.id",
                )?
                .query_map([], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        rules::Listing {
                            credits_listing_only: r.get(2)?,
                            refs_found_only: r.get(3)?,
                            tracks: r.get(4)?,
                            named: false,
                            hand: r.get(5)?,
                            opened: r.get(6)?,
                            merged: r.get(7)?,
                            labels: r.get(8)?,
                            kept: r.get(9)?,
                        },
                    ))
                })?
                .collect::<rusqlite::Result<_>>()?;
            report.count("listing records read", listing.len() as u64);
            let mut uncredited: BTreeSet<i64> = BTreeSet::new();
            for (record, artist, mut facts) in listing {
                facts.named = protected.contains(&record);
                if let Err(why) = rules::list_only(&facts) {
                    report.count("kept as records", 1);
                    report.list(why, ids::record(record));
                    continue;
                }
                let (title, year, kind, released, genres, cover, seen, born): (Option<String>, Option<i32>, Option<String>, Option<String>, Option<String>, Option<String>, Option<i64>, i64) = tx
                    .query_row("SELECT title, year, kind, released, genres, cover, seen_at, born FROM records WHERE id = ?1", [record], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?))
                    })?;
                let refs: Vec<Ref> = tx
                    .prepare_cached("SELECT source, kind, value FROM \"references\" WHERE subject = ?1 ORDER BY source, kind, value")?
                    .query_map([ids::record(record)], |r| Ok(Ref { source: r.get(0)?, kind: r.get(1)?, value: r.get(2)? }))?
                    .collect::<rusqlite::Result<_>>()?;
                let listed = Listing {
                    title: title.unwrap_or_default(),
                    year,
                    kind,
                    released,
                    genres: genres.map(|g| g.split(GENRES_APART).map(str::to_string).collect()).unwrap_or_default(),
                    cover,
                    refs: refs.clone(),
                    ..Listing::default()
                };
                let sources: BTreeSet<&str> = refs.iter().map(|r| r.source.as_str()).collect();
                let mut rows = 0;
                for source in sources {
                    if let Some(row) = kept_of(ArtistId::from_raw(artist), source, &listed, seen.unwrap_or(born)) {
                        tx.prepare_cached("DELETE FROM artist_rows WHERE artist = ?1 AND source = ?2 AND ref_kind = ?3 AND ref_value = ?4")?.execute(params![
                            artist,
                            row.reference.source,
                            row.reference.kind,
                            row.reference.value
                        ])?;
                        put_row_in(tx, &row)?;
                        rows += 1;
                    }
                }
                uncredited.extend(super::records::forget_record_in(tx, record, at)?);
                report.count("carried as rows", 1);
                report.count("rows written", rows);
                report.list("carried", format!("{} -> {} ({rows} rows)", ids::record(record), ids::artist(artist)));
            }
            for artist in uncredited {
                tx.prepare_cached(super::records::LAST_CREDIT_WENT)?.execute(params![artist, at])?;
            }
            // When each artist's lists were read, from their references to their lists' reads.
            let reads: Vec<(String, String, i64)> = tx
                .prepare("SELECT subject, source, max(read_at) FROM \"references\" WHERE kind = 'artist' AND read_at IS NOT NULL AND subject GLOB 'ar-[0-9]*' GROUP BY subject, source")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<rusqlite::Result<_>>()?;
            let mut carried = 0;
            for (subject, source, read) in reads {
                let Some(artist) = ids::artist_number(&subject) else { continue };
                tx.prepare_cached("INSERT INTO artist_list_reads (artist, source, at) VALUES (?1, ?2, ?3) ON CONFLICT (artist, source) DO UPDATE SET at = max(at, excluded.at)")?
                    .execute(params![artist, source, read])?;
                carried += 1;
            }
            tx.execute("UPDATE \"references\" SET read_at = NULL WHERE kind = 'artist' AND read_at IS NOT NULL AND subject GLOB 'ar-[0-9]*'", [])?;
            report.count("list reads carried", carried);
            after()?;
            {
                // SE2: catalogue.meta made as the catalogue, its file's owner.
                let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
                tx.execute("INSERT INTO meta (key, value) VALUES (?1, ?2)", params![ROWS, serde_json::to_string(&report)?])?;
            }
            Ok(std::ops::ControlFlow::Continue(report))
        })? {
            std::ops::ControlFlow::Continue(kept) => kept,
            std::ops::ControlFlow::Break(early) => return Ok(early),
        };
        Ok(Some(report))
    }
}
