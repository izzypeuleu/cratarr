-- index entries_key
CREATE UNIQUE INDEX entries_key ON entries (coalesce(account, ''), key) WHERE key IS NOT NULL;
-- table change_steps
CREATE TABLE change_steps (
  change INTEGER NOT NULL, place INTEGER NOT NULL, kind TEXT NOT NULL, what TEXT NOT NULL, data TEXT NOT NULL,
  state TEXT NOT NULL DEFAULT 'pending', why TEXT, tries INTEGER NOT NULL DEFAULT 0, next_at INTEGER NOT NULL DEFAULT 0, cause TEXT,
  PRIMARY KEY (change, place)) WITHOUT ROWID;
-- table changes
CREATE TABLE changes (
  id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, change TEXT NOT NULL, undone_at INTEGER, account TEXT);
-- table entries
CREATE TABLE entries (
  id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, account TEXT, at INTEGER NOT NULL, object TEXT NOT NULL,
  name TEXT NOT NULL, data TEXT NOT NULL, steps TEXT NOT NULL DEFAULT '[]', state TEXT NOT NULL, key TEXT, rev INTEGER,
  answer TEXT, undone_at INTEGER, undone_by TEXT, undo_rev INTEGER);
-- table events
CREATE TABLE events (
  id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, event TEXT NOT NULL, undone_at INTEGER, applied INTEGER NOT NULL DEFAULT 1, account TEXT, undone_by TEXT);
-- table file_runs
CREATE TABLE file_runs (
  id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, run TEXT NOT NULL, account TEXT, undone_at INTEGER);
-- table handled
CREATE TABLE handled (
  event INTEGER NOT NULL, handler TEXT NOT NULL, at INTEGER NOT NULL, result TEXT NOT NULL,
  PRIMARY KEY (event, handler)) WITHOUT ROWID;
-- table intake_items
CREATE TABLE intake_items (
  id TEXT PRIMARY KEY, kind TEXT NOT NULL, seq INTEGER NOT NULL, state TEXT NOT NULL, asked_by TEXT, item TEXT NOT NULL) WITHOUT ROWID;
-- table intake_marks
CREATE TABLE intake_marks (name TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
-- table intake_steps
CREATE TABLE intake_steps (
  item TEXT NOT NULL, step TEXT NOT NULL, state TEXT NOT NULL, tries INTEGER NOT NULL DEFAULT 0, failure TEXT, why TEXT,
  next_at INTEGER NOT NULL DEFAULT 0, batch TEXT, file TEXT, size INTEGER, modified INTEGER, verdict TEXT, notes TEXT,
  PRIMARY KEY (item, step)) WITHOUT ROWID;
-- table jobs
CREATE TABLE jobs (
  id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, key TEXT, account TEXT, preview INTEGER NOT NULL DEFAULT 0,
  state TEXT NOT NULL, started INTEGER NOT NULL, finished INTEGER, error TEXT, result TEXT);
-- table source_pauses
CREATE TABLE source_pauses (
  source TEXT PRIMARY KEY, until INTEGER NOT NULL, why TEXT, own INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID;
-- table step_receipts
CREATE TABLE step_receipts (change INTEGER NOT NULL, place INTEGER NOT NULL, PRIMARY KEY (change, place)) WITHOUT ROWID;
-- user_version 0
