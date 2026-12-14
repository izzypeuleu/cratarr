//! A record's credit set by hand (SCENARIOS-DC3 MATCH.11, MATCH.12; F2.9-hand, hand > files > services): the main artists an
//! administrator gave a record, by a split of a joint credit or a change of its artist, kept as a hand fact (`record_credit_hand`)
//! that the record pass reads before the files. While it holds, the record's `record_artists` are the hand's (`how` 'hand') and what
//! its files credit is kept beside it (`record_credit_files`, written by the pass) for its Reset; nothing is written to a file, and
//! no source is asked. Each hand main names the key of the files' spelling it stands for (`replaces`): what the library credits a
//! track's entry of that spelling to (`Credits::hand`), and where the files' own featuring goes after it.
//!
//! - **Offered, never applied by a rule:** the records credited the same way (`offer_of`: the artist by the same spelling, by the
//!   files, with no id), read from the store; a new arrival credited so stays as its files say.
//! - **Every writer of a record's mains but the pass** clears its extras in the same transaction (`mains_changed`).
//!
//! The records' tables (SE2): every statement on them is here, the catalogue's methods call into it.

use cratarr_domain::ids::ArtistId;
use std::collections::BTreeSet;

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::records::mains_changed;

/// One main artist of a record's hand credit: who, the phrase printed after them, and the key of the files' spelling they stand for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandMain {
    pub artist: ArtistId,
    pub phrase: Option<String>,
    pub replaces: String,
}

/// A record's hand credit: its mains, and the Change that set it (none: a step's or a test's).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandCredit {
    pub mains: Vec<HandMain>,
    pub change: Option<i64>,
}

/// A record's main artist as stored now: who, the phrase after them, how they were credited, the key of the files' spelling (none:
/// not by the files), and whether the files paired that spelling with an id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MainNow {
    pub artist: ArtistId,
    pub phrase: Option<String>,
    pub how: String,
    pub spelled_key: Option<String>,
    pub by_id: bool,
}

/// A record's hand credit in the caller's transaction; none: its files speak.
pub fn hand_in(tx: &Connection, record: i64) -> Result<Option<HandCredit>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let mut st = tx.prepare_cached("SELECT artist, phrase, replaces, change FROM record_credit_hand WHERE record = ?1 ORDER BY position")?;
    let rows: Vec<(HandMain, Option<i64>)> =
        st.query_map([record], |r| Ok((HandMain { artist: ArtistId::from_raw(r.get(0)?), phrase: r.get(1)?, replaces: r.get(2)? }, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
    let change = rows.first().and_then(|(_, c)| *c);
    Ok((!rows.is_empty()).then(|| HandCredit { mains: rows.into_iter().map(|(m, _)| m).collect(), change }))
}

/// What the files credit a record whose credit is the hand's, kept by the record pass for its Reset: (artist, phrase, spelled, key,
/// by an id) in order. Only where it differs.
pub fn keep_files_credit(tx: &Connection, record: i64, rows: &[(i64, Option<String>, String, String, bool)]) -> Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let held: Vec<(i64, Option<String>, String, String, bool)> = {
        let mut st = tx.prepare_cached("SELECT artist, phrase, COALESCE(spelled, ''), COALESCE(spelled_key, ''), by_id FROM record_credit_files WHERE record = ?1 ORDER BY position")?;
        st.query_map([record], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, i64>(4)? != 0)))?.collect::<rusqlite::Result<_>>()?
    };
    if held == rows {
        return Ok(());
    }
    tx.prepare_cached("DELETE FROM record_credit_files WHERE record = ?1")?.execute([record])?;
    for (position, (artist, phrase, spelled, key, by_id)) in rows.iter().enumerate() {
        tx.prepare_cached("INSERT INTO record_credit_files (record, position, artist, phrase, spelled, spelled_key, by_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?
            .execute(params![record, position as i64, artist, phrase, spelled, key, i64::from(*by_id)])?;
    }
    Ok(())
}

