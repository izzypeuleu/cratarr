//! The library's change log (0101's point 16, D08): one counter, `index_rev`, and the rows of a device's index that were
//! written since a device last looked, so it asks for those and not for the whole index again.
//!
//! - **Triggers write it**, on the tables the index reads, in the catalogue's own file. A write through any connection logs
//!   what it touched, in its own transaction, and no writer has to remember, as `count_facts_writes` found for the facts.
//! - **A trigger compares what it is handed.** A pass goes over rows it may leave as they were, and what changed no column the
//!   index reads logs nothing, so a quiet library's rev stands still.
//! - **An item's latest change only**, as the user data's change log has it: its earlier row goes, so the log holds what
//!   changed, however often it was written. The counter never goes back (AUTOINCREMENT), not even once rows are pruned.
//! - **Rows are named by what the index names them by:** a track, a record, an artist by their ids for life, a library by its
//!   catalogue folder. What a row says is read when it is sent, so all the log says is which.
//! - **A record nobody holds logs nothing:** a record not had (0100) is no row of the index, and the pages that name them name
//!   hundreds. The track that moves onto one logs it, as the track's record changes. An artist of such records alone logs
//!   nothing either.
//! - **A row can change with no write here at all:** a word of the household's, a mood whose bar moved with AudioMuse's new rows, a
//!   year set by hand, what a build makes of the tags that were read a minute ago. So what each row last said is kept as a print,
//!   and `index_settle` logs every row that says something else now, however it came to. A device is told what is logged, so
//!   it comes to what a fresh index says whatever moved it, and no writer or source has to be listed here.

use std::collections::{BTreeMap, HashMap};

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

use cratarr_core::db::owned::acting;

use crate::Mark;

pub const SCHEMA: &str = "
-- What was written that a device's index reads: `kind` is `track`, `record`, `artist`, `library`, `sound` or `cover`, `item` its id.
CREATE TABLE IF NOT EXISTS index_log (rev INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, item INTEGER NOT NULL);
CREATE UNIQUE INDEX IF NOT EXISTS index_log_one ON index_log (kind, item);
-- What each row of the index last said, as `index::Prints` makes it a number: one that says something else has changed.
CREATE TABLE IF NOT EXISTS index_prints (
  kind TEXT NOT NULL, item INTEGER NOT NULL, print INTEGER NOT NULL, PRIMARY KEY (kind, item)) WITHOUT ROWID;
-- The lowest rev a device can go on from: asked from before it, it fetches the index whole.
CREATE TABLE IF NOT EXISTS index_floor (one INTEGER PRIMARY KEY CHECK (one = 1), rev INTEGER NOT NULL);
";

/// The most rows the log keeps. It holds a row an item, so this is a library's every row more than once, and passing it takes
/// a change of nearly everything: a device behind that fetches whole, as rows would cost it as much.
pub const LOG_MOST: i64 = 200_000;

/// `kind`'s items that `select` names (as `item`), logged: each one's earlier row gone, a new rev handed out. Not `INSERT OR
/// REPLACE`: inside a trigger the conflict handling is the statement's that fired it, and its `OR IGNORE` would keep the old rev,
/// so a device that had read that one would miss this change.
fn logged(kind: &str, select: &str) -> String {
    format!(
        "DELETE FROM index_log WHERE kind = '{kind}' AND item IN (SELECT item FROM ({select}));
         INSERT INTO index_log (kind, item) SELECT DISTINCT '{kind}', item FROM ({select}) WHERE item IS NOT NULL;"
    )
}

/// A track of the row `at` (`NEW` or `OLD`) of a table that holds files by folder and path.
fn file_track(at: &str) -> String {
    logged("track", &format!("SELECT track AS item FROM files WHERE folder = {at}.folder AND rel = {at}.rel"))
}

/// Whether any of these columns differ: what an update of them has to say.
fn differ(columns: &[&str]) -> String {
    columns.iter().map(|c| format!("OLD.{c} IS NOT NEW.{c}")).collect::<Vec<_>>().join(" OR ")
}

/// Whether a track holds the record of the row `at`, retired or not. A record no track holds, a record not had (0100), is no row
/// of a device's index: logged, each a discography or a label's page names would cost every device a row for nothing. A track
/// that moves onto one logs it then, as its record changes.
fn held(at: &str) -> String {
    format!("EXISTS (SELECT 1 FROM tracks WHERE record = {at}.id)")
}

/// Whether a record a track holds credits the artist of the row `at` (`record_artists`), as `held` asks of a record: an artist
/// of records not had only, a discography's or a label's, is no row of a device's index either (C46). An artist credited on
/// tracks alone has no row here to say so: `index_settle` finds them, as it finds every row whatever moved it.
fn credited(at: &str) -> String {
    format!("EXISTS (SELECT 1 FROM record_artists ra JOIN tracks t ON t.record = ra.record WHERE ra.artist = {at}.id)")
}

