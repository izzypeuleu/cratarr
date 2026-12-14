-- index album_moved_one_record
CREATE UNIQUE INDEX album_moved_one_record ON album_moved (old) WHERE form = 'id';
-- index analysis_band_wave_form
CREATE INDEX analysis_band_wave_form ON analysis_band_wave (folder, rel, form);
-- index artist_list_ids_by_value
CREATE INDEX artist_list_ids_by_value ON artist_list_ids (source, kind, value);
-- index artist_numbers_once
CREATE UNIQUE INDEX artist_numbers_once ON artist_numbers (key, number);
-- index artist_owed_one
CREATE UNIQUE INDEX artist_owed_one ON artist_owed (artist);
-- index artist_relations_by_ref
CREATE INDEX artist_relations_by_ref ON artist_relations (ref, kind);
-- index artist_rows_by_ref
CREATE INDEX artist_rows_by_ref ON artist_rows (source, ref_kind, ref_value);
-- index artists_by_key
CREATE INDEX artists_by_key ON artists (key);
-- index changed_files_one
CREATE UNIQUE INDEX changed_files_one ON changed_files (folder, rel);
-- index credits_by_person
CREATE INDEX credits_by_person ON credits (source, person) WHERE person IS NOT NULL;
-- index discogs_masters_by_master
CREATE INDEX discogs_masters_by_master ON discogs_masters (master);
-- index files_by_track
CREATE INDEX files_by_track ON files (track);
-- index index_log_one
CREATE UNIQUE INDEX index_log_one ON index_log (kind, item);
-- index label_numbers_once
CREATE UNIQUE INDEX label_numbers_once ON label_numbers (key, number);
-- index label_owed_one
CREATE UNIQUE INDEX label_owed_one ON label_owed (label);
-- index label_rows_by_ref
CREATE INDEX label_rows_by_ref ON label_rows (source, ref_kind, ref_value);
-- index labels_by_key
CREATE INDEX labels_by_key ON labels (key);
-- index placements_record
CREATE INDEX placements_record ON placements (record);
-- index record_artists_by_artist
CREATE INDEX record_artists_by_artist ON record_artists (artist, record);
-- index record_credit_hand_by_artist
CREATE INDEX record_credit_hand_by_artist ON record_credit_hand (artist);
-- index record_labels_by_label
CREATE INDEX record_labels_by_label ON record_labels (label, record);
-- index record_owed_one
CREATE UNIQUE INDEX record_owed_one ON record_owed (record);
-- index records_by_names
CREATE INDEX records_by_names ON records (names);
-- index references_of
CREATE INDEX references_of ON "references" (subject);
-- index references_one
CREATE UNIQUE INDEX references_one ON "references" (source, kind, value) WHERE kind IN ('release', 'album', 'artist', 'label');
-- index source_ids_by_file
CREATE INDEX source_ids_by_file ON source_ids (folder, rel);
-- index tracks_by_record
CREATE INDEX tracks_by_record ON tracks (record);
-- table album_moved
CREATE TABLE album_moved (
  old TEXT NOT NULL, form TEXT NOT NULL, record INTEGER NOT NULL, folder INTEGER, rank INTEGER NOT NULL,
  PRIMARY KEY (old, form, record)) WITHOUT ROWID;
-- table analysis
CREATE TABLE analysis (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, version INTEGER NOT NULL,
  duration_secs REAL, loudness_lufs REAL, track_gain_db REAL, track_peak REAL, bpm REAL, bpm_confidence REAL,
  waveform BLOB, blocks TEXT, analysed_at INTEGER NOT NULL, complete INTEGER, four REAL,
  PRIMARY KEY (folder, rel)) WITHOUT ROWID;
-- table analysis_band_wave
CREATE TABLE analysis_band_wave (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, form INTEGER NOT NULL, band_wave BLOB NOT NULL,
  PRIMARY KEY (folder, rel));
-- table analysis_failed
CREATE TABLE analysis_failed (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, work TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, version INTEGER NOT NULL,
  PRIMARY KEY (folder, rel, work)) WITHOUT ROWID;
-- table analysis_shape
CREATE TABLE analysis_shape (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, waveform BLOB, blocks BLOB, beats BLOB, bands BLOB, beats_by INTEGER, band_wave BLOB, spectrum BLOB,
  PRIMARY KEY (folder, rel));
-- table artist_joins
CREATE TABLE artist_joins (change INTEGER PRIMARY KEY, data TEXT NOT NULL);
-- table artist_list_ids
CREATE TABLE artist_list_ids (
  artist INTEGER NOT NULL, source TEXT NOT NULL, kind TEXT NOT NULL, value TEXT NOT NULL, how TEXT NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (artist, source, kind, value)) WITHOUT ROWID;
-- table artist_list_reads
CREATE TABLE artist_list_reads (artist INTEGER NOT NULL, source TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (artist, source)) WITHOUT ROWID;
-- table artist_master_rows
CREATE TABLE artist_master_rows (
  artist INTEGER NOT NULL, master INTEGER NOT NULL, title TEXT NOT NULL, year INTEGER, cover TEXT, at INTEGER NOT NULL, tried INTEGER,
  PRIMARY KEY (artist, master)) WITHOUT ROWID;
-- table artist_moved
CREATE TABLE artist_moved (old TEXT PRIMARY KEY, id INTEGER NOT NULL) WITHOUT ROWID;
-- table artist_numbers
CREATE TABLE artist_numbers (artist INTEGER PRIMARY KEY, key TEXT NOT NULL, number INTEGER NOT NULL);
-- table artist_numbers_given
CREATE TABLE artist_numbers_given (key TEXT NOT NULL, number INTEGER NOT NULL, artist INTEGER NOT NULL, PRIMARY KEY (key, number)) WITHOUT ROWID;
-- table artist_owed
CREATE TABLE artist_owed (n INTEGER PRIMARY KEY AUTOINCREMENT, artist INTEGER NOT NULL);
-- table artist_relations
CREATE TABLE artist_relations (
  artist INTEGER NOT NULL, kind TEXT NOT NULL, ref TEXT NOT NULL, name TEXT NOT NULL, past INTEGER NOT NULL DEFAULT 0,
  source TEXT NOT NULL, at INTEGER NOT NULL, namesake INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (artist, kind, ref, source)) WITHOUT ROWID;
-- table artist_rows
CREATE TABLE artist_rows (
  artist INTEGER NOT NULL, source TEXT NOT NULL, ref_kind TEXT NOT NULL, ref_value TEXT NOT NULL,
  title TEXT NOT NULL, year INTEGER, kind TEXT, released TEXT, genres TEXT, cover TEXT, also TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL,
  PRIMARY KEY (artist, source, ref_kind, ref_value)) WITHOUT ROWID;
-- table artist_said
CREATE TABLE artist_said (
  artist INTEGER NOT NULL, source TEXT NOT NULL, name TEXT, at INTEGER NOT NULL, read_at INTEGER NOT NULL, who TEXT, change INTEGER,
  PRIMARY KEY (artist, source)) WITHOUT ROWID;
-- table artists
CREATE TABLE artists (
  id INTEGER PRIMARY KEY AUTOINCREMENT, born INTEGER NOT NULL, name TEXT NOT NULL, sort TEXT, key TEXT NOT NULL, merged_into INTEGER);
-- table artists_bare
CREATE TABLE artists_bare (artist INTEGER PRIMARY KEY, since INTEGER NOT NULL) WITHOUT ROWID;
-- table artists_kept_apart
CREATE TABLE artists_kept_apart (a INTEGER NOT NULL, b INTEGER NOT NULL, change INTEGER NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (a, b)) WITHOUT ROWID;
-- table audiomuse
CREATE TABLE audiomuse (
  track INTEGER PRIMARY KEY, energy REAL, key TEXT, style TEXT, moods TEXT, embedding BLOB);
