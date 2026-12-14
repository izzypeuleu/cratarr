//! The catalogue's tables as made (SE2): created where missing, then the columns added since, each where missing, then its
//! indexes. The store's opening runs them in their place in the file's order (`Catalogue::open_as_is`).

use anyhow::{Context, Result};
use rusqlite::Connection;

/// The catalogue's tables in the catalogue's file.
pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS folders (id INTEGER PRIMARY KEY, path TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS files (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL,
  state INTEGER NOT NULL DEFAULT 0, format TEXT, bitrate INTEGER, duration_ms INTEGER, error TEXT,
  PRIMARY KEY (folder, rel)) WITHOUT ROWID;
-- The cover files beside the audio (0.9.7), as the last walk found them: one changed builds the library again, so its
-- album's cover stamp moves.
CREATE TABLE IF NOT EXISTS cover_files (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL,
  PRIMARY KEY (folder, rel)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS tags (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, n INTEGER NOT NULL, raw TEXT NOT NULL, name TEXT, value TEXT NOT NULL,
  PRIMARY KEY (folder, rel, n)) WITHOUT ROWID;
-- T-CRED-26 (reader 10): a read file due to be read again by a better reader, marked apart from its state (no column a change log
-- reads), so a file whose tags read the same owes nothing; read after the files waiting.
CREATE TABLE IF NOT EXISTS tags_due (folder INTEGER NOT NULL, rel TEXT NOT NULL, PRIMARY KEY (folder, rel)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS source_ids (
  source TEXT NOT NULL, track_id TEXT NOT NULL, library TEXT NOT NULL, folder INTEGER NOT NULL, rel TEXT NOT NULL,
  seen INTEGER NOT NULL, PRIMARY KEY (source, track_id)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS source_ids_by_file ON source_ids (folder, rel);
-- 0101 point 11: a file Cratarr is putting in an old one's place (a better copy, its Undo) takes that track when it is
-- identified (`Catalogue::hand_over`); forgotten after a day unclaimed.
CREATE TABLE IF NOT EXISTS handovers (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, track INTEGER NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (folder, rel)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS tracks (id INTEGER PRIMARY KEY AUTOINCREMENT, born INTEGER NOT NULL, retired_at INTEGER);
-- 0101: a track a record's track took (`Catalogue::assign_records`) and what it became, always the last of a line of them.
-- Kept for good: an Undo from before, an export or a queue can name `old` long after, and it must not come back.
-- `followed`: what the user data names of it has moved (`Serve::built_now`).
CREATE TABLE IF NOT EXISTS track_moved (old INTEGER PRIMARY KEY, id INTEGER NOT NULL, followed INTEGER NOT NULL DEFAULT 0);
-- Where an album's ids from before 0.16 went (`Catalogue::first_records`), kept with what it maps, as a track's. `form` is `id`,
-- what one copy was known by, or `base`, the same in Music's form, which tags and words went by. An id names one copy, so one
-- record, where the same tags on other tracks make a base name two. `folder`: the copy's, for an `id`. `rank`: the order rows
-- that meet on one record go in, main libraries first.
CREATE TABLE IF NOT EXISTS album_moved (
  old TEXT NOT NULL, form TEXT NOT NULL, record INTEGER NOT NULL, folder INTEGER, rank INTEGER NOT NULL,
  PRIMARY KEY (old, form, record)) WITHOUT ROWID;
CREATE UNIQUE INDEX IF NOT EXISTS album_moved_one_record ON album_moved (old) WHERE form = 'id';
";

/// Columns added after the first schema; added to an existing database when missing.
pub const ADDED_COLUMNS: [(&str, &str); 23] = [
    // 0100: the record a track is of, and its place there.
    ("tracks", "record INTEGER"),
    ("tracks", "disc INTEGER"),
    ("tracks", "number INTEGER"),
    // A retired track a file took back, until it has been held against the album that file is in (`Held::most`).
    ("tracks", "back INTEGER"),
    // 0101 point 1 (the owner, 2026-11-04): a folder's id for life, kept while it is parked under a negative id, so it
    // comes back as itself (`set_folders`).
    ("folders", "home INTEGER"),
    // 0101 point 11: what a track was, kept as it retires (its tags go with its file): a missing entry shows it, and a
    // file that is it again takes the id back. Its last path, its length, and its title, artist, album and MusicBrainz
    // recording as tagged.
    ("tracks", "was_rel TEXT"),
    ("tracks", "was_ms INTEGER"),
    ("tracks", "was_title TEXT"),
    ("tracks", "was_artist TEXT"),
    ("tracks", "was_album TEXT"),
    ("tracks", "was_recording TEXT"),
    // T8: where a retiring track's last file lay, and when it went (its `gone_at`, else its trash token's time): where a record's
    // last copy went, read once its files gone a while have retired (`Catalogue::went_of`).
    ("tracks", "was_folder INTEGER"),
    ("tracks", "was_gone INTEGER"),
    ("files", "issue TEXT"),
    ("files", "issue_detail TEXT"),
    // Decision 0011: the Cratarr track id, when the file was last seen missing, and the trash token while trashed.
    ("files", "track INTEGER"),
    ("files", "gone_at INTEGER"),
    ("files", "trashed TEXT"),
    // What a file handed a track replaces, in the same folder: the one gone row that lets go of it.
    ("handovers", "replaces TEXT"),
    // A file's bit depth and sample rate (0.16, reader 9): what ranks one lossless copy above another. NULL: lossy, or not
    // read since they were kept, which ranks it last until the reader gets there.
    ("files", "bits INTEGER"),
    ("files", "rate INTEGER"),
    // When the file first came (docs/explanation/records-and-copies.md): a copy keeps its own date, where `tracks.born` is the track's.
    ("files", "came INTEGER"),
    // C39 (Copy to, files.md CP5): a copy whose blocks are its original's, as the file system said when it was made: read by the
    // backup's list (`SHARED_WITH`) and by room (`FREE_OF_ROOM`), each by its own rule. Let go of where the file's size or time
    // changes (a tag write makes it a file of its own); kept as it moves.
    ("files", "shared INTEGER NOT NULL DEFAULT 0"),
];

/// The catalogue's tables, columns and indexes, each made where missing.
pub fn create(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA).context("creating the catalogue's tables")?;
    add_missing_columns(conn, &ADDED_COLUMNS)?;
    conn.execute_batch("CREATE INDEX IF NOT EXISTS files_by_track ON files (track); CREATE INDEX IF NOT EXISTS tracks_by_record ON tracks (record);")?;
    Ok(())
}

/// Each of `columns` (a table, and the column as `ALTER TABLE … ADD COLUMN` takes it) added where its table lacks it.
pub fn add_missing_columns(conn: &Connection, columns: &[(&str, &str)]) -> Result<()> {
    for (table, column) in columns {
        let name = column.split_whitespace().next().unwrap_or(column);
        let has: bool = conn
            .prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name = ?1"))?
            .exists([name])?;
        if !has {
            conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column}"))?;
        }
    }
    Ok(())
}
