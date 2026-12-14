//! The placings Cratarr says before their files appear (SCENARIOS-COU COU.18): each a function on the caller's transaction, made
//! as the catalogue.

use anyhow::Result;
use cratarr_core::db::owned::acting;
use cratarr_domain::ids::{FolderId, FolderKey};
use rusqlite::{Connection, params};

use crate::{Mark, now};

/// A copy Cratarr places: its placing folder `dir` in catalogue folder `folder`, and the record it was fetched for (a later
/// placing of the same folder says it again).
pub fn copy_placed(tx: &Connection, folder: FolderId, dir: &str, record: i64) -> Result<()> {
    // A folder in use: its rows lie under its id (SCENARIOS-S3 I4).
    let folder = FolderKey::in_use(folder).number();
    let _catalogue = acting::<Mark>();
    tx.execute(
        "INSERT INTO placements (folder, path, record, at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (folder, path) DO UPDATE SET record = excluded.record, track = NULL, disc = NULL, number = NULL, at = excluded.at",
        params![folder, dir, record, now()],
    )?;
    Ok(())
}

/// A file Cratarr places into a record's copy: its path, its record, the track it was fetched for (its handover, where the record
/// has one), and its place on that record's list; the placement and its handover together.
pub fn file_placed(tx: &Connection, folder: FolderId, rel: &str, record: i64, track: Option<i64>, place: (u32, u32)) -> Result<()> {
    // A folder in use: its rows lie under its id (SCENARIOS-S3 I4).
    let folder = FolderKey::in_use(folder).number();
    let _catalogue = acting::<Mark>();
    tx.execute(
        "INSERT OR REPLACE INTO placements (folder, path, record, track, disc, number, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![folder, rel, record, track, place.0, place.1, now()],
    )?;
    if let Some(track) = track {
        tx.execute("INSERT OR REPLACE INTO handovers (folder, rel, track, at, replaces) VALUES (?1, ?2, ?3, ?4, NULL)", params![folder, rel, track, now()])?;
    }
    Ok(())
}

/// A placed file Cratarr itself rewrote (a Health repair, COU.3 (c), T-COU-17): as placed it stays, its new size and time noted,
/// where it was as placed (`before`).
pub fn rewritten(tx: &Connection, folder: FolderId, rel: &str, before: (i64, i64), after: (u64, i64)) -> Result<()> {
    // A folder in use: its rows lie under its id (SCENARIOS-S3 I4).
    let folder = FolderKey::in_use(folder).number();
    let _catalogue = acting::<Mark>();
    tx.execute(
        "UPDATE placements SET size = ?3, mtime = ?4 WHERE folder = ?1 AND path = ?2 AND number IS NOT NULL
           AND (size IS NULL OR size = ?5) AND (mtime IS NULL OR mtime = ?6)",
        params![folder, rel, after.0 as i64, after.1, before.0, before.1],
    )?;
    Ok(())
}
