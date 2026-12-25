//! An artist's id for life (docs/explanation/records-and-copies.md, step 8): a number given once per name, as a track's and a record's
//! are, and served as `ar-<id>`. The hash of the name it replaces could only ever be one id per name; a number can be split
//! when references say two people share one. Until then one name is one artist, and a row stays when nothing credits them
//! any more, so they come back to their id, and to what the user data holds under it.

use cratarr_domain::ids::ArtistId;
use cratarr_domain::ids::FolderKey;
use cratarr_domain::ids::AccountId;
use std::collections::{BTreeSet, HashMap};

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

use super::{Catalogue, now};
use super::records::LIBRARY_ARTISTS;
use cratarr_library::ids;
// SE2: an artist given, their number and the alias holder are the discography crate's.
use cratarr_discography::artists::{next_number, number};
pub(super) use cratarr_discography::artists::{alias_holder, give_artist};

pub(super) const SCHEMA: &str = "
-- C55 (the owner, 2026-11-16): each artist's number among the artists of their name (`key`), given once in the order they were
-- made, the first 1, and kept for life: a forgotten artist's row stays (RT01b), so their number is never given again. A view
-- that shows two artists of one name shows it: \"Rone (1)\", \"Rone (2)\".
CREATE TABLE IF NOT EXISTS artist_numbers (artist INTEGER PRIMARY KEY, key TEXT NOT NULL, number INTEGER NOT NULL);
CREATE UNIQUE INDEX IF NOT EXISTS artist_numbers_once ON artist_numbers (key, number);
-- C55 since an artist's key follows its name (T-NAMES-14): every number a key gave, and to whom, so none is given twice.
CREATE TABLE IF NOT EXISTS artist_numbers_given (key TEXT NOT NULL, number INTEGER NOT NULL, artist INTEGER NOT NULL, PRIMARY KEY (key, number)) WITHOUT ROWID;
-- NAMES (DC3a 3a-2): what a source says an artist is called, by its id: the hand's name (`hand`: who and its Change), each
-- service's kept answer (a NULL name: asked, none). `at`: since when it has said a name without a break; `read_at`: its last read.
-- Kept when its source is switched off (T-NAMES-4).
CREATE TABLE IF NOT EXISTS artist_said (
  artist INTEGER NOT NULL, source TEXT NOT NULL, name TEXT, at INTEGER NOT NULL, read_at INTEGER NOT NULL, who TEXT, change INTEGER,
  PRIMARY KEY (artist, source)) WITHOUT ROWID;
-- REL.1's shape (DC3a 3a-3 builds the `alias` kind; DC3b adds `performance_name` and `member_of` to this table unchanged): a relation
-- of an artist here (`artist`), a fact with its source, on ids. `ref`: what it relates to, `name:<key>` for an alias (identity's key
-- of its name), `ar-<n>` for another artist here or `<source>:<id>` for a Listed one (DC3b's members, groups, performance names);
-- `name` as its source writes it; `past` where the source ends it (DC3b's memberships); `source`: `files` (a spelling the files
-- give beside the artist's own id, written by the record pass), `hand` (a join's), DC3b's services.
CREATE TABLE IF NOT EXISTS artist_relations (
  artist INTEGER NOT NULL, kind TEXT NOT NULL, ref TEXT NOT NULL, name TEXT NOT NULL, past INTEGER NOT NULL DEFAULT 0,
  source TEXT NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (artist, kind, ref, source)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS artist_relations_by_ref ON artist_relations (ref, kind);
-- MATCH.8: what each hand join moved (the catalogue's and the user data's, as JSON), by its Change, for its Undo; let go when undone.
CREATE TABLE IF NOT EXISTS artist_joins (change INTEGER PRIMARY KEY, data TEXT NOT NULL);
-- Class 1 of the 0.19.1 artist audit (the owner, 2026-12-08: Keep apart): two artists whose names fold alike said by hand to be
-- two, each pair smaller first, by the Change that kept them apart (its Undo lets its pairs go).
CREATE TABLE IF NOT EXISTS artists_kept_apart (a INTEGER NOT NULL, b INTEGER NOT NULL, change INTEGER NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (a, b)) WITHOUT ROWID;
-- LVA.1 (the `artist` kind): an artist a write changed, owed to the change log until the library has it (as `record_owed`).
CREATE TABLE IF NOT EXISTS artist_owed (n INTEGER PRIMARY KEY AUTOINCREMENT, artist INTEGER NOT NULL);
CREATE UNIQUE INDEX IF NOT EXISTS artist_owed_one ON artist_owed (artist);
";

/// The artists `select` names (as `item`), owed to the change log: each one's earlier row gone, a new `n` (`record_log::owed`'s way).
fn owed(select: &str) -> String {
    format!(
        "DELETE FROM artist_owed WHERE artist IN (SELECT item FROM ({select}));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM ({select}) WHERE item IS NOT NULL;"
    )
}

/// The triggers that owe an artist's view its changes (LVA.1): on the tables it reads, whoever writes, in the writer's own transaction.
fn triggers() -> String {
    let id = |at: &str| owed(&format!("SELECT {at}.id AS item"));
    let artist = |at: &str| owed(&format!("SELECT {at}.artist AS item"));
    let subject = |at: &str| owed(&format!("SELECT CAST(substr({at}.subject, 4) AS INTEGER) AS item WHERE {at}.subject GLOB 'ar-[0-9]*' AND NOT substr({at}.subject, 4) GLOB '*[^0-9]*'"));
    let on = |name: &str, when: &str, table: &str, body: String| format!("DROP TRIGGER IF EXISTS artist_owed_{name}; CREATE TRIGGER artist_owed_{name} AFTER {when} ON {table} BEGIN {body} END;");
    let changed = |name: &str, table: &str, columns: &[&str], body: String| {
        let differ = columns.iter().map(|c| format!("OLD.{c} IS NOT NEW.{c}")).collect::<Vec<_>>().join(" OR ");
        format!("DROP TRIGGER IF EXISTS artist_owed_{name}; CREATE TRIGGER artist_owed_{name} AFTER UPDATE ON {table} WHEN {differ} BEGIN {body} END;")
    };
    [
        on("artists_insert", "INSERT", "artists", id("NEW")),
        on("artists_delete", "DELETE", "artists", id("OLD")),
        changed("artists_update", "artists", &["name", "key", "merged_into"], id("NEW")),
        changed("numbers_update", "artist_numbers", &["key", "number"], artist("NEW")),
        on("said_insert", "INSERT", "artist_said", artist("NEW")),
        on("said_delete", "DELETE", "artist_said", artist("OLD")),
        changed("said_update", "artist_said", &["name", "at"], artist("NEW")),
        on("credits_insert", "INSERT", "record_artists", artist("NEW")),
        on("credits_delete", "DELETE", "record_artists", artist("OLD")),
        changed("credits_update", "record_artists", &["artist", "record", "position"], format!("{} {}", artist("OLD"), artist("NEW"))),
        on("references_insert", "INSERT", "\"references\"", subject("NEW")),
        on("references_delete", "DELETE", "\"references\"", subject("OLD")),
        changed("references_update", "\"references\"", &["subject", "value", "how"], format!("{} {}", subject("OLD"), subject("NEW"))),
        on("relations_insert", "INSERT", "artist_relations", artist("NEW")),
        on("relations_delete", "DELETE", "artist_relations", artist("OLD")),
        changed("relations_update", "artist_relations", &["artist", "ref", "name", "past"], format!("{} {}", artist("OLD"), artist("NEW"))),
    ]
    .join("\n")
}

/// The artists' tables, their columns on tables older than them, and the triggers that owe an artist's view its changes, on a
/// catalogue whose records' tables are there.
pub(super) fn start(conn: &Connection) -> Result<()> {
    // SE2: the records' tables read here, made as the records.
    let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    conn.execute_batch(SCHEMA)?;
    let has = |table: &str, column: &str| -> Result<bool> { Ok(conn.prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name = ?1"))?.exists([column])?) };
    // ENT.4: an artist joined into another answers as merged into it (the join is 3a-3's).
    if !has("artists", "merged_into")? {
        conn.execute_batch("ALTER TABLE artists ADD COLUMN merged_into INTEGER")?;
    }
    // NAMES.2 (T-NAMES-1): what the deciding copy's files call each artist they credit, its key, how many files say it, the copy's
    // folder and how its library ranks (`copies::keeping`: a main library 2, own music 1, Incoming 0). The record pass's.
    // MATCH.12: whether the files paired the name with an id (`by_id`): a record credited so is never offered a hand's change.
    // REL.1: Discogs' "(n)" on a member's, group's or alias's name, kept beside the clean name (M6).
    if !has("artist_relations", "namesake")? {
        conn.execute_batch("ALTER TABLE artist_relations ADD COLUMN namesake INTEGER NOT NULL DEFAULT 0")?;
    }
    for column in ["spelled TEXT", "spelled_key TEXT", "files INTEGER", "folder INTEGER", "rank INTEGER", "by_id INTEGER"] {
        if !has("record_artists", column.split_whitespace().next().unwrap_or(column))? {
            conn.execute_batch(&format!("ALTER TABLE record_artists ADD COLUMN {column}"))?;
        }
    }
    conn.execute_batch(&format!("BEGIN; {} COMMIT;", triggers()))?;
    Ok(())
}

/// Every artist with no number given theirs (C55), in the order they were made: as the catalogue opens, so those from before the
/// numbers have them and a key's first is 1. How many. Blocking.
pub(super) fn number_all(db: &Connection) -> Result<usize> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    let tx = db.unchecked_transaction()?;
    let left: Vec<(i64, String)> = {
        let mut st = tx.prepare("SELECT id, key FROM artists WHERE id NOT IN (SELECT artist FROM artist_numbers) ORDER BY id")?;
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
    };
    for (artist, key) in &left {
        number(&tx, ArtistId::from_raw(*artist), key)?;
    }
    // The numbers given before the ledger kept them: each its key's for good.
    tx.execute("INSERT OR IGNORE INTO artist_numbers_given (key, number, artist) SELECT key, number, artist FROM artist_numbers", [])?;
    tx.commit()?;
    Ok(left.len())
}

/// What an artist is now (ENT.4): known, joined into another, forgotten since a time (its tombstone kept), or never made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtistState {
    Known,
    Merged { into: i64 },
    Forgotten { since: i64 },
    Never,
}

/// One credit of a record (`record_artists`'s row), as a join keeps what it took to put it back.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CreditKept {
    pub record: i64,
    pub position: i64,
    pub how: String,
    pub phrase: Option<String>,
    pub spelled: Option<String>,
    pub spelled_key: Option<String>,
    pub files: Option<i64>,
    pub folder: Option<FolderKey>,
    pub rank: Option<i64>,
}

/// What a hand join moved in the catalogue (MATCH.8), kept with its Change so its Undo puts each back where it was: `from`'s
/// credits re-keyed onto `into` (`moved`, the records) or let go where `into` was credited already (`dropped`); its references and
/// relations, now `into`'s; the aliases the join gave `into` (its name, by the hand).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Joined {
    pub from: i64,
    pub into: i64,
    pub moved: Vec<i64>,
    pub dropped: Vec<CreditKept>,
    pub references: Vec<(String, String, String)>,
    pub relations: Vec<(String, String, String)>,
    pub aliases: Vec<String>,
    /// MATCH.11, MATCH.12: the hand credits' places (record, position) and the files' credits kept beside them that named it.
    #[serde(default)]
    pub hand: Vec<(i64, i64)>,
    #[serde(default)]
    pub files_kept: Vec<(i64, i64)>,
}