-- table bandcamp_credits
CREATE TABLE bandcamp_credits (page TEXT PRIMARY KEY, credit TEXT NOT NULL, outcome TEXT NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
-- table bandcamp_pages
CREATE TABLE bandcamp_pages (page TEXT PRIMARY KEY, streamable INTEGER NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
-- table beat_this
CREATE TABLE beat_this (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL,
  beats BLOB NOT NULL, downbeats BLOB NOT NULL, at INTEGER NOT NULL, meter INTEGER, meter_sure REAL,
  PRIMARY KEY (folder, rel)) WITHOUT ROWID;
-- table changed_files
CREATE TABLE changed_files (seq INTEGER PRIMARY KEY AUTOINCREMENT, folder INTEGER NOT NULL, rel TEXT NOT NULL);
-- table cover_candidates
CREATE TABLE cover_candidates (
  record INTEGER NOT NULL, bytes BLOB NOT NULL, mime TEXT NOT NULL, source TEXT NOT NULL, who TEXT, at INTEGER NOT NULL, how TEXT NOT NULL,
  PRIMARY KEY (record, at, source)) WITHOUT ROWID;
-- table cover_files
CREATE TABLE cover_files (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL,
  PRIMARY KEY (folder, rel)) WITHOUT ROWID;
-- table credit_hands
CREATE TABLE credit_hands (change INTEGER PRIMARY KEY, data TEXT NOT NULL);
-- table credits
CREATE TABLE credits (
  record INTEGER NOT NULL, source TEXT NOT NULL, ref TEXT NOT NULL DEFAULT '', n INTEGER NOT NULL,
  track TEXT, tracks_said TEXT, person TEXT, name TEXT NOT NULL, credited_as TEXT, word TEXT NOT NULL, attributes TEXT,
  phrase TEXT, guess INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL,
  PRIMARY KEY (record, source, ref, n)) WITHOUT ROWID;
-- table discogs_master_types
CREATE TABLE discogs_master_types (master INTEGER PRIMARY KEY, kind TEXT, at INTEGER NOT NULL);
-- table discogs_masters
CREATE TABLE discogs_masters (release INTEGER PRIMARY KEY, master INTEGER NOT NULL, at INTEGER NOT NULL);
-- table edition_links
CREATE TABLE edition_links (record INTEGER PRIMARY KEY, of INTEGER NOT NULL, how TEXT NOT NULL, at INTEGER NOT NULL);
-- table expected
CREATE TABLE expected (
  folder INTEGER NOT NULL, dir TEXT NOT NULL, record INTEGER NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (folder, dir)) WITHOUT ROWID;
-- table facts
CREATE TABLE facts (
  record INTEGER NOT NULL, fact TEXT NOT NULL, source TEXT NOT NULL, ref TEXT NOT NULL DEFAULT '', value TEXT, at INTEGER NOT NULL,
  PRIMARY KEY (record, fact, source, ref)) WITHOUT ROWID;
-- table files
CREATE TABLE files (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL,
  state INTEGER NOT NULL DEFAULT 0, format TEXT, bitrate INTEGER, duration_ms INTEGER, error TEXT, issue TEXT, issue_detail TEXT, track INTEGER, gone_at INTEGER, trashed TEXT, bits INTEGER, rate INTEGER, came INTEGER, shared INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (folder, rel)) WITHOUT ROWID;
-- table folders
CREATE TABLE folders (id INTEGER PRIMARY KEY, path TEXT NOT NULL, home INTEGER);
-- table forgotten
CREATE TABLE forgotten (subject TEXT PRIMARY KEY, at INTEGER NOT NULL) WITHOUT ROWID;
-- table handovers
CREATE TABLE handovers (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, track INTEGER NOT NULL, at INTEGER NOT NULL, replaces TEXT,
  PRIMARY KEY (folder, rel)) WITHOUT ROWID;
-- table index_floor
CREATE TABLE index_floor (one INTEGER PRIMARY KEY CHECK (one = 1), rev INTEGER NOT NULL);
-- table index_log
CREATE TABLE index_log (rev INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, item INTEGER NOT NULL);
-- table index_prints
CREATE TABLE index_prints (
  kind TEXT NOT NULL, item INTEGER NOT NULL, print INTEGER NOT NULL, PRIMARY KEY (kind, item)) WITHOUT ROWID;
-- table joined_by_names
CREATE TABLE joined_by_names (record INTEGER PRIMARY KEY, artist INTEGER NOT NULL, refs TEXT NOT NULL);
-- table label_joins
CREATE TABLE label_joins (change INTEGER PRIMARY KEY, data TEXT NOT NULL);
-- table label_numbers
CREATE TABLE label_numbers (label INTEGER PRIMARY KEY, key TEXT NOT NULL, number INTEGER NOT NULL);
-- table label_numbers_given
CREATE TABLE label_numbers_given (key TEXT NOT NULL, number INTEGER NOT NULL, label INTEGER NOT NULL, PRIMARY KEY (key, number)) WITHOUT ROWID;
-- table label_owed
CREATE TABLE label_owed (n INTEGER PRIMARY KEY AUTOINCREMENT, label INTEGER NOT NULL);
-- table label_reads
CREATE TABLE label_reads (label INTEGER NOT NULL, source TEXT NOT NULL, at INTEGER NOT NULL, next INTEGER, PRIMARY KEY (label, source)) WITHOUT ROWID;
-- table label_rows
CREATE TABLE label_rows (
  label INTEGER NOT NULL, source TEXT NOT NULL, ref_kind TEXT NOT NULL, ref_value TEXT NOT NULL,
  title TEXT NOT NULL, artist TEXT NOT NULL DEFAULT '', year INTEGER, catno TEXT NOT NULL DEFAULT '', kind TEXT, cover TEXT, at INTEGER NOT NULL,
  also TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (label, source, ref_kind, ref_value)) WITHOUT ROWID;
-- table label_said
CREATE TABLE label_said (
  label INTEGER NOT NULL, source TEXT NOT NULL, kind TEXT NOT NULL, value TEXT NOT NULL, by TEXT NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (label, source, kind, value)) WITHOUT ROWID;
-- table labels
CREATE TABLE labels (id INTEGER PRIMARY KEY AUTOINCREMENT, born INTEGER NOT NULL, name TEXT NOT NULL, key TEXT NOT NULL, merged_into INTEGER);
-- table labels_bare
CREATE TABLE labels_bare (label INTEGER PRIMARY KEY, since INTEGER NOT NULL);
-- table list_reread
CREATE TABLE list_reread (artist INTEGER NOT NULL, source TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (artist, source)) WITHOUT ROWID;
-- table lists_to_read
CREATE TABLE lists_to_read (record INTEGER PRIMARY KEY, release TEXT NOT NULL, at INTEGER NOT NULL, tries INTEGER NOT NULL DEFAULT 0);
-- table meta
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
-- table placements
CREATE TABLE placements (
  folder INTEGER NOT NULL, path TEXT NOT NULL, record INTEGER NOT NULL, track INTEGER, disc INTEGER, number INTEGER,
  size INTEGER, mtime INTEGER, at INTEGER NOT NULL, heard TEXT,
  PRIMARY KEY (folder, path)) WITHOUT ROWID;
-- table record_artists
CREATE TABLE record_artists (
  record INTEGER NOT NULL, artist INTEGER NOT NULL, position INTEGER NOT NULL DEFAULT 0, how TEXT NOT NULL DEFAULT 'files',
  phrase TEXT, spelled TEXT, spelled_key TEXT, files INTEGER, folder INTEGER, rank INTEGER, by_id INTEGER,
  PRIMARY KEY (record, artist)) WITHOUT ROWID;
-- table record_covers
CREATE TABLE record_covers (
  record INTEGER PRIMARY KEY, bytes BLOB NOT NULL, mime TEXT NOT NULL, source TEXT NOT NULL, who TEXT, at INTEGER NOT NULL,
  how TEXT NOT NULL, run INTEGER, change INTEGER);
-- table record_credit_extra
CREATE TABLE record_credit_extra (
  record INTEGER NOT NULL, n INTEGER NOT NULL, after INTEGER NOT NULL, role TEXT NOT NULL, artist INTEGER, name TEXT NOT NULL,
  ref TEXT, phrase TEXT, PRIMARY KEY (record, n)) WITHOUT ROWID;
-- table record_credit_files
CREATE TABLE record_credit_files (
  record INTEGER NOT NULL, position INTEGER NOT NULL, artist INTEGER NOT NULL, phrase TEXT, spelled TEXT, spelled_key TEXT,
  by_id INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (record, position)) WITHOUT ROWID;
-- table record_credit_hand
CREATE TABLE record_credit_hand (
  record INTEGER NOT NULL, position INTEGER NOT NULL, artist INTEGER NOT NULL, phrase TEXT, replaces TEXT NOT NULL,
  change INTEGER, at INTEGER NOT NULL, PRIMARY KEY (record, position)) WITHOUT ROWID;
-- table record_labels
CREATE TABLE record_labels (
  record INTEGER NOT NULL, label INTEGER NOT NULL, catno TEXT NOT NULL DEFAULT '', how TEXT NOT NULL DEFAULT 'files',
  PRIMARY KEY (record, label, catno)) WITHOUT ROWID;
-- table record_owed
CREATE TABLE record_owed (n INTEGER PRIMARY KEY AUTOINCREMENT, record INTEGER NOT NULL);
-- table records
CREATE TABLE records (
  id INTEGER PRIMARY KEY AUTOINCREMENT, born INTEGER NOT NULL, retired_at INTEGER,
  title TEXT, artist TEXT, year INTEGER, kind TEXT, counting TEXT, counting_ref TEXT, credit_by TEXT, released TEXT, genres TEXT, cover TEXT, counted_by_hand INTEGER NOT NULL DEFAULT 0, checked_by_hand INTEGER NOT NULL DEFAULT 0, merged_into INTEGER, named_rank INTEGER, seen_at INTEGER, opened_at INTEGER, names TEXT, typed TEXT, was_folders TEXT, was_gone INTEGER);
-- table reference_tracks
CREATE TABLE reference_tracks (
  record INTEGER NOT NULL, source TEXT NOT NULL, kind TEXT NOT NULL DEFAULT '', value TEXT NOT NULL DEFAULT '',
  tracks TEXT NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (record, source, kind, value)) WITHOUT ROWID;
-- table references
CREATE TABLE "references" (
  subject TEXT NOT NULL, source TEXT NOT NULL, kind TEXT NOT NULL, value TEXT NOT NULL, at INTEGER NOT NULL, how TEXT NOT NULL,
  confirmed INTEGER NOT NULL DEFAULT 0, read_at INTEGER,
  PRIMARY KEY (source, kind, value, subject)) WITHOUT ROWID;
-- table shared_name_records
CREATE TABLE shared_name_records (names TEXT PRIMARY KEY, record INTEGER NOT NULL) WITHOUT ROWID;
-- table source_ids
CREATE TABLE source_ids (
  source TEXT NOT NULL, track_id TEXT NOT NULL, library TEXT NOT NULL, folder INTEGER NOT NULL, rel TEXT NOT NULL,
  seen INTEGER NOT NULL, PRIMARY KEY (source, track_id)) WITHOUT ROWID;
-- table step_receipts
CREATE TABLE step_receipts (change INTEGER NOT NULL, place INTEGER NOT NULL, PRIMARY KEY (change, place)) WITHOUT ROWID;
-- table tags
CREATE TABLE tags (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, n INTEGER NOT NULL, raw TEXT NOT NULL, name TEXT, value TEXT NOT NULL,
  PRIMARY KEY (folder, rel, n)) WITHOUT ROWID;
-- table tags_due
CREATE TABLE tags_due (folder INTEGER NOT NULL, rel TEXT NOT NULL, PRIMARY KEY (folder, rel)) WITHOUT ROWID;
-- table track_moved
CREATE TABLE track_moved (old INTEGER PRIMARY KEY, id INTEGER NOT NULL, followed INTEGER NOT NULL DEFAULT 0);
-- table tracks
CREATE TABLE tracks (id INTEGER PRIMARY KEY AUTOINCREMENT, born INTEGER NOT NULL, retired_at INTEGER, record INTEGER, disc INTEGER, number INTEGER, back INTEGER, was_rel TEXT, was_ms INTEGER, was_title TEXT, was_artist TEXT, was_album TEXT, was_recording TEXT, was_folder INTEGER, was_gone INTEGER);
-- trigger artist_owed_artists_delete
CREATE TRIGGER artist_owed_artists_delete AFTER DELETE ON artists BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT OLD.id AS item));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT OLD.id AS item) WHERE item IS NOT NULL; END;
-- trigger artist_owed_artists_insert
CREATE TRIGGER artist_owed_artists_insert AFTER INSERT ON artists BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT NEW.id AS item));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT NEW.id AS item) WHERE item IS NOT NULL; END;
-- trigger artist_owed_artists_update
CREATE TRIGGER artist_owed_artists_update AFTER UPDATE ON artists WHEN OLD.name IS NOT NEW.name OR OLD.key IS NOT NEW.key OR OLD.merged_into IS NOT NEW.merged_into BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT NEW.id AS item));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT NEW.id AS item) WHERE item IS NOT NULL; END;
-- trigger artist_owed_credits_delete
CREATE TRIGGER artist_owed_credits_delete AFTER DELETE ON record_artists BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT OLD.artist AS item));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT OLD.artist AS item) WHERE item IS NOT NULL; END;
-- trigger artist_owed_credits_insert
CREATE TRIGGER artist_owed_credits_insert AFTER INSERT ON record_artists BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT NEW.artist AS item));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT NEW.artist AS item) WHERE item IS NOT NULL; END;
-- trigger artist_owed_credits_update
CREATE TRIGGER artist_owed_credits_update AFTER UPDATE ON record_artists WHEN OLD.artist IS NOT NEW.artist OR OLD.record IS NOT NEW.record OR OLD.position IS NOT NEW.position BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT OLD.artist AS item));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT OLD.artist AS item) WHERE item IS NOT NULL; DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT NEW.artist AS item));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT NEW.artist AS item) WHERE item IS NOT NULL; END;
-- trigger artist_owed_numbers_update
CREATE TRIGGER artist_owed_numbers_update AFTER UPDATE ON artist_numbers WHEN OLD.key IS NOT NEW.key OR OLD.number IS NOT NEW.number BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT NEW.artist AS item));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT NEW.artist AS item) WHERE item IS NOT NULL; END;
-- trigger artist_owed_references_delete
CREATE TRIGGER artist_owed_references_delete AFTER DELETE ON "references" BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT CAST(substr(OLD.subject, 4) AS INTEGER) AS item WHERE OLD.subject GLOB 'ar-[0-9]*' AND NOT substr(OLD.subject, 4) GLOB '*[^0-9]*'));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT CAST(substr(OLD.subject, 4) AS INTEGER) AS item WHERE OLD.subject GLOB 'ar-[0-9]*' AND NOT substr(OLD.subject, 4) GLOB '*[^0-9]*') WHERE item IS NOT NULL; END;
-- trigger artist_owed_references_insert
CREATE TRIGGER artist_owed_references_insert AFTER INSERT ON "references" BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT CAST(substr(NEW.subject, 4) AS INTEGER) AS item WHERE NEW.subject GLOB 'ar-[0-9]*' AND NOT substr(NEW.subject, 4) GLOB '*[^0-9]*'));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT CAST(substr(NEW.subject, 4) AS INTEGER) AS item WHERE NEW.subject GLOB 'ar-[0-9]*' AND NOT substr(NEW.subject, 4) GLOB '*[^0-9]*') WHERE item IS NOT NULL; END;
-- trigger artist_owed_references_update
CREATE TRIGGER artist_owed_references_update AFTER UPDATE ON "references" WHEN OLD.subject IS NOT NEW.subject OR OLD.value IS NOT NEW.value OR OLD.how IS NOT NEW.how BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT CAST(substr(OLD.subject, 4) AS INTEGER) AS item WHERE OLD.subject GLOB 'ar-[0-9]*' AND NOT substr(OLD.subject, 4) GLOB '*[^0-9]*'));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT CAST(substr(OLD.subject, 4) AS INTEGER) AS item WHERE OLD.subject GLOB 'ar-[0-9]*' AND NOT substr(OLD.subject, 4) GLOB '*[^0-9]*') WHERE item IS NOT NULL; DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT CAST(substr(NEW.subject, 4) AS INTEGER) AS item WHERE NEW.subject GLOB 'ar-[0-9]*' AND NOT substr(NEW.subject, 4) GLOB '*[^0-9]*'));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT CAST(substr(NEW.subject, 4) AS INTEGER) AS item WHERE NEW.subject GLOB 'ar-[0-9]*' AND NOT substr(NEW.subject, 4) GLOB '*[^0-9]*') WHERE item IS NOT NULL; END;
-- trigger artist_owed_relations_delete
CREATE TRIGGER artist_owed_relations_delete AFTER DELETE ON artist_relations BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT OLD.artist AS item));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT OLD.artist AS item) WHERE item IS NOT NULL; END;
-- trigger artist_owed_relations_insert
CREATE TRIGGER artist_owed_relations_insert AFTER INSERT ON artist_relations BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT NEW.artist AS item));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT NEW.artist AS item) WHERE item IS NOT NULL; END;
-- trigger artist_owed_relations_update
CREATE TRIGGER artist_owed_relations_update AFTER UPDATE ON artist_relations WHEN OLD.artist IS NOT NEW.artist OR OLD.ref IS NOT NEW.ref OR OLD.name IS NOT NEW.name OR OLD.past IS NOT NEW.past BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT OLD.artist AS item));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT OLD.artist AS item) WHERE item IS NOT NULL; DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT NEW.artist AS item));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT NEW.artist AS item) WHERE item IS NOT NULL; END;
-- trigger artist_owed_rows_delete
CREATE TRIGGER artist_owed_rows_delete AFTER DELETE ON artist_rows BEGIN DELETE FROM artist_owed WHERE artist = OLD.artist; INSERT INTO artist_owed (artist) VALUES (OLD.artist); END;
-- trigger artist_owed_rows_insert
CREATE TRIGGER artist_owed_rows_insert AFTER INSERT ON artist_rows BEGIN DELETE FROM artist_owed WHERE artist = NEW.artist; INSERT INTO artist_owed (artist) VALUES (NEW.artist); END;
-- trigger artist_owed_said_delete
CREATE TRIGGER artist_owed_said_delete AFTER DELETE ON artist_said BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT OLD.artist AS item));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT OLD.artist AS item) WHERE item IS NOT NULL; END;
-- trigger artist_owed_said_insert
CREATE TRIGGER artist_owed_said_insert AFTER INSERT ON artist_said BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT NEW.artist AS item));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT NEW.artist AS item) WHERE item IS NOT NULL; END;
-- trigger artist_owed_said_update
CREATE TRIGGER artist_owed_said_update AFTER UPDATE ON artist_said WHEN OLD.name IS NOT NEW.name OR OLD.at IS NOT NEW.at BEGIN DELETE FROM artist_owed WHERE artist IN (SELECT item FROM (SELECT NEW.artist AS item));
         INSERT INTO artist_owed (artist) SELECT DISTINCT item FROM (SELECT NEW.artist AS item) WHERE item IS NOT NULL; END;
