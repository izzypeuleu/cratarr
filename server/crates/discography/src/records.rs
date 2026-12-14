//! The records' own rows as the records (SE2): where a record ends after its merges; its mains changed.

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension};

/// A chain of merges longer than this is a loop: the record it began at answers none.
const MERGES: usize = 32;

/// The record `id` is now, its merges followed. None: no such id, or merges that go round.
pub fn merged_end(db: &Connection, mut id: i64) -> Result<Option<i64>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    for _ in 0..MERGES {
        let into: Option<Option<i64>> = db.prepare_cached("SELECT merged_into FROM records WHERE id = ?1")?.query_row([id], |r| r.get(0)).optional()?;
        match into {
            None => return Ok(None),
            Some(Some(next)) if next != id => id = next,
            Some(_) => return Ok(Some(id)),
        }
    }
    Ok(None)
}

/// The rule every writer of a record's mains but the pass keeps: a write that inserts, deletes, re-keys or reorders a record's main
/// artists takes its extras away in the same transaction, as they are the pass's output and would print after the wrong artist; the
/// next pass writes them again. A missing featuring until then is safe, a misplaced one isn't.
pub fn mains_changed(tx: &Connection, record: i64) -> Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    tx.prepare_cached("DELETE FROM record_credit_extra WHERE record = ?1")?.execute([record])?;
    Ok(())
}
