//! The journal (decision 0011 §6): every event is written here before anything reacts to it. An entry holds the
//! event, when it happened, which handlers are done (with what they returned, so their work can be undone), and
//! whether it was undone. That makes each handler safe to run twice, lets handling resume after a restart, keeps
//! Undo working across restarts, and answers "what happened here". One small SQLite file in the data folder (in
//! memory without one).
//!
//! It is the app's one undo journal (decision 0026): besides the album events, the changes people make to playlists
//! and crates are kept here (`Change`, in a table of their own, so the album handlers never see them), each holding
//! what undoing it needs and a fingerprint of what it left.

use cratarr_domain::ids::FolderKey;
use cratarr_domain::ids::AccountId;
use std::path::Path;
use std::sync::Mutex;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

pub type EventId = i64;

/// A Change of the one path as the journal keeps it (`entries`).
pub use crate::entries::{Kept, StepKept};

/// What happened. An album action is one event carrying everything needed to react to it and to undo it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    /// An Incoming album was deleted: moved into the trash inside its own folder.
    AlbumRejected {
        source: String,
        album_id: String,
        title: String,
        /// Catalogue folder id, and the album folder relative to it.
        folder: FolderKey,
        dir: String,
        /// Restores it from the trash.
        token: String,
        release_group: Option<String>,
    },
    /// Keep (decision 0013): an Incoming album moved into Music, renamed per the library's template. Recorded after
    /// the catalogue rows moved with the files (track ids kept).
    AlbumAdopted {
        source: String,
        album_id: String,
        title: String,
        /// The Incoming album folder and its new Music folder: (catalogue folder, relative path).
        from_dir: (i64, String),
        to_dir: (i64, String),
        /// Every file, audio and others.
        moves: Vec<TrackMove>,
        release_group: Option<String>,
        /// Hi-res files converted to CD format just before (Undo puts the originals back).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        converted: Vec<Converted>,
    },
    /// Replace (decision 0013): an upgrade took the place of an album in Music. Every old track had a match (else
    /// Replace is refused). Recorded after the catalogue rows moved and the ids were handed on.
    AlbumReplaced {
        source: String,
        album_id: String,
        title: String,
        from_dir: (i64, String),
        to_dir: (i64, String),
        /// The new files, Incoming → Music; `track` is the id each inherited from its old track (or a fresh one for a
        /// track the old album did not have).
        moves: Vec<TrackMove>,
        /// The old files, Music → the Incoming trash; `track` is the id each handed on.
        replaced: Vec<TrackMove>,
        /// Puts the old files back on Undo.
        token: String,
        release_group: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        converted: Vec<Converted>,
    },
    /// Copy to (C40): an album copied into another library, someone's own music above all, its original staying where it is: one
    /// album, two copies on the same tracks (`Catalogue::copy_rows`). An album action like Keep (the owner, 2026-11-17: "Like
    /// Keep"), on its own path: the copied files are all it writes, nothing into or beside them or the original (files.md CP2). Its
    /// Undo takes the copy into its library's trash.
    AlbumCopied {
        source: String,
        album_id: String,
        title: String,
        /// The original's folder and the copy's: (catalogue folder, relative path).
        from_dir: (i64, String),
        to_dir: (i64, String),
        /// Every file, audio and others, from the original to the copy.
        copies: Vec<TrackMove>,
    },
    /// Replace in a main library from someone's own music (RY01; OQ2, the owner: "Copy in, admins"): the own copy copied into the
    /// place of the main library's, as Copy to copies (shared blocks, byte for byte, OQ-B), the own copy staying as it was; the
    /// main library's old files into its own trash. One album, its copy there made anew on the same tracks. An album action like
    /// Keep (the owner, 2026-11-17: "Like Keep"): the copies are all it writes, nothing into or beside either copy, Lidarr not
    /// told. Its Undo takes the copies, file by file, into that library's trash and its old files back.
    AlbumReplacedFromCopy {
        source: String,
        album_id: String,
        title: String,
        /// The own copy's folder and the main library's new one: (catalogue folder, relative path).
        from_dir: (i64, String),
        to_dir: (i64, String),
        /// Every file of the own copy, audio and others, copied into the main library; `track` the one it is on, its old file's.
        copies: Vec<TrackMove>,
        /// Each own file's size and time in milliseconds as the intent was written, in `copies`' order: what a copy of it is told by
        /// (RF6), whatever the own copy has become since (deleted, retagged).
        stamps: Vec<Option<(u64, i64)>>,
        /// The main library's old files, into its trash; `track` the one each let go of.
        replaced: Vec<TrackMove>,
        /// Where the old files lie in that trash.
        token: String,
    },
}

impl Event {
    /// The album's title and MusicBrainz release group, whatever happened to it.
    pub fn album(&self) -> (&str, Option<&str>) {
        match self {
            Event::AlbumRejected { title, release_group, .. }
            | Event::AlbumAdopted { title, release_group, .. }
            | Event::AlbumReplaced { title, release_group, .. } => (title, release_group.as_deref()),
            Event::AlbumCopied { title, .. } | Event::AlbumReplacedFromCopy { title, .. } => (title, None),
        }
    }
}

/// One file of an album action: where it was and where it went, as (catalogue folder, relative path).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackMove {
    pub track: Option<i64>,
    pub from: (i64, String),
    pub to: (i64, String),
    /// Replace: the track id a new file had before it took over an old one's (given back on Undo).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<i64>,
}

/// One hi-res file converted to CD format before Keep or Replace (decision 0013), in the album's Incoming folder
/// (`from_dir.0`): paths relative to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Converted {
    /// Where the original was.
    pub original: String,
    /// Where the original is now: in the trash.
    pub trashed: String,
    /// The converted file, before the action moved it (its `from` in `moves`).
    pub converted: String,
}