/// The record's mains written as the hand's, in the caller's transaction: what its files credit kept aside first where the hand did
/// not hold it yet; its extras taken away (`mains_changed`), the next pass writing them again after the hand's mains.
pub fn write_hand_in(tx: &Connection, record: i64, mains: &[HandMain], change: Option<i64>, at: i64) -> Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    if hand_in(tx, record)?.is_none() {
        tx.prepare_cached("DELETE FROM record_credit_files WHERE record = ?1")?.execute([record])?;
        tx.prepare_cached(
            "INSERT INTO record_credit_files (record, position, artist, phrase, spelled, spelled_key, by_id)
             SELECT record, position, artist, phrase, spelled, spelled_key, COALESCE(by_id, 0) FROM record_artists WHERE record = ?1 AND how = 'files'",
        )?
        .execute([record])?;
    }
    let was: Vec<i64> = tx.prepare_cached("SELECT artist FROM record_artists WHERE record = ?1")?.query_map([record], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    tx.prepare_cached("DELETE FROM record_credit_hand WHERE record = ?1")?.execute([record])?;
    tx.prepare_cached("DELETE FROM record_artists WHERE record = ?1")?.execute([record])?;
    let mut placed: Vec<ArtistId> = Vec::new();
    for m in mains {
        if placed.contains(&m.artist) {
            continue;
        }
        let position = placed.len() as i64;
        tx.prepare_cached("INSERT INTO record_credit_hand (record, position, artist, phrase, replaces, change, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?
            .execute(params![record, position, m.artist.number(), m.phrase, m.replaces, change, at])?;
        tx.prepare_cached("INSERT INTO record_artists (record, artist, position, how, phrase) VALUES (?1, ?2, ?3, 'hand', ?4)")?.execute(params![
            record, m.artist.number(), position, m.phrase
        ])?;
        tx.prepare_cached("DELETE FROM artists_bare WHERE artist = ?1")?.execute([m.artist.number()])?;
        placed.push(m.artist);
    }
    went(tx, &was, at)?;
    mains_changed(tx, record)?;
    Ok(())
}

/// The artists among `was` no record credits now: their day's grace counts from `at` (Z10).
fn went(tx: &Connection, was: &[i64], at: i64) -> Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    for artist in was {
        tx.prepare_cached("INSERT OR REPLACE INTO artists_bare (artist, since) SELECT ?1, ?2 WHERE NOT EXISTS (SELECT 1 FROM record_artists WHERE artist = ?1)")?
            .execute(params![artist, at])?;
    }
    Ok(())
}

/// The record's hand credit let go in the caller's transaction: its mains what its files credit (as the pass kept them), its extras
/// taken away. Whether it held one.
pub fn reset_in(tx: &Connection, record: i64, at: i64) -> Result<bool> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    if hand_in(tx, record)?.is_none() {
        return Ok(false);
    }
    let was: Vec<i64> = tx.prepare_cached("SELECT artist FROM record_artists WHERE record = ?1")?.query_map([record], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    tx.prepare_cached("DELETE FROM record_credit_hand WHERE record = ?1")?.execute([record])?;
    tx.prepare_cached("DELETE FROM record_artists WHERE record = ?1")?.execute([record])?;
    tx.prepare_cached(
        "INSERT OR IGNORE INTO record_artists (record, artist, position, how, phrase, spelled, spelled_key, by_id)
         SELECT record, artist, position, 'files', phrase, spelled, spelled_key, by_id FROM record_credit_files WHERE record = ?1",
    )?
    .execute([record])?;
    tx.prepare_cached("DELETE FROM record_credit_files WHERE record = ?1")?.execute([record])?;
    // An artist the hand's credit was the last of (Z10): their day's grace counts from now.
    went(tx, &was, at)?;
    mains_changed(tx, record)?;
    Ok(true)
}

