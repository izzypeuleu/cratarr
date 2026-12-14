//! What changed of the files the library is built from (SCENARIOS-S4 S4.14): the files whose served row (`rows_in`) may say
//! something else now, so a build where it changed reads their folders and not every row of the library.
//!
//! - **Triggers write it**, as the device index's log (`index_log`) is written: on every table a served row is made of, in the
//!   catalogue's own file, whatever connection writes. No writer has to remember.
//! - **What a row is made of:** its file (`files`), its track (`tracks`: record, born, disc, number), its tags, its analysis and
//!   its shape (the album's gain per folder), the placings over it (`placements`: one covers every file under its path), and
//!   whether another file holds its track (`shared`: a file in another folder changes that).
//! - **A file at most once,** at its latest change: its earlier row goes and a new `seq` is handed out (AUTOINCREMENT never goes
//!   back), so a build that read up to a `seq` and clears up to it never clears a change made while it built.
//! - **Too much is no harm:** a file marked that changed nothing is built again as it was.

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension};

use crate::Mark;
use cratarr_core::db::owned::acting;

pub const SCHEMA: &str = "
-- A file whose served row may say something else since a build last read it: `seq` its latest change's.
CREATE TABLE IF NOT EXISTS changed_files (seq INTEGER PRIMARY KEY AUTOINCREMENT, folder INTEGER NOT NULL, rel TEXT NOT NULL);
CREATE UNIQUE INDEX IF NOT EXISTS changed_files_one ON changed_files (folder, rel);
";

/// The files `select` names (as `folder`, `rel`), marked: each one's earlier mark gone, a new `seq` handed out. Not `INSERT OR
/// REPLACE` (as `index_log::logged` says): inside a trigger the conflict handling is the statement's that fired it.
fn marked(select: &str) -> String {
    format!(
        "DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM ({select}));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM ({select}) WHERE rel IS NOT NULL;"
    )
}

/// The file of the row `at` (`NEW` or `OLD`) of a table that holds files by folder and path.
fn file(at: &str) -> String {
    marked(&format!("SELECT {at}.folder AS folder, {at}.rel AS rel"))
}

/// Every file holding the track `id` (a track's row; whether another holds it, `shared`).
fn holding(id: &str) -> String {
    marked(&format!("SELECT folder, rel FROM files WHERE track = {id}"))
}

/// Every file a placing of the row `at` covers: the file at its path, and those under it.
fn placed(at: &str) -> String {
    marked(&format!(
        "SELECT folder, rel FROM files WHERE folder = {at}.folder AND (rel = {at}.path OR substr(rel, 1, length({at}.path) + 1) = {at}.path || '/')"
    ))
}

/// Every file holding a track of the record `record` (an SQL expression): what a build reads of a record besides its rows.
fn of_record(record: &str) -> String {
    marked(&format!("SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = {record})"))
}

/// The record a served subject names (`al-<n>`), as SQL over the row `at`.
fn subject_record(at: &str) -> String {
    format!("CAST(substr({at}.subject, 4) AS INTEGER)")
}

/// A trigger that fires only `when`.
fn trigger_when(name: &str, on: &str, table: &str, when: &str, body: &str) -> String {
    format!("DROP TRIGGER IF EXISTS changed_{name}; CREATE TRIGGER changed_{name} AFTER {on} ON {table} WHEN {when} BEGIN {body} END;")
}

/// A record's own table, every write to it marking the record's files (`OLD`'s and `NEW`'s, for a row moved to another record), the
/// rows `which` says only (SQL over `NEW`/`OLD`, `true` for all).
fn of_records(name: &str, table: &str, which: impl Fn(&str) -> String) -> [String; 3] {
    [
        trigger_when(&format!("{name}_insert"), "INSERT", table, &which("NEW"), &of_record("NEW.record")),
        trigger_when(&format!("{name}_delete"), "DELETE", table, &which("OLD"), &of_record("OLD.record")),
        trigger_when(
            &format!("{name}_update"),
            "UPDATE",
            table,
            &format!("({}) OR ({})", which("OLD"), which("NEW")),
            &format!("{} {}", of_record("OLD.record"), of_record("NEW.record")),
        ),
    ]
}

