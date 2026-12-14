//! A library folder's rows as a person's Change folder and a walk write them (SCENARIOS-S3 SE2): each a function on the caller's
//! transaction, made as the catalogue, with the meta keys they keep.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use anyhow::Result;
use cratarr_core::db::owned::acting;
use cratarr_domain::ids::{FolderId, FolderKey};
use rusqlite::{Connection, OptionalExtension, params};

use crate::{Mark, now, walk};

/// A folder's earlier paths, each with the moment it stopped being the folder's (epoch seconds), oldest first: `meta`
/// `folder_was:<its id for life>` (CU17: an Undo of a run written before a Change folder finds its files, LI5).
pub const FOLDER_WAS: &str = "folder_was:";

/// A walk the guard holds (CU17, LS6), by the folder's id for life (R16): `meta` `held:<id>`, a [`cratarr_domain::issues::Hold`] as
/// JSON, until a walk of that folder goes through.
pub const HELD: &str = "held:";

/// A folder whose next walk is guarded whatever its library (R19a, RECHECK-LB M-d: a wrong folder is a person's mistake, not a
/// fetcher's change): `meta` `guard:<its id for life>`, set by a person's Change folder (`move_folders`), cleared by a walk that
/// goes through.
pub const GUARD: &str = "guard:";
/// A held folder's next walk let through once (SCENARIOS-LS LS03): `through:<id>`, cleared with the hold as that walk is recorded.
pub const THROUGH: &str = "through:";

/// The meta key of the highest folder id ever given (`set_folders`).
pub const FOLDER_TOP: &str = "folder_top";

/// Whether a walk that misses `missing` of its folder's `present` files at once is held: more than a tenth, and at least 10.
pub fn held_back(missing: u64, present: u64) -> bool {
    missing >= 10 && missing * 10 > present
}

/// The folders moved to their new paths, as one set (`Catalogue::move_folders` says how): `Break` where none moves; else the
/// folders in use as they are now.
pub fn moved(tx: &Connection, moves: &[(FolderId, String)]) -> Result<std::ops::ControlFlow<(), BTreeMap<FolderId, PathBuf>>> {
    let _catalogue = acting::<Mark>();
    let mut rows: Vec<(i64, String, Option<i64>)> =
        tx.prepare("SELECT id, path, home FROM folders")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    // In use first: a folder's own row before a parked one naming the same id.
    rows.sort_by_key(|(id, _, _)| *id < 0);
    let home = |(id, _, home): &(i64, String, Option<i64>)| home.or((*id >= 0).then_some(*id));
    let trim = |p: &str| p.trim_end_matches('/').to_string();
    // (row, its id for life, from, to)
    let moving: Vec<(i64, i64, String, String)> = moves
        .iter()
        .filter_map(|(h, to)| {
            let row = rows.iter().find(|r| home(r) == Some(h.number()))?;
            (trim(&row.1) != trim(to)).then(|| (row.0, h.number(), row.1.clone(), trim(to)))
        })
        .collect();
    if moving.is_empty() {
        return Ok(std::ops::ControlFlow::Break(()));
    }
    for (_, _, _, to) in &moving {
        if rows.iter().any(|r| r.0 >= 0 && trim(&r.1) == *to && !moving.iter().any(|m| m.0 == r.0)) {
            anyhow::bail!("{to} is another library's folder");
        }
    }
    let now_s = now();
    for (id, h, from, to) in &moving {
        tx.execute("UPDATE folders SET path = ?2 WHERE id = ?1", params![id, to])?;
        let key = format!("{FOLDER_WAS}{h}");
        let mut was: Vec<(String, i64)> =
            tx.query_row("SELECT value FROM meta WHERE key = ?1", [&key], |r| r.get::<_, String>(0)).optional()?.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
        was.push((trim(from), now_s));
        tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![key, serde_json::to_string(&was)?])?;
        // Its first walk there guarded, Incoming's too (R19a): a folder of other files holds, never loses.
        tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, '1')", [format!("{GUARD}{h}")])?;
        tracing::info!("catalogue: folder {h} moved from {from} to {to}, with its rows");
    }
    let rows: Vec<(i64, PathBuf)> = tx
        .prepare("SELECT id, path FROM folders WHERE id >= 0")?
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, PathBuf::from(r.get::<_, String>(1)?))))?
        .collect::<rusqlite::Result<_>>()?;
    let in_use = rows.into_iter().filter_map(|(row, path)| Some((FolderKey::of_row(row).folder()?, path))).collect();
    Ok(std::ops::ControlFlow::Continue(in_use))
}

