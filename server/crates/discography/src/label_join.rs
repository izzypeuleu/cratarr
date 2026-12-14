//! A hand join of two labels (SCENARIOS-DC3 MATCH.8 (e), LBL.8 (c)), with what its Undo needs to put everything back; where a label
//! stands for a put out and a join (`label::Stands`); and the ties every pick reads a label's Out by (LBL.7: a record's labels by id),
//! and a label word's labels by its bare key (UPG.10). The records' tables (SE2): every statement on them is here, the catalogue's
//! methods call into it.

use std::collections::{BTreeMap, HashMap};

use anyhow::Result;
use cratarr_domain::label::Stands;
use cratarr_library::ids;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// What a label join moved (MATCH.8 (e)): the records it tied to the label joined (record, catno, how) that went to the remaining one,
/// those it held already with that catalogue number (dropped from the joined one), the references and the list rows it held.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LabelJoined {
    pub from: i64,
    pub into: i64,
    pub moved: Vec<(i64, String, String)>,
    pub dropped: Vec<(i64, String, String)>,
    pub references: Vec<(String, String, String)>,
    pub rows: Vec<(String, String, String)>,
}

impl LabelJoined {
    /// Every record the join or its Undo touched: owed to the change log, the library built.
    pub fn records(&self) -> Vec<i64> {
        let mut out: Vec<i64> = self.moved.iter().chain(&self.dropped).map(|(r, ..)| *r).collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// Where a label stands (LBL.7, MATCH.8 (e)): known, joined into another (the live one it answers as), or none here.
pub fn stands(db: &Connection, label: i64) -> Result<Stands> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let row: Option<Option<i64>> = db.prepare_cached("SELECT merged_into FROM labels WHERE id = ?1")?.query_row([label], |r| r.get(0)).optional()?;
    Ok(match row {
        None => Stands::Gone,
        Some(None) => Stands::Known,
        Some(Some(into)) => {
            // A chain of joins: the live label it answers as.
            let mut at = into;
            for _ in 0..64 {
                match db.prepare_cached("SELECT merged_into FROM labels WHERE id = ?1")?.query_row([at], |r| r.get::<_, Option<i64>>(0)).optional()? {
                    Some(Some(next)) => at = next,
                    Some(None) => break,
                    None => return Ok(Stands::Gone),
                }
            }
            Stands::Merged { into: at }
        }
    })
}

/// Where each joined label went (MATCH.8 (e), LVA.3): each merged id to the live label it answers as.
pub fn merged(db: &Connection) -> Result<HashMap<i64, i64>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let merged: Vec<i64> = db.prepare("SELECT id FROM labels WHERE merged_into IS NOT NULL")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut out = HashMap::new();
    for label in merged {
        if let Stands::Merged { into } = stands(db, label)? {
            out.insert(label, into);
        }
    }
    Ok(out)
}

/// Every record's labels by id (LBL.7): what the crates' facts and the device's index say each record is tied to.
pub fn by_record(db: &Connection) -> Result<HashMap<i64, Vec<i64>>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let mut st = db.prepare("SELECT DISTINCT t.record, t.label FROM record_labels t JOIN labels l ON l.id = t.label WHERE l.merged_into IS NULL ORDER BY t.record, t.label")?;
    let mut out: HashMap<i64, Vec<i64>> = HashMap::new();
    for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        let (record, label) = row?;
        out.entry(record).or_default().push(label);
    }
    Ok(out)
}

/// The records tied to any of these labels, by any of their labels (LBL.7: what an Out of them leaves out where a pick reads a
/// record, not a file's facts).
pub fn records_of(db: &Connection, labels: &[i64]) -> Result<Vec<i64>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    if labels.is_empty() {
        return Ok(Vec::new());
    }
    let list = labels.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    let mut st = db.prepare(&format!("SELECT DISTINCT record FROM record_labels WHERE label IN ({list}) ORDER BY record"))?;
    let rows = st.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The live labels of a name's bare key (UPG.10: what a label word resolves to), in their ids' order.
pub fn of_key(db: &Connection, name: &str) -> Result<Vec<i64>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let key = cratarr_domain::identity::bare_key(name.trim());
    if key.is_empty() {
        return Ok(Vec::new());
    }
    let mut st = db.prepare_cached("SELECT id FROM labels WHERE key = ?1 AND merged_into IS NULL ORDER BY id")?;
    let rows = st.query_map([key], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Every live label by its bare key (UPG.10: what the step resolves each label word by), each key's in their ids' order.
pub fn by_key(db: &Connection) -> Result<BTreeMap<String, Vec<i64>>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let mut st = db.prepare("SELECT key, id FROM labels WHERE merged_into IS NULL ORDER BY key, id")?;
    let mut out: BTreeMap<String, Vec<i64>> = BTreeMap::new();
    for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (key, id) = row?;
        out.entry(key).or_default().push(id);
    }
    Ok(out)
}