-- trigger changed_analysis_delete
CREATE TRIGGER changed_analysis_delete AFTER DELETE ON analysis BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT OLD.folder AS folder, OLD.rel AS rel));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT OLD.folder AS folder, OLD.rel AS rel) WHERE rel IS NOT NULL; END;
-- trigger changed_analysis_insert
CREATE TRIGGER changed_analysis_insert AFTER INSERT ON analysis BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel) WHERE rel IS NOT NULL; END;
-- trigger changed_analysis_update
CREATE TRIGGER changed_analysis_update AFTER UPDATE ON analysis WHEN OLD.track_gain_db IS NOT NEW.track_gain_db OR OLD.track_peak IS NOT NEW.track_peak OR OLD.bpm IS NOT NEW.bpm OR OLD.duration_secs IS NOT NEW.duration_secs OR OLD.complete IS NOT NEW.complete OR OLD.size IS NOT NEW.size OR OLD.mtime IS NOT NEW.mtime BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel) WHERE rel IS NOT NULL; END;
-- trigger changed_credit_extra_delete
CREATE TRIGGER changed_credit_extra_delete AFTER DELETE ON record_credit_extra WHEN 1 BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_credit_extra_insert
CREATE TRIGGER changed_credit_extra_insert AFTER INSERT ON record_credit_extra WHEN 1 BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_credit_extra_update
CREATE TRIGGER changed_credit_extra_update AFTER UPDATE ON record_credit_extra WHEN (1) OR (1) BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)) WHERE rel IS NOT NULL; DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_credit_hand_delete
CREATE TRIGGER changed_credit_hand_delete AFTER DELETE ON record_credit_hand WHEN 1 BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_credit_hand_insert
CREATE TRIGGER changed_credit_hand_insert AFTER INSERT ON record_credit_hand WHEN 1 BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_credit_hand_update
CREATE TRIGGER changed_credit_hand_update AFTER UPDATE ON record_credit_hand WHEN (1) OR (1) BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)) WHERE rel IS NOT NULL; DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_credits_delete
CREATE TRIGGER changed_credits_delete AFTER DELETE ON credits WHEN 1 BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_credits_insert
CREATE TRIGGER changed_credits_insert AFTER INSERT ON credits WHEN 1 BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_credits_update
CREATE TRIGGER changed_credits_update AFTER UPDATE ON credits WHEN (1) OR (1) BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)) WHERE rel IS NOT NULL; DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_facts_delete
CREATE TRIGGER changed_facts_delete AFTER DELETE ON facts WHEN 1 BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_facts_insert
CREATE TRIGGER changed_facts_insert AFTER INSERT ON facts WHEN 1 BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_facts_update
CREATE TRIGGER changed_facts_update AFTER UPDATE ON facts WHEN (1) OR (1) BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)) WHERE rel IS NOT NULL; DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_files_delete
CREATE TRIGGER changed_files_delete AFTER DELETE ON files BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT OLD.folder AS folder, OLD.rel AS rel));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT OLD.folder AS folder, OLD.rel AS rel) WHERE rel IS NOT NULL; DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track = OLD.track));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track = OLD.track) WHERE rel IS NOT NULL; END;
-- trigger changed_files_insert
CREATE TRIGGER changed_files_insert AFTER INSERT ON files BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel) WHERE rel IS NOT NULL; DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track = NEW.track));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track = NEW.track) WHERE rel IS NOT NULL; END;
-- trigger changed_files_update
CREATE TRIGGER changed_files_update AFTER UPDATE ON files WHEN OLD.folder IS NOT NEW.folder OR OLD.rel IS NOT NEW.rel OR OLD.track IS NOT NEW.track OR OLD.state IS NOT NEW.state OR OLD.format IS NOT NEW.format OR OLD.bitrate IS NOT NEW.bitrate OR OLD.duration_ms IS NOT NEW.duration_ms OR OLD.gone_at IS NOT NEW.gone_at OR OLD.trashed IS NOT NEW.trashed OR OLD.bits IS NOT NEW.bits OR OLD.rate IS NOT NEW.rate OR OLD.came IS NOT NEW.came OR OLD.size IS NOT NEW.size OR OLD.mtime IS NOT NEW.mtime BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT OLD.folder AS folder, OLD.rel AS rel));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT OLD.folder AS folder, OLD.rel AS rel) WHERE rel IS NOT NULL; DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel) WHERE rel IS NOT NULL; DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track = OLD.track));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track = OLD.track) WHERE rel IS NOT NULL; DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track = NEW.track));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track = NEW.track) WHERE rel IS NOT NULL; END;
-- trigger changed_placements_delete
CREATE TRIGGER changed_placements_delete AFTER DELETE ON placements BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE folder = OLD.folder AND (rel = OLD.path OR substr(rel, 1, length(OLD.path) + 1) = OLD.path || '/')));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE folder = OLD.folder AND (rel = OLD.path OR substr(rel, 1, length(OLD.path) + 1) = OLD.path || '/')) WHERE rel IS NOT NULL; END;
-- trigger changed_placements_insert
CREATE TRIGGER changed_placements_insert AFTER INSERT ON placements BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE folder = NEW.folder AND (rel = NEW.path OR substr(rel, 1, length(NEW.path) + 1) = NEW.path || '/')));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE folder = NEW.folder AND (rel = NEW.path OR substr(rel, 1, length(NEW.path) + 1) = NEW.path || '/')) WHERE rel IS NOT NULL; END;
-- trigger changed_placements_update
CREATE TRIGGER changed_placements_update AFTER UPDATE ON placements WHEN OLD.folder IS NOT NEW.folder OR OLD.path IS NOT NEW.path OR OLD.track IS NOT NEW.track OR OLD.disc IS NOT NEW.disc OR OLD.number IS NOT NEW.number OR OLD.size IS NOT NEW.size OR OLD.mtime IS NOT NEW.mtime BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE folder = OLD.folder AND (rel = OLD.path OR substr(rel, 1, length(OLD.path) + 1) = OLD.path || '/')));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE folder = OLD.folder AND (rel = OLD.path OR substr(rel, 1, length(OLD.path) + 1) = OLD.path || '/')) WHERE rel IS NOT NULL; DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE folder = NEW.folder AND (rel = NEW.path OR substr(rel, 1, length(NEW.path) + 1) = NEW.path || '/')));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE folder = NEW.folder AND (rel = NEW.path OR substr(rel, 1, length(NEW.path) + 1) = NEW.path || '/')) WHERE rel IS NOT NULL; END;
-- trigger changed_record_artists_delete
CREATE TRIGGER changed_record_artists_delete AFTER DELETE ON record_artists WHEN OLD.how IS NOT 'files' BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_record_artists_insert
CREATE TRIGGER changed_record_artists_insert AFTER INSERT ON record_artists WHEN NEW.how IS NOT 'files' BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_record_artists_update
CREATE TRIGGER changed_record_artists_update AFTER UPDATE ON record_artists WHEN (OLD.how IS NOT 'files') OR (NEW.how IS NOT 'files') BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)) WHERE rel IS NOT NULL; DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_record_labels_delete
CREATE TRIGGER changed_record_labels_delete AFTER DELETE ON record_labels WHEN OLD.how IS NOT 'files' BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_record_labels_insert
CREATE TRIGGER changed_record_labels_insert AFTER INSERT ON record_labels WHEN NEW.how IS NOT 'files' BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_record_labels_update
CREATE TRIGGER changed_record_labels_update AFTER UPDATE ON record_labels WHEN (OLD.how IS NOT 'files') OR (NEW.how IS NOT 'files') BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)) WHERE rel IS NOT NULL; DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_reference_tracks_delete
CREATE TRIGGER changed_reference_tracks_delete AFTER DELETE ON reference_tracks WHEN 1 BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_reference_tracks_insert
CREATE TRIGGER changed_reference_tracks_insert AFTER INSERT ON reference_tracks WHEN 1 BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_reference_tracks_update
CREATE TRIGGER changed_reference_tracks_update AFTER UPDATE ON reference_tracks WHEN (1) OR (1) BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = OLD.record)) WHERE rel IS NOT NULL; DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = NEW.record)) WHERE rel IS NOT NULL; END;
-- trigger changed_references_delete
CREATE TRIGGER changed_references_delete AFTER DELETE ON "references" WHEN OLD.subject LIKE 'al-%' BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = CAST(substr(OLD.subject, 4) AS INTEGER))));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = CAST(substr(OLD.subject, 4) AS INTEGER))) WHERE rel IS NOT NULL; END;
-- trigger changed_references_insert
CREATE TRIGGER changed_references_insert AFTER INSERT ON "references" WHEN NEW.subject LIKE 'al-%' BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = CAST(substr(NEW.subject, 4) AS INTEGER))));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = CAST(substr(NEW.subject, 4) AS INTEGER))) WHERE rel IS NOT NULL; END;
-- trigger changed_references_update
CREATE TRIGGER changed_references_update AFTER UPDATE ON "references" WHEN OLD.subject LIKE 'al-%' OR NEW.subject LIKE 'al-%' BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = CAST(substr(OLD.subject, 4) AS INTEGER))));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = CAST(substr(OLD.subject, 4) AS INTEGER))) WHERE rel IS NOT NULL; DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = CAST(substr(NEW.subject, 4) AS INTEGER))));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track IN (SELECT id FROM tracks WHERE record = CAST(substr(NEW.subject, 4) AS INTEGER))) WHERE rel IS NOT NULL; END;
-- trigger changed_shape_delete
CREATE TRIGGER changed_shape_delete AFTER DELETE ON analysis_shape BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT OLD.folder AS folder, OLD.rel AS rel));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT OLD.folder AS folder, OLD.rel AS rel) WHERE rel IS NOT NULL; END;
-- trigger changed_shape_insert
CREATE TRIGGER changed_shape_insert AFTER INSERT ON analysis_shape BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel) WHERE rel IS NOT NULL; END;
-- trigger changed_shape_update
CREATE TRIGGER changed_shape_update AFTER UPDATE ON analysis_shape WHEN OLD.blocks IS NOT NEW.blocks BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel) WHERE rel IS NOT NULL; END;
-- trigger changed_tags_delete
CREATE TRIGGER changed_tags_delete AFTER DELETE ON tags BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT OLD.folder AS folder, OLD.rel AS rel));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT OLD.folder AS folder, OLD.rel AS rel) WHERE rel IS NOT NULL; END;
-- trigger changed_tags_insert
CREATE TRIGGER changed_tags_insert AFTER INSERT ON tags BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel) WHERE rel IS NOT NULL; END;
-- trigger changed_tags_update
CREATE TRIGGER changed_tags_update AFTER UPDATE ON tags WHEN OLD.name IS NOT NEW.name OR OLD.value IS NOT NEW.value BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT NEW.folder AS folder, NEW.rel AS rel) WHERE rel IS NOT NULL; END;
-- trigger changed_tracks_delete
CREATE TRIGGER changed_tracks_delete AFTER DELETE ON tracks BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track = OLD.id));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track = OLD.id) WHERE rel IS NOT NULL; END;
-- trigger changed_tracks_update
CREATE TRIGGER changed_tracks_update AFTER UPDATE ON tracks WHEN OLD.born IS NOT NEW.born OR OLD.record IS NOT NEW.record OR OLD.disc IS NOT NEW.disc OR OLD.number IS NOT NEW.number OR OLD.retired_at IS NOT NEW.retired_at BEGIN DELETE FROM changed_files WHERE (folder, rel) IN (SELECT folder, rel FROM (SELECT folder, rel FROM files WHERE track = NEW.id));
         INSERT INTO changed_files (folder, rel) SELECT DISTINCT folder, rel FROM (SELECT folder, rel FROM files WHERE track = NEW.id) WHERE rel IS NOT NULL; END;
