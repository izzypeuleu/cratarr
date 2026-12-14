-- table left_by
CREATE TABLE left_by (playlist TEXT NOT NULL, source TEXT NOT NULL, user TEXT NOT NULL,
  PRIMARY KEY (playlist, source, user)) WITHOUT ROWID;
-- table links
CREATE TABLE links (
  source TEXT NOT NULL, user TEXT NOT NULL, name TEXT NOT NULL, remote TEXT NOT NULL, remote_name TEXT NOT NULL,
  stamp TEXT, base TEXT NOT NULL, base_ids TEXT NOT NULL DEFAULT '[]',
  PRIMARY KEY (source, user, name)) WITHOUT ROWID;
-- table meta
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
-- table retire
CREATE TABLE retire (playlist TEXT PRIMARY KEY, copy TEXT NOT NULL) WITHOUT ROWID;
-- table retired
CREATE TABLE retired (
  playlist TEXT NOT NULL, kind TEXT NOT NULL, source TEXT NOT NULL, user TEXT NOT NULL,
  direction TEXT NOT NULL, conflict TEXT NOT NULL,
  PRIMARY KEY (playlist, kind, source, user)) WITHOUT ROWID;
-- table spoken
CREATE TABLE spoken (playlist TEXT NOT NULL, name TEXT NOT NULL, PRIMARY KEY (playlist, name)) WITHOUT ROWID;
-- table step_receipts
CREATE TABLE step_receipts (change INTEGER NOT NULL, place INTEGER NOT NULL, PRIMARY KEY (change, place)) WITHOUT ROWID;
-- table targets
CREATE TABLE targets (
  playlist TEXT NOT NULL, kind TEXT NOT NULL, source TEXT NOT NULL, user TEXT NOT NULL,
  direction TEXT NOT NULL, conflict TEXT NOT NULL, copy TEXT,
  PRIMARY KEY (playlist, kind, source, user)) WITHOUT ROWID;
-- user_version 0
