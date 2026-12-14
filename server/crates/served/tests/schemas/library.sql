-- index album_artists_by_artist
CREATE INDEX album_artists_by_artist ON album_artists (artist_id, album_id);
-- index albums_by_artist
CREATE INDEX albums_by_artist ON albums (artist_id, year, n);
-- index albums_by_created
CREATE INDEX albums_by_created ON albums (created DESC, n);
-- index albums_by_name
CREATE INDEX albums_by_name ON albums (order_name, n);
-- index albums_by_year
CREATE INDEX albums_by_year ON albums (year, n);
-- index artists_by_name
CREATE INDEX artists_by_name ON artists (order_name, n);
-- index copies_by_place
CREATE INDEX copies_by_place ON copies (folder, dir);
-- index copy_files_by_album
CREATE INDEX copy_files_by_album ON copy_files (album);
-- index copy_files_by_dir
CREATE INDEX copy_files_by_dir ON copy_files (folder, dir);
-- index copy_files_by_song
CREATE INDEX copy_files_by_song ON copy_files (song);
-- index song_artists_by_artist
CREATE INDEX song_artists_by_artist ON song_artists (artist_id, song_id);
-- index songs_by_album
CREATE INDEX songs_by_album ON songs (album_id, disc_no, track_no, rel);
-- index songs_by_pid
CREATE INDEX songs_by_pid ON songs (pid);
-- index songs_by_title
CREATE INDEX songs_by_title ON songs (order_title, n);
-- table album_artists
CREATE TABLE album_artists (album_id TEXT NOT NULL, artist_id TEXT NOT NULL, name TEXT NOT NULL,
  position INTEGER NOT NULL, mbid TEXT, phrase TEXT, PRIMARY KEY (album_id, position)) WITHOUT ROWID;
-- table album_extras
CREATE TABLE album_extras (album_id TEXT NOT NULL, n INTEGER NOT NULL, after INTEGER NOT NULL, role TEXT NOT NULL,
  name TEXT NOT NULL, artist_id TEXT, phrase TEXT, PRIMARY KEY (album_id, n)) WITHOUT ROWID;
-- table albums
CREATE TABLE albums (
  n INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, name TEXT NOT NULL, artist TEXT NOT NULL, artist_id TEXT NOT NULL,
  year INTEGER, original_year INTEGER, genre TEXT, genres TEXT NOT NULL, song_count INTEGER NOT NULL,
  duration_ms INTEGER NOT NULL, size INTEGER NOT NULL, discs INTEGER NOT NULL, created INTEGER, mbid TEXT,
  compilation INTEGER NOT NULL, order_name TEXT NOT NULL, record INTEGER NOT NULL,
  format TEXT, min_kbps INTEGER, cover TEXT, release_type TEXT, type_from TEXT, secondary TEXT NOT NULL DEFAULT '', src TEXT NOT NULL DEFAULT '', type_why TEXT,
  set_fields TEXT NOT NULL DEFAULT '', whole_tracks INTEGER, edition_year INTEGER);
-- table albums_fts
CREATE VIRTUAL TABLE albums_fts USING fts5(name, artist, content='', contentless_delete=1, tokenize='unicode61 remove_diacritics 2');
-- table albums_fts_config
CREATE TABLE 'albums_fts_config'(k PRIMARY KEY, v) WITHOUT ROWID;
-- table albums_fts_data
CREATE TABLE 'albums_fts_data'(id INTEGER PRIMARY KEY, block BLOB);
-- table albums_fts_docsize
CREATE TABLE 'albums_fts_docsize'(id INTEGER PRIMARY KEY, sz BLOB, origin INTEGER);
-- table albums_fts_idx
CREATE TABLE 'albums_fts_idx'(segid, term, pgno, PRIMARY KEY(segid, term)) WITHOUT ROWID;
-- table albums_tri_fts
CREATE VIRTUAL TABLE albums_tri_fts USING fts5(letters, content='', contentless_delete=1, tokenize='trigram');
-- table albums_tri_fts_config
CREATE TABLE 'albums_tri_fts_config'(k PRIMARY KEY, v) WITHOUT ROWID;
-- table albums_tri_fts_data
CREATE TABLE 'albums_tri_fts_data'(id INTEGER PRIMARY KEY, block BLOB);
-- table albums_tri_fts_docsize
CREATE TABLE 'albums_tri_fts_docsize'(id INTEGER PRIMARY KEY, sz BLOB, origin INTEGER);
-- table albums_tri_fts_idx
CREATE TABLE 'albums_tri_fts_idx'(segid, term, pgno, PRIMARY KEY(segid, term)) WITHOUT ROWID;
-- table albums_vocab
CREATE VIRTUAL TABLE albums_vocab USING fts5vocab(albums_fts, 'row');
-- table artist_aliases
CREATE TABLE artist_aliases (artist TEXT PRIMARY KEY, aliases TEXT NOT NULL) WITHOUT ROWID;
-- table artists
CREATE TABLE artists (
  n INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, name TEXT NOT NULL, mbid TEXT, album_count INTEGER NOT NULL,
  song_count INTEGER NOT NULL, order_name TEXT NOT NULL);