/// A folder's walk recorded, or held (`Catalogue::record_walk` says how; `guarded`: a folder whose kind holds rather than loses):
/// what it missed, if held; how many files it had; whether it was held before.
pub fn walk_recorded(tx: &Connection, folder: FolderId, found: &[walk::Found], unread: &[String], guarded: bool) -> Result<(Option<u64>, u64, bool)> {
    // A folder walked is in use: its rows lie under its id, and its hold, guard and let-through are by that id (SCENARIOS-S3 I4).
    let folder = FolderKey::in_use(folder).number();
    let _catalogue = acting::<Mark>();
    // rel -> (size, mtime, gone); trashed rows are not walked (the trash is a hidden folder) and stay as they are.
    let known: HashMap<String, (i64, i64, bool)> = {
        let mut st = tx.prepare("SELECT rel, size, mtime, gone_at IS NOT NULL FROM files WHERE folder = ?1 AND trashed IS NULL")?;
        st.query_map([folder], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?.collect::<rusqlite::Result<_>>()?
    };
    let present: std::collections::HashSet<&str> = found.iter().map(|f| f.rel.as_str()).collect();
    // A file under what the walk could not read is unread (`domain::walk::seen`): kept as it is, never gone nor counted missing.
    let missing_now = |rel: &str| !present.contains(rel) && cratarr_domain::walk::seen(rel, false, unread) == cratarr_domain::walk::Seen::Missing;
    let had = known.values().filter(|k| !k.2).count() as u64;
    let missing = known.iter().filter(|(r, k)| !k.2 && missing_now(r)).count() as u64;
    let (held_key, guard_key, through_key) = (format!("{HELD}{folder}"), format!("{GUARD}{folder}"), format!("{THROUGH}{folder}"));
    let marked = tx.prepare_cached("SELECT 1 FROM meta WHERE key = ?1")?.exists([&guard_key])?;
    // A person said what it misses is gone (LS03): this walk goes through, whatever it misses.
    let through = tx.prepare_cached("SELECT 1 FROM meta WHERE key = ?1")?.exists([&through_key])?;
    let kept: Option<cratarr_domain::issues::Hold> =
        tx.query_row("SELECT value FROM meta WHERE key = ?1", [&held_key], |r| r.get::<_, String>(0)).optional()?.and_then(|v| serde_json::from_str(&v).ok());
    if !through && ((found.is_empty() && had > 0) || ((guarded || marked) && held_back(missing, had))) {
        let hold = cratarr_domain::issues::Hold { missing, since: kept.map_or_else(now, |h| h.since) };
        tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![held_key, serde_json::to_string(&hold)?])?;
        return Ok((Some(missing), had, kept.is_some()));
    }
    let now = now();
    {
        let mut upsert = tx.prepare(
            "INSERT INTO files (folder, rel, size, mtime, state, came) VALUES (?1, ?2, ?3, ?4, 0, ?5)
             ON CONFLICT (folder, rel) DO UPDATE SET size = ?3, mtime = ?4, state = 0, error = NULL, gone_at = NULL, shared = 0",
        )?;
        let mut back = tx.prepare("UPDATE files SET gone_at = NULL WHERE folder = ?1 AND rel = ?2")?;
        for f in found {
            match known.get(&f.rel) {
                Some(&(size, mtime, gone)) if (size, mtime) == (f.size as i64, f.mtime) => {
                    if gone {
                        back.execute(params![folder, f.rel])?;
                    }
                }
                _ => {
                    upsert.execute(params![folder, f.rel, f.size as i64, f.mtime, now])?;
                }
            }
        }
    }
    // Missing now: gone, not deleted. It keeps its track id and tags until it is recognised elsewhere (a move made
    // outside Cratarr) or `GONE_KEEP_SECS` pass. Its server links go at once: they point at a file that is not there.
    for rel in known.iter().filter(|(r, k)| !k.2 && missing_now(r)).map(|(r, _)| r) {
        tx.execute("UPDATE files SET gone_at = ?3 WHERE folder = ?1 AND rel = ?2", params![folder, rel, now])?;
        tx.execute("DELETE FROM source_ids WHERE folder = ?1 AND rel = ?2", params![folder, rel])?;
    }
    tx.execute("DELETE FROM meta WHERE key IN (?1, ?2, ?3)", params![held_key, guard_key, through_key])?;
    Ok((None, had, kept.is_some()))
}

/// Each of `paths` an id for life (`Catalogue::give_ids` says how), in one transaction.
pub fn ids_given(tx: &Connection, paths: &[String]) -> Result<()> {
    let _catalogue = acting::<Mark>();
    let rows: Vec<(i64, String, Option<i64>)> =
        tx.prepare("SELECT id, path, home FROM folders")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    let given: Option<i64> = tx.query_row("SELECT value FROM meta WHERE key = ?1", [FOLDER_TOP], |r| r.get::<_, String>(0)).optional()?.and_then(|v| v.parse().ok());
    let mut top = rows.iter().flat_map(|(id, _, home)| [Some(*id), *home]).flatten().chain(given).max().unwrap_or(-1);
    let mut lowest = rows.iter().map(|(id, _, _)| *id).min().unwrap_or(0).min(0);
    let mut raised = false;
    for path in paths {
        let path = path.trim_end_matches('/');
        match rows.iter().find(|(_, p, _)| p.trim_end_matches('/') == path) {
            Some((_, _, Some(_))) => {}
            Some((id, _, None)) if *id >= 0 => {
                tx.execute("UPDATE folders SET home = id WHERE id = ?1", [id])?;
            }
            // Parked before ids for life: its id for life now.
            Some((id, _, None)) => {
                top += 1;
                raised = true;
                tx.execute("UPDATE folders SET home = ?2 WHERE id = ?1", params![id, top])?;
            }
            None => {
                top += 1;
                lowest -= 1;
                raised = true;
                tx.execute("INSERT INTO folders (id, path, home) VALUES (?1, ?2, ?3)", params![lowest, path, top])?;
            }
        }
    }
    if raised {
        tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![FOLDER_TOP, top.to_string()])?;
    }
    Ok(())
}
