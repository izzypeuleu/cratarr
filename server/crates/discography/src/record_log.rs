//! What a record view shows that a write changed, owed to the user data's change log (decision 0087's `record` kind; SCENARIOS-DC1
//! LV1, LV10, LV11, H1): the change log's one sequence versions every record view.
//!
//! - **Triggers owe it**, on the tables a record view reads (records, tracks, files and their tags, references, reference_tracks,
//!   record_artists, record_labels, facts, credits; and an artist's reference, for the records whose credits name it), in the
//!   catalogue's own file, as the library's own log is written (`index_log`): a write through any connection owes what it touched
//!   in its own transaction, and no writer has to remember (LV1). A trigger compares what it is handed, so a pass that leaves a
//!   row as it was owes nothing.
//! - **Owed, then moved** (LV11): a row stays here until the store the views read has the change (the served library's check after
//!   the build it made, `Serve::refresh`), then goes into the change log at a new rev. A row owed again after it was read is
//!   owed anew (`n`), so it is moved again.
//! - **A crash between the two** (LV10): what was committed here is still owed at the next start, and moved then.
//! - **Every record, had or not:** a record not had has a view too (its references, its lists).
//! - **What it is now** is read as it is moved: changed, merged into another (its end), or forgotten (no row).
//!
//! The records' table (SE2): every statement on it is here, the catalogue's methods call into it.

use anyhow::Result;
use rusqlite::{Connection, params};

const SCHEMA: &str = "
-- LIVE (0087's record kind): a record a write changed, owed to the change log until the store its views read has it. `n` orders
-- the owing: a record owed again after it was read is owed anew.
CREATE TABLE IF NOT EXISTS record_owed (n INTEGER PRIMARY KEY AUTOINCREMENT, record INTEGER NOT NULL);
CREATE UNIQUE INDEX IF NOT EXISTS record_owed_one ON record_owed (record);
";

/// The records `select` names (as `item`), owed: each one's earlier row gone, a new `n`. Not `INSERT OR REPLACE`: inside a trigger
/// the conflict handling is the statement's that fired it (`index_log::logged`).
fn owed(select: &str) -> String {
    format!(
        "DELETE FROM record_owed WHERE record IN (SELECT item FROM ({select}));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM ({select}) WHERE item IS NOT NULL;"
    )
}

/// These records owed to the change log, in the caller's transaction: each one's earlier row gone, a new `n`.
pub fn owe(tx: &Connection, records: &[i64]) -> Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    for record in records {
        tx.execute("DELETE FROM record_owed WHERE record = ?1", [record])?;
        tx.execute("INSERT INTO record_owed (record) VALUES (?1)", [record])?;
    }
    Ok(())
}

/// Whether any of these columns differ: what an update of them has to say.
fn differ(columns: &[&str]) -> String {
    columns.iter().map(|c| format!("OLD.{c} IS NOT NEW.{c}")).collect::<Vec<_>>().join(" OR ")
}

fn trigger(name: &str, on: &str, table: &str, body: &str) -> String {
    format!("DROP TRIGGER IF EXISTS owed_{name}; CREATE TRIGGER owed_{name} AFTER {on} ON {table} BEGIN {body} END;")
}

fn on_change(name: &str, table: &str, columns: &[&str], body: &str) -> String {
    format!("DROP TRIGGER IF EXISTS owed_{name}; CREATE TRIGGER owed_{name} AFTER UPDATE ON {table} WHEN {} BEGIN {body} END;", differ(columns))
}

/// The tables a record view reads, and of each the columns it reads (LV1).
const RECORD: [&str; 13] = ["title", "artist", "year", "kind", "released", "genres", "cover", "counting", "counting_ref", "counted_by_hand", "checked_by_hand", "merged_into", "retired_at"];
const TRACK: [&str; 4] = ["record", "disc", "number", "retired_at"];
const FILE: [&str; 9] = ["folder", "rel", "track", "format", "bitrate", "duration_ms", "gone_at", "trashed", "size"];
const REFERENCE: [&str; 4] = ["subject", "value", "how", "confirmed"];