/// A change to playlists or crates (decision 0026): what undoing it needs, and what it left (so an undo can tell
/// whether anything changed since). Undoing one is recorded as a change of its own, whose undo is the redo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    /// Playlists' lines changed (an edit, repairs, repeats removed): each one's file before, and what it left. A playlist's
    /// change names it by its id (PK7, T-DC1b-8), so its Undo follows it through a rename; one that names it otherwise is 0.17's
    /// (by its name), and no longer undone (UG2, T-DC1b-23).
    Texts { changes: Vec<TextChange> },
    /// New playlists, each by its id with the fingerprint of the file it left.
    Created { playlists: Vec<(String, u64)> },
    /// Deleted playlists by their ids (the store keeps each aside), and those of them that were shared with users then.
    Deleted {
        playlists: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        shared: Vec<String>,
    },
    /// A playlist renamed: its names before and after, and the playlist by its id (none: 0.17's, by its name alone).
    Renamed {
        from: String,
        to: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        playlist: Option<String>,
    },
    /// The names a playlist is also spoken as (decision 0015), the playlist by its id.
    Spoken { playlist: String, before: Vec<String>, after: Vec<String> },
    /// One of one's own crates (decision 0024): its definition before and after (`None`: it did not exist).
    Crate { before: Option<cratarr_rules::crates::CrateDef>, after: Option<cratarr_rules::crates::CrateDef> },
    /// A crate's tracks and albums left out by hand (decision 0024, amended 2026-10-19): its list before and after.
    LeftOut { crate_id: cratarr_domain::ids::CrateId, before: cratarr_rules::crates::LeftOut, after: cratarr_rules::crates::LeftOut },
    /// The tracks excluded from every automatic pick (decision 0024, amended 2026-10-19): their song ids before and after.
    Excluded { before: Vec<String>, after: Vec<String> },
    /// The conditions an account added to a fixed crate (decision 0083: Not in this crate), by its kept id: before and
    /// after.
    Added { crate_id: cratarr_domain::ids::CrateId, before: Vec<cratarr_rules::crates::Condition>, after: Vec<cratarr_rules::crates::Condition> },
    /// An artist put on an account's everywhere list (`out`) or taken off it (decision 0083): the account, the entries it put on
    /// or took off (an artist's id, a name no artist here has, or an own list's key with its records: what 0.18's step resolved a
    /// 0.17 entry to, UPG.3) and the name it was said by.
    ArtistOut { user: String, entries: Vec<OutEntry>, name: String, out: bool },
    /// A change an older Cratarr kept that 0.18's step could not read to rewrite it by id (UPG.3, T-DC3-19): kept as it was, its
    /// Undo refused in words.
    Stale { was: serde_json::Value },
    /// Tracks' tempo adjusted (Adjust BPM, 2026-10-23): each one's BPM tag before and after.
    Tempo { tracks: Vec<TempoChange> },
}

/// One entry of an account's everywhere list as an `ArtistOut` keeps it: its key, and an own list's records (OQ-DC3-6 (b)).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutEntry {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub records: Option<Vec<String>>,
}

impl OutEntry {
    /// An entry by its key alone (an artist's id, or a name's key).
    pub fn of(key: &str) -> Self {
        Self { key: key.to_string(), records: None }
    }
}

/// One track's tempo changed: its BPM tag before (none: it had none) and after, for the undo.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TempoChange {
    pub source: String,
    pub id: String,
    pub before: Option<u32>,
    pub after: Option<u32>,
}

/// A run of changes to the library's files (decision 0092): what wrote it, and each file it wrote with its fields before
/// and after, by the tag reader's names ("releasetype", "date", "genre"). Undone only where a file still holds what the
/// run wrote.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileRun {
    /// The writer ("types", "fix:<finding>", "renumber") and how the page names it.
    pub what: String,
    pub title: String,
    /// Its records, as the review sheet named them.
    pub records: Vec<RunRecord>,
    pub files: Vec<FileWrite>,
    /// The files not written, and why.
    #[serde(default)]
    pub failed: Vec<RunFailed>,
    /// The records whose `files` are what was planned, not what was written: those of a run still writing, or of one a stop
    /// cut off, until its files have been read (`file_runs::settle`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub planned: Vec<String>,
}

/// A record of a run: its album id, title and artist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
    pub album: String,
    pub title: String,
    pub artist: String,
}

/// A file a run did not write, and why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "FileRunFailed"))]
pub struct RunFailed {
    pub album: String,
    /// Its record's title and artist, where known (a record set aside whole has no files in the run to name it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub file: Option<String>,
    pub why: String,
}

/// One file of a run: its album, where it is, its track's title, its fields before and after (each field's values as
/// items) with where each new value comes from, and whether it was undone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileWrite {
    pub album: String,
    pub path: std::path::PathBuf,
    #[serde(default)]
    pub track: Option<String>,
    pub before: Vec<(String, Vec<String>)>,
    pub after: Vec<(String, Vec<String>)>,
    #[serde(default)]
    pub from: Vec<(String, String)>,
    #[serde(default)]
    pub undone: bool,
    /// A file written whole, not its tags (a length's fixes: the writers' map, 0.14); its `before` and `after` say
    /// what changes for the sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whole: Option<Whole>,
}

/// A file written whole: what is done to it, the length it is given (ms) where one is, its original's copy kept for
/// Undo, and the file's prints as planned and as written (Undo puts the copy back only where it is still as written).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Whole {
    /// reread, length, trim, seektable (`app::length_fixes`).
    pub op: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<std::path::PathBuf>,
    pub planned: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrote: Option<String>,
}

/// One playlist's file before a change, and the fingerprint of the file the change left; the playlist by its id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextChange {
    pub playlist: String,
    pub before: String,
    pub left: u64,
}

/// Changes are offered for undo only in the toast after them: forgotten after a day.
pub const CHANGE_SECS: i64 = 24 * 3600;

/// A file's fingerprint (FNV-1a, 64 bits): the same text always gives the same number, across restarts and versions.
pub fn fingerprint(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// A file's print: its size and its first and last MiB (a whole file's change touches its header or its end), to tell
/// whether it is still as planned or as written: a file written whole (`Whole`), an added track (its Undo's).
pub fn print(path: &Path) -> Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    const PART: u64 = 1 << 20;
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    let mut buf = Vec::new();
    (&mut f).take(PART).read_to_end(&mut buf)?;
    if len > PART {
        f.seek(SeekFrom::Start(len.saturating_sub(PART).max(PART)))?;
        f.read_to_end(&mut buf)?;
    }
    let text: String = buf.iter().map(|b| char::from(*b)).collect();
    Ok(format!("{len}:{:016x}", fingerprint(&text)))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: EventId,
    /// Epoch seconds.
    pub at: i64,
    pub event: Event,
    pub undone: bool,
    /// False while the action is only intended (see `intend`): it may or may not have happened.
    pub applied: bool,
}

// journal_size_limit: as the catalogue's. (Temporary storage in memory: crate::db.)
const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA journal_size_limit = 8388608;
CREATE TABLE IF NOT EXISTS events (
  id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, event TEXT NOT NULL, undone_at INTEGER);
CREATE TABLE IF NOT EXISTS handled (
  event INTEGER NOT NULL, handler TEXT NOT NULL, at INTEGER NOT NULL, result TEXT NOT NULL,
  PRIMARY KEY (event, handler)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS changes (
  id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, change TEXT NOT NULL, undone_at INTEGER);
CREATE TABLE IF NOT EXISTS file_runs (
  id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, run TEXT NOT NULL, account TEXT, undone_at INTEGER);
";

/// Columns added after the first schema; added to an existing journal when missing.
const ADDED_COLUMNS: [(&str, &str); 4] =
    [("events", "applied INTEGER NOT NULL DEFAULT 1"), ("changes", "account TEXT"), ("events", "account TEXT"), ("events", "undone_by TEXT")];

pub struct Journal {
    /// Its writer and its one kept WAL reader (SE0, SCENARIOS-S3: every store a `db::Store`).
    store: cratarr_core::db::Store,
    /// New events, for the handlers listening (`subscribe`).
    tell: tokio::sync::broadcast::Sender<EventId>,
    /// Events just undone, for handlers that put their work back (`subscribe_undone`).
    tell_undone: tokio::sync::broadcast::Sender<EventId>,
    /// Runs still writing, by id (`record_run_writing`): added and read only inside a hold of `db` (never the other way
    /// round), so the list sees a run kept and writing at once.
    writing: Mutex<Vec<EventId>>,
    /// Which journal this is in the process (`key`).
    key: u64,
}

/// The next journal's key: one a journal opened, never twice in a process.
static NEXT_KEY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);


