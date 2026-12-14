//! The served library's tables (decision 0030): their layout, made on open, and the SQL functions its statements call.

use anyhow::{Context, Result};
use rusqlite::Connection;

/// The tables' layout; a library of another layout is built again. 23: an album's credit's phrases and extras (DC3a). 24: an
/// album's edition's year beside its original (FINDINGS-SF's year).
pub const LAYOUT: i64 = 24;

// journal_size_limit: as the catalogue's (the log's file cut back after a checkpoint).
pub const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA journal_size_limit = 8388608;
PRAGMA synchronous = NORMAL;
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS songs (
  n INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, pid TEXT NOT NULL, folder INTEGER NOT NULL, rel TEXT NOT NULL, path TEXT NOT NULL,
  album_id TEXT NOT NULL, title TEXT NOT NULL, artist TEXT, album TEXT NOT NULL, album_artist TEXT,
  track_no INTEGER, disc_no INTEGER, year INTEGER, genre TEXT, bpm INTEGER, duration_ms INTEGER, size INTEGER NOT NULL,
  suffix TEXT, kbps INTEGER, created INTEGER, mbid TEXT, order_title TEXT NOT NULL, cover TEXT,
  rg_track_gain REAL, rg_track_peak REAL, rg_album_gain REAL, rg_album_peak REAL, genres TEXT NOT NULL DEFAULT '',
  dir TEXT NOT NULL DEFAULT '', src TEXT NOT NULL DEFAULT '', track_total INTEGER);