-- trigger index_analysis_delete
CREATE TRIGGER index_analysis_delete AFTER DELETE ON analysis BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT track AS item FROM files WHERE folder = OLD.folder AND rel = OLD.rel));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT track AS item FROM files WHERE folder = OLD.folder AND rel = OLD.rel) WHERE item IS NOT NULL; END;
-- trigger index_analysis_insert
CREATE TRIGGER index_analysis_insert AFTER INSERT ON analysis BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT track AS item FROM files WHERE folder = NEW.folder AND rel = NEW.rel));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT track AS item FROM files WHERE folder = NEW.folder AND rel = NEW.rel) WHERE item IS NOT NULL; END;
-- trigger index_analysis_update
CREATE TRIGGER index_analysis_update AFTER UPDATE ON analysis WHEN OLD.bpm IS NOT NEW.bpm OR OLD.four IS NOT NEW.four OR OLD.complete IS NOT NEW.complete OR OLD.size IS NOT NEW.size OR OLD.mtime IS NOT NEW.mtime BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT track AS item FROM files WHERE folder = NEW.folder AND rel = NEW.rel));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT track AS item FROM files WHERE folder = NEW.folder AND rel = NEW.rel) WHERE item IS NOT NULL; END;
-- trigger index_artists_insert
CREATE TRIGGER index_artists_insert AFTER INSERT ON artists WHEN EXISTS (SELECT 1 FROM record_artists ra JOIN tracks t ON t.record = ra.record WHERE ra.artist = NEW.id) BEGIN DELETE FROM index_log WHERE kind = 'artist' AND item IN (SELECT item FROM (SELECT NEW.id AS item));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'artist', item FROM (SELECT NEW.id AS item) WHERE item IS NOT NULL; END;
-- trigger index_artists_update
CREATE TRIGGER index_artists_update AFTER UPDATE ON artists WHEN (OLD.name IS NOT NEW.name OR OLD.sort IS NOT NEW.sort OR OLD.key IS NOT NEW.key) AND EXISTS (SELECT 1 FROM record_artists ra JOIN tracks t ON t.record = ra.record WHERE ra.artist = NEW.id) BEGIN DELETE FROM index_log WHERE kind = 'artist' AND item IN (SELECT item FROM (SELECT NEW.id AS item));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'artist', item FROM (SELECT NEW.id AS item) WHERE item IS NOT NULL; END;
-- trigger index_beats_delete
CREATE TRIGGER index_beats_delete AFTER DELETE ON beat_this BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT track AS item FROM files WHERE folder = OLD.folder AND rel = OLD.rel));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT track AS item FROM files WHERE folder = OLD.folder AND rel = OLD.rel) WHERE item IS NOT NULL; END;
-- trigger index_beats_insert
CREATE TRIGGER index_beats_insert AFTER INSERT ON beat_this BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT track AS item FROM files WHERE folder = NEW.folder AND rel = NEW.rel));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT track AS item FROM files WHERE folder = NEW.folder AND rel = NEW.rel) WHERE item IS NOT NULL; END;
-- trigger index_beats_update
CREATE TRIGGER index_beats_update AFTER UPDATE ON beat_this WHEN OLD.meter IS NOT NEW.meter OR OLD.size IS NOT NEW.size OR OLD.mtime IS NOT NEW.mtime BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT track AS item FROM files WHERE folder = NEW.folder AND rel = NEW.rel));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT track AS item FROM files WHERE folder = NEW.folder AND rel = NEW.rel) WHERE item IS NOT NULL; END;
-- trigger index_files_delete
CREATE TRIGGER index_files_delete AFTER DELETE ON files BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT OLD.track AS item));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT OLD.track AS item) WHERE item IS NOT NULL; END;
-- trigger index_files_insert
CREATE TRIGGER index_files_insert AFTER INSERT ON files BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT NEW.track AS item));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT NEW.track AS item) WHERE item IS NOT NULL; END;
-- trigger index_files_update
CREATE TRIGGER index_files_update AFTER UPDATE ON files WHEN OLD.folder IS NOT NEW.folder OR OLD.rel IS NOT NEW.rel OR OLD.track IS NOT NEW.track OR OLD.state IS NOT NEW.state OR OLD.format IS NOT NEW.format OR OLD.bitrate IS NOT NEW.bitrate OR OLD.duration_ms IS NOT NEW.duration_ms OR OLD.gone_at IS NOT NEW.gone_at OR OLD.trashed IS NOT NEW.trashed OR OLD.bits IS NOT NEW.bits OR OLD.rate IS NOT NEW.rate OR OLD.came IS NOT NEW.came OR OLD.size IS NOT NEW.size BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT OLD.track AS item UNION SELECT NEW.track));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT OLD.track AS item UNION SELECT NEW.track) WHERE item IS NOT NULL; END;
-- trigger index_folders_delete
CREATE TRIGGER index_folders_delete AFTER DELETE ON folders BEGIN DELETE FROM index_log WHERE kind = 'library' AND item IN (SELECT item FROM (SELECT OLD.id AS item WHERE OLD.id >= 0));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'library', item FROM (SELECT OLD.id AS item WHERE OLD.id >= 0) WHERE item IS NOT NULL; END;
-- trigger index_folders_insert
CREATE TRIGGER index_folders_insert AFTER INSERT ON folders BEGIN DELETE FROM index_log WHERE kind = 'library' AND item IN (SELECT item FROM (SELECT NEW.id AS item WHERE NEW.id >= 0));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'library', item FROM (SELECT NEW.id AS item WHERE NEW.id >= 0) WHERE item IS NOT NULL; END;
-- trigger index_folders_update
CREATE TRIGGER index_folders_update AFTER UPDATE ON folders WHEN OLD.id IS NOT NEW.id OR OLD.path IS NOT NEW.path BEGIN DELETE FROM index_log WHERE kind = 'library' AND item IN (SELECT item FROM (SELECT OLD.id AS item WHERE OLD.id >= 0));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'library', item FROM (SELECT OLD.id AS item WHERE OLD.id >= 0) WHERE item IS NOT NULL; DELETE FROM index_log WHERE kind = 'library' AND item IN (SELECT item FROM (SELECT NEW.id AS item WHERE NEW.id >= 0));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'library', item FROM (SELECT NEW.id AS item WHERE NEW.id >= 0) WHERE item IS NOT NULL; END;
-- trigger index_muse_delete
CREATE TRIGGER index_muse_delete AFTER DELETE ON audiomuse BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT OLD.track AS item));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT OLD.track AS item) WHERE item IS NOT NULL; DELETE FROM index_log WHERE kind = 'sound' AND item IN (SELECT item FROM (SELECT OLD.track AS item));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'sound', item FROM (SELECT OLD.track AS item) WHERE item IS NOT NULL; END;
-- trigger index_muse_insert
CREATE TRIGGER index_muse_insert AFTER INSERT ON audiomuse BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT NEW.track AS item));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT NEW.track AS item) WHERE item IS NOT NULL; DELETE FROM index_log WHERE kind = 'sound' AND item IN (SELECT item FROM (SELECT NEW.track AS item));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'sound', item FROM (SELECT NEW.track AS item) WHERE item IS NOT NULL; END;
-- trigger index_muse_update
CREATE TRIGGER index_muse_update AFTER UPDATE ON audiomuse WHEN OLD.track IS NOT NEW.track OR OLD.energy IS NOT NEW.energy OR OLD.key IS NOT NEW.key OR OLD.style IS NOT NEW.style OR OLD.moods IS NOT NEW.moods OR OLD.embedding IS NOT NEW.embedding BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT OLD.track AS item UNION SELECT NEW.track));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT OLD.track AS item UNION SELECT NEW.track) WHERE item IS NOT NULL; DELETE FROM index_log WHERE kind = 'sound' AND item IN (SELECT item FROM (SELECT OLD.track AS item UNION SELECT NEW.track));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'sound', item FROM (SELECT OLD.track AS item UNION SELECT NEW.track) WHERE item IS NOT NULL; END;
-- trigger index_records_insert
CREATE TRIGGER index_records_insert AFTER INSERT ON records WHEN EXISTS (SELECT 1 FROM tracks WHERE record = NEW.id) BEGIN DELETE FROM index_log WHERE kind = 'record' AND item IN (SELECT item FROM (SELECT NEW.id AS item));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'record', item FROM (SELECT NEW.id AS item) WHERE item IS NOT NULL; END;
-- trigger index_records_update
CREATE TRIGGER index_records_update AFTER UPDATE ON records WHEN (OLD.retired_at IS NOT NEW.retired_at OR OLD.title IS NOT NEW.title OR OLD.artist IS NOT NEW.artist OR OLD.year IS NOT NEW.year OR OLD.kind IS NOT NEW.kind) AND EXISTS (SELECT 1 FROM tracks WHERE record = NEW.id) BEGIN DELETE FROM index_log WHERE kind = 'record' AND item IN (SELECT item FROM (SELECT NEW.id AS item));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'record', item FROM (SELECT NEW.id AS item) WHERE item IS NOT NULL; END;
-- trigger index_tags_delete
CREATE TRIGGER index_tags_delete AFTER DELETE ON tags BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT track AS item FROM files WHERE folder = OLD.folder AND rel = OLD.rel));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT track AS item FROM files WHERE folder = OLD.folder AND rel = OLD.rel) WHERE item IS NOT NULL; END;
-- trigger index_tags_insert
CREATE TRIGGER index_tags_insert AFTER INSERT ON tags BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT track AS item FROM files WHERE folder = NEW.folder AND rel = NEW.rel));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT track AS item FROM files WHERE folder = NEW.folder AND rel = NEW.rel) WHERE item IS NOT NULL; END;
-- trigger index_tags_update
CREATE TRIGGER index_tags_update AFTER UPDATE ON tags WHEN OLD.name IS NOT NEW.name OR OLD.value IS NOT NEW.value BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT track AS item FROM files WHERE folder = NEW.folder AND rel = NEW.rel));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT track AS item FROM files WHERE folder = NEW.folder AND rel = NEW.rel) WHERE item IS NOT NULL; END;
-- trigger index_tracks_update
CREATE TRIGGER index_tracks_update AFTER UPDATE ON tracks WHEN OLD.born IS NOT NEW.born OR OLD.record IS NOT NEW.record OR OLD.disc IS NOT NEW.disc OR OLD.number IS NOT NEW.number OR OLD.retired_at IS NOT NEW.retired_at BEGIN DELETE FROM index_log WHERE kind = 'track' AND item IN (SELECT item FROM (SELECT NEW.id AS item));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'track', item FROM (SELECT NEW.id AS item) WHERE item IS NOT NULL; DELETE FROM index_log WHERE kind = 'record' AND item IN (SELECT item FROM (SELECT OLD.record AS item UNION SELECT NEW.record));
         INSERT INTO index_log (kind, item) SELECT DISTINCT 'record', item FROM (SELECT OLD.record AS item UNION SELECT NEW.record) WHERE item IS NOT NULL; END;