#[cfg(any(test, feature = "test-utils"))]
thread_local! {
    // A test's step (`between`), on its own thread alone.
    static BETWEEN: std::cell::RefCell<Option<Box<dyn FnMut()>>> = const { std::cell::RefCell::new(None) };
}

/// What another thread could do between the journal's own steps, done on this one (tests): `step` comes each time before
/// the journal takes its database and each time once it lets it go, until set to `None`. What the step itself asks of the
/// journal lets nothing in.
#[cfg(any(test, feature = "test-utils"))]
pub fn between(step: Option<Box<dyn FnMut()>>) {
    BETWEEN.with(|b| *b.borrow_mut() = step);
}

/// The step a test set (`between`), if any.
#[cfg(any(test, feature = "test-utils"))]
fn let_in() {
    let Some(mut step) = BETWEEN.with(|b| b.borrow_mut().take()) else { return };
    step();
    BETWEEN.with(|b| {
        let mut b = b.borrow_mut();
        if b.is_none() {
            *b = Some(step);
        }
    });
}

/// The journal's writer or a reader while a step holds it (tests): `between`'s step comes once it is let go (SE0: the reader's
/// too, so a test's step comes around a read as it did when every read took the one connection).
#[cfg(any(test, feature = "test-utils"))]
pub(crate) struct Held<C: std::ops::DerefMut<Target = Connection>>(Option<C>);

#[cfg(any(test, feature = "test-utils"))]
impl<C: std::ops::DerefMut<Target = Connection>> std::ops::Deref for Held<C> {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.0.as_deref().expect("held until let go")
    }
}

#[cfg(any(test, feature = "test-utils"))]
impl<C: std::ops::DerefMut<Target = Connection>> std::ops::DerefMut for Held<C> {
    fn deref_mut(&mut self) -> &mut Connection {
        self.0.as_deref_mut().expect("held until let go")
    }
}

#[cfg(any(test, feature = "test-utils"))]
impl<C: std::ops::DerefMut<Target = Connection>> Drop for Held<C> {
    fn drop(&mut self) {
        drop(self.0.take());
        let_in();
    }
}