/// Every trigger, as a batch. Written again at each opening, so what an older one owed cannot stay on.
fn triggers() -> String {
    let record = |at: &str, column: &str| owed(&format!("SELECT {at}.{column} AS item"));
    let both = |column: &str| owed(&format!("SELECT OLD.{column} AS item UNION SELECT NEW.{column}"));
    let of_track = |at: &str| owed(&format!("SELECT record AS item FROM tracks WHERE id = {at}.track"));
    // A record's references (`al-<n>`); an artist's or a label's are no record's.
    let of_subject = |at: &str| {
        owed(&format!("SELECT CAST(substr({at}.subject, 4) AS INTEGER) AS item WHERE {at}.subject GLOB 'al-[0-9]*' AND NOT substr({at}.subject, 4) GLOB '*[^0-9]*'"))
    };
    // A file's tags say its track's title and place: whose record, by its file.
    let of_file = |at: &str| owed(&format!("SELECT t.record AS item FROM files f JOIN tracks t ON t.id = f.track WHERE f.folder = {at}.folder AND f.rel = {at}.rel"));
    // CRED.8 (b): an artist's reference, kept or let go, changes who the records whose credits name that id credit.
    let of_credited = |at: &str| {
        owed(&format!("SELECT record AS item FROM credits WHERE source = {at}.source AND person = {at}.value AND {at}.kind = 'artist' AND {at}.subject GLOB 'ar-[0-9]*'"))
    };
    let mut out = vec![
        trigger("records_insert", "INSERT", "records", &record("NEW", "id")),
        trigger("records_delete", "DELETE", "records", &record("OLD", "id")),
        on_change("records_update", "records", &RECORD, &record("NEW", "id")),
        trigger("tracks_insert", "INSERT", "tracks", &record("NEW", "record")),
        trigger("tracks_delete", "DELETE", "tracks", &record("OLD", "record")),
        on_change("tracks_update", "tracks", &TRACK, &both("record")),
        trigger("files_insert", "INSERT", "files", &of_track("NEW")),
        trigger("files_delete", "DELETE", "files", &of_track("OLD")),
        on_change("files_update", "files", &FILE, &format!("{} {}", of_track("OLD"), of_track("NEW"))),
        trigger("tags_insert", "INSERT", "tags", &of_file("NEW")),
        trigger("tags_delete", "DELETE", "tags", &of_file("OLD")),
        on_change("tags_update", "tags", &["name", "value"], &of_file("NEW")),
        trigger("references_insert", "INSERT", "\"references\"", &format!("{} {}", of_subject("NEW"), of_credited("NEW"))),
        trigger("references_delete", "DELETE", "\"references\"", &format!("{} {}", of_subject("OLD"), of_credited("OLD"))),
        on_change(
            "references_update",
            "\"references\"",
            &REFERENCE,
            &format!("{} {} {} {}", of_subject("OLD"), of_subject("NEW"), of_credited("OLD"), of_credited("NEW")),
        ),
    ];
    // CN4: a Bandcamp page's count read anew: the records whose album page it is (their Play row reads it).
    let of_page = |at: &str| {
        owed(&format!(
            "SELECT CAST(substr(r.subject, 4) AS INTEGER) AS item FROM \"references\" r WHERE r.source = 'bandcamp' AND r.kind = 'album' AND r.value = {at}.page AND r.subject GLOB 'al-[0-9]*' AND NOT substr(r.subject, 4) GLOB '*[^0-9]*'"
        ))
    };
    out.push(trigger("bandcamp_pages_insert", "INSERT", "bandcamp_pages", &of_page("NEW")));
    out.push(on_change("bandcamp_pages_update", "bandcamp_pages", &["streamable"], &of_page("NEW")));
    for (table, columns) in [
        ("reference_tracks", &["source", "kind", "value", "tracks"][..]),
        ("record_artists", &["artist", "position", "how", "phrase"][..]),
        // DC3a: what a record's credit prints beside its main artists.
        ("record_credit_extra", &["n", "after", "role", "artist", "name", "ref", "phrase"][..]),
        ("record_labels", &["label", "catno", "how"][..]),
        ("facts", &["fact", "source", "ref", "value"][..]),
        // CRED (LV1): a record's credits as the services said them.
        ("credits", &["source", "ref", "n", "track", "tracks_said", "person", "name", "credited_as", "word", "attributes", "phrase", "guess"][..]),
    ] {
        out.push(trigger(&format!("{table}_insert"), "INSERT", table, &record("NEW", "record")));
        out.push(trigger(&format!("{table}_delete"), "DELETE", table, &record("OLD", "record")));
        let mut changed = columns.to_vec();
        changed.push("record");
        out.push(on_change(&format!("{table}_update"), table, &changed, &both("record")));
    }
    out.join("\n")
}

/// The owed rows' table and the triggers, on a catalogue whose tables are all there (the facts' too, `facts::SCHEMA`).
pub fn start(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA)?;
    conn.execute_batch(&format!("BEGIN; {} COMMIT;", triggers()))?;
    Ok(())
}

/// What an owed record is now, as the change log says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Now {
    Changed,
    /// Merged into another: the record it ends in.
    Merged { into: i64 },
    /// No row any more (retention's forgetting, RT01).
    Forgotten,
}

/// One record owed to the change log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owed {
    pub n: i64,
    pub record: i64,
    pub now: Now,
}

/// The records owed to the change log, oldest first, at most `most`, each as it is now; `only` these, where given.
pub fn rows(db: &Connection, most: usize, only: Option<&[i64]>) -> Result<Vec<Owed>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let only = only.map_or(String::new(), |ids| format!("WHERE o.record IN ({})", ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")));
    let rows: Vec<(i64, i64, bool, Option<i64>)> = db
        .prepare(&format!("SELECT o.n, o.record, r.id IS NULL, r.merged_into FROM record_owed o LEFT JOIN records r ON r.id = o.record {only} ORDER BY o.n LIMIT ?1"))?
        .query_map([i64::try_from(most).unwrap_or(i64::MAX)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::with_capacity(rows.len());
    for (n, record, gone, merged) in rows {
        let now = match (gone, merged) {
            (true, _) => Now::Forgotten,
            (false, Some(_)) => match crate::records::merged_end(db, record)? {
                Some(end) if end != record => Now::Merged { into: end },
                _ => Now::Changed,
            },
            (false, None) => Now::Changed,
        };
        out.push(Owed { n, record, now });
    }
    Ok(out)
}

/// These owed rows are in the change log, in the caller's transaction: each goes, unless it was owed again since it was read.
pub fn moved(tx: &Connection, moved: &[Owed]) -> Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let mut st = tx.prepare_cached("DELETE FROM record_owed WHERE n = ?1 AND record = ?2")?;
    for o in moved {
        st.execute(params![o.n, o.record])?;
    }
    Ok(())
}