/// An artist as their page names them (C55): their name, their number among the artists of their name, and whether another
/// artist has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub id: i64,
    pub name: String,
    pub number: Option<i64>,
    pub namesakes: bool,
}

/// The artist a key names (T-NAMES-6): the one whose shown name it is, its key following its name (T-NAMES-14); among namesakes the
/// first, the lowest of those not forgotten (C55: a bare name from outside opens the first). An artist joined into another answers
/// none: its name is no one's any more.
fn artist_by_key(db: &Connection, key: &str) -> Result<Option<i64>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    Ok(db.prepare_cached("SELECT min(id) FROM artists WHERE key = ?1 AND merged_into IS NULL")?.query_row([key], |r| r.get(0))?)
}

/// Every key's artist, as a files' name with no id is credited by (C55's first of the shown name); a spelling no artist's shown name
/// has, the artist whose files spell it so (`record_artists.spelled_key`), so a renamed artist's files never make another of their
/// old name (NAMES.6, NAMES.9).
fn every_artist(db: &Connection) -> Result<HashMap<String, i64>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    let mut st = db.prepare_cached(
        "SELECT key, min(id) FROM artists WHERE merged_into IS NULL GROUP BY key
         UNION ALL
         SELECT ra.spelled_key, min(ra.artist) FROM record_artists ra JOIN artists a ON a.id = ra.artist
         WHERE ra.spelled_key IS NOT NULL AND a.merged_into IS NULL AND ra.spelled_key NOT IN (SELECT key FROM artists WHERE merged_into IS NULL)
         GROUP BY ra.spelled_key",
    )?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// What the served library serves artists by (NAMES.25): each record's credited artists in order, (artist, its name's key), and each
/// MusicBrainz artist id's holder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Credits {
    pub records: HashMap<i64, Vec<(i64, String)>>,
    pub musicbrainz: HashMap<String, i64>,
    /// Each record's stored title, where it has one: what a copy whose files name no album shows (WM.3, WM.12, COU.3).
    pub titles: HashMap<i64, String>,
    /// Each record's kept cover's stamp, and whether it is a choice (above the files) or a service's first (below them): what the
    /// served album's cover names (COU.11, the one resolver).
    pub pictures: HashMap<i64, (String, bool)>,
    /// DC3a: each credited artist's name as the catalogue keeps it; each record's phrases printed after its artists, by position; and
    /// what its credit prints beside them (`record_credit_extra`): what the served line and the album's artists read.
    pub names: HashMap<i64, String>,
    pub phrases: HashMap<i64, Vec<Option<String>>>,
    pub extras: HashMap<i64, Vec<super::records::Extra>>,
    /// 3a-3 (MATCH.2): each artist's aliases, what search finds it by besides its one name.
    pub aliases: HashMap<i64, Vec<String>>,
    /// 3a-3 (MATCH.8): each artist's own MusicBrainz id, the first it held (after a join, the remaining artist's own).
    pub first_mbid: HashMap<i64, String>,
    /// 3a-3 (MATCH.11, MATCH.12): each record's hand credit, as (the key of the files' spelling a main stands for, the artist): what a
    /// track's entry of that spelling is credited to, each artist standing for it.
    pub hand: HashMap<i64, Vec<(String, i64)>>,
}

/// Every artist's id by key, these names' among them, in the caller's transaction: at first start the migration's.
pub(super) fn artists_in(tx: &Connection, names: &BTreeSet<String>, born: i64) -> Result<HashMap<String, i64>> {
    let mut known = every_artist(tx)?;
    for name in names {
        let key = cratarr_domain::identity::artist_key(name);
        // Two spellings of a new name meet here: the first gives the id, the second finds it.
        if !known.contains_key(&key) {
            let id = give_artist(tx, name, born)?;
            known.insert(key, id);
        }
    }
    Ok(known)
}

/// An artist's shown name set to `name` (NAMES.1's rule's answer, or a hand's): its key follows (T-NAMES-14), and its number with
/// it, its own where that key never gave it to another, else the key's next (C55). Whether anything changed.
fn named_again(tx: &Connection, artist: ArtistId, name: &str) -> Result<bool> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    let key = cratarr_domain::identity::artist_key(name);
    let Some((was, was_key)): Option<(String, String)> = tx.prepare_cached("SELECT name, key FROM artists WHERE id = ?1")?.query_row([artist.number()], |r| Ok((r.get(0)?, r.get(1)?))).optional()? else {
        return Ok(false);
    };
    if was == name && was_key == key {
        return Ok(false);
    }
    tx.prepare_cached("UPDATE artists SET name = ?2, key = ?3 WHERE id = ?1")?.execute(params![artist.number(), name, key])?;
    if was_key != key {
        let own: Option<i64> = tx.prepare_cached("SELECT number FROM artist_numbers WHERE artist = ?1")?.query_row([artist.number()], |r| r.get(0)).optional()?;
        let theirs = |n: i64| -> Result<bool> {
            let given = tx.prepare_cached("SELECT artist FROM artist_numbers_given WHERE key = ?1 AND number = ?2")?.query_row(params![key, n], |r| r.get(0)).optional()?.map(ArtistId::from_raw);
            let held = tx.prepare_cached("SELECT artist FROM artist_numbers WHERE key = ?1 AND number = ?2")?.query_row(params![key, n], |r| r.get(0)).optional()?.map(ArtistId::from_raw);
            Ok(given.is_none_or(|a| a == artist) && held.is_none_or(|a| a == artist))
        };
        let n = match own {
            Some(n) if theirs(n)? => n,
            _ => next_number(tx, &key)?,
        };
        tx.prepare_cached("INSERT INTO artist_numbers (artist, key, number) VALUES (?1, ?2, ?3) ON CONFLICT (artist) DO UPDATE SET key = excluded.key, number = excluded.number")?
            .execute(params![artist.number(), key, n])?;
        tx.prepare_cached("INSERT OR IGNORE INTO artist_numbers_given (key, number, artist) VALUES (?1, ?2, ?3)")?.execute(params![key, n, artist.number()])?;
    }
    Ok(true)
}

/// What names each artist by its own id, as the catalogue keeps it (NAMES.1's inputs): the names its files spell it with beside its
/// own id (each with its files in main libraries and in the others; `library` the copy's folder), each source's kept answer, and the
/// hand's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NameSaid {
    /// (name, folder, rank, files): rank 2 a main library's copy (`copies::keeping`).
    pub files: Vec<(String, i64, i64, u32)>,
    pub said: Vec<cratarr_domain::artist::Said>,
    pub hand: Option<String>,
}

/// Each artist's name inputs, these artists' or every one's.
fn names_said(db: &Connection, only: Option<i64>) -> Result<HashMap<i64, NameSaid>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    let mut out: HashMap<i64, NameSaid> = HashMap::new();
    let filter = only.map_or(String::new(), |a| format!(" AND ra.artist = {a}"));
    let mut st = db.prepare(&format!(
        "SELECT ra.artist, ra.spelled, ra.rank, COALESCE(ra.folder, 0), sum(COALESCE(ra.files, 0)) FROM record_artists ra JOIN records r ON r.id = ra.record
         WHERE ra.how = 'files' AND ra.spelled IS NOT NULL AND r.merged_into IS NULL AND r.retired_at IS NULL{filter}
         GROUP BY ra.artist, ra.spelled, ra.rank, ra.folder ORDER BY ra.artist, ra.spelled"
    ))?;
    for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?)))? {
        let (artist, name, rank, folder, files) = row?;
        out.entry(artist).or_default().files.push((name, folder, rank.unwrap_or(2), u32::try_from(files).unwrap_or(u32::MAX)));
    }
    let filter = only.map_or(String::new(), |a| format!(" WHERE artist = {a}"));
    let mut st = db.prepare(&format!("SELECT artist, source, name, at FROM artist_said{filter} ORDER BY artist, source"))?;
    for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, i64>(3)?)))? {
        let (artist, source, name, at) = row?;
        let e = out.entry(artist).or_default();
        if source == "hand" {
            e.hand = name;
        } else {
            e.said.push(cratarr_domain::artist::Said { source, name, at });
        }
    }
    Ok(out)
}

/// An artist's files' names as NAMES.1's rule reads them: a main library's apart from the others' (`library` names the folder).
pub fn files_names(files: &[(String, i64, i64, u32)], library: impl Fn(i64) -> String) -> Vec<cratarr_domain::artist::FilesName> {
    let mut out: Vec<cratarr_domain::artist::FilesName> = Vec::new();
    for (name, folder, rank, n) in files {
        let i = match out.iter().position(|f| &f.name == name) {
            Some(i) => i,
            None => {
                out.push(cratarr_domain::artist::FilesName { name: name.clone(), ..Default::default() });
                out.len() - 1
            }
        };
        let side = if *rank >= 2 { &mut out[i].main } else { &mut out[i].own };
        match side.iter_mut().find(|(l, _)| *l == library(*folder)) {
            Some((_, m)) => *m += n,
            None => side.push((library(*folder), *n)),
        }
    }
    out
}

/// Every artist's name worked out again from what names it (NAMES.1): the hand's, its files' beside its own id, the services' kept
/// answers, the names others hold by their own id. Those named anew follow it (`named_again`); one nothing names keeps the name it
/// was made by. The artists whose name changed. In the caller's transaction.
pub(super) fn names_again(tx: &Connection) -> Result<Vec<i64>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    let all = names_said(tx, None)?;
    let held: Vec<(i64, &str)> = all
        .iter()
        .flat_map(|(a, s)| s.files.iter().map(move |f| (*a, f.0.as_str())).chain(s.said.iter().filter_map(move |x| x.name.as_deref().map(|n| (*a, n)))))
        .collect();
    let others = cratarr_domain::identity::held_by_others(&held);
    let merged: std::collections::HashSet<i64> = tx.prepare("SELECT id FROM artists WHERE merged_into IS NOT NULL")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut changed = Vec::new();
    for (artist, said) in &all {
        if merged.contains(artist) {
            continue;
        }
        let files = files_names(&said.files, |f| f.to_string());
        let theirs = others.get(artist).cloned().unwrap_or_default();
        if let Some(name) = cratarr_domain::artist::resolve_name(said.hand.as_deref(), &files, &said.said, &theirs)
            && named_again(tx, ArtistId::from_raw(*artist), &name.shown.value)?
        {
            changed.push(*artist);
        }
    }
    files_aliases_again(tx)?;
    Ok(changed)
}

/// Every live artist's aliases from its files (MATCH.2; REL.7: search and matching only, never joining): each spelling its files give
/// beside its own id whose key is not its shown name's, kept as a relation of kind `alias` by `files`; one its files no longer give
/// goes. Only what changed is written (an artist's view owes nothing else). In the caller's transaction.
fn files_aliases_again(tx: &Connection) -> Result<()> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    const GIVEN: &str = "FROM record_artists ra JOIN records r ON r.id = ra.record JOIN artists a ON a.id = ra.artist
         WHERE ra.spelled_key IS NOT NULL AND ra.spelled_key <> a.key AND a.merged_into IS NULL AND r.merged_into IS NULL AND r.retired_at IS NULL";
    tx.execute(
        &format!(
            "DELETE FROM artist_relations WHERE kind = 'alias' AND source = 'files'
               AND NOT EXISTS (SELECT 1 {GIVEN} AND ra.artist = artist_relations.artist AND 'name:' || ra.spelled_key = artist_relations.ref)"
        ),
        [],
    )?;
    tx.execute(
        &format!(
            "INSERT OR IGNORE INTO artist_relations (artist, kind, ref, name, past, source, at)
             SELECT ra.artist, 'alias', 'name:' || ra.spelled_key, min(ra.spelled), 0, 'files', ?1 {GIVEN} GROUP BY ra.artist, ra.spelled_key"
        ),
        [now()],
    )?;
    Ok(())
}

