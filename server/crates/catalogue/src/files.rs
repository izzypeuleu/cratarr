//! The catalogue's file rows as a pass writes them (SCENARIOS-S3 SE2): each statement a function on the caller's transaction,
//! made as the catalogue.

use std::collections::HashMap;

use anyhow::Result;
use cratarr_core::db::owned::acting;
use cratarr_domain::ids::{FolderId, FolderKey};
use rusqlite::{Connection, OptionalExtension, params};

use crate::{Mark, now, tags, walk};

/// File states.
pub const PENDING: i64 = 0;
pub const READ: i64 = 1;
pub const FAILED: i64 = 2;

/// A file read for its tags, and what came of it.
pub type TagsRead = (i64, String, Result<(tags::FileTags, Option<(tags::Issue, String)>)>);

/// The folder's cover files as the walk found them, written only where they differ from what was kept: `Break` where they were
/// as kept, and nothing was written.
pub fn covers_found(tx: &Connection, folder: FolderId, found: &[walk::Found]) -> Result<std::ops::ControlFlow<()>> {
    // A folder in use: its rows lie under its id (SCENARIOS-S3 I4).
    let folder = FolderKey::in_use(folder).number();
    let _catalogue = acting::<Mark>();
    let kept: HashMap<String, (i64, i64)> = {
        let mut st = tx.prepare_cached("SELECT rel, size, mtime FROM cover_files WHERE folder = ?1")?;
        st.query_map([folder], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?))))?.collect::<rusqlite::Result<_>>()?
    };
    let now: HashMap<&str, (i64, i64)> = found.iter().map(|f| (f.rel.as_str(), (f.size as i64, f.mtime))).collect();
    if now.len() == kept.len() && now.iter().all(|(rel, v)| kept.get(*rel) == Some(v)) {
        return Ok(std::ops::ControlFlow::Break(()));
    }
    for rel in kept.keys().filter(|rel| !now.contains_key(rel.as_str())) {
        tx.execute("DELETE FROM cover_files WHERE folder = ?1 AND rel = ?2", params![folder, rel])?;
    }
    for (rel, (size, mtime)) in now.iter().filter(|(rel, v)| kept.get(**rel) != Some(*v)) {
        tx.execute("INSERT OR REPLACE INTO cover_files (folder, rel, size, mtime) VALUES (?1, ?2, ?3, ?4)", params![folder, rel, size, mtime])?;
    }
    Ok(std::ops::ControlFlow::Continue(()))
}