impl Journal {
    /// `file`: the journal; `None` keeps it in memory (no data folder).
    pub fn open(file: Option<&Path>) -> Result<Self> {
        let conn = cratarr_core::db::open(file)?;
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        conn.execute_batch(SCHEMA).context("creating the journal")?;
        // DI01's tables (RN): the saved queues, the sources' pauses and the runner's jobs, in this file (R1).
        conn.execute_batch(crate::intake::SCHEMA).context("creating the saved queues")?;
        // The one table of Changes (GF), in this file too.
        conn.execute_batch(crate::entries::SCHEMA).context("creating the table of Changes")?;
        for (table, column) in ADDED_COLUMNS {
            let name = column.split_whitespace().next().unwrap_or_default();
            let has: bool = conn
                .prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name = ?1"))?
                .exists([name])?;
            if !has {
                conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column}")).context("updating the journal")?;
            }
        }
        conn.execute_batch(crate::intake::AT_OPEN).context("opening the saved queues")?;
        let key = NEXT_KEY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let store = cratarr_core::db::Store::new(cratarr_domain::store::StoreName::Journal, file, conn)?;
        // SE0: its reader opened with it, as its one connection was before.
        store.open_readers_now()?;
        Ok(Self { store, tell: tokio::sync::broadcast::channel(64).0, tell_undone: tokio::sync::broadcast::channel(64).0, writing: Mutex::default(), key })
    }

    /// Which journal this is among those open in the process: what keeps one journal's runs from another's where both
    /// number them from 1 (`file_runs`' live runs). A server opens one; its tests open many.
    pub fn key(&self) -> u64 {
        self.key
    }

    /// Its writer held bare, for the tests alone (SE1 by type: the journal writes through `write_blocking` and `write`), with the
    /// step a test set (`between`) before it is taken and once it is let go.
    #[cfg(any(test, feature = "test-utils"))]
    #[track_caller]
    pub(crate) fn db(&self) -> Held<cratarr_core::db::Writing<'_>> {
        let_in();
        Held(Some(self.store.writer_for_tests()))
    }

    /// `f`'s writes, as one transaction on the journal's file: all kept, or none (SE1 by type: every write of the journal's goes
    /// through here or `write`). A test's step (`between`) comes before the writer is taken and once it is let go, as it did around
    /// `db()`.
    #[track_caller]
    pub(crate) fn write_blocking<R>(&self, f: impl FnOnce(&rusqlite::Transaction) -> Result<R>) -> Result<R> {
        #[cfg(any(test, feature = "test-utils"))]
        let_in();
        let out = self.store.write_blocking(f);
        #[cfg(any(test, feature = "test-utils"))]
        let_in();
        out
    }

    /// Its kept reader (SE0): a read beside the writer, never waiting on a write.
    #[cfg(not(any(test, feature = "test-utils")))]
    #[track_caller]
    pub(crate) fn reader(&self) -> Result<cratarr_core::db::Reading<'_>> {
        self.store.reader_blocking("journal")
    }

    /// As above, with the step a test set (`between`) before the reader is taken and once it is given back.
    #[cfg(any(test, feature = "test-utils"))]
    #[track_caller]
    pub(crate) fn reader(&self) -> Result<Held<cratarr_core::db::Reading<'_>>> {
        let_in();
        Ok(Held(Some(self.store.reader_blocking("journal")?)))
    }

    /// Write-ahead: write what is about to be done, before doing it. Nobody hears of it until `applied`; a crash in
    /// between leaves it in `intents`, to be finished or forgotten (whichever the disk shows). Returns its id.
    pub fn intend(&self, at: i64, event: &Event, by: Option<&AccountId>) -> Result<EventId> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let event = serde_json::to_string(event)?;
        self.write_blocking(|tx| {
            tx.execute("INSERT INTO events (at, event, applied, account) VALUES (?1, ?2, 0, ?3)", params![at, event, by.map(AccountId::as_str)])?;
            Ok(tx.last_insert_rowid())
        })
    }

    /// The intended action happened: tell whoever listens. Safe to call twice.
    pub fn applied(&self, id: EventId) -> Result<()> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        self.write_blocking(|tx| Ok(tx.execute("UPDATE events SET applied = 1 WHERE id = ?1", [id])?))?;
        let _ = self.tell.send(id);
        Ok(())
    }

    /// The intended action did not happen: forget it.
    pub fn forget(&self, id: EventId) -> Result<()> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        // SE1: the event and what handled it, in one transaction (on `db()`, so a test's `between` step still comes).
        self.write_blocking(|tx| {
            tx.execute("DELETE FROM handled WHERE event = ?1", [id])?;
            tx.execute("DELETE FROM events WHERE id = ?1 AND applied = 0", [id])?;
            Ok(())
        })
    }

    /// Actions intended but not known to have happened (a crash in between), oldest first.
    pub fn intents(&self) -> Result<Vec<Entry>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT id, at, event FROM events WHERE applied = 0 ORDER BY id")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?;
        rows.map(|r| {
            let (id, at, event) = r?;
            Ok(Entry { id, at, event: serde_json::from_str(&event)?, undone: false, applied: false })
        })
        .collect()
    }

    /// Write an event that already happened, then tell whoever listens. Returns its id.
    #[allow(dead_code)] // album actions use intend/applied; kept for events with nothing to apply
    pub fn record(&self, at: i64, event: &Event, by: Option<&AccountId>) -> Result<EventId> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let event = serde_json::to_string(event)?;
        let id = self.write_blocking(|tx| {
            tx.execute("INSERT INTO events (at, event, account) VALUES (?1, ?2, ?3)", params![at, event, by.map(AccountId::as_str)])?;
            Ok(tx.last_insert_rowid())
        })?;
        let _ = self.tell.send(id);
        Ok(id)
    }

    /// New event ids as they are recorded. A listener that falls behind catches up through `pending`.
    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<EventId> {
        self.tell.subscribe()
    }

    /// Who did an event (decision 0051: the journal says who changed the library): its account; none for Cratarr itself, or an
    /// event not known.
    pub fn account(&self, id: EventId) -> Result<Option<AccountId>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        Ok(self.reader()?.query_row("SELECT account FROM events WHERE id = ?1", [id], |r| r.get::<_, Option<String>>(0)).optional()?.flatten().map(AccountId::from_raw))
    }

    pub fn get(&self, id: EventId) -> Result<Option<Entry>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let row = self
            .reader()?
            .query_row("SELECT at, event, undone_at, applied FROM events WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()?;
        row.map(|(at, event, undone, applied): (i64, String, Option<i64>, i64)| {
            Ok(Entry { id, at, event: serde_json::from_str(&event)?, undone: undone.is_some(), applied: applied == 1 })
        })
        .transpose()
    }

    /// Record that `handler` is done with an event, and what it returned (what its undo needs).
    pub fn done(&self, id: EventId, handler: &str, at: i64, result: &serde_json::Value) -> Result<()> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        self.write_blocking(|tx| Ok(tx.execute(
            "INSERT OR REPLACE INTO handled (event, handler, at, result) VALUES (?1, ?2, ?3, ?4)",
            params![id, handler, at, result.to_string()],
        )?))?;
        Ok(())
    }

    /// What `handler` returned for an event; `None` when it has not handled it.
    pub fn result(&self, id: EventId, handler: &str) -> Result<Option<serde_json::Value>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let text: Option<String> = self
            .reader()?
            .query_row("SELECT result FROM handled WHERE event = ?1 AND handler = ?2", params![id, handler], |r| r.get(0))
            .optional()?;
        Ok(text.map(|t| serde_json::from_str(&t)).transpose()?)
    }

    /// Events that happened and were not undone that `handler` has a result for, oldest first: an Undo begun (its mark written
    /// before its files move, RF9) and not finished.
    pub fn begun(&self, handler: &str) -> Result<Vec<Entry>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let db = self.reader()?;
        let mut st = db.prepare(
            "SELECT id, at, event FROM events e WHERE applied = 1 AND undone_at IS NULL
             AND EXISTS (SELECT 1 FROM handled h WHERE h.event = e.id AND h.handler = ?1) ORDER BY id",
        )?;
        let rows = st.query_map([handler], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?;
        rows.map(|r| {
            let (id, at, event) = r?;
            Ok(Entry { id, at, event: serde_json::from_str(&event)?, undone: false, applied: true })
        })
        .collect()
    }

    /// What `handler` returned for an event, forgotten: it never happened after all (an Undo put back whole, RF9).
    pub fn forget_result(&self, id: EventId, handler: &str) -> Result<()> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        self.write_blocking(|tx| Ok(tx.execute("DELETE FROM handled WHERE event = ?1 AND handler = ?2", params![id, handler])?))?;
        Ok(())
    }

    /// Events since `since` (epoch seconds) that happened, that `handler` has not handled and that were not undone,
    /// oldest first.
    pub fn pending(&self, handler: &str, since: i64) -> Result<Vec<Entry>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let db = self.reader()?;
        let mut st = db.prepare(
            "SELECT id, at, event FROM events e WHERE at >= ?2 AND undone_at IS NULL AND applied = 1
             AND NOT EXISTS (SELECT 1 FROM handled h WHERE h.event = e.id AND h.handler = ?1) ORDER BY id",
        )?;
        let rows = st.query_map(params![handler, since], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?;
        rows.map(|r| {
            let (id, at, event) = r?;
            Ok(Entry { id, at, event: serde_json::from_str(&event)?, undone: false, applied: true })
        })
        .collect()
    }

    /// The last album action done (and not undone) on a server's album: what became of it, for a page still showing
    /// the album by its old id.
    /// The album actions applied since `since` (epoch seconds), newest first: id, when, the event, whether undone.
    pub fn album_events_since(&self, since: i64) -> Result<Vec<(EventId, i64, Event, bool)>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT id, at, event, undone_at FROM events WHERE applied = 1 AND at >= ?1 ORDER BY id DESC")?;
        let rows = st.query_map([since], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<i64>>(3)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (id, at, event, undone) = row?;
            // An event of another kind than the album actions is not one of them.
            if let Ok(e) = serde_json::from_str::<Event>(&event) {
                out.push((id, at, e, undone.is_some()));
            }
        }
        Ok(out)
    }

    pub fn album_fate(&self, source: &str, album_id: &str) -> Result<Option<Event>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let db = self.reader()?;
        let event: Option<String> = db
            .query_row(
                "SELECT event FROM events WHERE applied = 1 AND undone_at IS NULL AND json_extract(event, '$.kind') NOT IN ('album_copied', 'album_replaced_from_copy')
                 AND json_extract(event, '$.source') = ?1 AND json_extract(event, '$.album_id') = ?2 ORDER BY id DESC LIMIT 1",
                params![source, album_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(event.map(|e| serde_json::from_str(&e)).transpose()?)
    }

    /// Mark an event undone, then tell whoever listens for that. False when it already was (so an Undo runs once).
    pub fn mark_undone(&self, id: EventId, at: i64, by: Option<&AccountId>) -> Result<bool> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let marked = self.write_blocking(|tx| Ok(tx.execute("UPDATE events SET undone_at = ?2, undone_by = ?3 WHERE id = ?1 AND undone_at IS NULL", params![id, at, by.map(AccountId::as_str)])?))? == 1;
        if marked {
            let _ = self.tell_undone.send(id);
        }
        Ok(marked)
    }

    /// Event ids as they are undone. A listener that falls behind catches up through `undone_since`.
    pub fn subscribe_undone(&self) -> tokio::sync::broadcast::Receiver<EventId> {
        self.tell_undone.subscribe()
    }

    /// Undone events since `since` that `handler` handled and has not put back yet (no `undo_handler` row), oldest
    /// first.
    pub fn undone_since(&self, handler: &str, undo_handler: &str, since: i64) -> Result<Vec<Entry>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let db = self.reader()?;
        let mut st = db.prepare(
            "SELECT id, at, event FROM events e WHERE at >= ?3 AND undone_at IS NOT NULL
             AND EXISTS (SELECT 1 FROM handled h WHERE h.event = e.id AND h.handler = ?1)
             AND NOT EXISTS (SELECT 1 FROM handled h WHERE h.event = e.id AND h.handler = ?2) ORDER BY id",
        )?;
        let rows = st.query_map(params![handler, undo_handler, since], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?;
        rows.map(|r| {
            let (id, at, event) = r?;
            Ok(Entry { id, at, event: serde_json::from_str(&event)?, undone: true, applied: true })
        })
        .collect()
    }

    /// Keep a change to playlists or crates (decision 0026) of `account`'s (decision 0051; `None`: the first
    /// administrator's); changes older than a day are forgotten on the way.
    pub fn record_change(&self, at: i64, change: &Change, account: Option<&AccountId>) -> Result<EventId> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        // SE1: the old ones pruned and this one kept, in one transaction.
        self.write_blocking(|tx| {
            tx.execute("DELETE FROM changes WHERE at < ?1", [at - CHANGE_SECS])?;
            tx.execute("INSERT INTO changes (at, change, account) VALUES (?1, ?2, ?3)", params![at, serde_json::to_string(change)?, account.map(AccountId::as_str)])?;
            let id = tx.last_insert_rowid();
            Ok(id)
        })
    }

    /// Tests elsewhere: a change kept as an older Cratarr wrote it (its JSON as given), of `account`'s: its id.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn record_change_raw_for_tests(&self, at: i64, change: &str, account: Option<&str>) -> EventId {
        let db = self.db();
        db.execute("INSERT INTO changes (at, change, account) VALUES (?1, ?2, ?3)", params![at, change, account]).unwrap();
        db.last_insert_rowid()
    }

    /// Tests elsewhere: a kept change's JSON as it stands.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn change_raw_for_tests(&self, id: EventId) -> Option<String> {
        self.db().query_row("SELECT change FROM changes WHERE id = ?1", [id], |r| r.get(0)).optional().unwrap()
    }

    /// A change, whether it was undone, and whose it is; `None` when it is not (or no longer) kept.
    pub fn change(&self, id: EventId) -> Result<Option<(Change, bool, Option<String>)>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let row = self
            .reader()?
            .query_row("SELECT change, undone_at, account FROM changes WHERE id = ?1", [id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, Option<String>>(2)?))
            })
            .optional()?;
        row.map(|(c, undone, account)| Ok((serde_json::from_str(&c)?, undone.is_some(), account))).transpose()
    }

    /// The last change kept, by its id: what a test reads to say nothing was kept since.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn last_change_for_tests(&self) -> Option<EventId> {
        self.db().query_row("SELECT MAX(id) FROM changes", [], |r| r.get::<_, Option<i64>>(0)).ok().flatten()
    }

    /// Take a change for undoing: true for the one caller that may undo it (it was not undone yet).
    pub fn claim_change(&self, id: EventId, at: i64) -> Result<bool> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        Ok(self.write_blocking(|tx| Ok(tx.execute("UPDATE changes SET undone_at = ?2 WHERE id = ?1 AND undone_at IS NULL", params![id, at])?))? == 1)
    }

    /// Hand a claimed change back (its undo was refused or failed): it can be undone again.
    pub fn release_change(&self, id: EventId) -> Result<()> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        self.write_blocking(|tx| Ok(tx.execute("UPDATE changes SET undone_at = NULL WHERE id = ?1", [id])?))?;
        Ok(())
    }

    /// Every kept change as it is written, by its id (0.18's step reads them to rewrite their names by id). Blocking.
    pub fn change_rows(&self) -> Result<Vec<(EventId, String)>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT id, change FROM changes ORDER BY id")?;
        Ok(st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
    }

    /// A step part's mark kept here (its report), none before it ran.
    pub fn step_mark(&self, part: &str) -> Result<Option<String>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        Ok(self.reader()?.query_row("SELECT value FROM intake_marks WHERE name = ?1", [part], |r| r.get(0)).optional()?)
    }

    /// 0.18's step, the journal's part (UPG.3): each of `rewritten` (a change's id and its JSON as it must read now) written, `after`
    /// heard after them and before the mark, the part's report its mark, its last write; one IMMEDIATE transaction. Blocking.
    pub fn step_018_changes(&self, part: &str, rewritten: &[(EventId, String)], report: &str, after: &dyn Fn() -> Result<()>) -> Result<()> {
        self.write_blocking(|tx| {
            {
                // SE2: the changes made as their owner; `after` and the mark below are others'.
                let _owner = cratarr_core::db::owned::acting_for("changes");
                for (id, change) in rewritten {
                    tx.execute("UPDATE changes SET change = ?2 WHERE id = ?1", params![id, change])?;
                }
            }
            after()?;
            // SE2: the requests' step mark written here, made as the requests.
            let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
            tx.execute("INSERT INTO intake_marks (name, value) VALUES (?1, ?2) ON CONFLICT(name) DO UPDATE SET value = ?2", params![part, report])?;
            Ok(())
        })
    }

    /// The kept changes as they must read after the move (`Moved::change`, Q25): what a day's Undo holds against the stores.
    /// `events` and `file_runs` are left: an old link to a gone album finds "was deleted" by its old id, and a run's ids only
    /// match each other. Both are in the report, as left. Blocking.
    pub fn move_changes(&self, moved: &crate::moved::Moved) -> Result<crate::moved::Report> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        self.write_blocking(|tx| {
            let rows: Vec<(i64, String)> = tx.prepare("SELECT id, change FROM changes")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            let (n, mut walk) = (rows.len() as u64, crate::moved::Walk::default());
            for (id, text) in rows {
                let mut change: serde_json::Value = serde_json::from_str(&text)?;
                let was = change.clone();
                moved.change(&mut change, &mut walk);
                if change != was {
                    tx.execute("UPDATE changes SET change = ?2 WHERE id = ?1", params![id, change.to_string()])?;
                }
            }
            let mut report = crate::moved::Report::default();
            report.walked("journal: changes", n, walk);
            for table in ["events", "file_runs"] {
                // SE2: each count made as its table's owner (`file_runs` is above the base).
                let _owner = cratarr_core::db::owned::acting_for(table);
                let held: i64 = tx.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?;
                report.table(&format!("journal: {table} (left)"), held as u64, held as u64, 0);
            }
            Ok(report)
        })
    }

    /// Keep a run of changes to the library's files (decision 0092) of `account`'s; runs older than `keep` seconds (the
    /// trash's days) are forgotten on the way.
    pub fn record_run(&self, at: i64, run: &FileRun, account: Option<&AccountId>, keep: i64) -> Result<EventId> {
        // SE1: the old runs pruned and this one kept, in one transaction.
        self.write_blocking(|tx| {
            let id = Self::keep_run(tx, at, run, account, keep)?;
            Ok(id)
        })
    }

    /// A run kept before it writes, and writing from that moment, both in one hold of the journal: a reading of the list
    /// (`file_runs_since`) never finds it kept and not writing, which says it done before it wrote anything (F5: the cover
    /// run listed done, its cover not written yet). Left out of the list until `run_ended`. In memory: after a restart
    /// nothing is writing, and a run cut off is listed.
    pub fn record_run_writing(&self, at: i64, run: &FileRun, account: Option<&AccountId>, keep: i64) -> Result<EventId> {
        // SE1: the old runs pruned and this one kept, in one transaction, and set writing before it commits: a reader that sees
        // the run kept then finds it writing (`file_runs_since` reads the rows first, then this list). Not kept, not writing.
        let mut set = None;
        let kept = self.write_blocking(|tx| {
            let id = Self::keep_run(tx, at, run, account, keep)?;
            self.writing.lock().unwrap_or_else(|p| p.into_inner()).push(id);
            set = Some(id);
            Ok(id)
        });
        if kept.is_err()
            && let Some(id) = set
        {
            self.run_ended(id);
        }
        kept
    }

    /// A run into the journal, those older than `keep` seconds out.
    pub(crate) fn keep_run(db: &Connection, at: i64, run: &FileRun, account: Option<&AccountId>, keep: i64) -> Result<EventId> {
        // SE2: the incoming's file_runs written here, made as the incoming.
        let _incoming = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Incoming>();
        db.execute("DELETE FROM file_runs WHERE at < ?1", [at - keep])?;
        db.execute("INSERT INTO file_runs (at, run, account) VALUES (?1, ?2, ?3)", params![at, serde_json::to_string(run)?, account.map(AccountId::as_str)])?;
        Ok(db.last_insert_rowid())
    }

    /// A run kept again, in `db`'s transaction, its Undo as it was.
    pub(crate) fn keep_run_again(db: &Connection, id: EventId, run: &FileRun) -> Result<()> {
        // SE2: the incoming's file_runs written here, made as the incoming.
        let _incoming = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Incoming>();
        db.execute("UPDATE file_runs SET run = ?2 WHERE id = ?1", params![id, serde_json::to_string(run)?])?;
        Ok(())
    }

    /// A run, when it ran, and whether it was undone; `None` when it is not (or no longer) kept.
    pub fn file_run(&self, id: EventId) -> Result<Option<(FileRun, i64, bool)>> {
        // SE2: the incoming's file_runs read here, made as the incoming.
        let _incoming = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Incoming>();
        let row = self
            .reader()?
            .query_row("SELECT run, at, undone_at FROM file_runs WHERE id = ?1", [id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<i64>>(2)?))
            })
            .optional()?;
        row.map(|(run, at, undone)| Ok((serde_json::from_str(&run)?, at, undone.is_some()))).transpose()
    }

    /// A run kept again after some of it was undone; `undone` once all of it is.
    pub fn update_run(&self, id: EventId, run: &FileRun, undone: Option<i64>) -> Result<()> {
        // SE2: the incoming's file_runs written here, made as the incoming.
        let _incoming = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Incoming>();
        self.write_blocking(|tx| Ok(tx.execute("UPDATE file_runs SET run = ?2, undone_at = ?3 WHERE id = ?1", params![id, serde_json::to_string(run)?, undone])?))?;
        Ok(())
    }

    /// A run writing no more.
    pub fn run_ended(&self, id: EventId) {
        self.writing.lock().unwrap_or_else(|p| p.into_inner()).retain(|w| *w != id);
    }

    /// A run that came to nothing: it wrote no file and set none aside.
    pub fn forget_run(&self, id: EventId) -> Result<()> {
        // SE2: the incoming's file_runs written here, made as the incoming.
        let _incoming = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Incoming>();
        self.write_blocking(|tx| Ok(tx.execute("DELETE FROM file_runs WHERE id = ?1", [id])?))?;
        Ok(())
    }

    /// The runs kept since `since` (epoch seconds), newest first, those writing left out: id, when, the run, whether all of
    /// it was undone.
    pub fn file_runs_since(&self, since: i64) -> Result<Vec<(EventId, i64, FileRun, bool)>> {
        // SE2: the incoming's file_runs read here, made as the incoming.
        let _incoming = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Incoming>();
        // The rows first, then the writing list (SE1: the read is a reader's, beside the writer, so not one hold with the write):
        // a run is set writing before its row commits (`record_run_writing`), so a row read here that is still being written is
        // in the list read after it.
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT id, at, run, undone_at FROM file_runs WHERE at >= ?1 ORDER BY id DESC")?;
        let rows = st
            .query_map([since], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<i64>>(3)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let writing = self.writing.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let mut out = Vec::new();
        for (id, at, run, undone) in rows {
            if !writing.contains(&id) {
                out.push((id, at, serde_json::from_str(&run)?, undone.is_some()));
            }
        }
        Ok(out)
    }

    /// Forget events older than `before` (epoch seconds): nothing can undo or handle them any more.
    pub fn prune(&self, before: i64) -> Result<usize> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        // SE1: the events and what handled them, in one transaction.
        self.write_blocking(|tx| {
            tx.execute("DELETE FROM handled WHERE event IN (SELECT id FROM events WHERE at < ?1)", [before])?;
            let n = tx.execute("DELETE FROM events WHERE at < ?1", [before])?;
            Ok(n)
        })
    }
}