/// Notes where each artist's id from before 0.16 went, in the transaction that gives them, as the map commits with what it
/// maps. The table alone says: `key` is what the hash was made of, so no name needs looking up. Safe to repeat. The count of
/// rows new here.
pub(super) fn note_artists_moved(tx: &Connection) -> Result<usize> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    let mut note = tx.prepare_cached("INSERT OR IGNORE INTO artist_moved (old, id) VALUES (?1, ?2)")?;
    let mut noted = 0;
    for (key, id) in every_artist(tx)? {
        noted += note.execute(params![ids::old_artist(&key), id])?;
    }
    Ok(noted)
}

/// Who an open of a source's id is before anything is asked (RF13, the review of runs 11 and 12, RB6): the artist who holds the id;
/// else the one live artist of the name holding no id at that source, whom the id goes to only where it is the source's first sure
/// match for the name: the one case its answer decides; else a new artist, whatever it would answer (no live artist of the name, two
/// or more, or one holding another id there).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    Held(i64),
    Decides(i64),
    New,
}

/// `Opening` as `db` reads it (a forgotten artist's row goes, RT01b, its tombstone kept).
pub(super) fn opening_in(db: &Connection, r: &super::records::Ref, name: &str) -> Result<Opening> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    let held: Vec<String> = db
        .prepare_cached("SELECT subject FROM \"references\" WHERE source = ?1 AND kind = ?2 AND value = ?3 ORDER BY subject")?
        .query_map(params![r.source, r.kind, r.value], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if let Some(artist) = held.iter().find_map(|s| ids::artist_number(s)) {
        return Ok(Opening::Held(artist));
    }
    let named: Vec<(i64, bool)> = db
        .prepare_cached(
            "SELECT a.id, EXISTS (SELECT 1 FROM \"references\" f WHERE f.subject = 'ar-' || a.id AND f.source = ?2 AND f.kind = ?3)
             FROM artists a WHERE a.key = ?1 AND NOT EXISTS (SELECT 1 FROM forgotten g WHERE g.subject = 'ar-' || a.id) ORDER BY a.id",
        )?
        .query_map(params![cratarr_domain::identity::artist_key(name), r.source, r.kind], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(match named.as_slice() {
        [(only, false)] => Opening::Decides(*only),
        _ => Opening::New,
    })
}

/// `Catalogue::artist_by_reference` in the caller's transaction: the artist who holds `r`; else, where `sure`, the one live artist of
/// the name holding none of that source's ids; else one made (the name's next number); the one found or made given it, `how`.
pub(super) fn by_reference_in(tx: &Connection, r: &super::records::Ref, name: &str, how: &str, sure: bool, at: i64) -> Result<i64> {
    let artist = match opening_in(tx, r, name)? {
        Opening::Held(artist) => return Ok(artist),
        Opening::Decides(only) if sure => only,
        _ => give_artist(tx, name, at)?,
    };
    super::records::put_reference(tx, &ids::artist(artist), r, how, at, false)?;
    Ok(artist)
}

/// An artist credited on a record one of a set of artists is credited on too (`record_artists`): who stands beside them.
/// One row per pair, the artist and the one they are found beside, with how many of that artist's records they share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beside {
    /// The artist standing beside one of the asked ones, by their id here.
    pub artist: ArtistId,
    /// Their name, as the catalogue keeps it.
    pub name: String,
    /// Their MusicBrainz id, where they hold one (a reference, never a name's guess).
    pub mbid: Option<String>,
    /// The MusicBrainz id of the asked artist whose records they were found on.
    pub seed: String,
    /// How many of `seed`'s records they are credited on.
    pub shared: usize,
    /// Whether the library has albums by them (`LIBRARY_ARTISTS`): an artist here's gaps are Discover's missing list's,
    /// never the company's, and one is `library` by id rather than by its name's compare.
    pub library: bool,
}

impl Catalogue {
    /// Who an open of a source's id and a name is, as the catalogue stands (`Opening`, RF13): what an open asks the source of, and
    /// when not at all. Blocking.
    pub fn opening_of(&self, r: &super::records::Ref, name: &str) -> Result<Opening> {
        opening_in(&*self.reader()?, r, name)
    }

    /// The artist a name is, given an id if it has none: what a build's credit by a name with no id is (C55's first of the name).
    /// Never for a name from outside (a heart, an import, a play: ENT.3, T-DC3-2), which is a bare name (`artist_of`). Blocking.
    pub fn artist_for(&self, name: &str) -> Result<i64> {
        // SE1: found or made, the artist with its number, in one transaction.
        self.store.write_blocking(|tx| match artist_by_key(tx, &cratarr_domain::identity::artist_key(name))? {
            Some(id) => Ok(id),
            None => give_artist(tx, name, now()),
        })
    }

    /// An artist of their own, though another has the name (C55): a new id, and the next number of the name. A split, and
    /// Beyond's artists (C57, `artist_by_reference`), which no name merges. Blocking.
    #[cfg_attr(not(test), allow(dead_code))] // a split
    pub fn artist_apart(&self, name: &str) -> Result<i64> {
        self.store.write_blocking(|tx| give_artist(tx, name, now()))
    }

    /// A source's answer for an artist's id kept (NAMES.14): its name, or none ("asked, none"), at `at`. The same name read again,
    /// or none again, keeps its time (it has answered it since then: OQ-NAMES-3 (a)); a name after none, or another name, is said from `at`. The
    /// artists' names worked out again with it. Whether the name shown changed. Blocking.
    pub fn keep_artist_said(&self, artist: ArtistId, source: &str, name: Option<&str>, at: i64) -> Result<bool> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let changed = match self.store.write_blocking(|tx| {
            // MATCH.9: an answer for an artist joined into another since it was asked is dropped, never kept on its tombstone (the one it
            // went into is asked at its own read).
            if !tx.prepare_cached("SELECT 1 FROM artists WHERE id = ?1 AND merged_into IS NULL")?.exists([artist.number()])? {
                return Ok(std::ops::ControlFlow::Break(false));
            }
            let was: Option<(Option<String>, i64)> = tx.prepare_cached("SELECT name, at FROM artist_said WHERE artist = ?1 AND source = ?2")?.query_row(params![artist.number(), source], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
            // The same answer read again keeps its time, a name (the same by `one_name`, agreement's one rule) or none (the print
            // unchanged, nothing built); a name after none, none after a name, another name, or a first answer is said from `at`.
            let since = match (&was, name) {
                (Some((Some(was), since)), Some(name)) if cratarr_domain::identity::one_name(was, name) => *since,
                (Some((None, since)), None) => *since,
                _ => at,
            };
            tx.prepare_cached(
                "INSERT INTO artist_said (artist, source, name, at, read_at) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (artist, source) DO UPDATE SET name = excluded.name, at = excluded.at, read_at = excluded.read_at",
            )?
            .execute(params![artist.number(), source, name, since, at])?;
            let changed = names_again(tx)?.contains(&artist.number());
            Ok(std::ops::ControlFlow::Continue(changed))
        })? {
            std::ops::ControlFlow::Continue(kept) => kept,
            std::ops::ControlFlow::Break(early) => return Ok(early),
        };
        // The library told at once, so every reader names it so (a name the same as before builds nothing: its print is unchanged).
        self.changed_outside_pass();
        Ok(changed)
    }