/// `name` on `table`, `on` being what fires it.
fn trigger(name: &str, on: &str, table: &str, body: &str) -> String {
    format!("DROP TRIGGER IF EXISTS index_{name}; CREATE TRIGGER index_{name} AFTER {on} ON {table} BEGIN {body} END;")
}

/// `name` on `table`, `on` being what fires it, only where `when` holds.
fn trigger_when(name: &str, on: &str, table: &str, when: &str, body: &str) -> String {
    format!("DROP TRIGGER IF EXISTS index_{name}; CREATE TRIGGER index_{name} AFTER {on} ON {table} WHEN {when} BEGIN {body} END;")
}

/// `name` on `table`, for an update that changes one of `columns`.
fn on_change(name: &str, table: &str, columns: &[&str], body: &str) -> String {
    trigger_when(name, "UPDATE", table, &differ(columns), body)
}

/// Every trigger, as a batch. Written again at each opening, so what an older one logged cannot stay on.
fn triggers() -> String {
    let track = |id: &str| logged("track", &format!("SELECT {id} AS item"));
    let record = |id: &str| logged("record", &format!("SELECT {id} AS item"));
    let artist = |id: &str| logged("artist", &format!("SELECT {id} AS item"));
    let sound = |id: &str| logged("sound", &format!("SELECT {id} AS item"));
    // What an update moves off a row and onto one, a rev for each: most often they are one.
    let both = |kind: &str, id: &str| logged(kind, &format!("SELECT OLD.{id} AS item UNION SELECT NEW.{id}"));
    // A folder parked has a negative id: it is no library, and its rows count for nothing.
    let library = |at: &str| logged("library", &format!("SELECT {at}.id AS item WHERE {at}.id >= 0"));
    // Of a file: what a row of the index reads, whether it is there at all, and which track it is.
    const FILE: [&str; 13] = ["folder", "rel", "track", "state", "format", "bitrate", "duration_ms", "gone_at", "trashed", "bits", "rate", "came", "size"];
    // Of a track: what a row says, and the record that lists it.
    const TRACK: [&str; 5] = ["born", "record", "disc", "number", "retired_at"];
    const RECORD: [&str; 5] = ["retired_at", "title", "artist", "year", "kind"];
    const ARTIST: [&str; 3] = ["name", "sort", "key"];
    const ANALYSIS: [&str; 5] = ["bpm", "four", "complete", "size", "mtime"];
    const BEATS: [&str; 3] = ["meter", "size", "mtime"];
    const MUSE: [&str; 6] = ["track", "energy", "key", "style", "moods", "embedding"];
    let muse = |at: &str| format!("{} {}", track(&format!("{at}.track")), sound(&format!("{at}.track")));
    [
        trigger("files_insert", "INSERT", "files", &track("NEW.track")),
        trigger("files_delete", "DELETE", "files", &track("OLD.track")),
        on_change("files_update", "files", &FILE, &both("track", "track")),
        // A file's tags are read whole: all that says is whose. Moved, they follow their file, which logs it.
        trigger("tags_insert", "INSERT", "tags", &file_track("NEW")),
        trigger("tags_delete", "DELETE", "tags", &file_track("OLD")),
        on_change("tags_update", "tags", &["name", "value"], &file_track("NEW")),
        on_change("tracks_update", "tracks", &TRACK, &format!("{} {}", track("NEW.id"), both("record", "record"))),
        trigger_when("records_insert", "INSERT", "records", &held("NEW"), &record("NEW.id")),
        trigger_when("records_update", "UPDATE", "records", &format!("({}) AND {}", differ(&RECORD), held("NEW")), &record("NEW.id")),
        trigger_when("artists_insert", "INSERT", "artists", &credited("NEW"), &artist("NEW.id")),
        trigger_when("artists_update", "UPDATE", "artists", &format!("({}) AND {}", differ(&ARTIST), credited("NEW")), &artist("NEW.id")),
        trigger("analysis_insert", "INSERT", "analysis", &file_track("NEW")),
        trigger("analysis_delete", "DELETE", "analysis", &file_track("OLD")),
        on_change("analysis_update", "analysis", &ANALYSIS, &file_track("NEW")),
        trigger("beats_insert", "INSERT", "beat_this", &file_track("NEW")),
        trigger("beats_delete", "DELETE", "beat_this", &file_track("OLD")),
        on_change("beats_update", "beat_this", &BEATS, &file_track("NEW")),
        trigger("muse_insert", "INSERT", "audiomuse", &muse("NEW")),
        trigger("muse_delete", "DELETE", "audiomuse", &muse("OLD")),
        on_change("muse_update", "audiomuse", &MUSE, &format!("{} {}", both("track", "track"), both("sound", "track"))),
        trigger("folders_insert", "INSERT", "folders", &library("NEW")),
        trigger("folders_delete", "DELETE", "folders", &library("OLD")),
        on_change("folders_update", "folders", &["id", "path"], &format!("{} {}", library("OLD"), library("NEW"))),
    ]
    .join("\n")
}