-- trigger label_owed_labels_delete
CREATE TRIGGER label_owed_labels_delete AFTER DELETE ON labels BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT OLD.id AS item));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT OLD.id AS item) WHERE item IS NOT NULL; END;
-- trigger label_owed_labels_insert
CREATE TRIGGER label_owed_labels_insert AFTER INSERT ON labels BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT NEW.id AS item));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT NEW.id AS item) WHERE item IS NOT NULL; END;
-- trigger label_owed_labels_update
CREATE TRIGGER label_owed_labels_update AFTER UPDATE ON labels WHEN OLD.name IS NOT NEW.name OR OLD.key IS NOT NEW.key OR OLD.merged_into IS NOT NEW.merged_into BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT NEW.id AS item));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT NEW.id AS item) WHERE item IS NOT NULL; END;
-- trigger label_owed_numbers_update
CREATE TRIGGER label_owed_numbers_update AFTER UPDATE ON label_numbers WHEN OLD.key IS NOT NEW.key OR OLD.number IS NOT NEW.number BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT NEW.label AS item));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT NEW.label AS item) WHERE item IS NOT NULL; END;
-- trigger label_owed_reads_delete
CREATE TRIGGER label_owed_reads_delete AFTER DELETE ON label_reads BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT OLD.label AS item));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT OLD.label AS item) WHERE item IS NOT NULL; END;
-- trigger label_owed_reads_insert
CREATE TRIGGER label_owed_reads_insert AFTER INSERT ON label_reads BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT NEW.label AS item));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT NEW.label AS item) WHERE item IS NOT NULL; END;
-- trigger label_owed_reads_update
CREATE TRIGGER label_owed_reads_update AFTER UPDATE ON label_reads WHEN OLD.at IS NOT NEW.at OR OLD.next IS NOT NEW.next BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT NEW.label AS item));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT NEW.label AS item) WHERE item IS NOT NULL; END;
-- trigger label_owed_references_delete
CREATE TRIGGER label_owed_references_delete AFTER DELETE ON "references" BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT CAST(substr(OLD.subject, 4) AS INTEGER) AS item WHERE OLD.subject GLOB 'la-[0-9]*' AND NOT substr(OLD.subject, 4) GLOB '*[^0-9]*'));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT CAST(substr(OLD.subject, 4) AS INTEGER) AS item WHERE OLD.subject GLOB 'la-[0-9]*' AND NOT substr(OLD.subject, 4) GLOB '*[^0-9]*') WHERE item IS NOT NULL; END;
-- trigger label_owed_references_insert
CREATE TRIGGER label_owed_references_insert AFTER INSERT ON "references" BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT CAST(substr(NEW.subject, 4) AS INTEGER) AS item WHERE NEW.subject GLOB 'la-[0-9]*' AND NOT substr(NEW.subject, 4) GLOB '*[^0-9]*'));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT CAST(substr(NEW.subject, 4) AS INTEGER) AS item WHERE NEW.subject GLOB 'la-[0-9]*' AND NOT substr(NEW.subject, 4) GLOB '*[^0-9]*') WHERE item IS NOT NULL; END;
-- trigger label_owed_references_update
CREATE TRIGGER label_owed_references_update AFTER UPDATE ON "references" WHEN OLD.subject IS NOT NEW.subject OR OLD.value IS NOT NEW.value OR OLD.how IS NOT NEW.how BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT CAST(substr(OLD.subject, 4) AS INTEGER) AS item WHERE OLD.subject GLOB 'la-[0-9]*' AND NOT substr(OLD.subject, 4) GLOB '*[^0-9]*'));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT CAST(substr(OLD.subject, 4) AS INTEGER) AS item WHERE OLD.subject GLOB 'la-[0-9]*' AND NOT substr(OLD.subject, 4) GLOB '*[^0-9]*') WHERE item IS NOT NULL; DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT CAST(substr(NEW.subject, 4) AS INTEGER) AS item WHERE NEW.subject GLOB 'la-[0-9]*' AND NOT substr(NEW.subject, 4) GLOB '*[^0-9]*'));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT CAST(substr(NEW.subject, 4) AS INTEGER) AS item WHERE NEW.subject GLOB 'la-[0-9]*' AND NOT substr(NEW.subject, 4) GLOB '*[^0-9]*') WHERE item IS NOT NULL; END;
-- trigger label_owed_rows_delete
CREATE TRIGGER label_owed_rows_delete AFTER DELETE ON label_rows BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT OLD.label AS item));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT OLD.label AS item) WHERE item IS NOT NULL; END;
-- trigger label_owed_rows_insert
CREATE TRIGGER label_owed_rows_insert AFTER INSERT ON label_rows BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT NEW.label AS item));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT NEW.label AS item) WHERE item IS NOT NULL; END;
-- trigger label_owed_said_insert
CREATE TRIGGER label_owed_said_insert AFTER INSERT ON label_said BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT NEW.label AS item));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT NEW.label AS item) WHERE item IS NOT NULL; END;
-- trigger label_owed_ties_delete
CREATE TRIGGER label_owed_ties_delete AFTER DELETE ON record_labels BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT OLD.label AS item));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT OLD.label AS item) WHERE item IS NOT NULL; INSERT OR REPLACE INTO labels_bare (label, since) SELECT OLD.label, CAST(strftime('%s', 'now') AS INTEGER)
                 WHERE NOT EXISTS (SELECT 1 FROM record_labels WHERE label = OLD.label); END;