    /// When a source last answered for an artist's id (its `read_at`), where it was ever asked: what an open's read is paced by
    /// (NAMES.14). Blocking.
    pub fn artist_said_at(&self, artist: ArtistId, source: &str) -> Result<Option<i64>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        Ok(self.reader()?.prepare_cached("SELECT read_at FROM artist_said WHERE artist = ?1 AND source = ?2")?.query_row(params![artist.number(), source], |r| r.get(0)).optional()?)
    }

    /// The name set by hand on an artist (NAMES.6): `name` (none: Reset, the hand's let go), by `who` in Change `change`; the names
    /// worked out again. The hand's name it had before, and whether one was set. Blocking.
    pub fn set_hand_name(&self, artist: ArtistId, name: Option<&str>, who: Option<&AccountId>, change: Option<i64>, at: i64) -> Result<Option<String>> {
        // SE2: the records' tables written here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let before = self.store.write_blocking(|tx| {
            let before: Option<String> = tx.prepare_cached("SELECT name FROM artist_said WHERE artist = ?1 AND source = 'hand'")?.query_row([artist.number()], |r| r.get(0)).optional()?.flatten();
            match name {
                Some(n) => {
                    tx.prepare_cached(
                        "INSERT INTO artist_said (artist, source, name, at, read_at, who, change) VALUES (?1, 'hand', ?2, ?3, ?3, ?4, ?5)
                         ON CONFLICT (artist, source) DO UPDATE SET name = excluded.name, at = excluded.at, read_at = excluded.read_at, who = excluded.who, change = excluded.change",
                    )?
                    .execute(params![artist.number(), n, at, who.map(AccountId::as_str), change])?;
                }
                None => {
                    tx.prepare_cached("DELETE FROM artist_said WHERE artist = ?1 AND source = 'hand'")?.execute([artist.number()])?;
                }
            }
            names_again(tx)?;
            Ok(before)
        })?;
        self.changed_outside_pass();
        Ok(before)
    }

    /// The hand's name on an artist, and the Change that set it, where one is set. Blocking.
    pub fn hand_name(&self, artist: ArtistId) -> Result<Option<(String, Option<i64>)>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.read_blocking("hand_name", |c| Ok(c
            .prepare_cached("SELECT name, change FROM artist_said WHERE artist = ?1 AND source = 'hand' AND name IS NOT NULL")?
            .query_row([artist.number()], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?))
    }

    /// What names an artist (NAMES.1's inputs, for its view), and the names other artists hold by their own id that are one of its
    /// own. On a reader. Blocking.
    pub fn name_said(&self, artist: ArtistId) -> Result<(NameSaid, Vec<String>)> {
        let read = |db: &Connection| -> Result<(NameSaid, Vec<String>)> {
            let all = names_said(db, None)?;
            let held: Vec<(i64, &str)> = all
                .iter()
                .flat_map(|(a, s)| s.files.iter().map(move |f| (*a, f.0.as_str())).chain(s.said.iter().filter_map(move |x| x.name.as_deref().map(|n| (*a, n)))))
                .collect();
            let others = cratarr_domain::identity::held_by_others(&held).remove(&artist.number()).unwrap_or_default();
            Ok((all.get(&artist.number()).cloned().unwrap_or_default(), others))
        };
        read(&*self.reader()?)
    }

    /// An artist's state (ENT.4, 0104's machines): known (with the one it was joined into, where it was), forgotten since a time
    /// (its tombstone), or never made. On a reader. Blocking.
    pub fn artist_state(&self, artist: ArtistId) -> Result<ArtistState> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let read = |db: &Connection| -> Result<ArtistState> {
            if let Some(into) = db.prepare_cached("SELECT merged_into FROM artists WHERE id = ?1")?.query_row([artist.number()], |r| r.get::<_, Option<i64>>(0)).optional()? {
                return Ok(match into {
                    Some(into) => ArtistState::Merged { into },
                    None => ArtistState::Known,
                });
            }
            let since: Option<i64> = db.prepare_cached("SELECT at FROM forgotten WHERE subject = ?1")?.query_row([ids::artist(artist.number())], |r| r.get(0)).optional()?;
            Ok(since.map_or(ArtistState::Never, |since| ArtistState::Forgotten { since }))
        };
        read(&*self.reader()?)
    }

    /// An artist's records here (ENT.13), as a viewer with the catalogue folders `off` switched off sees them (0.18.12, the chips'
    /// (a)): those crediting it that hold a live track with a copy in a folder switched on, or with no copy (on while any copy is,
    /// LC9: none has no library to switch off) — its own; and those its lists name, not had: the records credited by a list
    /// (`listing`) and its list rows (ENT.14 (e)). One count for the artist's own page and each related artist's `had`. On a reader.
    /// Blocking.
    pub fn artist_records(&self, artist: ArtistId, off: &[i64]) -> Result<(usize, usize)> {
        let off = serde_json::to_string(off)?;
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let read = |db: &Connection| -> Result<(usize, usize)> {
            let (own, listed): (i64, i64) = db.prepare_cached(
                "SELECT count(CASE WHEN EXISTS (SELECT 1 FROM tracks t WHERE t.record = r.id AND t.retired_at IS NULL
                          AND (NOT EXISTS (SELECT 1 FROM files f WHERE f.track = t.id)
                               OR EXISTS (SELECT 1 FROM files f WHERE f.track = t.id AND f.folder NOT IN (SELECT value FROM json_each(?2))))) THEN 1 END),
                        count(CASE WHEN ra.how = 'listing' AND NOT EXISTS (SELECT 1 FROM tracks t WHERE t.record = r.id AND t.retired_at IS NULL) THEN 1 END)
                 FROM record_artists ra JOIN records r ON r.id = ra.record WHERE ra.artist = ?1 AND r.merged_into IS NULL AND r.retired_at IS NULL",
            )?
            .query_row(params![artist.number(), off], |r| Ok((r.get(0)?, r.get(1)?)))?;
            let rows: i64 = db.prepare_cached("SELECT count(*) FROM artist_rows WHERE artist = ?1")?.query_row([artist.number()], |r| r.get(0))?;
            Ok((usize::try_from(own).unwrap_or(0), usize::try_from(listed + rows).unwrap_or(0)))
        };
        read(&*self.reader()?)
    }

    /// The live records crediting an artist (what names it on its line). Blocking.
    pub fn records_crediting(&self, artist: ArtistId) -> Result<Vec<i64>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT DISTINCT ra.record FROM record_artists ra JOIN records r ON r.id = ra.record WHERE ra.artist = ?1 AND r.merged_into IS NULL")?;
        Ok(st.query_map([artist.number()], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    /// The artists owed to the change log (LVA.1), oldest first, at most `most`, each: (n, artist, whether it is still known). On a
    /// reader. Blocking.
    pub fn owed_artists(&self, most: usize) -> Result<Vec<(i64, i64, bool)>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let read = |db: &Connection| -> Result<Vec<(i64, i64, bool)>> {
            let mut st = db.prepare_cached("SELECT o.n, o.artist, EXISTS (SELECT 1 FROM artists a WHERE a.id = o.artist) FROM artist_owed o ORDER BY o.n LIMIT ?1")?;
            let rows = st.query_map([i64::try_from(most).unwrap_or(i64::MAX)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        };
        // On the writer: a command's own write is read back before its answer (CP9).
        read(&*self.reader()?)
    }

    /// These artists owed to the change log (LVA.1) by a write no trigger here sees: what their view shows changed in the artist
    /// store, another file (their picture or description: PIC.5). Blocking.
    pub fn owe_artists(&self, artists: &[ArtistId]) -> Result<()> {
        // SE2: the records' tables written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| {
            for artist in artists {
                tx.execute("DELETE FROM artist_owed WHERE artist = ?1", [artist.number()])?;
                tx.execute("INSERT INTO artist_owed (artist) VALUES (?1)", [artist.number()])?;
            }
            Ok(())
        })
    }

    /// Of `artists`, those owed to the change log, as `owed_artists` reads them: (n, artist, whether it is still known). On the
    /// writer, so it reads what was just owed. Blocking.
    pub fn owed_artists_of(&self, artists: &[ArtistId]) -> Result<Vec<(i64, i64, bool)>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT o.n, o.artist, EXISTS (SELECT 1 FROM artists a WHERE a.id = o.artist) FROM artist_owed o WHERE o.artist = ?1")?;
        let mut owed = Vec::new();
        for artist in artists {
            owed.extend(st.query_map([artist.number()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?);
        }
        Ok(owed)
    }

    /// These owed artists are in the change log: each goes, unless owed again since. Blocking.
    pub fn owed_artists_moved(&self, moved: &[(i64, i64, bool)]) -> Result<()> {
        // SE2: the records' tables written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| {
            {
                let mut st = tx.prepare_cached("DELETE FROM artist_owed WHERE n = ?1 AND artist = ?2")?;
                for (n, artist, _) in moved {
                    st.execute(params![n, artist])?;
                }
            }
            Ok(())
        })
    }

    /// Whether two artists are of one name (one key, C55: "Coma" and "Coma (2)"): namesakes, never one page (M2). Blocking.
    pub fn of_one_name(&self, a: i64, b: i64) -> Result<bool> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        Ok(self.reader()?.prepare_cached("SELECT 1 FROM artists x JOIN artists y ON y.key = x.key WHERE x.id = ?1 AND y.id = ?2")?.exists(params![a, b])?)
    }

    /// The artist a source's id names (C57: an artist of Beyond's opened, OQ12 (a)): the one who holds it; else, where the id is the
    /// source's first sure match for the name (`sure`, U6), the one live artist of the name who holds no id at that source (Z2), as
    /// the monthly read finds a library artist by their name (`discover::mb_artist_by_name`); else one of their own made now, as
    /// `artist_apart` makes them (the name's next number where another has it). Two or more of the name, one holding another id,
    /// or an id not the name's sure match (a namesake opened on purpose) say nothing of which: a new artist. The one found or made
    /// holds the id, found `how`. In one transaction, so two opens at once make one artist. Blocking.
    pub fn artist_by_reference(&self, r: &super::records::Ref, name: &str, how: &str, sure: bool) -> Result<i64> {
        self.store.write_blocking(|tx| {
            let artist = by_reference_in(tx, r, name, how, sure, now())?;
            Ok(artist)
        })
    }

    /// Each of these artists' number for their name (C55, G5), where they have one, in one query: what a list shows as "Name (n)"
    /// where it holds two of a name. On a reader. Blocking.
    pub fn artist_numbers(&self, artists: &[ArtistId]) -> Result<HashMap<i64, i64>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        if artists.is_empty() {
            return Ok(HashMap::new());
        }
        let read = |db: &Connection| -> Result<HashMap<i64, i64>> {
            let ids = artists.iter().map(|a| a.number().to_string()).collect::<Vec<_>>().join(",");
            let mut st = db.prepare(&format!("SELECT artist, number FROM artist_numbers WHERE artist IN ({ids})"))?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        };
        read(&*self.reader()?)
    }

    /// An artist as their page names them (C55): their name, number, and whether another artist has the name. None: no such
    /// artist, or one forgotten. On a reader. Blocking.
    pub fn artist_named(&self, artist: ArtistId) -> Result<Option<Named>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let read = |db: &Connection| -> Result<Option<Named>> {
            let mut st = db.prepare_cached(
                "SELECT a.name, n.number, EXISTS (SELECT 1 FROM artists b WHERE b.key = a.key AND b.id <> a.id)
                 FROM artists a LEFT JOIN artist_numbers n ON n.artist = a.id WHERE a.id = ?1",
            )?;
            Ok(st.query_row([artist.number()], |r| Ok(Named { id: artist.number(), name: r.get(0)?, number: r.get(1)?, namesakes: r.get(2)? })).optional()?)
        };
        read(&*self.reader()?)
    }

    /// Who stands beside these artists, each given by their MusicBrainz id (`mbids`, any case): each other artist credited
    /// on a record one of them is credited on (`record_artists`), one row per pair, the most of that artist's records shared
    /// first. Never by a name (CI.1: a name may be two artists', an id is one's). `record_artists` is the one store of a
    /// record's main artists, a hand's credit and a file's alike, so a pair is two artists on one record however it was
    /// credited; an artist merged into another or forgotten is none, and so is an id no artist here holds. On a reader.
    /// Blocking.
    pub fn standing_beside(&self, mbids: &[String]) -> Result<Vec<Beside>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        if mbids.is_empty() {
            return Ok(Vec::new());
        }
        let read = |db: &Connection| -> Result<Vec<Beside>> {
            let asked: Vec<String> = mbids.iter().map(|m| m.to_ascii_lowercase()).collect();
            let list = (1..=asked.len()).map(|i| format!("?{i}")).collect::<Vec<_>>().join(",");
            let mut st = db.prepare(&format!(
                "WITH seed (artist, mbid) AS (
                   SELECT DISTINCT CAST(substr(v.subject, 4) AS INTEGER), lower(v.value) FROM \"references\" v
                   WHERE v.source = 'musicbrainz' AND v.kind = 'artist' AND lower(v.value) IN ({list})
                 )
                 SELECT o.artist, a.name, (SELECT w.value FROM \"references\" w WHERE w.subject = 'ar-' || o.artist
                    AND w.source = 'musicbrainz' AND w.kind = 'artist' ORDER BY w.at, w.value LIMIT 1), seed.mbid,
                    count(DISTINCT o.record), o.artist IN ({LIBRARY_ARTISTS})
                 FROM seed JOIN record_artists s ON s.artist = seed.artist
                 JOIN record_artists o ON o.record = s.record AND o.artist <> s.artist
                 JOIN artists a ON a.id = o.artist
                 WHERE a.merged_into IS NULL
                 GROUP BY o.artist, seed.mbid ORDER BY count(DISTINCT o.record) DESC, o.artist"
            ))?;
            let rows = st.query_map(rusqlite::params_from_iter(asked.iter()), |r| {
                Ok(Beside {
                    artist: ArtistId::from_raw(r.get::<_, i64>(0)?),
                    name: r.get(1)?,
                    mbid: r.get(2)?,
                    seed: r.get(3)?,
                    shared: usize::try_from(r.get::<_, i64>(4)?).unwrap_or(0),
                    library: r.get(5)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        };
        read(&*self.reader()?)
    }

    /// These artists and every live artist of their names (their key), each with its shown name and the artist references it holds:
    /// what identity judges a Listed artist against before an Out matches it by id (MATCH.5, X8; NAMES.17). On a reader. Blocking.
    pub fn here_with_namesakes(&self, artists: &[ArtistId]) -> Result<Vec<cratarr_domain::identity::Here>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        if artists.is_empty() {
            return Ok(Vec::new());
        }
        let read = |db: &Connection| -> Result<Vec<cratarr_domain::identity::Here>> {
            let list = artists.iter().map(|a| a.number().to_string()).collect::<Vec<_>>().join(",");
            let mut st = db.prepare(&format!("SELECT id, name FROM artists WHERE merged_into IS NULL AND key IN (SELECT key FROM artists WHERE id IN ({list})) ORDER BY id"))?;
            let named: Vec<(i64, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            let mut refs = db.prepare_cached("SELECT source, value FROM \"references\" WHERE subject = ?1 AND kind = 'artist' ORDER BY source, value")?;
            let mut out = Vec::with_capacity(named.len());
            for (id, name) in named {
                let held = refs.query_map([ids::artist(id)], |r| Ok(cratarr_domain::identity::Held { source: r.get(0)?, value: r.get(1)? }))?.collect::<rusqlite::Result<_>>()?;
                out.push(cratarr_domain::identity::Here { id, name, refs: held });
            }
            Ok(out)
        };
        read(&*self.reader()?)
    }

    /// The pairs `id_twins` joins, as the catalogue holds them now: the artists known (not joined, not forgotten), whether each holds
    /// a MusicBrainz id, and every record's credited artists. Blocking.
    pub fn id_twins_now(&self) -> Result<Vec<(i64, i64)>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let artists: Vec<(i64, String, bool)> = db
            .prepare(
                "SELECT a.id, a.name, EXISTS (SELECT 1 FROM \"references\" f WHERE f.subject = 'ar-' || a.id AND f.source = 'musicbrainz' AND f.kind = 'artist')
                 FROM artists a WHERE a.merged_into IS NULL AND NOT EXISTS (SELECT 1 FROM forgotten g WHERE g.subject = 'ar-' || a.id)",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let credited: Vec<(i64, i64)> = db.prepare("SELECT DISTINCT record, artist FROM record_artists")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(id_twins(&artists, &credited))
    }

    /// `from` joined into `into` by hand (MATCH.8; ENT.4: `from` answers as merged into `into`), in one IMMEDIATE transaction: every
    /// credit of `from` is `into`'s (a record crediting both keeps `into`'s; the records' printed extras let go for the next pass,
    /// the extras rule), every reference and relation it holds is `into`'s, its name `into`'s alias, by the hand; C55's numbers are
    /// untouched; the names worked out again. None, nothing done: either is no longer known (ENT.11 (c): never half of a join and a
    /// forget), one is already joined into another, or they are one. What it moved, for its Undo. Blocking.
    pub fn join_artists(&self, from: i64, into: i64, at: i64) -> Result<Option<Joined>> {
        // SE2: the records' tables written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let joined = match self.store.write_blocking(|tx| {
            let live = |a: i64| -> Result<Option<(String, String)>> {
                Ok(tx.prepare_cached("SELECT name, key FROM artists WHERE id = ?1 AND merged_into IS NULL")?.query_row([a], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
            };
            let (Some((name, key)), Some(_)) = (live(from)?, live(into)?) else { return Ok(std::ops::ControlFlow::Break(None)) };
            if from == into {
                return Ok(std::ops::ControlFlow::Break(None));
            }
            let mut joined = Joined { from, into, ..Joined::default() };
            let rows: Vec<CreditKept> = tx
                .prepare("SELECT record, position, how, phrase, spelled, spelled_key, files, folder, rank FROM record_artists WHERE artist = ?1 ORDER BY record")?
                .query_map([from], |r| {
                    Ok(CreditKept { record: r.get(0)?, position: r.get(1)?, how: r.get(2)?, phrase: r.get(3)?, spelled: r.get(4)?, spelled_key: r.get(5)?, files: r.get(6)?, folder: r.get::<_, Option<i64>>(7)?.map(FolderKey::of_row), rank: r.get(8)? })
                })?
                .collect::<rusqlite::Result<_>>()?;
            for row in rows {
                let both = tx.prepare_cached("SELECT 1 FROM record_artists WHERE record = ?1 AND artist = ?2")?.exists(params![row.record, into])?;
                if both {
                    tx.prepare_cached("DELETE FROM record_artists WHERE record = ?1 AND artist = ?2")?.execute(params![row.record, from])?;
                    super::records::mains_changed(tx, row.record)?;
                    joined.dropped.push(row);
                } else {
                    tx.prepare_cached("UPDATE record_artists SET artist = ?3 WHERE record = ?1 AND artist = ?2")?.execute(params![row.record, from, into])?;
                    super::records::mains_changed(tx, row.record)?;
                    joined.moved.push(row.record);
                }
            }
            // A hand credit naming it, and the files' credit kept beside one, name the artist it went into (MATCH.11, MATCH.12).
            for (table, into_list) in [("record_credit_hand", &mut joined.hand), ("record_credit_files", &mut joined.files_kept)] {
                *into_list = tx
                    .prepare(&format!("SELECT record, position FROM {table} WHERE artist = ?1 ORDER BY record, position"))?
                    .query_map([from], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?;
                tx.execute(&format!("UPDATE {table} SET artist = ?2 WHERE artist = ?1"), params![from, into])?;
            }
            joined.references = tx
                .prepare("SELECT source, kind, value FROM \"references\" WHERE subject = ?1 ORDER BY source, kind, value")?
                .query_map([ids::artist(from)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<rusqlite::Result<_>>()?;
            tx.execute("UPDATE \"references\" SET subject = ?2 WHERE subject = ?1", params![ids::artist(from), ids::artist(into)])?;
            joined.relations = tx
                .prepare("SELECT kind, ref, source FROM artist_relations WHERE artist = ?1 ORDER BY kind, ref, source")?
                .query_map([from], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<rusqlite::Result<_>>()?;
            tx.execute("UPDATE OR IGNORE artist_relations SET artist = ?2 WHERE artist = ?1", params![from, into])?;
            tx.execute("DELETE FROM artist_relations WHERE artist = ?1", [from])?;
            tx.execute("UPDATE OR IGNORE artist_relations SET ref = ?2 WHERE ref = ?1", params![ids::artist(from), ids::artist(into)])?;
            // Its name, the hand's alias of the one it went into (REL.7: search and matching only).
            let alias = format!("name:{key}");
            if tx.execute("INSERT OR IGNORE INTO artist_relations (artist, kind, ref, name, past, source, at) VALUES (?1, 'alias', ?2, ?3, 0, 'hand', ?4)", params![into, alias, name, at])? > 0 {
                joined.aliases.push(alias);
            }
            tx.execute("UPDATE artists SET merged_into = ?2 WHERE id = ?1", params![from, into])?;
            names_again(tx)?;
            Ok(std::ops::ControlFlow::Continue(joined))
        })? {
            std::ops::ControlFlow::Continue(kept) => kept,
            std::ops::ControlFlow::Break(early) => return Ok(early),
        };
        self.changed_outside_pass();
        Ok(Some(joined))
    }

    /// A join's Undo (MATCH.8 (c), (g)): `from` known again with what the join moved back where it was, in one IMMEDIATE transaction;
    /// a record credited since by an id `from` holds again follows it back (its holder again, T-DC3-35). False, nothing done: `from`
    /// is no longer joined into `into` (a change on top, CP5). Blocking.
    pub fn unjoin_artists(&self, joined: &Joined) -> Result<bool> {
        // SE2: the records' tables written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let (from, into) = (joined.from, joined.into);
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        if let std::ops::ControlFlow::Break(early) = self.store.write_blocking(|tx| {
            let now: Option<Option<i64>> = tx.prepare_cached("SELECT merged_into FROM artists WHERE id = ?1")?.query_row([from], |r| r.get(0)).optional()?;
            if now != Some(Some(into)) {
                return Ok(std::ops::ControlFlow::Break(false));
            }
            tx.execute("UPDATE artists SET merged_into = NULL WHERE id = ?1", [from])?;
            for record in &joined.moved {
                tx.prepare_cached("UPDATE OR IGNORE record_artists SET artist = ?3 WHERE record = ?1 AND artist = ?2")?.execute(params![record, into, from])?;
                super::records::mains_changed(tx, *record)?;
            }
            for row in &joined.dropped {
                tx.prepare_cached(
                    "INSERT OR IGNORE INTO record_artists (record, artist, position, how, phrase, spelled, spelled_key, files, folder, rank) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                )?
                .execute(params![row.record, from, row.position, row.how, row.phrase, row.spelled, row.spelled_key, row.files, row.folder.map(FolderKey::number), row.rank])?;
                super::records::mains_changed(tx, row.record)?;
            }
            for (source, kind, value) in &joined.references {
                tx.prepare_cached("UPDATE OR IGNORE \"references\" SET subject = ?1 WHERE subject = ?2 AND source = ?3 AND kind = ?4 AND value = ?5")?
                    .execute(params![ids::artist(from), ids::artist(into), source, kind, value])?;
            }
            for (kind, r, source) in &joined.relations {
                tx.prepare_cached("UPDATE OR IGNORE artist_relations SET artist = ?1 WHERE artist = ?2 AND kind = ?3 AND ref = ?4 AND source = ?5")?.execute(params![from, into, kind, r, source])?;
            }
            for alias in &joined.aliases {
                tx.prepare_cached("DELETE FROM artist_relations WHERE artist = ?1 AND kind = 'alias' AND ref = ?2 AND source = 'hand'")?.execute(params![into, alias])?;
            }
            for (table, places) in [("record_credit_hand", &joined.hand), ("record_credit_files", &joined.files_kept)] {
                for (record, position) in places {
                    tx.prepare_cached(&format!("UPDATE {table} SET artist = ?3 WHERE record = ?1 AND position = ?2 AND artist = ?4"))?.execute(params![record, position, from, into])?;
                }
            }
            // Later writes follow their references (T-DC3-35): a record its files credit by a MusicBrainz id `from` holds again is its own.
            let held: std::collections::HashSet<String> = tx
                .prepare("SELECT lower(value) FROM \"references\" WHERE subject = ?1 AND source = 'musicbrainz' AND kind = 'artist'")?
                .query_map([ids::artist(from)], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            if !held.is_empty() {
                let since: Vec<i64> = tx
                    .prepare("SELECT record FROM record_artists WHERE artist = ?1 AND how = 'files'")?
                    .query_map([into], |r| r.get(0))?
                    .collect::<rusqlite::Result<Vec<i64>>>()?
                    .into_iter()
                    .filter(|r| !joined.moved.contains(r))
                    .collect();
                for record in since {
                    let ids_of: Vec<String> = tx
                        .prepare_cached(
                            "SELECT g.value FROM tracks t JOIN files f ON f.track = t.id JOIN tags g ON g.folder = f.folder AND g.rel = f.rel
                             WHERE t.record = ?1 AND t.retired_at IS NULL AND g.name = 'musicbrainz_albumartistid'",
                        )?
                        .query_map([record], |r| r.get::<_, String>(0))?
                        .collect::<rusqlite::Result<_>>()?;
                    if ids_of.iter().flat_map(|v| v.split([';', '/', ','])).any(|v| held.contains(&v.trim().to_lowercase())) {
                        tx.prepare_cached("UPDATE OR IGNORE record_artists SET artist = ?3 WHERE record = ?1 AND artist = ?2")?.execute(params![record, into, from])?;
                        super::records::mains_changed(tx, record)?;
                    }
                }
            }
            names_again(tx)?;
            Ok(std::ops::ControlFlow::Continue(()))
        })? {
            return Ok(early);
        }
        self.changed_outside_pass();
        Ok(true)
    }

    /// The ghosts (MATCH.3, OQ-DC3-4 (a)) among `served` (artists a served credit names): an artist holding no reference and no record
    /// credit whose name is a spelling the files give beside exactly one other artist's own MusicBrainz id, each with that holder. An
    /// artist none of whose names a file gives beside another's id (one a heart made by a name) is no ghost. Blocking.
    pub fn ghosts(&self, served: &[i64]) -> Result<Vec<(i64, i64)>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut out = Vec::new();
        for &ghost in served {
            let bare: Option<String> = db
                .prepare_cached(
                    "SELECT a.key FROM artists a WHERE a.id = ?1 AND a.merged_into IS NULL
                       AND NOT EXISTS (SELECT 1 FROM \"references\" r WHERE r.subject = 'ar-' || a.id)
                       AND NOT EXISTS (SELECT 1 FROM record_artists ra WHERE ra.artist = a.id)",
                )?
                .query_row([ghost], |r| r.get(0))
                .optional()?;
            let Some(key) = bare else { continue };
            let holders: Vec<i64> = db
                .prepare_cached(
                    "SELECT DISTINCT ra.artist FROM record_artists ra JOIN artists b ON b.id = ra.artist
                     WHERE ra.spelled_key = ?1 AND ra.artist <> ?2 AND b.merged_into IS NULL
                       AND EXISTS (SELECT 1 FROM \"references\" r WHERE r.subject = 'ar-' || b.id AND r.source = 'musicbrainz' AND r.kind = 'artist')",
                )?
                .query_map(params![key, ghost], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            if let [holder] = holders.as_slice() {
                out.push((ghost, *holder));
            }
        }
        Ok(out)
    }

    /// What a join's Change `change` moved, kept for its Undo (`data`, the command's own JSON). Blocking.
    pub fn keep_join(&self, change: i64, data: &str) -> Result<()> {
        // SE2: the records' tables written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO artist_joins (change, data) VALUES (?1, ?2)", params![change, data])?))?;
        Ok(())
    }

    /// Artists kept apart by hand (Keep apart): every pair of `artists` written, smaller first, by the Change `change`; a pair kept
    /// already keeps its own Change. How many pairs were new. Blocking.
    pub fn keep_apart(&self, artists: &[ArtistId], change: i64, at: i64) -> Result<usize> {
        // SE2: the records' tables written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let mut ids: Vec<i64> = artists.iter().map(|a| a.number()).collect();
        ids.sort_unstable();
        ids.dedup();
        self.store.write_blocking(|tx| {
            let mut st = tx.prepare_cached("INSERT OR IGNORE INTO artists_kept_apart (a, b, change, at) VALUES (?1, ?2, ?3, ?4)")?;
            let mut new = 0;
            for (i, a) in ids.iter().enumerate() {
                for b in &ids[i + 1..] {
                    new += st.execute(params![a, b, change, at])?;
                }
            }
            Ok(new)
        })
    }

    /// Every pair of artists kept apart by hand, smaller first, in order. On a reader. Blocking.
    pub fn kept_apart(&self) -> Result<Vec<(i64, i64)>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let pairs: Vec<(i64, i64)> = db.prepare("SELECT a, b FROM artists_kept_apart ORDER BY a, b")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(pairs)
    }

    /// Whether the Change `change` still keeps a pair apart (its Undo not run). Blocking.
    pub fn apart_kept_by(&self, change: i64) -> Result<bool> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        Ok(self.reader()?.query_row("SELECT EXISTS (SELECT 1 FROM artists_kept_apart WHERE change = ?1)", [change], |r| r.get(0))?)
    }

    /// A hand credit's new artist kept apart from every live artist whose name folds alike (the owner, 2026-12-08: a hand credit to
    /// a new artist is a hand's word that they are two), by the hand's own Change, undone with it (`unkeep_apart`). How many pairs
    /// were new. Blocking.
    pub fn keep_made_apart(&self, made: i64, change: i64, at: i64) -> Result<usize> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let artists: Vec<(i64, String)> = {
            let db = self.reader()?;
            db.prepare("SELECT a.id, a.name FROM artists a WHERE a.merged_into IS NULL AND NOT EXISTS (SELECT 1 FROM forgotten g WHERE g.subject = 'ar-' || a.id)")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?
        };
        let Some(key) = artists.iter().find(|(id, _)| *id == made).map(|(_, n)| cratarr_domain::identity::alike_key(n)) else { return Ok(0) };
        if key.is_empty() {
            return Ok(0);
        }
        let mut new = 0;
        for (id, name) in &artists {
            if *id != made && cratarr_domain::identity::alike_key(name) == key {
                new += self.keep_apart(&[ArtistId::from_raw(made), ArtistId::from_raw(*id)], change, at)?;
            }
        }
        Ok(new)
    }

    /// A Keep apart undone: the pairs its Change wrote let go. How many. Blocking.
    pub fn unkeep_apart(&self, change: i64) -> Result<usize> {
        // SE2: the records' tables written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| Ok(tx.execute("DELETE FROM artists_kept_apart WHERE change = ?1", [change])?))
    }

    /// What a join's Change moved, where it is still kept (not undone). Blocking.
    pub fn join_kept(&self, change: i64) -> Result<Option<String>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        Ok(self.reader()?.query_row("SELECT data FROM artist_joins WHERE change = ?1", [change], |r| r.get(0)).optional()?)
    }

    /// A join undone: what it moved let go. Blocking.
    pub fn forget_join(&self, change: i64) -> Result<()> {
        // SE2: the records' tables written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| Ok(tx.execute("DELETE FROM artist_joins WHERE change = ?1", [change])?))?;
        Ok(())
    }

    /// Where each joined artist went (ENT.4, MATCH.8): each merged id to the live artist it answers as, following a chain of joins.
    /// On a reader. Blocking.
    pub fn merged_artists(&self) -> Result<HashMap<i64, i64>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let read = |db: &Connection| -> Result<HashMap<i64, i64>> {
            let direct: HashMap<i64, i64> = db.prepare("SELECT id, merged_into FROM artists WHERE merged_into IS NOT NULL")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            Ok(direct
                .keys()
                .map(|&a| {
                    let (mut at, mut hops) = (a, 0);
                    while let Some(&next) = direct.get(&at) {
                        at = next;
                        hops += 1;
                        if hops > direct.len() {
                            break;
                        }
                    }
                    (a, at)
                })
                .collect())
        };
        read(&*self.reader()?)
    }

    /// An artist's aliases (MATCH.2, REL.7; `artist_relations` of kind `alias`, whatever their source), as their sources write them,
    /// once each. On a reader. Blocking.
    pub fn aliases_of(&self, artist: ArtistId) -> Result<Vec<String>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let read = |db: &Connection| -> Result<Vec<String>> {
            let mut st = db.prepare_cached("SELECT min(name) FROM artist_relations WHERE artist = ?1 AND kind = 'alias' GROUP BY ref ORDER BY min(name)")?;
            Ok(st.query_map([artist.number()], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
        };
        read(&*self.reader()?)
    }

    /// What `source` said of `artist`'s relations (REL.2), as kept: every kind, aliases too. Blocking.
    pub fn relations_said(&self, artist: ArtistId, source: &str) -> Result<Vec<cratarr_domain::relations::Kept>> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT kind, ref, name, namesake, past FROM artist_relations WHERE artist = ?1 AND source = ?2 ORDER BY kind, ref")?;
        let rows = st.query_map(params![artist.number(), source], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (kind, reference, name, namesake, past) = row?;
            if let Some(kind) = cratarr_domain::relations::Kind::parse(&kind) {
                out.push(cratarr_domain::relations::Kept { kind, reference, name, namesake, past });
            }
        }
        Ok(out)
    }

    /// `source`'s whole answer of `artist`'s relations kept (REL.2): what it no longer gives goes, what it gives newly comes, what
    /// changed is changed (`relations::diff`), in one transaction; the same answer writes nothing, so its view is told nothing. A
    /// change of its aliases reaches search and the bare name's lookup at once. What changed. Blocking.
    pub fn keep_relations(&self, artist: ArtistId, source: &str, found: &[cratarr_domain::relations::Found], at: i64) -> Result<cratarr_domain::relations::Diff> {
        // SE2: the records' tables written here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let kept = self.relations_said(artist, source)?;
        let diff = cratarr_domain::relations::diff(&kept, found);
        if diff.is_empty() {
            return Ok(diff);
        }
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        self.store.write_blocking(|tx| {
            for (kind, reference) in &diff.gone {
                tx.prepare_cached("DELETE FROM artist_relations WHERE artist = ?1 AND kind = ?2 AND ref = ?3 AND source = ?4")?.execute(params![artist.number(), kind.as_str(), reference, source])?;
            }
            for f in &diff.new {
                tx.prepare_cached("INSERT OR REPLACE INTO artist_relations (artist, kind, ref, name, past, source, at, namesake) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?
                    .execute(params![artist.number(), f.kind.as_str(), f.reference(), f.name, f.past, source, at, f.namesake])?;
            }
            for f in &diff.changed {
                tx.prepare_cached("UPDATE artist_relations SET name = ?5, past = ?6, namesake = ?7 WHERE artist = ?1 AND kind = ?2 AND ref = ?3 AND source = ?4")?
                    .execute(params![artist.number(), f.kind.as_str(), f.reference(), source, f.name, f.past, f.namesake])?;
            }
            Ok(())
        })?;
        let aliases = |k: &cratarr_domain::relations::Kind| *k == cratarr_domain::relations::Kind::Alias;
        if diff.gone.iter().any(|(k, _)| aliases(k)) || diff.new.iter().chain(&diff.changed).any(|f| aliases(&f.kind)) {
            self.changed_outside_pass();
        }
        Ok(diff)
    }

    /// Every relation kept of `artist`, of every source (REL.2), and the artists here a view may resolve them to (`relations::shown`'s
    /// `here`): each live artist holding a reference one names, or whose key is one's name's, with the references it holds. On a
    /// reader. Blocking.
    pub fn relations_of(&self, artist: ArtistId) -> Result<(Vec<cratarr_domain::relations::Row>, Vec<cratarr_domain::identity::Here>)> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        use cratarr_domain::identity::{Held, Here};
        let read = |db: &Connection| -> Result<(Vec<cratarr_domain::relations::Row>, Vec<Here>)> {
            let mut st = db.prepare_cached("SELECT kind, ref, name, namesake, past, source FROM artist_relations WHERE artist = ?1 AND kind <> 'alias' ORDER BY kind, ref, source")?;
            let mut rows = Vec::new();
            for row in st.query_map([artist.number()], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, bool>(3)?, r.get::<_, bool>(4)?, r.get::<_, String>(5)?)))? {
                let (kind, reference, name, namesake, past, source) = row?;
                if let Some(kind) = cratarr_domain::relations::Kind::parse(&kind) {
                    rows.push(cratarr_domain::relations::Row { kind, reference, name, namesake, past, source });
                }
            }
            let mut ids: BTreeSet<i64> = BTreeSet::new();
            for key in cratarr_domain::identity::keys_of(rows.iter().map(|r| r.name.as_str())) {
                let mut named = db.prepare_cached("SELECT id FROM artists WHERE key = ?1 AND merged_into IS NULL")?;
                for a in named.query_map([key], |r| r.get::<_, i64>(0))? {
                    ids.insert(a?);
                }
            }
            for r in &rows {
                if let Some((source, value)) = r.reference.split_once(':') {
                    let mut held = db.prepare_cached("SELECT subject FROM \"references\" WHERE source = ?1 AND kind = 'artist' AND lower(value) = lower(?2)")?;
                    for s in held.query_map(params![source, value], |r| r.get::<_, String>(0))? {
                        ids.extend(ids::artist_number(&s?));
                    }
                }
            }
            let mut here = Vec::new();
            for id in ids {
                let Some(name): Option<String> = db.prepare_cached("SELECT name FROM artists WHERE id = ?1 AND merged_into IS NULL")?.query_row([id], |r| r.get(0)).optional()? else { continue };
                let mut refs = db.prepare_cached("SELECT source, value FROM \"references\" WHERE subject = ?1 AND kind = 'artist' ORDER BY source, value")?;
                let refs = refs.query_map([ids::artist(id)], |r| Ok(Held::new(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<_>>()?;
                here.push(Here { id, name, refs });
            }
            Ok((rows, here))
        };
        read(&*self.reader()?)
    }

    /// Every live artist's aliases (`aliases_of`), by id: what search and the device's index find an artist by besides its one name
    /// (MATCH.2). On a reader. Blocking.
    pub fn aliases_by_artist(&self) -> Result<HashMap<i64, Vec<String>>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let read = |db: &Connection| -> Result<HashMap<i64, Vec<String>>> {
            let mut st = db.prepare(
                "SELECT r.artist, min(r.name) FROM artist_relations r JOIN artists a ON a.id = r.artist
                 WHERE r.kind = 'alias' AND a.merged_into IS NULL GROUP BY r.artist, r.ref ORDER BY r.artist, min(r.name)",
            )?;
            let mut out: HashMap<i64, Vec<String>> = HashMap::new();
            for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
                let (artist, name) = row?;
                out.entry(artist).or_default().push(name);
            }
            Ok(out)
        };
        read(&*self.reader()?)
    }

    /// Every live artist (not joined into another), by id with its shown name: what an Out entry by a name resolves against once an
    /// artist of the name exists (T-NAMES-8). On a reader. Blocking.
    pub fn artists_shown(&self) -> Result<Vec<(String, String)>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let read = |db: &Connection| -> Result<Vec<(String, String)>> {
            let mut st = db.prepare("SELECT id, name FROM artists WHERE merged_into IS NULL ORDER BY id")?;
            let rows = st.query_map([], |r| Ok((ids::artist(r.get(0)?), r.get::<_, String>(1)?)))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        };
        read(&*self.reader()?)
    }

    /// Tests elsewhere: every artist's name worked out again (`names_again`), as a record pass ends.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn names_again_for_tests(&self) -> Vec<i64> {
        let mut db = self.db();
        let tx = db.transaction().unwrap();
        let changed = names_again(&tx).unwrap();
        tx.commit().unwrap();
        changed
    }

    /// Tests elsewhere: an artist named `name` as 0.17 left it (its name and key, no number moved), as a copy of 0.17's data holds it
    /// before 0.18's step.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn as_named_for_tests(&self, artist: ArtistId, name: &str) {
        // SE2: the records' tables written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        // A test's names are plain: their key is their lower case.
        self.db().execute("UPDATE artists SET name = ?2, key = lower(?2) WHERE id = ?1", params![artist.number(), name]).unwrap();
    }

    /// Tests elsewhere: a count the catalogue answers (`SELECT count(*) …`).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn count_for_tests(&self, sql: &str) -> i64 {
        self.db().query_row(sql, [], |r| r.get(0)).unwrap()
    }

    /// The artist a name is, if it has an id (T-DC3-6): the one whose shown name it is (among namesakes C55's first), else the one
    /// artist holding it as an alias, else none. It gives none: a look at a name must not make an artist of it. Blocking.
    pub fn artist_of(&self, name: &str) -> Result<Option<i64>> {
        let key = cratarr_domain::identity::artist_key(name);
        let read = |db: &Connection| -> Result<Option<i64>> {
            match artist_by_key(db, &key)? {
                Some(a) => Ok(Some(a)),
                None => alias_holder(db, &key),
            }
        };
        read(&*self.reader()?)
    }

    /// Every artist's id by their key (`ids::artist_key`). Blocking.
    pub fn artist_ids(&self) -> Result<HashMap<String, i64>> {
        every_artist(&*self.reader()?)
    }

    /// Every artist's id by their key, these names' among them: those new here are given theirs together, as a first build
    /// meets thousands. In the names' order, so a library read twice numbers its artists alike. Blocking.
    /// What the served library reads to serve artists by id (NAMES.25, MATCH.4's track rule): each record's credited artists in
    /// credit order, each with its name's key; and each MusicBrainz artist id's holder (lower case). On a reader. Blocking.
    pub fn served_credits(&self) -> Result<Credits> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let read = |db: &Connection| -> Result<Credits> {
            let mut credits = Credits::default();
            let mut st = db.prepare("SELECT ra.record, ra.artist, a.key, a.name, ra.phrase FROM record_artists ra JOIN artists a ON a.id = ra.artist ORDER BY ra.record, ra.position")?;
            for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?)))? {
                let (record, artist, key, name, phrase) = row?;
                credits.records.entry(record).or_default().push((artist, key));
                credits.phrases.entry(record).or_default().push(phrase);
                credits.names.insert(artist, name);
            }
            // NAMES.1: every artist's one name, the name fact's, as every served reader names it by its id.
            let mut st = db.prepare("SELECT id, name FROM artists WHERE merged_into IS NULL")?;
            for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
                let (artist, name) = row?;
                credits.names.insert(artist, name);
            }
            // MATCH.2: each artist's aliases, as search finds it.
            let mut st = db.prepare("SELECT artist, min(name) FROM artist_relations WHERE kind = 'alias' GROUP BY artist, ref ORDER BY artist, min(name)")?;
            for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
                let (artist, name) = row?;
                credits.aliases.entry(artist).or_default().push(name);
            }
            // MATCH.11, MATCH.12: the hand's credits, each main by the spelling it stands for.
            let mut st = db.prepare("SELECT record, replaces, artist FROM record_credit_hand ORDER BY record, position")?;
            for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))? {
                let (record, replaces, artist) = row?;
                credits.hand.entry(record).or_default().push((replaces, artist));
            }
            let mut st = db.prepare("SELECT record, after, role, artist, name, ref, phrase FROM record_credit_extra ORDER BY record, n")?;
            for row in st.query_map([], |r| {
                Ok((r.get::<_, i64>(0)?, super::records::Extra { after: r.get(1)?, role: r.get(2)?, artist: r.get::<_, Option<i64>>(3)?.map(ArtistId::from_raw), name: r.get(4)?, reference: r.get(5)?, phrase: r.get(6)? }))
            })? {
                let (record, extra) = row?;
                credits.extras.entry(record).or_default().push(extra);
            }
            let mut st = db.prepare("SELECT subject, lower(value) FROM \"references\" WHERE source = 'musicbrainz' AND kind = 'artist' AND subject LIKE 'ar-%' ORDER BY subject, at, value")?;
            for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
                let (subject, mbid) = row?;
                if let Some(artist) = ids::artist_number(&subject) {
                    credits.first_mbid.entry(artist).or_insert_with(|| mbid.clone());
                    credits.musicbrainz.entry(mbid).or_insert(artist);
                }
            }
            let mut st = db.prepare("SELECT id, title FROM records WHERE merged_into IS NULL AND COALESCE(title, '') NOT IN ('', '[Unknown Album]')")?;
            for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
                let (record, title) = row?;
                credits.titles.insert(record, title);
            }
            credits.pictures = super::covers::prints_in(db)?;
            Ok(credits)
        };
        read(&*self.reader()?)
    }

    pub fn artists_for(&self, names: &BTreeSet<String>) -> Result<HashMap<String, i64>> {
        self.store.write_blocking(|tx| {
            let known = artists_in(tx, names, now())?;
            Ok(known)
        })
    }

    /// `note_artists_moved`, in a transaction of its own. Blocking.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn note_artists_moved(&self) -> Result<usize> {
        self.store.write_blocking(|tx| {
            let noted = note_artists_moved(tx)?;
            Ok(noted)
        })
    }

    /// What the user data moves by: each artist's id from before 0.16 to the id it became, both as served. Blocking.
    pub fn artists_moved(&self) -> Result<HashMap<String, String>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT old, id FROM artist_moved")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, ids::artist(r.get(1)?))))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