#[cfg(test)]
mod change_tests {
    use super::*;

    /// Q25: `changes` read as the stores will, by the same mapper, from what 0.15 kept: a left-out list's `lines`, the excluded
    /// lines, conditions, a crate's id. `events` and `file_runs` stay, and the report says so.
    #[test]
    fn a_change_from_before_the_move_reads_as_the_move_left_it() {
        use cratarr_rules::{crates::Condition, crates::LeftOut, crates::Value};
        let j = Journal::open(None).unwrap();
        let like = |of: &str| serde_json::json!({ "axis": "like", "not": false, "value": { "kind": "like", "of": [of], "count": 5 } });
        let kept = [
            serde_json::json!({ "kind": "left_out", "crate_id": "like:al-old", "before": { "lines": [], "albums": [] }, "after": { "lines": ["A/1.flac", "Gone.flac"], "albums": ["al-old"] } }),
            serde_json::json!({ "kind": "excluded", "before": [], "after": ["A/1.flac"] }),
            serde_json::json!({ "kind": "crate", "before": null, "after": { "id": "c1", "name": "One", "conditions": [like("al-old")] } }),
            serde_json::json!({ "kind": "added", "crate_id": "like:al-old@50", "before": [], "after": [like("ar-old")] }),
            serde_json::json!({ "kind": "renamed", "from": "al-old", "to": "b" }),
        ];
        let ids: Vec<i64> = kept
            .iter()
            .map(|c| {
                let db = j.db();
                db.execute("INSERT INTO changes (at, change) VALUES (1, ?1)", [c.to_string()]).unwrap();
                db.last_insert_rowid()
            })
            .collect();
        j.db().execute("INSERT INTO events (at, event) VALUES (1, '{}')", []).unwrap();
        let moved = crate::moved::Moved {
            ids: [("al-old", "al-7"), ("ar-old", "ar-3")].map(|(a, b)| (a.to_string(), b.to_string())).into(),
            lines: [("A/1.flac".to_string(), "tr-1".to_string())].into(),
        };
        let report = j.move_changes(&moved).unwrap();
        let change = |n: usize| j.change(ids[n]).unwrap().unwrap().0;
        assert_eq!(
            change(0),
            Change::LeftOut { crate_id: cratarr_domain::ids::CrateId::from_raw("like:al-7"), before: LeftOut::default(), after: LeftOut { tracks: vec!["tr-1".into(), "Gone.flac".into()], albums: vec!["al-7".into()] } }
        );
        assert_eq!(change(1), Change::Excluded { before: Vec::new(), after: vec!["tr-1".to_string()] });
        let seeds = |c: &[Condition]| cratarr_rules::crates::named_ids(c);
        assert!(matches!(change(2), Change::Crate { after: Some(def), .. } if seeds(&def.conditions) == ["al-7"]));
        assert!(matches!(change(3), Change::Added { crate_id, after, .. } if crate_id.as_str() == "like:al-7@50" && seeds(&after) == ["ar-3"]));
        assert_eq!(change(4), Change::Renamed { from: "al-old".into(), to: "b".into(), playlist: None }, "a playlist's name is no id");
        assert!(matches!(&change(2), Change::Crate { after: Some(def), .. } if matches!(def.conditions[0].value, Value::Like { .. })));
        let row = |name: &str| report.table_named(name).map(|t| (t.before, t.after, t.moved));
        assert_eq!(row("journal: changes"), Some((5, 5, 7)));
        assert_eq!((row("journal: events (left)"), row("journal: file_runs (left)")), (Some((1, 1, 0)), Some((0, 0, 0))));
        assert_eq!(report.unmatched_count(), 1, "the line no track holds");
        let again = j.move_changes(&moved).unwrap();
        assert_eq!(again.table_named("journal: changes").unwrap().moved, 0, "safe to repeat");
    }