-- table artists_fts
CREATE VIRTUAL TABLE artists_fts USING fts5(name, content='', contentless_delete=1, tokenize='unicode61 remove_diacritics 2');
-- table artists_fts_config
CREATE TABLE 'artists_fts_config'(k PRIMARY KEY, v) WITHOUT ROWID;
-- table artists_fts_data
CREATE TABLE 'artists_fts_data'(id INTEGER PRIMARY KEY, block BLOB);
-- table artists_fts_docsize
CREATE TABLE 'artists_fts_docsize'(id INTEGER PRIMARY KEY, sz BLOB, origin INTEGER);
-- table artists_fts_idx
CREATE TABLE 'artists_fts_idx'(segid, term, pgno, PRIMARY KEY(segid, term)) WITHOUT ROWID;
-- table artists_tri_fts
CREATE VIRTUAL TABLE artists_tri_fts USING fts5(letters, content='', contentless_delete=1, tokenize='trigram');
-- table artists_tri_fts_config
CREATE TABLE 'artists_tri_fts_config'(k PRIMARY KEY, v) WITHOUT ROWID;
-- table artists_tri_fts_data
CREATE TABLE 'artists_tri_fts_data'(id INTEGER PRIMARY KEY, block BLOB);
-- table artists_tri_fts_docsize
CREATE TABLE 'artists_tri_fts_docsize'(id INTEGER PRIMARY KEY, sz BLOB, origin INTEGER);
-- table artists_tri_fts_idx
CREATE TABLE 'artists_tri_fts_idx'(segid, term, pgno, PRIMARY KEY(segid, term)) WITHOUT ROWID;
-- table artists_vocab
CREATE VIRTUAL TABLE artists_vocab USING fts5vocab(artists_fts, 'row');
-- table copies
CREATE TABLE copies (
  album TEXT NOT NULL, folder INTEGER NOT NULL, dir TEXT NOT NULL, format TEXT, min_kbps INTEGER, size INTEGER NOT NULL,
  added INTEGER, tracks INTEGER NOT NULL, bits INTEGER, rate INTEGER, short INTEGER NOT NULL, PRIMARY KEY (album, folder, dir)) WITHOUT ROWID;
-- table copy_files
CREATE TABLE copy_files (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, dir TEXT NOT NULL, song TEXT NOT NULL, album TEXT NOT NULL, src TEXT NOT NULL,
  size INTEGER NOT NULL, suffix TEXT, kbps INTEGER, duration_ms INTEGER, bpm INTEGER,
  rg_track_gain REAL, rg_track_peak REAL, rg_album_gain REAL, rg_album_peak REAL, PRIMARY KEY (folder, rel)) WITHOUT ROWID;
-- table genres
CREATE TABLE genres (name TEXT PRIMARY KEY, song_count INTEGER NOT NULL, album_count INTEGER NOT NULL);
-- table meta
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
-- table song_artists
CREATE TABLE song_artists (song_id TEXT NOT NULL, artist_id TEXT NOT NULL, name TEXT NOT NULL,
  position INTEGER NOT NULL, featuring INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (song_id, position)) WITHOUT ROWID;
-- table songs
CREATE TABLE songs (
  n INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, pid TEXT NOT NULL, folder INTEGER NOT NULL, rel TEXT NOT NULL, path TEXT NOT NULL,
  album_id TEXT NOT NULL, title TEXT NOT NULL, artist TEXT, album TEXT NOT NULL, album_artist TEXT,
  track_no INTEGER, disc_no INTEGER, year INTEGER, genre TEXT, bpm INTEGER, duration_ms INTEGER, size INTEGER NOT NULL,
  suffix TEXT, kbps INTEGER, created INTEGER, mbid TEXT, order_title TEXT NOT NULL, cover TEXT,
  rg_track_gain REAL, rg_track_peak REAL, rg_album_gain REAL, rg_album_peak REAL, genres TEXT NOT NULL DEFAULT '',
  dir TEXT NOT NULL DEFAULT '', src TEXT NOT NULL DEFAULT '', track_total INTEGER);
-- table songs_fts
CREATE VIRTUAL TABLE songs_fts USING fts5(title, artist, album, content='', contentless_delete=1, tokenize='unicode61 remove_diacritics 2');
-- table songs_fts_config
CREATE TABLE 'songs_fts_config'(k PRIMARY KEY, v) WITHOUT ROWID;
-- table songs_fts_data
CREATE TABLE 'songs_fts_data'(id INTEGER PRIMARY KEY, block BLOB);
-- table songs_fts_docsize
CREATE TABLE 'songs_fts_docsize'(id INTEGER PRIMARY KEY, sz BLOB, origin INTEGER);
-- table songs_fts_idx
CREATE TABLE 'songs_fts_idx'(segid, term, pgno, PRIMARY KEY(segid, term)) WITHOUT ROWID;
-- table songs_tri_fts
CREATE VIRTUAL TABLE songs_tri_fts USING fts5(letters, content='', contentless_delete=1, tokenize='trigram');
-- table songs_tri_fts_config
CREATE TABLE 'songs_tri_fts_config'(k PRIMARY KEY, v) WITHOUT ROWID;
-- table songs_tri_fts_data
CREATE TABLE 'songs_tri_fts_data'(id INTEGER PRIMARY KEY, block BLOB);
-- table songs_tri_fts_docsize
CREATE TABLE 'songs_tri_fts_docsize'(id INTEGER PRIMARY KEY, sz BLOB, origin INTEGER);
-- table songs_tri_fts_idx
CREATE TABLE 'songs_tri_fts_idx'(segid, term, pgno, PRIMARY KEY(segid, term)) WITHOUT ROWID;
-- table songs_vocab
CREATE VIRTUAL TABLE songs_vocab USING fts5vocab(songs_fts, 'row');
-- table step_receipts
CREATE TABLE step_receipts (change INTEGER NOT NULL, place INTEGER NOT NULL, PRIMARY KEY (change, place)) WITHOUT ROWID;
-- user_version 24