#[path = "artists_tests.rs"]
mod names_tests;

/// The artists 0.19.1's step joins (the owner, 2026-12-08: "the rows made so far are joined by the upgrade's step"): a second artist a
/// file's credit made of one artist's name (YIN YIN beside YĪN YĪN, Curren$y beside Curren$y), (`from`, `into`): `from` holds no
/// MusicBrainz id; exactly one artist holding one has a name alike (`identity::alike_key`); and every record crediting `from`
/// credits `into` too. Names alone join nothing elsewhere: two artists with ids are two (Salamanda), and one whose records stand
/// apart is left to Health's "maybe one artist". `artists`: (id, name, holds an id); `credited`: (record, artist). Pure.
pub fn id_twins(artists: &[(i64, String, bool)], credited: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let key = |n: &str| cratarr_domain::identity::alike_key(n);
    let mut by_record: std::collections::HashMap<i64, std::collections::HashSet<i64>> = std::collections::HashMap::new();
    for (record, artist) in credited {
        by_record.entry(*record).or_default().insert(*artist);
    }
    let mut out = Vec::new();
    for (from, name, held) in artists.iter().filter(|(_, _, held)| !held) {
        let _ = held;
        let k = key(name);
        let holders: Vec<i64> = artists.iter().filter(|(id, n, held)| *held && id != from && !k.is_empty() && key(n) == k).map(|(id, ..)| *id).collect();
        let [into] = holders.as_slice() else { continue };
        let records: Vec<&std::collections::HashSet<i64>> = by_record.values().filter(|a| a.contains(from)).collect();
        if !records.is_empty() && records.iter().all(|a| a.contains(into)) {
            out.push((*from, *into));
        }
    }
    out.sort_unstable();
    out
}