/// `from` joined into `into` by hand (MATCH.8 (e)), in the caller's transaction: every record tied to `from` is tied to `into` (one
/// tied to both with the same catalogue number keeps `into`'s), every reference and kept list row it holds is `into`'s, and `from`
/// answers as joined into `into`; its number stays its own (never given again). None, nothing done: either is not a live label, or
/// they are one. What it moved, for its Undo.
pub fn join(tx: &Connection, from: i64, into: i64) -> Result<Option<LabelJoined>> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let live = |l: i64| -> Result<bool> { Ok(tx.prepare_cached("SELECT 1 FROM labels WHERE id = ?1 AND merged_into IS NULL")?.exists([l])?) };
    if from == into || !live(from)? || !live(into)? {
        return Ok(None);
    }
    let mut joined = LabelJoined { from, into, ..LabelJoined::default() };
    let ties: Vec<(i64, String, String)> =
        tx.prepare("SELECT record, catno, how FROM record_labels WHERE label = ?1 ORDER BY record, catno")?.query_map([from], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    for (record, catno, how) in ties {
        let both = tx.prepare_cached("SELECT 1 FROM record_labels WHERE record = ?1 AND label = ?2 AND catno = ?3")?.exists(params![record, into, catno])?;
        if both {
            tx.prepare_cached("DELETE FROM record_labels WHERE record = ?1 AND label = ?2 AND catno = ?3")?.execute(params![record, from, catno])?;
            joined.dropped.push((record, catno, how));
        } else {
            tx.prepare_cached("UPDATE record_labels SET label = ?3 WHERE record = ?1 AND label = ?2 AND catno = ?4")?.execute(params![record, from, into, catno])?;
            joined.moved.push((record, catno, how));
        }
    }
    joined.references = tx
        .prepare("SELECT source, kind, value FROM \"references\" WHERE subject = ?1 ORDER BY source, kind, value")?
        .query_map([ids::label(from)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    tx.execute("UPDATE OR IGNORE \"references\" SET subject = ?2 WHERE subject = ?1", params![ids::label(from), ids::label(into)])?;
    // Its kept rows the remaining one's (a row both hold stays the joined one's, unseen, for the Undo).
    let rows: Vec<(String, String, String)> = tx
        .prepare("SELECT source, ref_kind, ref_value FROM label_rows WHERE label = ?1 ORDER BY source, ref_kind, ref_value")?
        .query_map([from], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (source, kind, value) in rows {
        if tx.prepare_cached("UPDATE OR IGNORE label_rows SET label = ?2 WHERE label = ?1 AND source = ?3 AND ref_kind = ?4 AND ref_value = ?5")?.execute(params![from, into, source, kind, value])? > 0 {
            joined.rows.push((source, kind, value));
        }
    }
    tx.execute("UPDATE labels SET merged_into = ?2 WHERE id = ?1", params![from, into])?;
    Ok(Some(joined))
}

/// A label join's Undo (MATCH.8 (e)), in the caller's transaction: `from` known again with what the join moved back where it was.
/// False, nothing done: `from` is no longer joined into `into` (a change on top, CP5).
pub fn unjoin(tx: &Connection, joined: &LabelJoined) -> Result<bool> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let (from, into) = (joined.from, joined.into);
    let now: Option<Option<i64>> = tx.prepare_cached("SELECT merged_into FROM labels WHERE id = ?1")?.query_row([from], |r| r.get(0)).optional()?;
    if now != Some(Some(into)) {
        return Ok(false);
    }
    tx.execute("UPDATE labels SET merged_into = NULL WHERE id = ?1", [from])?;
    for (record, catno, _) in &joined.moved {
        tx.prepare_cached("UPDATE OR IGNORE record_labels SET label = ?3 WHERE record = ?1 AND label = ?2 AND catno = ?4")?.execute(params![record, into, from, catno])?;
    }
    for (record, catno, how) in &joined.dropped {
        tx.prepare_cached("INSERT OR IGNORE INTO record_labels (record, label, catno, how) VALUES (?1, ?2, ?3, ?4)")?.execute(params![record, from, catno, how])?;
    }
    for (source, kind, value) in &joined.references {
        tx.prepare_cached("UPDATE OR IGNORE \"references\" SET subject = ?1 WHERE subject = ?2 AND source = ?3 AND kind = ?4 AND value = ?5")?
            .execute(params![ids::label(from), ids::label(into), source, kind, value])?;
    }
    for (source, kind, value) in &joined.rows {
        tx.prepare_cached("UPDATE OR IGNORE label_rows SET label = ?1 WHERE label = ?2 AND source = ?3 AND ref_kind = ?4 AND ref_value = ?5")?.execute(params![from, into, source, kind, value])?;
    }
    Ok(true)
}

/// What a label join's Change `change` moved, kept for its Undo (`data`, the command's own JSON), in the caller's transaction.
pub fn keep(tx: &Connection, change: i64, data: &str) -> Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    tx.execute("INSERT OR REPLACE INTO label_joins (change, data) VALUES (?1, ?2)", params![change, data])?;
    Ok(())
}

/// What a label join's Change moved, where it is still kept.
pub fn kept(db: &Connection, change: i64) -> Result<Option<String>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    Ok(db.query_row("SELECT data FROM label_joins WHERE change = ?1", [change], |r| r.get(0)).optional()?)
}

/// A label join undone, in the caller's transaction: what it moved let go.
pub fn forget(tx: &Connection, change: i64) -> Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    tx.execute("DELETE FROM label_joins WHERE change = ?1", [change])?;
    Ok(())
}