/// These files' tags as read, kept: how many read otherwise than kept. A file whose named tags read as they are kept keeps its
/// rows (T-CRED-26: it owes no change-log row), and is due no re-read now.
pub fn tags_read(tx: &Connection, results: &[TagsRead]) -> Result<usize> {
    let _catalogue = acting::<Mark>();
    let mut changed = 0usize;
    for (folder, rel, r) in results {
        tx.execute("DELETE FROM tags_due WHERE folder = ?1 AND rel = ?2", params![folder, rel])?;
        // Its named tags as kept, and as read now: the same set owes nothing (T-CRED-26).
        let kept: Vec<(i64, String, Option<String>, String)> = tx
            .prepare_cached("SELECT n, raw, name, value FROM tags WHERE folder = ?1 AND rel = ?2 ORDER BY n")?
            .query_map(params![folder, rel], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let now: Vec<(i64, String, Option<String>, String)> = match r {
            Ok((t, _)) => t
                .items
                .iter()
                .enumerate()
                .filter(|(_, (_, name, _))| name.is_some())
                .map(|(i, (raw, name, value))| (i as i64, raw.clone(), name.map(str::to_string), value.clone()))
                .collect(),
            Err(_) => Vec::new(),
        };
        let same = kept == now;
        if !same {
            changed += 1;
            tx.execute("DELETE FROM tags WHERE folder = ?1 AND rel = ?2", params![folder, rel])?;
        }
        match r {
            Ok((t, issue)) => {
                tx.execute(
                    "UPDATE files SET state = ?3, format = ?4, bitrate = ?5, duration_ms = ?6, error = NULL, issue = ?7, issue_detail = ?8, bits = ?9, rate = ?10
                     WHERE folder = ?1 AND rel = ?2",
                    params![
                        folder,
                        rel,
                        READ,
                        t.format,
                        t.bitrate_kbps.map(i64::from),
                        t.duration_ms.map(|d| d as i64),
                        issue.as_ref().map(|(i, _)| i.code()),
                        issue.as_ref().map(|(_, d)| d.as_str()),
                        t.bit_depth.map(i64::from),
                        t.sample_rate_hz.map(i64::from)
                    ],
                )?;
                let mut ins = tx.prepare_cached("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
                // Only the tags Cratarr knows by name: no query reads the others.
                for (i, raw, name, value) in now.iter().filter(|_| !same) {
                    ins.execute(params![folder, rel, i, raw, name, value])?;
                }
            }
            Err(e) => {
                tx.execute(
                    "UPDATE files SET state = ?3, error = ?4, issue = 'broken', issue_detail = ?4 WHERE folder = ?1 AND rel = ?2",
                    params![folder, rel, FAILED, tags::field_problem(&format!("{e:#}"))],
                )?;
            }
        }
    }
    Ok(changed)
}

/// A server's tracks linked to files, `stamp` marking them seen in this pass.
pub fn links_seen(tx: &Connection, source: &str, library: &str, links: &[(String, i64, String)], stamp: i64) -> Result<()> {
    let _catalogue = acting::<Mark>();
    {
        let mut st = tx.prepare_cached(
            "INSERT OR REPLACE INTO source_ids (source, track_id, library, folder, rel, seen) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        for (id, folder, rel) in links {
            st.execute(params![source, id, library, folder, rel, stamp])?;
        }
    }
    Ok(())
}

/// What `tracks_to_follow` gave, followed. One taken again meanwhile has another row now, and waits.
pub fn tracks_followed(tx: &Connection, moved: &[(i64, i64)]) -> Result<()> {
    let _catalogue = acting::<Mark>();
    for (old, id) in moved {
        tx.execute("UPDATE track_moved SET followed = 1 WHERE old = ?1 AND id = ?2", params![old, id])?;
    }
    Ok(())
}

/// What a track id is now: the track that took it (`track_moved`), else itself. An Undo from before a take, an export or a
/// queue names ids that went, and each must reach the record's track, or the record splits again.
pub fn taken_by(db: &Connection, track: i64) -> rusqlite::Result<i64> {
    Ok(db.prepare_cached("SELECT id FROM track_moved WHERE old = ?1")?.query_row([track], |r| r.get(0)).optional()?.unwrap_or(track))
}

/// These files given these track ids (`None` lets go), each id as it is now (`taken_by`).
pub fn tracks_set(tx: &Connection, files: &[((i64, String), Option<i64>)]) -> Result<()> {
    let _catalogue = acting::<Mark>();
    for ((folder, rel), track) in files {
        let track = track.map(|t| taken_by(tx, t)).transpose()?;
        tx.execute("UPDATE files SET track = ?3 WHERE folder = ?1 AND rel = ?2", params![folder, rel, track])?;
    }
    Ok(())
}

/// The file arriving at `rel` in `folder` takes `track` when it is identified; `replaces`, the file that held it there, lets go
/// once gone (`Catalogue::hand_over`).
pub fn handed_over(tx: &Connection, folder: FolderId, rel: &str, track: i64, replaces: Option<&str>) -> Result<()> {
    // A folder in use: its rows lie under its id (SCENARIOS-S3 I4).
    let folder = FolderKey::in_use(folder).number();
    let _catalogue = acting::<Mark>();
    tx.execute(
        "INSERT OR REPLACE INTO handovers (folder, rel, track, at, replaces) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![folder, rel, track, now(), replaces],
    )?;
    Ok(())
}

/// After a full listing: this library's links not seen in it forgotten; how many.
pub fn links_unseen(tx: &Connection, source: &str, library: &str, stamp: i64) -> Result<usize> {
    let _catalogue = acting::<Mark>();
    Ok(tx.execute("DELETE FROM source_ids WHERE source = ?1 AND library = ?2 AND seen < ?3", params![source, library, stamp])?)
}

/// A newer tag reader's due files marked (each reader's note says which), and its version kept; `was` the reader before.
pub fn read_again(tx: &Connection, was: Option<u32>) -> Result<()> {
    let _catalogue = acting::<Mark>();
    // A row with nothing read has no format to go by, or it is served as read, with no tags, until it is read.
    tx.execute("UPDATE files SET state = ?1, format = NULL WHERE state = ?2", params![PENDING, FAILED])?;
    // Reader 5 names ID3v2's TBPM and MP4's tmpo "bpm" as it already named Vorbis's BPM: the tags read before.
    tx.execute("UPDATE tags SET name = 'bpm' WHERE raw IN ('TBPM', 'tmpo') AND name IS NULL", [])?;
    // Reader 6 names a file's mood, style and grouping (0.9.7, the library's words), which no reader before kept:
    // every file read before is read again, and served as it was read until then.
    // Reader 7 names the release type (0.13, written into files by decision 0092) and reads the fields lofty has
    // no key for (STYLE, unread since lofty 0.25): every file read again too.
    if was.is_some_and(|v| v < 7) {
        tx.execute("UPDATE files SET state = ?1 WHERE state = ?2", params![PENDING, READ])?;
    }
    // Reader 8 checks a FLAC's seek table (0.14, a broken one ended tracks on a far seek): the FLACs read again.
    if was.is_some_and(|v| v < 8) {
        tx.execute("UPDATE files SET state = ?1 WHERE state = ?2 AND format = 'FLAC'", params![PENDING, READ])?;
    }
    // Reader 9 keeps bit depth and rate (0.16): only lossless copies rank by them, so only they are read again (an
    // MP4 at a lossless rate is ALAC, as `export::kind_guessed` tells it). Served as read until then.
    if was.is_some_and(|v| v < 9) {
        tx.execute(
            "UPDATE files SET state = ?1 WHERE state = ?2 AND (format IN ('FLAC', 'WAV', 'AIFF', 'APE', 'WAVPACK') OR (format = 'MP4' AND bitrate >= 500))",
            params![PENDING, READ],
        )?;
    }
    // Reader 10 names every role tag and reads ID3v2's TIPL, TMCL and IPLS pairs (CRED.4, T-CRED-25): every read file is due
    // again, marked apart from its state, so one whose tags read the same owes nothing (T-CRED-26). Served as read until then.
    if was.is_some_and(|v| v < 10) {
        tx.execute("INSERT OR IGNORE INTO tags_due (folder, rel) SELECT folder, rel FROM files WHERE state = ?1", [READ])?;
    }
    // Reader 12 reads a field from the file's primary tag alone where it holds it (0.19.1: YIN YIN's v1 artist, Covert Coup's id read
    // twice): the MP3s whose kept tags hold one field under two keys (two tags' names for it: ID3v2's, an APE tag's, the v1 trailer's) are
    // due again, apart from their state as reader 10's are. A field with two values under one key is the file's own, and another
    // format's two keys are one tag's (a FLAC's DATE and YEAR, 2,108 of production's): neither owes a read. Served as read until then.
    if was.is_some_and(|v| v < 12) {
        tx.execute(
            "INSERT OR IGNORE INTO tags_due (folder, rel)
             SELECT DISTINCT t.folder, t.rel FROM tags t JOIN files f ON f.folder = t.folder AND f.rel = t.rel
             WHERE f.state = ?1 AND f.format = 'MP3' AND t.name IS NOT NULL GROUP BY t.folder, t.rel, t.name HAVING COUNT(DISTINCT t.raw) > 1",
            [READ],
        )?;
    }
    // Reader 13 (issue #4: a name in sort form folds as the plain one), as reader 12 did: the files whose kept tags give an artist
    // field two values that fold alike are read again.
    if was.is_some_and(|v| v < 13) {
        // The files whose kept tags give an artist field two values that fold alike (The Age of Aquarius: a FLAC's ALBUMARTIST
        // "Yin Yin" and "YĪN YĪN"), whatever their format: read again, their credit is worked out again as one artist. Two artists
        // under one field (a joint credit's) owe nothing.
        let mut st = tx.prepare(
            "SELECT t.folder, t.rel, t.name, t.value FROM tags t
             JOIN (SELECT folder, rel, name FROM tags WHERE name IN ('artist', 'albumartist', 'artists', 'albumartists')
                   GROUP BY folder, rel, name HAVING COUNT(DISTINCT value) > 1) g ON g.folder = t.folder AND g.rel = t.rel AND g.name = t.name
             JOIN files f ON f.folder = t.folder AND f.rel = t.rel WHERE f.state = ?1",
        )?;
        let mut said: HashMap<(i64, String, String), Vec<String>> = HashMap::new();
        for row in st.query_map([READ], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))? {
            let (folder, rel, name, value) = row?;
            said.entry((folder, rel, name)).or_default().push(value);
        }
        for ((folder, rel, _), values) in said {
            let mut seen: HashMap<String, &str> = HashMap::new();
            let twice = values.iter().any(|v| seen.insert(cratarr_domain::identity::alike_key(v), v).is_some_and(|before| before != v));
            if twice {
                tx.execute("INSERT OR IGNORE INTO tags_due (folder, rel) VALUES (?1, ?2)", params![folder, rel])?;
            }
        }
    }
    tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('reader', ?1)", [tags::READER_VERSION.to_string()])?;
    Ok(())
}