#[cfg(test)]
mod apart_tests {
    use crate::catalogue::Catalogue;

    /// Keep apart (the owner, 2026-12-08): every pair of the artists kept, smaller first, by its Change; a pair kept already keeps
    /// its first Change; the Undo lets its own pairs go, no other's.
    #[test]
    fn artists_kept_apart_are_kept_by_their_change_until_undone() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        assert_eq!(cat.keep_apart(&[7, 3, 5].map(cratarr_domain::ids::ArtistId::from_raw), 41, 1_800_000_000).unwrap(), 3);
        assert_eq!(cat.kept_apart().unwrap(), vec![(3, 5), (3, 7), (5, 7)]);
        assert_eq!(cat.keep_apart(&[5, 3, 9].map(cratarr_domain::ids::ArtistId::from_raw), 42, 1_800_000_100).unwrap(), 2, "(3, 5) kept already");
        assert!(cat.apart_kept_by(41).unwrap() && cat.apart_kept_by(42).unwrap());
        assert_eq!(cat.unkeep_apart(41).unwrap(), 3);
        assert_eq!(cat.kept_apart().unwrap(), vec![(3, 9), (5, 9)], "42's own stay");
        assert!(!cat.apart_kept_by(41).unwrap());
    }

    /// The owner, 2026-12-08: a hand credit's new artist ("Sirius Mo" typed while "Siriusmo" is here) is kept apart from each
    /// artist alike by the hand's Change, never from one merely near ("Siriusmos"), never from itself; its Undo lets them go.
    #[test]
    fn a_hand_made_artist_is_kept_apart_from_those_alike_by_its_change() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let (one, two, near) = (cat.artist_for("Siriusmo").unwrap(), cat.artist_for("SIRIUSMO!").unwrap(), cat.artist_for("Siriusmos").unwrap());
        let made = cat.artist_by_hand("Sirius Mo", 1_800_000_000).unwrap();
        assert_eq!(cat.keep_made_apart(made, 77, 1_800_000_000).unwrap(), 2);
        let mut want = vec![(one.min(made), one.max(made)), (two.min(made), two.max(made))];
        want.sort_unstable();
        assert_eq!(cat.kept_apart().unwrap(), want);
        assert!(!cat.kept_apart().unwrap().iter().any(|(a, b)| *a == near || *b == near));
        assert_eq!(cat.unkeep_apart(77).unwrap(), 2, "undone with the hand's change");
        assert!(cat.kept_apart().unwrap().is_empty());
    }
}