    #[test]
    fn a_file_run_is_kept_while_the_trash_keeps_and_undone_once() {
        let j = Journal::open(None).unwrap();
        let file = FileWrite {
            album: "al-1".into(),
            path: "/m/a.flac".into(),
            track: Some("A".into()),
            before: vec![("date".into(), vec![])],
            after: vec![("date".into(), vec!["2010".into()])],
            from: vec![("date".into(), "the album's year".into())],
            undone: false, whole: None,
        };
        let record = RunRecord { album: "al-1".into(), title: "Skylon".into(), artist: "Ott".into() };
        let mut run = FileRun { what: "types".into(), title: "Types and years".into(), records: vec![record], files: vec![file], failed: Vec::new(), planned: Vec::new() };
        let old = j.record_run(1_000, &run, None, 100).unwrap();
        let id = j.record_run(2_000, &run, Some(&AccountId::from_raw("ann")), 100).unwrap();
        assert_eq!(j.file_run(old).unwrap(), None, "older than the trash keeps: forgotten");
        assert_eq!(j.file_run(id).unwrap(), Some((run.clone(), 2_000, false)));
        assert_eq!(j.file_runs_since(1_500).unwrap().len(), 1);
        run.files[0].undone = true;
        j.update_run(id, &run, Some(2_010)).unwrap();
        assert_eq!(j.file_run(id).unwrap(), Some((run, 2_000, true)));
    }