/// A record's main artists as stored now, in order (MATCH.11, MATCH.12's plan).
pub fn record_mains(db: &Connection, record: i64) -> Result<Vec<MainNow>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let mut st = db.prepare_cached("SELECT artist, phrase, how, spelled_key, COALESCE(by_id, 0) FROM record_artists WHERE record = ?1 ORDER BY position")?;
    let rows = st.query_map([record], |r| Ok(MainNow { artist: ArtistId::from_raw(r.get(0)?), phrase: r.get(1)?, how: r.get(2)?, spelled_key: r.get(3)?, by_id: r.get::<_, i64>(4)? != 0 }))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The records offered to follow a hand's split or change of `artist` on `record` (MATCH.11's "offer the rest", MATCH.12's offer):
/// every other live record whose files credit `artist` by the same spelling with no id, as stored. Never one credited by an id, by
/// the hand, or by a list; never a search.
pub fn offer_of(db: &Connection, artist: ArtistId, record: i64) -> Result<Vec<i64>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let key: Option<String> = db
        .prepare_cached(
            "SELECT COALESCE(ra.spelled_key, a.key) FROM record_artists ra JOIN artists a ON a.id = ra.artist WHERE ra.record = ?1 AND ra.artist = ?2
             UNION ALL SELECT h.replaces FROM record_credit_hand h WHERE h.record = ?1 AND h.artist = ?2 LIMIT 1",
        )?
        .query_row(params![record, artist.number()], |r| r.get(0))
        .optional()?;
    let Some(key) = key else { return Ok(Vec::new()) };
    let mut st = db.prepare_cached(
        "SELECT ra.record FROM record_artists ra JOIN records r ON r.id = ra.record JOIN artists a ON a.id = ra.artist
         WHERE ra.artist = ?1 AND ra.record <> ?2 AND ra.how = 'files' AND COALESCE(ra.by_id, 0) = 0 AND COALESCE(ra.spelled_key, a.key) = ?3
           AND r.merged_into IS NULL
         ORDER BY ra.record",
    )?;
    Ok(st.query_map(params![artist.number(), record, key], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}

/// The live artists of a name's key (identity's), in id order: a hand's part resolves only where exactly one is (MATCH.11, X8).
pub fn artists_of_name(db: &Connection, name: &str) -> Result<Vec<i64>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let mut st = db.prepare_cached("SELECT id FROM artists WHERE key = ?1 AND merged_into IS NULL ORDER BY id")?;
    Ok(st.query_map([cratarr_domain::identity::artist_key(name)], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}

/// Whether an artist a hand's Change made holds nothing else here (MATCH.11 (d)): no record, no reference, no relation, no kept
/// credit. In the caller's transaction.
pub fn made_artist_bare(tx: &Connection, artist: ArtistId) -> Result<bool> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    Ok(tx
        .prepare_cached(
            "SELECT 1 FROM artists a WHERE a.id = ?1 AND a.merged_into IS NULL
               AND NOT EXISTS (SELECT 1 FROM record_artists ra WHERE ra.artist = a.id)
               AND NOT EXISTS (SELECT 1 FROM \"references\" f WHERE f.subject = 'ar-' || a.id)
               AND NOT EXISTS (SELECT 1 FROM artist_relations x WHERE x.ref = 'ar-' || a.id OR x.artist = a.id)
               AND NOT EXISTS (SELECT 1 FROM record_credit_files k WHERE k.artist = a.id)
               AND NOT EXISTS (SELECT 1 FROM record_credit_hand h WHERE h.artist = a.id)",
        )?
        .exists([artist.number()])?)
}

/// What a hand credit's Change `change` moved, kept for its Undo (`data`, the command's own JSON), in the caller's transaction.
pub fn keep_hand_change(tx: &Connection, change: i64, data: &str) -> Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    tx.execute("INSERT OR REPLACE INTO credit_hands (change, data) VALUES (?1, ?2)", params![change, data])?;
    Ok(())
}

/// What a hand credit's Change moved, while its Undo may come.
pub fn hand_change_kept(db: &Connection, change: i64) -> Result<Option<String>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    Ok(db.query_row("SELECT data FROM credit_hands WHERE change = ?1", [change], |r| r.get(0)).optional()?)
}