#[cfg(test)]
mod id_twins_tests {
    use super::id_twins;

    #[test]
    fn a_no_id_artist_whose_every_record_credits_its_alike_id_holder_is_joined_into_it() {
        let artists = |v: &[(i64, &str, bool)]| v.iter().map(|(i, n, m)| (*i, n.to_string(), *m)).collect::<Vec<_>>();
        let a = artists(&[
            (3880, "YIN YIN", false),
            (3921, "YĪN YĪN", true),
            (4436, "Curren$y", false),
            (4478, "Curren$y", true),
            (3409, "The Alchemist", true),
            (3016, "Salamanda", true),
            (4069, "Salamanda", true),
            (10, "Bonobo", false),
            (11, "bonobo", true),
            (20, "Lone", false),
            (21, "LONE", true),
            (22, "Lone.", true),
            (30, "Gone", false),
            (31, "gone", true),
        ]);
        let credited = [
            (2583, 3921), (2583, 3880), (2782, 3880), (2782, 3921),
            (16942, 4436), (16942, 4478), (3356, 4478), (3356, 3409),
            (1, 3016), (2, 4069),
            (5, 10), (6, 11), (6, 10),
            (7, 20), (7, 21), (7, 22),
        ];
        assert_eq!(id_twins(&a, &credited), [(3880, 3921), (4436, 4478)]);
        // Bonobo: one of its records credits no id holder (a record apart, Health's). Lone: two id holders alike, which is not told.
        // Gone: no record credits it. Salamanda: both hold ids.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SE1 (SCENARIOS-S3: writes only inside `write(|tx| …)`, atomic by construction), a row and its number (`artist_for`:
    /// the artist, then its number among its name's, then the number given). The fault hook fails the second write. RED before
    /// SE1: the artist stands without its number, and a view of two artists of its name can't tell them apart.
    #[test]
    fn se1_an_artist_made_part_way_leaves_nothing() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        cat.store.fail_write_at_for_tests(Some(2));
        assert!(cat.artist_for("Glass Harbour").is_err(), "its second write was failed");
        cat.store.fail_write_at_for_tests(None);
        let unnumbered: i64 = cat
            .db()
            .query_row("SELECT count(*) FROM artists a WHERE NOT EXISTS (SELECT 1 FROM artist_numbers n WHERE n.artist = a.id)", [], |r| r.get(0))
            .unwrap();
        assert_eq!(unnumbered, 0, "no artist without its number");
    }

