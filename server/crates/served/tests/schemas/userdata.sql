-- index album_review_by_base
CREATE INDEX album_review_by_base ON album_review (base);
-- index album_tags_by_tag
CREATE INDEX album_tags_by_tag ON album_tags (tag, album);
-- index annotation_own_played
CREATE INDEX annotation_own_played ON annotation (user, kind, own_date);
-- index annotation_pid
CREATE INDEX annotation_pid ON annotation (pid);
-- index annotation_played
CREATE INDEX annotation_played ON annotation (user, kind, play_date);
-- index annotation_plays
CREATE INDEX annotation_plays ON annotation (user, kind, play_count);
-- index annotation_starred
CREATE INDEX annotation_starred ON annotation (user, kind, starred, starred_at);
-- index bookmark_pid
CREATE INDEX bookmark_pid ON bookmark (pid);
-- index change_log_one
CREATE UNIQUE INDEX change_log_one ON change_log (account, kind, item, seen_by);
-- index imported_pid
CREATE INDEX imported_pid ON imported (pid);
-- index kept_answer_at
CREATE INDEX kept_answer_at ON kept_answer (at);
-- index play_seen_at
CREATE INDEX play_seen_at ON play_seen (at);
-- index playlist_item_gone
CREATE INDEX playlist_item_gone ON playlist_item (gone);
-- index playlist_named
CREATE UNIQUE INDEX playlist_named ON playlist (owner, name) WHERE gone IS NULL;
-- index playlist_op_at
CREATE INDEX playlist_op_at ON playlist_op (at);
-- index plays_by_event
CREATE UNIQUE INDEX plays_by_event ON plays (event) WHERE event IS NOT NULL;
-- index plays_by_user
CREATE INDEX plays_by_user ON plays (user, at);
-- index request_open_once
CREATE UNIQUE INDEX request_open_once ON request (user, record) WHERE record IS NOT NULL AND status IN ('pending', 'approved');
-- index request_record
CREATE INDEX request_record ON request (record);
-- index request_status
CREATE INDEX request_status ON request (status, at);
-- index scrobble_queue_due
CREATE INDEX scrobble_queue_due ON scrobble_queue (next, at);
-- index scrobble_seen_at
CREATE INDEX scrobble_seen_at ON scrobble_seen (at);
-- table added
CREATE TABLE added (album TEXT PRIMARY KEY, at INTEGER NOT NULL, origin TEXT NOT NULL);
-- table album_complete
CREATE TABLE album_complete (album TEXT PRIMARY KEY, at INTEGER NOT NULL, found TEXT, discs INTEGER, rule INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID;
-- table album_matches
CREATE TABLE album_matches (album TEXT PRIMARY KEY, at INTEGER NOT NULL, found TEXT) WITHOUT ROWID;
-- table album_review
CREATE TABLE album_review (album TEXT NOT NULL, folder INTEGER NOT NULL DEFAULT -1, base TEXT NOT NULL, state TEXT NOT NULL, at INTEGER NOT NULL, undo TEXT,
  name TEXT NOT NULL, album_artist TEXT NOT NULL, PRIMARY KEY (album, folder));
-- table album_tags
CREATE TABLE album_tags (album TEXT NOT NULL, tag TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (album, tag)) WITHOUT ROWID;
-- table annotation
CREATE TABLE annotation (
  user TEXT NOT NULL, item TEXT NOT NULL, kind TEXT NOT NULL, pid TEXT,
  play_count INTEGER NOT NULL DEFAULT 0, play_date INTEGER, rating INTEGER NOT NULL DEFAULT 0,
  starred INTEGER NOT NULL DEFAULT 0, starred_at INTEGER, own_count INTEGER NOT NULL DEFAULT 0, own_date INTEGER,
  PRIMARY KEY (user, item, kind)) WITHOUT ROWID;
-- table app_queue
CREATE TABLE app_queue (
  user TEXT NOT NULL, client TEXT NOT NULL, songs TEXT NOT NULL, current INTEGER, position_ms INTEGER NOT NULL DEFAULT 0,
  changed INTEGER NOT NULL, PRIMARY KEY (user, client)) WITHOUT ROWID;
-- table artist_person
CREATE TABLE artist_person (artist TEXT PRIMARY KEY, person TEXT, name TEXT, discogs INTEGER, at INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID;
-- table bandcamp_found
CREATE TABLE bandcamp_found (album TEXT PRIMARY KEY, at INTEGER NOT NULL, page TEXT) WITHOUT ROWID;
-- table bookmark
CREATE TABLE bookmark (
  user TEXT NOT NULL, item TEXT NOT NULL, pid TEXT, position_ms INTEGER NOT NULL, comment TEXT NOT NULL DEFAULT '',
  created INTEGER NOT NULL, changed INTEGER NOT NULL, changed_by TEXT,
  PRIMARY KEY (user, item)) WITHOUT ROWID;
-- table change_at
CREATE TABLE change_at (
  account TEXT NOT NULL, kind TEXT NOT NULL, item TEXT NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (account, kind, item)) WITHOUT ROWID;
-- table change_log
CREATE TABLE change_log (
  rev INTEGER PRIMARY KEY AUTOINCREMENT, account TEXT NOT NULL, kind TEXT NOT NULL, item TEXT NOT NULL, op TEXT NOT NULL,
  at INTEGER NOT NULL, shared INTEGER NOT NULL DEFAULT 0, seen_by TEXT NOT NULL DEFAULT '', into_item TEXT);
-- table change_log_floor
CREATE TABLE change_log_floor (one INTEGER PRIMARY KEY CHECK (one = 1), rev INTEGER NOT NULL);
-- table change_log_kind_floor
CREATE TABLE change_log_kind_floor (kind TEXT PRIMARY KEY, rev INTEGER NOT NULL) WITHOUT ROWID;
-- table classical_marks
CREATE TABLE classical_marks (album TEXT PRIMARY KEY, mark TEXT NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
-- table composer_keys
CREATE TABLE composer_keys (key TEXT PRIMARY KEY, name TEXT NOT NULL, alias_of TEXT, at INTEGER NOT NULL) WITHOUT ROWID;
-- table discography
CREATE TABLE discography (artist TEXT PRIMARY KEY, at INTEGER NOT NULL, groups TEXT NOT NULL) WITHOUT ROWID;
-- table discogs_facts
CREATE TABLE discogs_facts (subject TEXT PRIMARY KEY, at INTEGER NOT NULL, facts TEXT) WITHOUT ROWID;
-- table discogs_genres
CREATE TABLE discogs_genres (album TEXT PRIMARY KEY, genres TEXT NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
-- table discogs_link_genres
CREATE TABLE discogs_link_genres (link TEXT PRIMARY KEY, genres TEXT NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
-- table discogs_names
CREATE TABLE discogs_names (discogs INTEGER PRIMARY KEY, realname TEXT, aliases TEXT NOT NULL, at INTEGER NOT NULL);
-- table discover_answer
CREATE TABLE discover_answer (
  user TEXT NOT NULL, album TEXT NOT NULL, artist TEXT NOT NULL, answer TEXT NOT NULL, at INTEGER NOT NULL, name TEXT, artist_name TEXT, year INTEGER, cover TEXT,
  PRIMARY KEY (user, album)) WITHOUT ROWID;
-- table discover_around
CREATE TABLE discover_around (user TEXT PRIMARY KEY, state TEXT NOT NULL) WITHOUT ROWID;
-- table discover_found
CREATE TABLE discover_found (user TEXT PRIMARY KEY, at INTEGER NOT NULL, found TEXT NOT NULL) WITHOUT ROWID;
-- table excluded_artist
CREATE TABLE excluded_artist (
           user TEXT NOT NULL, key TEXT NOT NULL, name TEXT NOT NULL, at INTEGER NOT NULL, records TEXT,
           PRIMARY KEY (user, key)) WITHOUT ROWID;
-- table excluded_label
CREATE TABLE excluded_label (
           user TEXT NOT NULL, label TEXT NOT NULL, at INTEGER NOT NULL,
           PRIMARY KEY (user, label)) WITHOUT ROWID;
-- table import_choices
CREATE TABLE import_choices (source TEXT PRIMARY KEY, choice TEXT NOT NULL);
-- table imported
CREATE TABLE imported (
  account TEXT NOT NULL, source TEXT NOT NULL, server_user TEXT NOT NULL, kind TEXT NOT NULL, item TEXT NOT NULL,
  server_item TEXT, pid TEXT, plays INTEGER NOT NULL DEFAULT 0, played INTEGER, starred INTEGER NOT NULL DEFAULT 0,
  rating INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL,
  PRIMARY KEY (account, source, server_user, kind, item)) WITHOUT ROWID;
-- table intake_heard
CREATE TABLE intake_heard (album TEXT NOT NULL, folder INTEGER NOT NULL DEFAULT -1, at INTEGER NOT NULL, heard TEXT NOT NULL, PRIMARY KEY (album, folder)) WITHOUT ROWID;
-- table kept_answer
CREATE TABLE kept_answer (
  user TEXT NOT NULL, key TEXT NOT NULL, asked TEXT NOT NULL, status INTEGER NOT NULL, kind TEXT, body BLOB NOT NULL,
  at INTEGER NOT NULL, PRIMARY KEY (user, key)) WITHOUT ROWID;
-- table mb_releases
CREATE TABLE mb_releases (release TEXT PRIMARY KEY, found INTEGER NOT NULL, facts TEXT NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
-- table mb_work_parents
CREATE TABLE mb_work_parents (work TEXT PRIMARY KEY, parent TEXT NOT NULL, title TEXT NOT NULL, number INTEGER, at INTEGER NOT NULL) WITHOUT ROWID;
-- table mb_works
CREATE TABLE mb_works (work TEXT PRIMARY KEY, title TEXT NOT NULL, composers TEXT NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
-- table meta
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
-- table migration_report
CREATE TABLE migration_report (part TEXT PRIMARY KEY, at INTEGER NOT NULL, report TEXT NOT NULL) WITHOUT ROWID;
-- table original_years
CREATE TABLE original_years (release TEXT PRIMARY KEY, year INTEGER, at INTEGER NOT NULL) WITHOUT ROWID;
-- table play_queue
CREATE TABLE play_queue (
  user TEXT PRIMARY KEY, songs TEXT NOT NULL, current TEXT, position_ms INTEGER NOT NULL DEFAULT 0,
  changed INTEGER NOT NULL, changed_by TEXT);
-- table play_seen
CREATE TABLE play_seen (id TEXT PRIMARY KEY, at INTEGER NOT NULL) WITHOUT ROWID;
-- table playlist
CREATE TABLE playlist (
  id TEXT PRIMARY KEY, owner TEXT NOT NULL, name TEXT NOT NULL, shared INTEGER NOT NULL DEFAULT 0,
  created INTEGER NOT NULL, changed INTEGER NOT NULL, gone INTEGER) WITHOUT ROWID;
-- table playlist_import
CREATE TABLE playlist_import (one INTEGER PRIMARY KEY CHECK (one = 1), at INTEGER NOT NULL, found INTEGER NOT NULL);
-- table playlist_item
CREATE TABLE playlist_item (
  playlist TEXT NOT NULL, entry TEXT NOT NULL, n INTEGER, line TEXT NOT NULL, track TEXT, added INTEGER,
  placed INTEGER NOT NULL DEFAULT 0, gone INTEGER, after TEXT, pid TEXT, PRIMARY KEY (playlist, entry)) WITHOUT ROWID;
-- table playlist_moved
CREATE TABLE playlist_moved (old TEXT PRIMARY KEY, id TEXT NOT NULL) WITHOUT ROWID;
-- table playlist_op
CREATE TABLE playlist_op (account TEXT NOT NULL, op_id TEXT NOT NULL, at INTEGER NOT NULL, why TEXT,
  PRIMARY KEY (account, op_id)) WITHOUT ROWID;
-- table plays
CREATE TABLE plays (
  user TEXT NOT NULL, song TEXT NOT NULL, pid TEXT, at INTEGER NOT NULL, heard_secs REAL, length_secs REAL,
  ended TEXT NOT NULL, counted INTEGER NOT NULL, player TEXT, output TEXT, context TEXT, event TEXT, followed INTEGER NOT NULL DEFAULT 0);
-- table preference
CREATE TABLE preference (
  account TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, changed INTEGER NOT NULL,
  PRIMARY KEY (account, key)) WITHOUT ROWID;
-- table record_overrides
CREATE TABLE record_overrides (album TEXT NOT NULL, field TEXT NOT NULL, value TEXT NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (album, field)) WITHOUT ROWID;
-- table record_references
CREATE TABLE record_references (album TEXT PRIMARY KEY, chosen TEXT NOT NULL) WITHOUT ROWID;
-- table refusals
CREATE TABLE refusals (key TEXT PRIMARY KEY, at INTEGER NOT NULL, times INTEGER NOT NULL) WITHOUT ROWID;
-- table related_artists
CREATE TABLE related_artists (artist TEXT PRIMARY KEY, at INTEGER NOT NULL, found TEXT NOT NULL) WITHOUT ROWID;
-- table release_types
CREATE TABLE release_types (key TEXT PRIMARY KEY, primary_type TEXT, secondary TEXT NOT NULL, at INTEGER NOT NULL, rule INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID;
-- table renumber_matched
CREATE TABLE renumber_matched (album TEXT PRIMARY KEY, at INTEGER NOT NULL) WITHOUT ROWID;
-- table request
CREATE TABLE request (
  id INTEGER PRIMARY KEY AUTOINCREMENT, user TEXT NOT NULL, album_key TEXT NOT NULL, artist_key TEXT NOT NULL,
  release_group TEXT, album TEXT NOT NULL, artist TEXT NOT NULL, year INTEGER, cover TEXT,
  at INTEGER NOT NULL, status TEXT NOT NULL, reason TEXT, decided_by TEXT, decided_at INTEGER, fetched TEXT, record INTEGER);
-- table rg_covers
CREATE TABLE rg_covers (rg TEXT PRIMARY KEY, url TEXT, at INTEGER NOT NULL) WITHOUT ROWID;
-- table scrobble_queue
CREATE TABLE scrobble_queue (
  id INTEGER PRIMARY KEY, user TEXT NOT NULL, target TEXT NOT NULL, song TEXT NOT NULL, at INTEGER NOT NULL,
  tries INTEGER NOT NULL DEFAULT 0, next INTEGER NOT NULL DEFAULT 0, why TEXT, named TEXT);
-- table scrobble_seen
CREATE TABLE scrobble_seen (
  user TEXT NOT NULL, id TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (user, id)) WITHOUT ROWID;
-- table scrobble_target
CREATE TABLE scrobble_target (
  user TEXT NOT NULL, target TEXT NOT NULL, name TEXT NOT NULL, secret TEXT NOT NULL, broken TEXT, at INTEGER NOT NULL, off INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (user, target)) WITHOUT ROWID;
-- table step_receipts
CREATE TABLE step_receipts (change INTEGER NOT NULL, place INTEGER NOT NULL, PRIMARY KEY (change, place)) WITHOUT ROWID;
-- table track_words
CREATE TABLE track_words (track TEXT NOT NULL, kind TEXT NOT NULL, words TEXT NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (track, kind)) WITHOUT ROWID;
-- table user_settings
CREATE TABLE user_settings (user TEXT PRIMARY KEY, version INTEGER NOT NULL, settings TEXT NOT NULL, at INTEGER NOT NULL);
-- table visual_limits
CREATE TABLE visual_limits (
  user TEXT PRIMARY KEY, version INTEGER NOT NULL, limits TEXT NOT NULL, at INTEGER NOT NULL);
-- table visual_rating
CREATE TABLE visual_rating (
  user TEXT NOT NULL, at INTEGER NOT NULL, a TEXT NOT NULL, b TEXT NOT NULL, choice TEXT NOT NULL, track TEXT,
  context TEXT);
-- table visual_snapshot
CREATE TABLE visual_snapshot (
  user TEXT NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL, settings TEXT NOT NULL, created INTEGER NOT NULL, picture TEXT,
  PRIMARY KEY (user, id));
-- table visual_thumb
CREATE TABLE visual_thumb (user TEXT NOT NULL, at INTEGER NOT NULL, thumb TEXT NOT NULL, body TEXT NOT NULL);
-- table words
CREATE TABLE words (
  subject TEXT NOT NULL, source TEXT NOT NULL, word TEXT NOT NULL, kind TEXT NOT NULL, weight REAL NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (subject, source, word)) WITHOUT ROWID;
-- table words_asked
CREATE TABLE words_asked (subject TEXT NOT NULL, source TEXT NOT NULL, at INTEGER NOT NULL, ok INTEGER NOT NULL,
  PRIMARY KEY (subject, source)) WITHOUT ROWID;
-- table work_titles
CREATE TABLE work_titles (song TEXT PRIMARY KEY, work TEXT NOT NULL, title TEXT NOT NULL) WITHOUT ROWID;
-- trigger record_logged_album_review_delete
CREATE TRIGGER record_logged_album_review_delete AFTER DELETE ON album_review WHEN (OLD.album GLOB 'al-[0-9]*' AND NOT substr(OLD.album, 4) GLOB '*[^0-9]*') BEGIN DELETE FROM change_log WHERE account = '' AND kind = 'record' AND item = OLD.album AND seen_by = '';
         INSERT INTO change_log (account, kind, item, op, at, shared) VALUES ('', 'record', OLD.album, 'changed', CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER), 1); END;
-- trigger record_logged_album_review_insert
CREATE TRIGGER record_logged_album_review_insert AFTER INSERT ON album_review WHEN (NEW.album GLOB 'al-[0-9]*' AND NOT substr(NEW.album, 4) GLOB '*[^0-9]*') BEGIN DELETE FROM change_log WHERE account = '' AND kind = 'record' AND item = NEW.album AND seen_by = '';
         INSERT INTO change_log (account, kind, item, op, at, shared) VALUES ('', 'record', NEW.album, 'changed', CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER), 1); END;
-- trigger record_logged_album_review_update
CREATE TRIGGER record_logged_album_review_update AFTER UPDATE ON album_review WHEN (NEW.album GLOB 'al-[0-9]*' AND NOT substr(NEW.album, 4) GLOB '*[^0-9]*') AND (OLD.folder IS NOT NEW.folder OR OLD.state IS NOT NEW.state OR OLD.undo IS NOT NEW.undo) BEGIN DELETE FROM change_log WHERE account = '' AND kind = 'record' AND item = NEW.album AND seen_by = '';
         INSERT INTO change_log (account, kind, item, op, at, shared) VALUES ('', 'record', NEW.album, 'changed', CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER), 1); END;
-- trigger record_logged_intake_heard_delete
CREATE TRIGGER record_logged_intake_heard_delete AFTER DELETE ON intake_heard WHEN (OLD.album GLOB 'al-[0-9]*' AND NOT substr(OLD.album, 4) GLOB '*[^0-9]*') BEGIN DELETE FROM change_log WHERE account = '' AND kind = 'record' AND item = OLD.album AND seen_by = '';
         INSERT INTO change_log (account, kind, item, op, at, shared) VALUES ('', 'record', OLD.album, 'changed', CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER), 1); END;
-- trigger record_logged_intake_heard_insert
CREATE TRIGGER record_logged_intake_heard_insert AFTER INSERT ON intake_heard WHEN (NEW.album GLOB 'al-[0-9]*' AND NOT substr(NEW.album, 4) GLOB '*[^0-9]*') BEGIN DELETE FROM change_log WHERE account = '' AND kind = 'record' AND item = NEW.album AND seen_by = '';
         INSERT INTO change_log (account, kind, item, op, at, shared) VALUES ('', 'record', NEW.album, 'changed', CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER), 1); END;
-- trigger record_logged_intake_heard_update
CREATE TRIGGER record_logged_intake_heard_update AFTER UPDATE ON intake_heard WHEN (NEW.album GLOB 'al-[0-9]*' AND NOT substr(NEW.album, 4) GLOB '*[^0-9]*') AND (OLD.folder IS NOT NEW.folder OR OLD.heard IS NOT NEW.heard) BEGIN DELETE FROM change_log WHERE account = '' AND kind = 'record' AND item = NEW.album AND seen_by = '';
         INSERT INTO change_log (account, kind, item, op, at, shared) VALUES ('', 'record', NEW.album, 'changed', CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER), 1); END;
-- trigger record_logged_record_overrides_delete
CREATE TRIGGER record_logged_record_overrides_delete AFTER DELETE ON record_overrides WHEN (OLD.album GLOB 'al-[0-9]*' AND NOT substr(OLD.album, 4) GLOB '*[^0-9]*') BEGIN DELETE FROM change_log WHERE account = '' AND kind = 'record' AND item = OLD.album AND seen_by = '';
         INSERT INTO change_log (account, kind, item, op, at, shared) VALUES ('', 'record', OLD.album, 'changed', CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER), 1); END;
-- trigger record_logged_record_overrides_insert
CREATE TRIGGER record_logged_record_overrides_insert AFTER INSERT ON record_overrides WHEN (NEW.album GLOB 'al-[0-9]*' AND NOT substr(NEW.album, 4) GLOB '*[^0-9]*') BEGIN DELETE FROM change_log WHERE account = '' AND kind = 'record' AND item = NEW.album AND seen_by = '';
         INSERT INTO change_log (account, kind, item, op, at, shared) VALUES ('', 'record', NEW.album, 'changed', CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER), 1); END;
-- trigger record_logged_record_overrides_update
CREATE TRIGGER record_logged_record_overrides_update AFTER UPDATE ON record_overrides WHEN (NEW.album GLOB 'al-[0-9]*' AND NOT substr(NEW.album, 4) GLOB '*[^0-9]*') AND (OLD.field IS NOT NEW.field OR OLD.value IS NOT NEW.value) BEGIN DELETE FROM change_log WHERE account = '' AND kind = 'record' AND item = NEW.album AND seen_by = '';
         INSERT INTO change_log (account, kind, item, op, at, shared) VALUES ('', 'record', NEW.album, 'changed', CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER), 1); END;
-- user_version 0
