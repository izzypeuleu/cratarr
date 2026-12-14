-- table signals
CREATE TABLE signals (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, signals BLOB NOT NULL,
  PRIMARY KEY (folder, rel)) WITHOUT ROWID;
-- user_version 0