/// A hand credit's Change undone, in the caller's transaction: what it moved let go.
pub fn forget_hand_change(tx: &Connection, change: i64) -> Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    tx.execute("DELETE FROM credit_hands WHERE change = ?1", [change])?;
    Ok(())
}

/// A pick's context (MATCH.11's namesakes, PAGE9-REPORT's "What waits"): the live records crediting `artist`, each its number and
/// title (by title), and the ids it holds, each its source and value, so a namesake is picked by what it is, never its name alone.
/// From what is stored.
pub fn pick_context(db: &Connection, artist: ArtistId) -> Result<(Vec<(i64, String)>, Vec<(String, String)>)> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let mut st = db.prepare_cached(
        "SELECT DISTINCT r.id, r.title FROM record_artists ra JOIN records r ON r.id = ra.record WHERE ra.artist = ?1 AND r.merged_into IS NULL ORDER BY r.title, r.id",
    )?;
    let records = st.query_map([artist.number()], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut st = db.prepare_cached("SELECT source, value FROM \"references\" WHERE subject = ?1 ORDER BY source, value")?;
    let ids = st.query_map([cratarr_library::ids::artist(artist.number())], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    Ok((records, ids))
}

/// The picker's suggestions for changing a record's artist `artist` (MATCH.12, the owner 15:25), from what is stored, asking no
/// source, in order: (1) the artists related to it (DC3b's relations: none until then); (2) the artists whose name, or a spelling
/// they hold (an alias), holds its name or is held by it, or shares a word with it; (3) the rest whose name or alias holds `q`.
/// Each artist once, by its own id and its one name, with why ("related", "alike", "search"), never `artist` itself; an alias is
/// never a suggestion of its own. At most `most`.
pub fn picker_of(db: &Connection, artist: ArtistId, q: &str, most: usize) -> Result<Vec<(i64, String, &'static str)>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let Some(name): Option<String> = db.prepare_cached("SELECT name FROM artists WHERE id = ?1").and_then(|mut st| st.query_row([artist.number()], |r| r.get(0)).optional())? else {
        return Ok(Vec::new());
    };
    // Each live artist with its one name and the spellings it holds as aliases.
    let mut every: Vec<(i64, String, Vec<String>)> = Vec::new();
    {
        let mut st = db.prepare_cached("SELECT id, name FROM artists WHERE merged_into IS NULL AND id <> ?1 ORDER BY id")?;
        for row in st.query_map([artist.number()], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let (id, n) = row?;
            every.push((id, n, Vec::new()));
        }
        let mut st = db.prepare_cached("SELECT artist, name FROM artist_relations WHERE kind = 'alias' ORDER BY artist, name")?;
        for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let (id, alias) = row?;
            if let Some(e) = every.iter_mut().find(|(a, ..)| *a == id) {
                e.2.push(alias);
            }
        }
    }
    let fold = |s: &str| cratarr_domain::identity::artist_key(s);
    let words = |s: &str| -> BTreeSet<String> { fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 2).map(str::to_string).collect() };
    let (own, own_words) = (fold(&name), words(&name));
    let alike = |n: &str| {
        let k = fold(n);
        !k.is_empty() && (k.contains(&own) || own.contains(&k) || !words(n).is_disjoint(&own_words))
    };
    let mut out: Vec<(i64, String, &'static str)> = Vec::new();
    // (1) DC3b's relations come first; none are kept before it lands.
    for (id, n, aliases) in &every {
        if alike(n) || aliases.iter().any(|a| alike(a)) {
            out.push((*id, n.clone(), "alike"));
        }
    }
    let q = fold(q.trim());
    if !q.is_empty() {
        for (id, n, aliases) in &every {
            if !out.iter().any(|(a, ..)| a == id) && (fold(n).contains(&q) || aliases.iter().any(|a| fold(a).contains(&q))) {
                out.push((*id, n.clone(), "search"));
            }
        }
    }
    out.truncate(most);
    Ok(out)
}