    fn names(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn one_name_is_one_artist() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let guns = cat.artist_for("Guns N’ Roses").unwrap();
        assert_eq!(cat.artist_for("guns n' roses").unwrap(), guns, "case and typographic quotes are no other name");
        assert_ne!(cat.artist_for("Björk").unwrap(), cat.artist_for("Bjork").unwrap(), "a letter is");
        assert_eq!(cat.artist_of("GUNS N' ROSES").unwrap(), Some(guns));
        assert_eq!(cat.artist_of("Nobody Yet").unwrap(), None);
        assert_eq!(cat.artist_of("Nobody Yet").unwrap(), None, "looking gave no id");

        // Two spellings first met together are one too, by the first in order.
        let known = cat.artists_for(&names(&["THE ORB", "The Orb", "Björk"])).unwrap();
        assert_eq!(known.len(), 4, "{known:?}");
        assert_eq!(known[&cratarr_domain::identity::artist_key("the orb")], cat.artist_for("The Orb").unwrap());
        let rows: Vec<(String, String)> = cat.db().prepare("SELECT name, key FROM artists ORDER BY id").unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
        let written = |n: &str, k: &str| (n.to_string(), k.to_string());
        assert_eq!(rows, [written("Guns N’ Roses", "guns n' roses"), written("Björk", "björk"), written("Bjork", "bjork"), written("THE ORB", "the orb")]);
        assert_eq!(cat.artist_ids().unwrap(), known);
    }

    /// CR3, as for records: in a new file `ar-12` in a favourite or a crate must not quietly name another artist.
    #[test]
    fn a_fresh_start_numbers_artists_above_every_old_artist_id() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        cat.number_above(3_000_000).unwrap();
        assert_eq!(cat.artist_for("New").unwrap(), 3_000_001);
        assert_eq!(cat.top_id().unwrap(), 3_000_001, "what the user data remembers next");
        let fresh = Catalogue::open(None, Vec::new()).unwrap();
        assert_eq!(fresh.artist_for("New").unwrap(), 1, "as any new catalogue");
        assert_eq!(fresh.top_id().unwrap(), 1, "an artist counts though no track was given");
    }

    /// The map is the artists' table read: an old id needs no name looked up, and a second look notes nothing again.
    #[test]
    fn every_artists_old_id_leads_to_their_id_for_life() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let bjork = cat.artist_for("Björk").unwrap();
        let orb = cat.artist_for("The Orb").unwrap();
        assert_eq!(cat.note_artists_moved().unwrap(), 2);
        assert_eq!(cat.note_artists_moved().unwrap(), 0, "safe to repeat");
        let moved = cat.artists_moved().unwrap();
        assert_eq!(moved.len(), 2);
        assert_eq!(moved["ar-5vcUvYmuWJAgyxLXEUmaPz"], ids::artist(bjork), "the hash 0.15 served, from the key alone");
        assert_eq!(moved[&ids::old_artist("the orb")], ids::artist(orb));
    }

    /// A split leaves two rows of one key, and the name stays with the first (Q37: none is built yet, the table allows it).
    #[test]
    fn a_name_two_artists_share_means_the_first() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let first = cat.artist_for("Air").unwrap();
        cat.db().execute("INSERT INTO artists (born, name, key) VALUES (1, 'Air', 'air')", []).unwrap();
        assert_eq!((cat.artist_for("Air").unwrap(), cat.artist_of("Air").unwrap()), (first, Some(first)));
        assert_eq!(cat.artist_ids().unwrap()["air"], first);
        assert_eq!(cat.artists_for(&names(&["Air"])).unwrap()["air"], first);
    }

    /// C55 (the owner, 2026-11-16): each artist of a name gets a number once, in the order they were made, the first 1: those from
    /// before the numbers as the catalogue opens, those made since as they are made. A forgotten artist keeps theirs (RT01b), so
    /// it is never given again.
    #[test]
    fn same_name_artists_are_numbered_once_for_life() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        for name in ["Air", "Rone", "AIR"] {
            cat.db().execute("INSERT INTO artists (born, name, key) VALUES (1, ?1, ?2)", params![name, cratarr_domain::identity::artist_key(name)]).unwrap();
        }
        assert_eq!(number_all(&cat.db()).unwrap(), 3, "those from before");
        assert_eq!(number_all(&cat.db()).unwrap(), 0, "once");
        let number = |artist: i64| cat.db().query_row("SELECT number FROM artist_numbers WHERE artist = ?1", [artist], |r| r.get::<_, i64>(0)).optional().unwrap();
        assert_eq!([1, 2, 3].map(number), [Some(1), Some(1), Some(2)], "in the order they were made, a name's own count");
        let rone = cat.artist_apart("Rone").unwrap();
        assert_eq!(cat.artist_named(ArtistId::from_raw(rone)).unwrap().map(|n| (n.name, n.number, n.namesakes)), Some(("Rone".to_string(), Some(2), true)));
        assert_eq!(cat.artist_named(ArtistId::from_raw(3)).unwrap().map(|n| n.namesakes), Some(true), "AIR shares Air's name");
        let older: BTreeSet<i64> = [1, 2, 3].into();
        assert_eq!(cat.forget_quiet_artists(now() + 2 * 86_400, &older).unwrap(), [rone]);
        assert_eq!(cat.artist_named(ArtistId::from_raw(rone)).unwrap(), None, "forgotten");
        assert_eq!(number(rone), Some(2), "their number stays theirs");
        let next = cat.artist_apart("rone").unwrap();
        assert_eq!(number(next), Some(3), "and is not given again");
        assert_eq!(cat.artist_named(ArtistId::from_raw(2)).unwrap().map(|n| (n.number, n.namesakes)), Some((Some(1), true)));
    }

    /// NAMES.14 (OQ-NAMES-3 (a)): a source asked again that again answers none keeps its time, as the same name read again does, so
    /// the library's print is unchanged and nothing is built. Red first: none again took the new time, and each background read of
    /// an artist with no name there moved the print and owed a build of no folder (0.19's chain after an empty folder pass).
    #[test]
    fn none_read_again_keeps_its_time_and_the_print() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let artist = ArtistId::from_raw(cat.artist_for("Nameless Elsewhere").unwrap());
        cat.keep_artist_said(artist, "musicbrainz", None, 1_000).unwrap();
        let print = cat.served_fingerprint().unwrap();
        assert!(!cat.keep_artist_said(artist, "musicbrainz", None, 2_000).unwrap(), "no name shown changed");
        assert_eq!(cat.served_fingerprint().unwrap(), print, "none again: the print as it was");
        let said: (i64, i64) = {
            let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
            cat.db().query_row("SELECT at, read_at FROM artist_said WHERE artist = ?1", [artist.number()], |r| Ok((r.get(0)?, r.get(1)?))).unwrap()
        };
        assert_eq!(said, (1_000, 2_000), "said since the first none; read at the second");
        // A name after none is said from its read.
        cat.keep_artist_said(artist, "musicbrainz", Some("Nameless"), 3_000).unwrap();
        assert_ne!(cat.served_fingerprint().unwrap(), print, "a name after none: built");
    }

    /// OQ-NAMES-3 (a): the first to answer *that still answers* stays shown, so a source's `at` is when it began to say what it says
    /// now. The same name read again keeps its time; another name is said from its read (a source renamed is no longer the first
    /// to answer its old name). Red first: another name kept the old time, so the renaming source stayed first and showed its new
    /// name above one that answered before it.
    #[test]
    fn another_name_is_said_from_its_read() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let artist = ArtistId::from_raw(cat.artist_for("Night Harbour").unwrap());
        let at = |cat: &Catalogue| -> i64 {
            let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
            cat.db().query_row("SELECT at FROM artist_said WHERE artist = ?1 AND source = 'musicbrainz'", [artist.number()], |r| r.get(0)).unwrap()
        };
        cat.keep_artist_said(artist, "musicbrainz", Some("Night Harbour"), 100).unwrap();
        cat.keep_artist_said(artist, "musicbrainz", Some("Night Harbour"), 150).unwrap();
        assert_eq!(at(&cat), 100, "the same name again: said since its first read");
        cat.keep_artist_said(artist, "musicbrainz", Some("Night Harbour (UK)"), 200).unwrap();
        assert_eq!(at(&cat), 200, "another name: said from its read");
        // A re-spelling is the same name by the one rule agreement has (`identity::one_name`): case and typographic quotes.
        cat.keep_artist_said(artist, "musicbrainz", Some("NIGHT HARBOUR (uk)"), 300).unwrap();
        assert_eq!(at(&cat), 200, "the same name by one_name: said since 200");
    }

    /// C55: a bare name from outside (Home Assistant, an old address) opens the first artist of it, the lowest number of those not
    /// forgotten, as it always meant the first id; one made since of the name is no answer to it.
    #[test]
    fn a_bare_name_opens_the_first() {
        let cat = Catalogue::open(None, Vec::new()).unwrap();
        let first = cat.artist_for("Rone").unwrap();
        let second = cat.artist_apart("RONE").unwrap();
        assert_ne!(first, second);
        assert_eq!((cat.artist_of("rone").unwrap(), cat.artist_for("Rone").unwrap()), (Some(first), first));
        assert_eq!(cat.artist_ids().unwrap()["rone"], first);
        assert_eq!([first, second].map(|a| cat.artist_named(ArtistId::from_raw(a)).unwrap().and_then(|n| n.number)), [Some(1), Some(2)]);
        let kept: BTreeSet<i64> = [second].into();
        assert_eq!(cat.forget_quiet_artists(now() + 2 * 86_400, &kept).unwrap(), [first]);
        assert_eq!(cat.artist_of("Rone").unwrap(), Some(second), "the first left: the lowest number now");
    }
}