CREATE INDEX IF NOT EXISTS songs_by_album ON songs (album_id, disc_no, track_no, rel);
CREATE INDEX IF NOT EXISTS songs_by_title ON songs (order_title, n);
CREATE INDEX IF NOT EXISTS songs_by_pid ON songs (pid);
CREATE TABLE IF NOT EXISTS song_artists (song_id TEXT NOT NULL, artist_id TEXT NOT NULL, name TEXT NOT NULL,
  position INTEGER NOT NULL, featuring INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (song_id, position)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS albums (
  n INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, name TEXT NOT NULL, artist TEXT NOT NULL, artist_id TEXT NOT NULL,
  year INTEGER, original_year INTEGER, genre TEXT, genres TEXT NOT NULL, song_count INTEGER NOT NULL,
  duration_ms INTEGER NOT NULL, size INTEGER NOT NULL, discs INTEGER NOT NULL, created INTEGER, mbid TEXT,
  compilation INTEGER NOT NULL, order_name TEXT NOT NULL, record INTEGER NOT NULL,
  format TEXT, min_kbps INTEGER, cover TEXT, release_type TEXT, type_from TEXT, secondary TEXT NOT NULL DEFAULT '', src TEXT NOT NULL DEFAULT '', type_why TEXT,
  set_fields TEXT NOT NULL DEFAULT '', whole_tracks INTEGER, edition_year INTEGER);
CREATE INDEX IF NOT EXISTS albums_by_name ON albums (order_name, n);
CREATE INDEX IF NOT EXISTS albums_by_created ON albums (created DESC, n);
CREATE INDEX IF NOT EXISTS albums_by_year ON albums (year, n);
CREATE INDEX IF NOT EXISTS albums_by_artist ON albums (artist_id, year, n);
CREATE TABLE IF NOT EXISTS album_artists (album_id TEXT NOT NULL, artist_id TEXT NOT NULL, name TEXT NOT NULL,
  position INTEGER NOT NULL, mbid TEXT, phrase TEXT, PRIMARY KEY (album_id, position)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS album_artists_by_artist ON album_artists (artist_id, album_id);
-- DC3a: what an album's credit prints beside its artists (the catalogue's `record_credit_extra`): its own featuring, after the
-- artist at `after`, by `artist_id` where it is an artist here; or the whole credit's text (`printed`).
CREATE TABLE IF NOT EXISTS album_extras (album_id TEXT NOT NULL, n INTEGER NOT NULL, after INTEGER NOT NULL, role TEXT NOT NULL,
  name TEXT NOT NULL, artist_id TEXT, phrase TEXT, PRIMARY KEY (album_id, n)) WITHOUT ROWID;
-- A copy (0100): what one folder holds of an album. `album` is `albums.id`: a record's id once ids are the records'.
CREATE TABLE IF NOT EXISTS copies (
  album TEXT NOT NULL, folder INTEGER NOT NULL, dir TEXT NOT NULL, format TEXT, min_kbps INTEGER, size INTEGER NOT NULL,
  added INTEGER, tracks INTEGER NOT NULL, bits INTEGER, rate INTEGER, short INTEGER NOT NULL, PRIMARY KEY (album, folder, dir)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS copies_by_place ON copies (folder, dir);
-- Every served file, with its own numbers. `dir` is the file's own folder, a copy's is what its files share: a copy over
-- CD1 and CD2 is one row above and has two `dir` here. `src` is the print of the row it was built from.
CREATE TABLE IF NOT EXISTS copy_files (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, dir TEXT NOT NULL, song TEXT NOT NULL, album TEXT NOT NULL, src TEXT NOT NULL,
  size INTEGER NOT NULL, suffix TEXT, kbps INTEGER, duration_ms INTEGER, bpm INTEGER,
  rg_track_gain REAL, rg_track_peak REAL, rg_album_gain REAL, rg_album_peak REAL, PRIMARY KEY (folder, rel)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS copy_files_by_dir ON copy_files (folder, dir);
CREATE INDEX IF NOT EXISTS copy_files_by_album ON copy_files (album);
CREATE INDEX IF NOT EXISTS copy_files_by_song ON copy_files (song);
CREATE INDEX IF NOT EXISTS song_artists_by_artist ON song_artists (artist_id, song_id);
CREATE TABLE IF NOT EXISTS artists (
  n INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, name TEXT NOT NULL, mbid TEXT, album_count INTEGER NOT NULL,
  song_count INTEGER NOT NULL, order_name TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS artists_by_name ON artists (order_name, n);
CREATE TABLE IF NOT EXISTS genres (name TEXT PRIMARY KEY, song_count INTEGER NOT NULL, album_count INTEGER NOT NULL);
CREATE VIRTUAL TABLE IF NOT EXISTS songs_fts USING fts5(title, artist, album, content='', contentless_delete=1, tokenize='unicode61 remove_diacritics 2');
CREATE VIRTUAL TABLE IF NOT EXISTS albums_fts USING fts5(name, artist, content='', contentless_delete=1, tokenize='unicode61 remove_diacritics 2');
CREATE VIRTUAL TABLE IF NOT EXISTS artists_fts USING fts5(name, content='', contentless_delete=1, tokenize='unicode61 remove_diacritics 2');
-- REL.7: each artist's aliases as its search row was last written with them (its index is contentless), so a change of them alone
-- (a source's read, no album touched) writes its row again.
CREATE TABLE IF NOT EXISTS artist_aliases (artist TEXT PRIMARY KEY, aliases TEXT NOT NULL) WITHOUT ROWID;
-- The indexes' terms (0.9.7): a query's word with typos stands for those it meets (`search::typo_terms`).
CREATE VIRTUAL TABLE IF NOT EXISTS songs_vocab USING fts5vocab(songs_fts, 'row');
CREATE VIRTUAL TABLE IF NOT EXISTS albums_vocab USING fts5vocab(albums_fts, 'row');
CREATE VIRTUAL TABLE IF NOT EXISTS artists_vocab USING fts5vocab(artists_fts, 'row');
";

/// The trigram tables (0.12: one matcher, search in general), beside the FTS tables: (table, the table it indexes, the
/// name it holds). Each holds a name's letters run together as the matcher reads them (`cratarr_letters`, the rules
/// crate's `matcher::letters`: separators gone, folded), `tokenize='trigram'` (SQLite 3.34 on; case folded, its
/// default), contentless as the FTS tables, the same row numbers. Search asks them for candidates however a name is
/// spelled or spaced ("hiphop" for Hip Hop Orchestra, "radiohed" for Radiohead) and the matcher judges them
/// (`read::trigram_extras`). Kept in step where the FTS tables' rows are written and deleted, in the same transaction
/// (`build_with`, `rebuild_dirs`, `write_albums`, `artists_again`); made and filled on open where missing
/// (`add_trigrams`). Named `*_tri_fts` so a library of another layout drops them as the FTS tables (their shadow
/// tables, `*_fts_*`, go with them).
pub const TRIGRAMS: [(&str, &str, &str); 3] = [("songs_tri_fts", "songs", "title"), ("albums_tri_fts", "albums", "name"), ("artists_tri_fts", "artists", "name")];

/// `cratarr_letters(text)` (0.12): a name's letters run together as the matcher reads them (`matcher::letters`: NFKD,
/// marks dropped, case folded, everything but letters and digits gone), for SQL: what the trigram tables are filled
/// with, on open as in every write. Deterministic; NULL stays NULL.
pub fn register_letters(conn: &Connection) -> Result<()> {
    use rusqlite::functions::FunctionFlags;
    conn.create_scalar_function(
        "cratarr_letters",
        1,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC | FunctionFlags::SQLITE_INNOCUOUS,
        |ctx| Ok(ctx.get::<Option<String>>(0)?.map(|t| cratarr_rules::matcher::letters(&t))),
    )?;
    Ok(())
}

/// `cratarr_various(name)` (3a-3): whether an album artist is a compilation's ("Various Artists"), by the rules' one list
/// (`crates::various`), for SQL (`index_rows::ALBUM_ARTIST_HEARD`): no second list of the names. Deterministic; NULL is none.
pub fn register_various(conn: &Connection) -> Result<()> {
    use rusqlite::functions::FunctionFlags;
    conn.create_scalar_function(
        "cratarr_various",
        1,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC | FunctionFlags::SQLITE_INNOCUOUS,
        |ctx| Ok(ctx.get::<Option<String>>(0)?.is_some_and(|n| cratarr_rules::crates::various(&n))),
    )?;
    Ok(())
}

/// Libraries from before the trigram tables (0.12) get them, filled from the names they hold: one INSERT … SELECT each,
/// in one transaction (the songs' a few seconds on a large library at most). Safe to repeat.
pub fn add_trigrams(conn: &Connection) -> Result<()> {
    for (tri, table, column) in TRIGRAMS {
        let has: bool = conn.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1")?.exists([tri])?;
        if !has {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(&format!(
                "CREATE VIRTUAL TABLE {tri} USING fts5(letters, content='', contentless_delete=1, tokenize='trigram');
                 INSERT INTO {tri} (rowid, letters) SELECT n, cratarr_letters({column}) FROM {table};"
            ))
            .with_context(|| format!("making {tri}"))?;
            tx.commit()?;
        }
    }
    Ok(())
}