fn differ(columns: &[&str]) -> String {
    columns.iter().map(|c| format!("OLD.{c} IS NOT NEW.{c}")).collect::<Vec<_>>().join(" OR ")
}

fn trigger(name: &str, on: &str, table: &str, body: &str) -> String {
    format!("DROP TRIGGER IF EXISTS changed_{name}; CREATE TRIGGER changed_{name} AFTER {on} ON {table} BEGIN {body} END;")
}

fn on_change(name: &str, table: &str, columns: &[&str], body: &str) -> String {
    format!(
        "DROP TRIGGER IF EXISTS changed_{name}; CREATE TRIGGER changed_{name} AFTER UPDATE ON {table} WHEN {} BEGIN {body} END;",
        differ(columns)
    )
}

/// Every trigger, as a batch. Written again at each opening, so what an older one marked cannot stay on.
fn triggers() -> String {
    // What a served row reads of its file, whether it is there at all, and which track it is.
    const FILE: [&str; 14] = ["folder", "rel", "track", "state", "format", "bitrate", "duration_ms", "gone_at", "trashed", "bits", "rate", "came", "size", "mtime"];
    const TRACK: [&str; 5] = ["born", "record", "disc", "number", "retired_at"];
    const ANALYSIS: [&str; 7] = ["track_gain_db", "track_peak", "bpm", "duration_secs", "complete", "size", "mtime"];
    const PLACING: [&str; 7] = ["folder", "path", "track", "disc", "number", "size", "mtime"];
    let mut all = vec![
        // A file: itself, and every other holding its track (they say whether another does).
        trigger("files_insert", "INSERT", "files", &format!("{} {}", file("NEW"), holding("NEW.track"))),
        trigger("files_delete", "DELETE", "files", &format!("{} {}", file("OLD"), holding("OLD.track"))),
        on_change("files_update", "files", &FILE, &format!("{} {} {} {}", file("OLD"), file("NEW"), holding("OLD.track"), holding("NEW.track"))),
        trigger("tags_insert", "INSERT", "tags", &file("NEW")),
        trigger("tags_delete", "DELETE", "tags", &file("OLD")),
        on_change("tags_update", "tags", &["name", "value"], &file("NEW")),
        on_change("tracks_update", "tracks", &TRACK, &holding("NEW.id")),
        trigger("tracks_delete", "DELETE", "tracks", &holding("OLD.id")),
        trigger("analysis_insert", "INSERT", "analysis", &file("NEW")),
        trigger("analysis_delete", "DELETE", "analysis", &file("OLD")),
        on_change("analysis_update", "analysis", &ANALYSIS, &file("NEW")),
        // The shape: the album's gain is read from its folder's (`album_gains_in`), so its file marks the folder it is in.
        trigger("shape_insert", "INSERT", "analysis_shape", &file("NEW")),
        trigger("shape_delete", "DELETE", "analysis_shape", &file("OLD")),
        on_change("shape_update", "analysis_shape", &["blocks"], &file("NEW")),
        trigger("placements_insert", "INSERT", "placements", &placed("NEW")),
        trigger("placements_delete", "DELETE", "placements", &placed("OLD")),
        on_change("placements_update", "placements", &PLACING, &format!("{} {}", placed("OLD"), placed("NEW"))),
    ];
    // What a build reads of a record besides its rows, written outside a build (a lookup, a hand): its files marked, so the record
    // is built again with it. Never what a build writes itself from its files (`record_artists`' and `record_labels`' rows `how =
    // 'files'`, rewritten at every build): marked, every build would mark what it built.
    let all_rows = |_: &str| "1".to_string();
    let not_files = |at: &str| format!("{at}.how IS NOT 'files'");
    all.extend(of_records("credits", "credits", all_rows));
    all.extend(of_records("facts", "facts", all_rows));
    all.extend(of_records("credit_hand", "record_credit_hand", all_rows));
    all.extend(of_records("credit_extra", "record_credit_extra", all_rows));
    all.extend(of_records("reference_tracks", "reference_tracks", all_rows));
    all.extend(of_records("record_artists", "record_artists", not_files));
    all.extend(of_records("record_labels", "record_labels", not_files));
    // A record's references by its served id (`al-<n>`); an artist's are the artists' ids', which a build compares itself.
    let a_record = |at: &str| format!("{at}.subject LIKE 'al-%'");
    all.push(trigger_when("references_insert", "INSERT", "\"references\"", &a_record("NEW"), &of_record(&subject_record("NEW"))));
    all.push(trigger_when("references_delete", "DELETE", "\"references\"", &a_record("OLD"), &of_record(&subject_record("OLD"))));
    all.push(trigger_when(
        "references_update",
        "UPDATE",
        "\"references\"",
        &format!("{} OR {}", a_record("OLD"), a_record("NEW")),
        &format!("{} {}", of_record(&subject_record("OLD")), of_record(&subject_record("NEW"))),
    ));
    all.join("\n")
}