    #[test]
    fn a_change_is_kept_for_a_day_and_claimed_once() {
        let j = Journal::open(None).unwrap();
        let c = Change::Renamed { from: "a".into(), to: "b".into(), playlist: None };
        let id = j.record_change(1_000_000, &c, Some(&AccountId::from_raw("ann"))).unwrap();
        assert_eq!(j.change(id).unwrap(), Some((c.clone(), false, Some("ann".into()))));
        assert!(j.claim_change(id, 1_000_010).unwrap(), "the first undo takes it");
        assert!(!j.claim_change(id, 1_000_011).unwrap(), "a second, at the same time, does not");
        j.release_change(id).unwrap();
        assert_eq!(j.change(id).unwrap(), Some((c.clone(), false, Some("ann".into()))), "handed back after a refusal");
        j.record_change(1_000_000 + CHANGE_SECS + 1, &c, None).unwrap();
        assert_eq!(j.change(id).unwrap(), None, "forgotten after a day");
        assert_eq!(fingerprint("x"), fingerprint("x"));
        assert_ne!(fingerprint("x"), fingerprint("y"));
        assert_eq!(fingerprint(""), 0xcbf2_9ce4_8422_2325, "FNV-1a's offset basis: stable");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SE0 (SCENARIOS-S3: every store a `db::Store`, its reads on its WAL reader): a read answers while a job holds the
    /// journal's writer. RED before SE0: its one connection is its writer, so `intents` waits the job out.
    #[test]
    fn se0_a_read_answers_while_the_writer_is_held() {
        let dir = std::env::temp_dir().join(format!("cratarr-se0-journal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = Journal::open(Some(&dir.join("journal.sqlite"))).unwrap();
        let holding = std::sync::Barrier::new(2);
        std::thread::scope(|s| {
            s.spawn(|| {
                let _job = store.db();
                holding.wait();
                std::thread::sleep(std::time::Duration::from_millis(1_500));
            });
            holding.wait();
            let t = std::time::Instant::now();
            assert!(store.intents().unwrap().is_empty());
            assert!(t.elapsed() < std::time::Duration::from_millis(500), "the read waited {:?} for the writer", t.elapsed());
        });
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn rejected(title: &str) -> Event {
        Event::AlbumRejected {
            source: "jellyfin".into(),
            album_id: "a1".into(),
            title: title.into(),
            folder: FolderKey::of_row(1),
            dir: "X - Y".into(),
            token: "100/X - Y".into(),
            release_group: Some("rg".into()),
        }
    }

    /// Decision 0051: the journal says who changed the library, as its callers hand it (a queued job's queuer, an undo's asker).
    #[test]
    fn a_library_change_says_who_made_it_and_who_undid_it() {
        let j = Journal::open(None).unwrap();
        let id = j.intend(100, &rejected("A"), Some(&AccountId::from_raw("ann"))).unwrap();
        j.mark_undone(id, 200, Some(&AccountId::from_raw("bob"))).unwrap();
        let who: (Option<String>, Option<String>) =
            j.db().query_row("SELECT account, undone_by FROM events WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(who, (Some("ann".into()), Some("bob".into())), "a queued job's: who queued it; an undo: who asked");
        let own = j.intend(300, &rejected("B"), None).unwrap();
        let by: Option<String> = j.db().query_row("SELECT account FROM events WHERE id = ?1", [own], |r| r.get(0)).unwrap();
        assert_eq!(by, None, "Cratarr's own");
    }

    #[test]
    fn an_albums_fate_is_its_last_action_not_undone() {
        let j = Journal::open(None).unwrap();
        assert_eq!(j.album_fate("jellyfin", "a1").unwrap(), None);
        let id = j.record(100, &rejected("Album"), None).unwrap();
        assert_eq!(j.album_fate("jellyfin", "a1").unwrap(), Some(rejected("Album")));
        assert_eq!(j.album_fate("other", "a1").unwrap(), None);
        assert_eq!(j.album_fate("jellyfin", "a2").unwrap(), None);
        j.mark_undone(id, 101, None).unwrap();
        assert_eq!(j.album_fate("jellyfin", "a1").unwrap(), None);
    }

    #[test]
    fn events_are_kept_with_what_each_handler_did() {
        let j = Journal::open(None).unwrap();
        let mut rx = j.subscribe();
        let id = j.record(100, &rejected("Album"), None).unwrap();
        assert_eq!(rx.try_recv().unwrap(), id, "listeners hear of it");
        let e = j.get(id).unwrap().unwrap();
        assert_eq!((e.at, e.undone, e.applied, e.event), (100, false, true, rejected("Album")));
        assert_eq!(j.pending("acquisition", 0).unwrap().len(), 1);
        j.done(id, "acquisition", 101, &serde_json::json!([7, 8])).unwrap();
        assert!(j.pending("acquisition", 0).unwrap().is_empty(), "handled once");
        assert_eq!(j.pending("playlists", 0).unwrap().len(), 1, "per handler");
        assert_eq!(j.result(id, "acquisition").unwrap(), Some(serde_json::json!([7, 8])));
        assert_eq!(j.result(id, "playlists").unwrap(), None);
    }

    #[test]
    fn an_intent_is_heard_of_only_once_applied_and_can_be_forgotten() {
        let j = Journal::open(None).unwrap();
        let mut rx = j.subscribe();
        let id = j.intend(100, &rejected("Album"), None).unwrap();
        assert!(rx.try_recv().is_err(), "nobody hears of an intent");
        assert!(j.pending("acquisition", 0).unwrap().is_empty(), "not handled before it happened");
        assert_eq!(j.intents().unwrap().iter().map(|e| e.id).collect::<Vec<_>>(), vec![id]);
        assert!(!j.get(id).unwrap().unwrap().applied);
        j.applied(id).unwrap();
        j.applied(id).unwrap();
        assert_eq!(rx.try_recv().unwrap(), id);
        assert!(j.intents().unwrap().is_empty());
        assert_eq!(j.pending("acquisition", 0).unwrap().len(), 1);
        let other = j.intend(100, &rejected("Never"), None).unwrap();
        j.forget(other).unwrap();
        assert!(j.get(other).unwrap().is_none());
        j.forget(id).unwrap();
        assert!(j.get(id).unwrap().is_some(), "an applied event is never forgotten");
    }

    #[test]
    fn a_journal_from_before_intents_reads_as_applied() {
        let d = std::env::temp_dir().join(format!("cratarr-journal-old-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("journal.sqlite");
        {
            let c = Connection::open(&file).unwrap();
            c.execute_batch(
                "CREATE TABLE events (id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, event TEXT NOT NULL, undone_at INTEGER);",
            )
            .unwrap();
            c.execute("INSERT INTO events (at, event) VALUES (100, ?1)", [serde_json::to_string(&rejected("Old")).unwrap()]).unwrap();
        }
        let j = Journal::open(Some(&file)).unwrap();
        assert!(j.get(1).unwrap().unwrap().applied);
        assert_eq!(j.pending("acquisition", 0).unwrap().len(), 1);
        drop(j);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn an_event_is_undone_once_and_then_no_longer_pending() {
        let j = Journal::open(None).unwrap();
        let id = j.record(100, &rejected("Album"), None).unwrap();
        assert!(j.mark_undone(id, 200, None).unwrap());
        assert!(!j.mark_undone(id, 201, None).unwrap(), "twice: no");
        assert!(j.get(id).unwrap().unwrap().undone);
        assert!(j.pending("acquisition", 0).unwrap().is_empty());
    }

    #[test]
    fn an_undo_is_heard_of_and_listed_until_put_back() {
        let j = Journal::open(None).unwrap();
        let mut rx = j.subscribe_undone();
        let (a, b) = (j.record(100, &rejected("A"), None).unwrap(), j.record(100, &rejected("B"), None).unwrap());
        j.done(a, "playlists", 101, &serde_json::json!(1)).unwrap();
        j.mark_undone(a, 200, None).unwrap();
        j.mark_undone(b, 200, None).unwrap();
        j.mark_undone(a, 201, None).unwrap();
        assert_eq!((rx.try_recv().unwrap(), rx.try_recv().unwrap()), (a, b));
        assert!(rx.try_recv().is_err(), "heard of once");
        let ids = |v: Vec<Entry>| v.into_iter().map(|e| e.id).collect::<Vec<_>>();
        assert_eq!(ids(j.undone_since("playlists", "playlists-undone", 0).unwrap()), vec![a], "only what the handler did");
        j.done(a, "playlists-undone", 202, &serde_json::json!(1)).unwrap();
        assert!(j.undone_since("playlists", "playlists-undone", 0).unwrap().is_empty());
    }

    #[test]
    fn old_events_are_pruned_and_the_file_survives_a_restart() {
        let d = std::env::temp_dir().join(format!("cratarr-journal-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("journal.sqlite");
        let (old, new) = {
            let j = Journal::open(Some(&file)).unwrap();
            (j.record(100, &rejected("Old"), None).unwrap(), j.record(5_000, &rejected("New"), None).unwrap())
        };
        let j = Journal::open(Some(&file)).unwrap();
        assert!(j.get(new).unwrap().is_some(), "kept across a restart");
        assert_eq!(j.prune(1_000).unwrap(), 1);
        assert!(j.get(old).unwrap().is_none());
        assert!(j.pending("acquisition", 1_000).unwrap().iter().all(|e| e.id == new));
        drop(j);
        std::fs::remove_dir_all(&d).ok();
    }
}