-- trigger label_owed_ties_insert
CREATE TRIGGER label_owed_ties_insert AFTER INSERT ON record_labels BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT NEW.label AS item));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT NEW.label AS item) WHERE item IS NOT NULL; DELETE FROM labels_bare WHERE label = NEW.label; END;
-- trigger label_owed_ties_update
CREATE TRIGGER label_owed_ties_update AFTER UPDATE ON record_labels WHEN OLD.label IS NOT NEW.label OR OLD.record IS NOT NEW.record OR OLD.catno IS NOT NEW.catno BEGIN DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT OLD.label AS item));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT OLD.label AS item) WHERE item IS NOT NULL; DELETE FROM label_owed WHERE label IN (SELECT item FROM (SELECT NEW.label AS item));
         INSERT INTO label_owed (label) SELECT DISTINCT item FROM (SELECT NEW.label AS item) WHERE item IS NOT NULL; INSERT OR REPLACE INTO labels_bare (label, since) SELECT OLD.label, CAST(strftime('%s', 'now') AS INTEGER)
                 WHERE NOT EXISTS (SELECT 1 FROM record_labels WHERE label = OLD.label); DELETE FROM labels_bare WHERE label = NEW.label; END;
-- trigger owed_bandcamp_pages_insert
CREATE TRIGGER owed_bandcamp_pages_insert AFTER INSERT ON bandcamp_pages BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT CAST(substr(r.subject, 4) AS INTEGER) AS item FROM "references" r WHERE r.source = 'bandcamp' AND r.kind = 'album' AND r.value = NEW.page AND r.subject GLOB 'al-[0-9]*' AND NOT substr(r.subject, 4) GLOB '*[^0-9]*'));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT CAST(substr(r.subject, 4) AS INTEGER) AS item FROM "references" r WHERE r.source = 'bandcamp' AND r.kind = 'album' AND r.value = NEW.page AND r.subject GLOB 'al-[0-9]*' AND NOT substr(r.subject, 4) GLOB '*[^0-9]*') WHERE item IS NOT NULL; END;
-- trigger owed_bandcamp_pages_update
CREATE TRIGGER owed_bandcamp_pages_update AFTER UPDATE ON bandcamp_pages WHEN OLD.streamable IS NOT NEW.streamable BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT CAST(substr(r.subject, 4) AS INTEGER) AS item FROM "references" r WHERE r.source = 'bandcamp' AND r.kind = 'album' AND r.value = NEW.page AND r.subject GLOB 'al-[0-9]*' AND NOT substr(r.subject, 4) GLOB '*[^0-9]*'));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT CAST(substr(r.subject, 4) AS INTEGER) AS item FROM "references" r WHERE r.source = 'bandcamp' AND r.kind = 'album' AND r.value = NEW.page AND r.subject GLOB 'al-[0-9]*' AND NOT substr(r.subject, 4) GLOB '*[^0-9]*') WHERE item IS NOT NULL; END;
-- trigger owed_credits_delete
CREATE TRIGGER owed_credits_delete AFTER DELETE ON credits BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT OLD.record AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT OLD.record AS item) WHERE item IS NOT NULL; END;
-- trigger owed_credits_insert
CREATE TRIGGER owed_credits_insert AFTER INSERT ON credits BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT NEW.record AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT NEW.record AS item) WHERE item IS NOT NULL; END;
-- trigger owed_credits_update
CREATE TRIGGER owed_credits_update AFTER UPDATE ON credits WHEN OLD.source IS NOT NEW.source OR OLD.ref IS NOT NEW.ref OR OLD.n IS NOT NEW.n OR OLD.track IS NOT NEW.track OR OLD.tracks_said IS NOT NEW.tracks_said OR OLD.person IS NOT NEW.person OR OLD.name IS NOT NEW.name OR OLD.credited_as IS NOT NEW.credited_as OR OLD.word IS NOT NEW.word OR OLD.attributes IS NOT NEW.attributes OR OLD.phrase IS NOT NEW.phrase OR OLD.guess IS NOT NEW.guess OR OLD.record IS NOT NEW.record BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT OLD.record AS item UNION SELECT NEW.record));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT OLD.record AS item UNION SELECT NEW.record) WHERE item IS NOT NULL; END;
-- trigger owed_facts_delete
CREATE TRIGGER owed_facts_delete AFTER DELETE ON facts BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT OLD.record AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT OLD.record AS item) WHERE item IS NOT NULL; END;
-- trigger owed_facts_insert
CREATE TRIGGER owed_facts_insert AFTER INSERT ON facts BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT NEW.record AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT NEW.record AS item) WHERE item IS NOT NULL; END;
-- trigger owed_facts_update
CREATE TRIGGER owed_facts_update AFTER UPDATE ON facts WHEN OLD.fact IS NOT NEW.fact OR OLD.source IS NOT NEW.source OR OLD.ref IS NOT NEW.ref OR OLD.value IS NOT NEW.value OR OLD.record IS NOT NEW.record BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT OLD.record AS item UNION SELECT NEW.record));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT OLD.record AS item UNION SELECT NEW.record) WHERE item IS NOT NULL; END;
-- trigger owed_files_delete
CREATE TRIGGER owed_files_delete AFTER DELETE ON files BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT record AS item FROM tracks WHERE id = OLD.track));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT record AS item FROM tracks WHERE id = OLD.track) WHERE item IS NOT NULL; END;
-- trigger owed_files_insert
CREATE TRIGGER owed_files_insert AFTER INSERT ON files BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT record AS item FROM tracks WHERE id = NEW.track));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT record AS item FROM tracks WHERE id = NEW.track) WHERE item IS NOT NULL; END;
-- trigger owed_files_update
CREATE TRIGGER owed_files_update AFTER UPDATE ON files WHEN OLD.folder IS NOT NEW.folder OR OLD.rel IS NOT NEW.rel OR OLD.track IS NOT NEW.track OR OLD.format IS NOT NEW.format OR OLD.bitrate IS NOT NEW.bitrate OR OLD.duration_ms IS NOT NEW.duration_ms OR OLD.gone_at IS NOT NEW.gone_at OR OLD.trashed IS NOT NEW.trashed OR OLD.size IS NOT NEW.size BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT record AS item FROM tracks WHERE id = OLD.track));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT record AS item FROM tracks WHERE id = OLD.track) WHERE item IS NOT NULL; DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT record AS item FROM tracks WHERE id = NEW.track));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT record AS item FROM tracks WHERE id = NEW.track) WHERE item IS NOT NULL; END;
-- trigger owed_record_artists_delete
CREATE TRIGGER owed_record_artists_delete AFTER DELETE ON record_artists BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT OLD.record AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT OLD.record AS item) WHERE item IS NOT NULL; END;
-- trigger owed_record_artists_insert
CREATE TRIGGER owed_record_artists_insert AFTER INSERT ON record_artists BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT NEW.record AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT NEW.record AS item) WHERE item IS NOT NULL; END;
-- trigger owed_record_artists_update
CREATE TRIGGER owed_record_artists_update AFTER UPDATE ON record_artists WHEN OLD.artist IS NOT NEW.artist OR OLD.position IS NOT NEW.position OR OLD.how IS NOT NEW.how OR OLD.phrase IS NOT NEW.phrase OR OLD.record IS NOT NEW.record BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT OLD.record AS item UNION SELECT NEW.record));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT OLD.record AS item UNION SELECT NEW.record) WHERE item IS NOT NULL; END;
-- trigger owed_record_credit_extra_delete
CREATE TRIGGER owed_record_credit_extra_delete AFTER DELETE ON record_credit_extra BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT OLD.record AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT OLD.record AS item) WHERE item IS NOT NULL; END;
-- trigger owed_record_credit_extra_insert
CREATE TRIGGER owed_record_credit_extra_insert AFTER INSERT ON record_credit_extra BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT NEW.record AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT NEW.record AS item) WHERE item IS NOT NULL; END;
-- trigger owed_record_credit_extra_update
CREATE TRIGGER owed_record_credit_extra_update AFTER UPDATE ON record_credit_extra WHEN OLD.n IS NOT NEW.n OR OLD.after IS NOT NEW.after OR OLD.role IS NOT NEW.role OR OLD.artist IS NOT NEW.artist OR OLD.name IS NOT NEW.name OR OLD.ref IS NOT NEW.ref OR OLD.phrase IS NOT NEW.phrase OR OLD.record IS NOT NEW.record BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT OLD.record AS item UNION SELECT NEW.record));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT OLD.record AS item UNION SELECT NEW.record) WHERE item IS NOT NULL; END;
-- trigger owed_record_labels_delete
CREATE TRIGGER owed_record_labels_delete AFTER DELETE ON record_labels BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT OLD.record AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT OLD.record AS item) WHERE item IS NOT NULL; END;
-- trigger owed_record_labels_insert
CREATE TRIGGER owed_record_labels_insert AFTER INSERT ON record_labels BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT NEW.record AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT NEW.record AS item) WHERE item IS NOT NULL; END;
-- trigger owed_record_labels_update
CREATE TRIGGER owed_record_labels_update AFTER UPDATE ON record_labels WHEN OLD.label IS NOT NEW.label OR OLD.catno IS NOT NEW.catno OR OLD.how IS NOT NEW.how OR OLD.record IS NOT NEW.record BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT OLD.record AS item UNION SELECT NEW.record));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT OLD.record AS item UNION SELECT NEW.record) WHERE item IS NOT NULL; END;
-- trigger owed_records_delete
CREATE TRIGGER owed_records_delete AFTER DELETE ON records BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT OLD.id AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT OLD.id AS item) WHERE item IS NOT NULL; END;
-- trigger owed_records_insert
CREATE TRIGGER owed_records_insert AFTER INSERT ON records BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT NEW.id AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT NEW.id AS item) WHERE item IS NOT NULL; END;
-- trigger owed_records_update
CREATE TRIGGER owed_records_update AFTER UPDATE ON records WHEN OLD.title IS NOT NEW.title OR OLD.artist IS NOT NEW.artist OR OLD.year IS NOT NEW.year OR OLD.kind IS NOT NEW.kind OR OLD.released IS NOT NEW.released OR OLD.genres IS NOT NEW.genres OR OLD.cover IS NOT NEW.cover OR OLD.counting IS NOT NEW.counting OR OLD.counting_ref IS NOT NEW.counting_ref OR OLD.counted_by_hand IS NOT NEW.counted_by_hand OR OLD.checked_by_hand IS NOT NEW.checked_by_hand OR OLD.merged_into IS NOT NEW.merged_into OR OLD.retired_at IS NOT NEW.retired_at BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT NEW.id AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT NEW.id AS item) WHERE item IS NOT NULL; END;
-- trigger owed_reference_tracks_delete
CREATE TRIGGER owed_reference_tracks_delete AFTER DELETE ON reference_tracks BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT OLD.record AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT OLD.record AS item) WHERE item IS NOT NULL; END;
-- trigger owed_reference_tracks_insert
CREATE TRIGGER owed_reference_tracks_insert AFTER INSERT ON reference_tracks BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT NEW.record AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT NEW.record AS item) WHERE item IS NOT NULL; END;
-- trigger owed_reference_tracks_update
CREATE TRIGGER owed_reference_tracks_update AFTER UPDATE ON reference_tracks WHEN OLD.source IS NOT NEW.source OR OLD.kind IS NOT NEW.kind OR OLD.value IS NOT NEW.value OR OLD.tracks IS NOT NEW.tracks OR OLD.record IS NOT NEW.record BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT OLD.record AS item UNION SELECT NEW.record));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT OLD.record AS item UNION SELECT NEW.record) WHERE item IS NOT NULL; END;
-- trigger owed_references_delete
CREATE TRIGGER owed_references_delete AFTER DELETE ON "references" BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT CAST(substr(OLD.subject, 4) AS INTEGER) AS item WHERE OLD.subject GLOB 'al-[0-9]*' AND NOT substr(OLD.subject, 4) GLOB '*[^0-9]*'));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT CAST(substr(OLD.subject, 4) AS INTEGER) AS item WHERE OLD.subject GLOB 'al-[0-9]*' AND NOT substr(OLD.subject, 4) GLOB '*[^0-9]*') WHERE item IS NOT NULL; DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT record AS item FROM credits WHERE source = OLD.source AND person = OLD.value AND OLD.kind = 'artist' AND OLD.subject GLOB 'ar-[0-9]*'));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT record AS item FROM credits WHERE source = OLD.source AND person = OLD.value AND OLD.kind = 'artist' AND OLD.subject GLOB 'ar-[0-9]*') WHERE item IS NOT NULL; END;
-- trigger owed_references_insert
CREATE TRIGGER owed_references_insert AFTER INSERT ON "references" BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT CAST(substr(NEW.subject, 4) AS INTEGER) AS item WHERE NEW.subject GLOB 'al-[0-9]*' AND NOT substr(NEW.subject, 4) GLOB '*[^0-9]*'));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT CAST(substr(NEW.subject, 4) AS INTEGER) AS item WHERE NEW.subject GLOB 'al-[0-9]*' AND NOT substr(NEW.subject, 4) GLOB '*[^0-9]*') WHERE item IS NOT NULL; DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT record AS item FROM credits WHERE source = NEW.source AND person = NEW.value AND NEW.kind = 'artist' AND NEW.subject GLOB 'ar-[0-9]*'));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT record AS item FROM credits WHERE source = NEW.source AND person = NEW.value AND NEW.kind = 'artist' AND NEW.subject GLOB 'ar-[0-9]*') WHERE item IS NOT NULL; END;
-- trigger owed_references_update
CREATE TRIGGER owed_references_update AFTER UPDATE ON "references" WHEN OLD.subject IS NOT NEW.subject OR OLD.value IS NOT NEW.value OR OLD.how IS NOT NEW.how OR OLD.confirmed IS NOT NEW.confirmed BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT CAST(substr(OLD.subject, 4) AS INTEGER) AS item WHERE OLD.subject GLOB 'al-[0-9]*' AND NOT substr(OLD.subject, 4) GLOB '*[^0-9]*'));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT CAST(substr(OLD.subject, 4) AS INTEGER) AS item WHERE OLD.subject GLOB 'al-[0-9]*' AND NOT substr(OLD.subject, 4) GLOB '*[^0-9]*') WHERE item IS NOT NULL; DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT CAST(substr(NEW.subject, 4) AS INTEGER) AS item WHERE NEW.subject GLOB 'al-[0-9]*' AND NOT substr(NEW.subject, 4) GLOB '*[^0-9]*'));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT CAST(substr(NEW.subject, 4) AS INTEGER) AS item WHERE NEW.subject GLOB 'al-[0-9]*' AND NOT substr(NEW.subject, 4) GLOB '*[^0-9]*') WHERE item IS NOT NULL; DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT record AS item FROM credits WHERE source = OLD.source AND person = OLD.value AND OLD.kind = 'artist' AND OLD.subject GLOB 'ar-[0-9]*'));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT record AS item FROM credits WHERE source = OLD.source AND person = OLD.value AND OLD.kind = 'artist' AND OLD.subject GLOB 'ar-[0-9]*') WHERE item IS NOT NULL; DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT record AS item FROM credits WHERE source = NEW.source AND person = NEW.value AND NEW.kind = 'artist' AND NEW.subject GLOB 'ar-[0-9]*'));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT record AS item FROM credits WHERE source = NEW.source AND person = NEW.value AND NEW.kind = 'artist' AND NEW.subject GLOB 'ar-[0-9]*') WHERE item IS NOT NULL; END;
-- trigger owed_tags_delete
CREATE TRIGGER owed_tags_delete AFTER DELETE ON tags BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT t.record AS item FROM files f JOIN tracks t ON t.id = f.track WHERE f.folder = OLD.folder AND f.rel = OLD.rel));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT t.record AS item FROM files f JOIN tracks t ON t.id = f.track WHERE f.folder = OLD.folder AND f.rel = OLD.rel) WHERE item IS NOT NULL; END;
-- trigger owed_tags_insert
CREATE TRIGGER owed_tags_insert AFTER INSERT ON tags BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT t.record AS item FROM files f JOIN tracks t ON t.id = f.track WHERE f.folder = NEW.folder AND f.rel = NEW.rel));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT t.record AS item FROM files f JOIN tracks t ON t.id = f.track WHERE f.folder = NEW.folder AND f.rel = NEW.rel) WHERE item IS NOT NULL; END;
-- trigger owed_tags_update
CREATE TRIGGER owed_tags_update AFTER UPDATE ON tags WHEN OLD.name IS NOT NEW.name OR OLD.value IS NOT NEW.value BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT t.record AS item FROM files f JOIN tracks t ON t.id = f.track WHERE f.folder = NEW.folder AND f.rel = NEW.rel));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT t.record AS item FROM files f JOIN tracks t ON t.id = f.track WHERE f.folder = NEW.folder AND f.rel = NEW.rel) WHERE item IS NOT NULL; END;
-- trigger owed_tracks_delete
CREATE TRIGGER owed_tracks_delete AFTER DELETE ON tracks BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT OLD.record AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT OLD.record AS item) WHERE item IS NOT NULL; END;
-- trigger owed_tracks_insert
CREATE TRIGGER owed_tracks_insert AFTER INSERT ON tracks BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT NEW.record AS item));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT NEW.record AS item) WHERE item IS NOT NULL; END;
-- trigger owed_tracks_update
CREATE TRIGGER owed_tracks_update AFTER UPDATE ON tracks WHEN OLD.record IS NOT NEW.record OR OLD.disc IS NOT NEW.disc OR OLD.number IS NOT NEW.number OR OLD.retired_at IS NOT NEW.retired_at BEGIN DELETE FROM record_owed WHERE record IN (SELECT item FROM (SELECT OLD.record AS item UNION SELECT NEW.record));
         INSERT INTO record_owed (record) SELECT DISTINCT item FROM (SELECT OLD.record AS item UNION SELECT NEW.record) WHERE item IS NOT NULL; END;
-- trigger records_names_unfolded
CREATE TRIGGER records_names_unfolded AFTER UPDATE OF artist, title ON records WHEN OLD.artist IS NOT NEW.artist OR OLD.title IS NOT NEW.title
BEGIN UPDATE records SET names = NULL WHERE id = NEW.id; END;
-- user_version 0