/// The marks' table and triggers, on a catalogue whose tables are all there.
pub fn start(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA)?;
    conn.execute_batch(&format!("BEGIN; {} COMMIT;", triggers()))?;
    Ok(())
}

/// The files marked so far, and the `seq` they go up to (none marked: 0).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changed {
    pub upto: i64,
    pub files: Vec<(i64, String)>,
}

/// What changed of the files since the marks were last cleared (S4.14), read on `db` (a reader).
pub fn changed(db: &Connection) -> Result<Changed> {
    let upto = upto(db)?;
    let mut st = db.prepare("SELECT folder, rel FROM changed_files WHERE seq <= ?1")?;
    let files = st.query_map([upto], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    Ok(Changed { upto, files })
}

/// Every file right in these folders marked, as a trigger marks them (the sizing harness's build where it changed, S4.19), in
/// the caller's transaction; how many.
pub fn mark_in(tx: &Connection, dirs: &[(i64, String)]) -> Result<usize> {
    let _catalogue = acting::<Mark>();
    let mut files: Vec<(i64, String)> = Vec::new();
    let mut st = tx.prepare("SELECT rel FROM files WHERE folder = ?1 AND substr(rel, 1, length(?2) + 1) = ?2 || '/'")?;
    for (folder, dir) in dirs {
        for rel in st.query_map(rusqlite::params![folder, dir], |r| r.get::<_, String>(0))? {
            let rel = rel?;
            if crate::dir_of(&rel) == dir {
                files.push((*folder, rel));
            }
        }
    }
    let mut gone = tx.prepare("DELETE FROM changed_files WHERE folder = ?1 AND rel = ?2")?;
    let mut mark = tx.prepare("INSERT INTO changed_files (folder, rel) VALUES (?1, ?2)")?;
    for (folder, rel) in &files {
        gone.execute(rusqlite::params![folder, rel])?;
        mark.execute(rusqlite::params![folder, rel])?;
    }
    Ok(files.len())
}

/// The `seq` the marks go up to now (none marked: 0): what a read made after it reflects.
pub fn upto(db: &Connection) -> Result<i64> {
    Ok(db.query_row("SELECT seq FROM sqlite_sequence WHERE name = 'changed_files'", [], |r| r.get(0)).optional()?.unwrap_or(0))
}

/// The marks up to `upto` cleared, in the caller's transaction, once what they marked is built (a file marked again since keeps
/// its later mark).
pub fn clear(tx: &Connection, upto: i64) -> Result<()> {
    let _catalogue = acting::<Mark>();
    tx.execute("DELETE FROM changed_files WHERE seq <= ?1", [upto])?;
    Ok(())
}