/// The log's tables and triggers, on a catalogue whose tables are all there.
pub fn start(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA)?;
    conn.execute_batch(&format!("BEGIN; {} COMMIT;", triggers()))?;
    Ok(())
}

/// Where the log stands: the rev of its last change, none being 0.
pub fn rev_in(db: &Connection) -> Result<i64> {
    Ok(db.query_row("SELECT seq FROM sqlite_sequence WHERE name = 'index_log'", [], |r| r.get(0)).optional()?.unwrap_or(0))
}

/// What a device can go on from.
pub fn floor_in(db: &Connection) -> Result<i64> {
    Ok(db.query_row("SELECT rev FROM index_floor WHERE one = 1", [], |r| r.get(0)).optional()?.unwrap_or(0))
}

fn raise_floor(db: &Connection, rev: i64) -> Result<()> {
    // SE2: the catalogue's tables written here, made as the catalogue.
    let _catalogue = acting::<Mark>();
    db.execute("INSERT INTO index_floor (one, rev) VALUES (1, ?1) ON CONFLICT (one) DO UPDATE SET rev = max(rev, excluded.rev)", [rev])?;
    Ok(())
}

/// A row logged by what is no trigger, as a trigger logs one.
pub fn log_one(db: &Connection, kind: &str, item: i64) -> Result<()> {
    // SE2: the catalogue's tables written here, made as the catalogue.
    let _catalogue = acting::<Mark>();
    db.prepare_cached("DELETE FROM index_log WHERE kind = ?1 AND item = ?2")?.execute(params![kind, item])?;
    db.prepare_cached("INSERT INTO index_log (kind, item) VALUES (?1, ?2)")?.execute(params![kind, item])?;
    Ok(())
}

/// The oldest rows past `LOG_MOST` gone, and the floor raised past them.
fn prune(db: &Connection) -> Result<()> {
    // SE2: the catalogue's tables written here, made as the catalogue.
    let _catalogue = acting::<Mark>();
    let upto: Option<i64> = db.query_row("SELECT rev FROM index_log ORDER BY rev DESC LIMIT 1 OFFSET ?1", [LOG_MOST], |r| r.get(0)).optional()?;
    if let Some(upto) = upto {
        db.execute("DELETE FROM index_log WHERE rev <= ?1", [upto])?;
        raise_floor(db, upto)?;
    }
    Ok(())
}

/// What the log holds after `after`, up to and with `upto`: the items of each kind.
pub fn logged_in(db: &Connection, after: i64, upto: i64) -> Result<BTreeMap<String, Vec<i64>>> {
    let mut st = db.prepare_cached("SELECT kind, item FROM index_log WHERE rev > ?1 AND rev <= ?2 ORDER BY rev")?;
    let mut out: BTreeMap<String, Vec<i64>> = BTreeMap::new();
    for row in st.query_map(params![after, upto], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (kind, item) = row?;
        out.entry(kind).or_default().push(item);
    }
    Ok(out)
}

/// Whether the log names anything but covers after `after`, up to and with `upto`. Covers are no rows and have a feed of their own,
/// and a library's worth of them takes hours: at each a device would ask for a whole build, to hear nothing.
pub fn moved(db: &Connection, after: i64, upto: i64) -> Result<bool> {
    Ok(db.query_row("SELECT EXISTS (SELECT 1 FROM index_log WHERE rev > ?1 AND rev <= ?2 AND kind <> 'cover')", [after, upto], |r| r.get(0))?)
}

/// The index as it stands now, each kind's rows as (id, print), settled in the caller's transaction (`Catalogue::index_settle`
/// says what it answers).
pub fn settle(tx: &Connection, read_at: i64, rows: &[(&str, &[(i64, u64)])]) -> Result<i64> {
    let _catalogue = acting::<Mark>();
    let before = rev_in(tx)?;
    let first = !tx.prepare_cached("SELECT 1 FROM index_prints LIMIT 1")?.exists([])?;
    for (kind, now) in rows {
        let mut was: HashMap<i64, i64> = {
            let mut st = tx.prepare_cached("SELECT item, print FROM index_prints WHERE kind = ?1")?;
            st.query_map([kind], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
        };
        let mut put = tx.prepare_cached("INSERT OR REPLACE INTO index_prints (kind, item, print) VALUES (?1, ?2, ?3)")?;
        for (item, print) in *now {
            let print = *print as i64;
            if was.remove(item) != Some(print) {
                put.execute(params![kind, item, print])?;
                if !first {
                    log_one(tx, kind, *item)?;
                }
            }
        }
        let mut left = tx.prepare_cached("DELETE FROM index_prints WHERE kind = ?1 AND item = ?2")?;
        for item in was.into_keys() {
            left.execute(params![kind, item])?;
            log_one(tx, kind, item)?;
        }
    }
    let after = rev_in(tx)?;
    if first {
        raise_floor(tx, after)?;
    }
    prune(tx)?;
    Ok(if before == read_at { after } else { read_at })
}
