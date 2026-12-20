use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use super::super::{Catalogue, artist_rows, artists, bandcamp_credits, bandcamp_pages, changed_files, covers, credits, facts, index_log, labels, lists, now, record_log, records, signals};
use cratarr_catalogue::tags;
use super::record_glue::{FACTS_TABLES, FactsWrites};
use super::folders::InUse;
use super::analyses::{blocks_bytes, blocks_from, meter_of};

// Temporary storage in memory: set where the connection is opened (crate::db).
// journal_size_limit: a write-ahead log is folded in as it goes, but its file keeps the size of the largest burst (a full
// pass, a vacuum: 86 MB seen on the NAS) unless it is cut back after each checkpoint; 8 MB.
const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA journal_size_limit = 8388608;
PRAGMA synchronous = NORMAL;
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
-- 0100: a record's id for life, as a track's is, owned or not: one with no tracks, not retired, is a record not had.
-- Its facts are here, so a retired one keeps what it was. Its copies are its tracks' files, one folder's each
-- (docs/explanation/records-and-copies.md).
CREATE TABLE IF NOT EXISTS records (
  id INTEGER PRIMARY KEY AUTOINCREMENT, born INTEGER NOT NULL, retired_at INTEGER,
  title TEXT, artist TEXT, year INTEGER, kind TEXT, counting TEXT);
-- 0100: an artist's id for life, served as `ar-<id>`, kept when nothing credits them any more (`catalogue::artists`).
-- `key`, `ids::artist_key`: one name, one row, until references say two share it, so no unique index.
CREATE TABLE IF NOT EXISTS artists (
  id INTEGER PRIMARY KEY AUTOINCREMENT, born INTEGER NOT NULL, name TEXT NOT NULL, sort TEXT, key TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS artists_by_key ON artists (key);
-- Where an artist's id from before 0.16 went (`ar-<hash>`): what the migration moves by, kept with what it maps, as a track's.
CREATE TABLE IF NOT EXISTS artist_moved (old TEXT PRIMARY KEY, id INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS analysis (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, version INTEGER NOT NULL,
  duration_secs REAL, loudness_lufs REAL, track_gain_db REAL, track_peak REAL, bpm REAL, bpm_confidence REAL,
  waveform BLOB, blocks TEXT, analysed_at INTEGER NOT NULL,
  PRIMARY KEY (folder, rel)) WITHOUT ROWID;
-- The analysis' large parts, read only for an album's gain and the seekbar's waveform: apart from the small numbers
-- every list reads (decision 0035, amendment 2026-10-17), so those stay a few pages (as one table with the 512-byte
-- waveform and the gating blocks, its 30,000 rows overflowed: 132 MB, read through by every scan).
CREATE TABLE IF NOT EXISTS analysis_shape (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, waveform BLOB, blocks BLOB,
  PRIMARY KEY (folder, rel));
-- AudioMuse's analysis (decision 0054), by track: taken in whole from the PC where AudioMuse runs.
CREATE TABLE IF NOT EXISTS audiomuse (
  track INTEGER PRIMARY KEY, energy REAL, key TEXT, style TEXT, moods TEXT, embedding BLOB);
-- Beat this!'s beats and downbeats (decision 0049, amended), by file as it was heard (its size and mtime): from the PC's
-- pass over the library or the NAS's over new music. Milliseconds, four bytes each, little-endian.
CREATE TABLE IF NOT EXISTS beat_this (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL,
  beats BLOB NOT NULL, downbeats BLOB NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (folder, rel)) WITHOUT ROWID;
-- The waveform in three bands (`analysis::band_wave`), apart from the shape since 0.17 (M1): in `analysis_shape` it lay
-- behind each row's signals for the visuals (`bands`, about 250 KB), so the pass's question of which files have none read
-- 1.3 GB every ten minutes. `form` says what `band_wave` holds (`BandWave::form`), and the index holds it too, so that
-- question reads the index alone. A rowid table: a row of 1.5 KB stays on its page, where WITHOUT ROWID would put most of
-- each on an overflow page of its own. `analysis_shape.band_wave` stays as 0.16 left it, never written; read a row at a time, by
-- its key, where the part `band_wave` was marked by hand and left a file none here (P6, `copy_kept_band_wave`).
CREATE TABLE IF NOT EXISTS analysis_band_wave (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, form INTEGER NOT NULL, band_wave BLOB NOT NULL,
  PRIMARY KEY (folder, rel));
CREATE INDEX IF NOT EXISTS analysis_band_wave_form ON analysis_band_wave (folder, rel, form);
-- The files the analysis pass could not hear (SCENARIOS-AN1 AN1.5), by work (`analysis`, `beat_this`), with the file's size and mtime
-- and the work's version as they were: a restart reads none of them again, nor do they hold back new music; tried again only when the
-- file or the version changes. Band waves keep theirs in `analysis_band_wave` (`FAILED`).
CREATE TABLE IF NOT EXISTS analysis_failed (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, work TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, version INTEGER NOT NULL,
  PRIMARY KEY (folder, rel, work)) WITHOUT ROWID;
";

/// The tables whose ids are for life and held in user data: what a fresh start of lost ids lifts.
const IDS_FOR_LIFE: [&str; 4] = ["tracks", "records", "artists", "labels"];

/// The meta key of `Catalogue::generation`.
const GENERATION: &str = "generation";

/// Columns added after the first schema; added to an existing database when missing.
const ADDED_COLUMNS: [(&str, &str); 24] = [
    // VR5 (H5): the administrator's pick names its reference: its kind and value, apart by U+001F, beside `counting`'s source.
    ("records", "counting_ref TEXT"),
    // DC3a (NAMES.20, NAMES.22): what its credit is by, as the record pass decided it: `files`, each source agreeing, or the source whose
    // credit it is (row 2), joined by ','.
    ("records", "credit_by TEXT"),
    // Decision 0035: whether the analysis decoded the whole stream (NULL: not known, analysed before it was recorded).
    ("analysis", "complete INTEGER"),
    // Decision 0046: the track's beats (`analysis::Beats`; empty: no tempo; NULL: not worked out yet).
    ("analysis_shape", "beats BLOB"),
    // Decision 0046, amended: the sound's signals for the visuals (`analysis::signals::Signals`; the column kept its first
    // name), kept only once the visuals asked for them.
    ("analysis_shape", "bands BLOB"),
    // Decision 0049, amended: whose the kept beats are (NULL: the analysis' own grid; 1: Beat this!'s).
    ("analysis_shape", "beats_by INTEGER"),
    // The waveform in three bands (`analysis::band_wave::BandWave`; NULL: not worked out yet), 2026-10-24.
    ("analysis_shape", "band_wave BLOB"),
    // The spectrum, 32 bands 20 times a second (`analysis::spectrum::Spectrum`; NULL: not worked out yet: only on a
    // play), 2026-10-24.
    ("analysis_shape", "spectrum BLOB"),
    // Rhythm (0.15): four on the floor, 0 to 1 (`analysis::rhythm`; NULL: not measured yet).
    ("analysis", "four REAL"),
    // The time signature from Beat this!'s downbeats: beats a bar (0: none sure), and how sure; NULL: not worked out yet.
    ("beat_this", "meter INTEGER"),
    ("beat_this", "meter_sure REAL"),
    // 0100 (`records`): what a record not had shows with no file to read it from, its first release date, its genres (joined by
    // U+001F) and a picture where no reference makes one; whether `counting` was chosen by hand (0.14's "Use this", a link
    // pasted) or worked out; 0.14's "Checked by hand"; and the record it became where two proved one (G3), so its id stays good.
    ("records", "released TEXT"),
    ("records", "genres TEXT"),
    ("records", "cover TEXT"),
    ("records", "counted_by_hand INTEGER NOT NULL DEFAULT 0"),
    ("records", "checked_by_hand INTEGER NOT NULL DEFAULT 0"),
    ("records", "merged_into INTEGER"),
    // The rank of the copy that named a record last (R28): a copy ranked lower does not name it again.
    ("records", "named_rank INTEGER"),
    // RT01: when a list read last showed a record not had (but Bandcamp's), and when it was last opened. One neither for six
    // months, that nothing points at, is forgotten (`Catalogue::forget_quiet`); its kept lists go after thirty days unopened
    // (RT01b). NULL: not since 0.17, or never.
    ("records", "seen_at INTEGER"),
    ("records", "opened_at INTEGER"),
    // Y12: its names as the clash of names compares them (`records::names_of`: artist|title, each folded), kept so a Want finds the
    // records of its names by an index. NULL until folded (`records::live_named_in`), and again once either is renamed (a trigger).
    ("records", "names TEXT"),
    // RF1 (one class for "had"): the release type the record's album was built with, as the last build typed it (the Library's:
    // set by hand, an incomplete album's whole release, else the services' word and the owner's rule), kept by
    // `Catalogue::keep_types`: what classes a had record for the had rule's names clause (`records::classes_of`). NULL until a
    // build typed it.
    ("records", "typed TEXT"),
    // RF4 (the review of runs 11 and 12, RB4): a record retired as every track of it moved on to other records (its files retagged, or
    // found to be another record's: the same rows, their tracks another record's now), where those tracks' files lay (a JSON list of
    // catalogue folders) and when they moved on: what `Catalogue::went_of` reads for it. Written at that retirement only.
    ("records", "was_folders TEXT"),
    ("records", "was_gone INTEGER"),
];

/// Each row written to those tables counted in `written`, whoever writes it through this connection: temporary
/// triggers, so nothing changes on disk and no writer has to remember. The connection's change count could not be the
/// stamp: every pass writes its time and a track first played its shape, so the facts, with every AudioMuse vector in
/// them, were read again every five minutes on a library where nothing had changed.
fn count_facts_writes(conn: &Connection, written: Arc<AtomicU64>, times: Arc<FactsWrites>) -> Result<()> {
    use rusqlite::functions::FunctionFlags;
    conn.create_scalar_function("facts_written", 0, FunctionFlags::SQLITE_UTF8, move |_| {
        written.fetch_add(1, Ordering::Relaxed);
        // When (SCENARIOS-S3.2): a stream of writes rebuilds the facts once, quiet or long enough after the first.
        times.wrote(now());
        Ok(0)
    })?;
    for table in FACTS_TABLES {
        for on in ["INSERT", "UPDATE", "DELETE"] {
            conn.execute_batch(&format!("CREATE TEMP TRIGGER facts_{table}_{on} AFTER {on} ON main.{table} BEGIN SELECT facts_written(); END;"))?;
        }
    }
    Ok(())
}

/// The time signatures of the files Beat this! heard before they were worked out (0.15), once. Safe to repeat.
fn fill_meters(conn: &Connection) -> Result<()> {
    let rows: Vec<(i64, String, Vec<u8>, Vec<u8>)> = conn
        .prepare("SELECT folder, rel, beats, downbeats FROM beat_this WHERE meter IS NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if rows.is_empty() {
        return Ok(());
    }
    let ms = |b: &[u8]| b.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect::<Vec<u32>>();
    let tx = conn.unchecked_transaction()?;
    {
        let mut st = tx.prepare("UPDATE beat_this SET meter = ?3, meter_sure = ?4 WHERE folder = ?1 AND rel = ?2")?;
        for (folder, rel, beats, downbeats) in &rows {
            let (meter, sure) = meter_of(&ms(beats), &ms(downbeats));
            st.execute(params![folder, rel, meter, sure])?;
        }
    }
    tx.commit()?;
    tracing::info!("catalogue: time signatures worked out for {} files", rows.len());
    Ok(())
}

/// The waveforms and gating blocks kept in `analysis` itself move to `analysis_shape` (the blocks re-encoded), and are
/// cleared there: at every start, which finds nothing to do but after the first (or after an older build kept some there,
/// a rollback). The first time, the file is vacuumed too, so it shrinks: the move is one transaction, marked `moved`;
/// the vacuum after it, marked `apart`; a start that finds `moved` (stopped while vacuuming) vacuums again. Runs before
/// the catalogue is shared, on its only connection.
fn move_analysis_shapes(conn: &Connection) -> Result<()> {
    let mark: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = 'analysis_shape'", [], |r| r.get(0)).optional()?;
    let tx = conn.unchecked_transaction()?;
    let rows: Vec<(i64, String, Option<Vec<u8>>, cratarr_media::analysis::Loudness)> = {
        let mut st = tx.prepare("SELECT folder, rel, waveform, blocks FROM analysis WHERE waveform IS NOT NULL OR blocks IS NOT NULL")?;
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, blocks_from(r.get_ref(3)?))))?.collect::<rusqlite::Result<_>>()?
    };
    if rows.is_empty() && mark.as_deref() == Some("apart") {
        return Ok(());
    }
    let started = std::time::Instant::now();
    if !rows.is_empty() {
        tracing::info!("catalogue: moving {} analyses' waveforms and gating blocks apart (decision 0035)", rows.len());
        let mut put = tx.prepare("INSERT OR REPLACE INTO analysis_shape (folder, rel, waveform, blocks) VALUES (?1, ?2, ?3, ?4)")?;
        for (folder, rel, waveform, blocks) in &rows {
            put.execute(params![folder, rel, waveform, blocks_bytes(blocks)])?;
        }
        drop(put);
        tx.execute("UPDATE analysis SET waveform = NULL, blocks = NULL WHERE waveform IS NOT NULL OR blocks IS NOT NULL", [])?;
    }
    if mark.as_deref() != Some("apart") {
        tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('analysis_shape', 'moved')", [])?;
    }
    tx.commit()?;
    if mark.as_deref() != Some("apart") {
        tracing::info!("catalogue: vacuuming the file once, so it shrinks (about a minute for a large library)");
        // In the memory the connection keeps temporary storage in (crate::db): the image has no /tmp. Never set back to
        // the default here: this is the connection the catalogue keeps, and every large sort after it failed (Crates,
        // preview 50's first start, 2026-10-17).
        conn.execute_batch(
            "VACUUM;
             INSERT OR REPLACE INTO meta (key, value) VALUES ('analysis_shape', 'apart');",
        )?;
    }
    tracing::info!("catalogue: analyses' shapes apart ({} moved) in {:.1} s", rows.len(), started.elapsed().as_secs_f64());
    Ok(())
}

impl Catalogue {
    /// `file`: the database; `None` keeps it in memory (no data folder).
    pub fn open(file: Option<&Path>, folders: Vec<PathBuf>) -> Result<Self> {
        let cat = Self::open_as_is(file)?;
        cat.set_folders(folders)?;
        Ok(cat)
    }

    /// The catalogue with its folders as they were kept, none placed (CU17's step and a start give ids before anything places a
    /// library, R3; `open` then sets the folders in use).
    pub fn open_as_is(file: Option<&Path>) -> Result<Self> {
        let conn = cratarr_core::db::open(file)?;
        conn.busy_timeout(Duration::from_secs(10))?;
        conn.execute_batch(SCHEMA).context("creating the catalogue's file's tables")?;
        // SE2: the catalogue's own tables, their columns added since and their indexes, its crate's.
        cratarr_catalogue::schema::create(&conn).context("creating the catalogue tables")?;
        cratarr_catalogue::schema::add_missing_columns(&conn, &ADDED_COLUMNS)?;
        let set_aside = lists::reshape_before(&conn).context("keying the lists by reference")?;
        conn.execute_batch(records::SCHEMA).context("creating the records' references")?;
        // T-COU-17 (DC1a part 3b): a placed file's tags as first read, on a table part 3a made.
        if !conn.prepare("SELECT 1 FROM pragma_table_info('placements') WHERE name = 'heard'")?.exists([])? {
            conn.execute_batch("ALTER TABLE placements ADD COLUMN heard TEXT")?;
        }
        // DC3a (CRED.27): the phrase printed after each of a record's main artists, on a table 0.17 made.
        if !conn.prepare("SELECT 1 FROM pragma_table_info('record_artists') WHERE name = 'phrase'")?.exists([])? {
            conn.execute_batch("ALTER TABLE record_artists ADD COLUMN phrase TEXT")?;
        }
        lists::reshape_after(&conn, set_aside).context("keying the lists by reference")?;
        artists::start(&conn).context("creating the artists' numbers and names")?;
        // ENT.14 (e): an artist's list rows, the ids their lists were found by and their reads, and the triggers owing the artist.
        artist_rows::start(&conn).context("creating the artists' list rows")?;
        // The labels' kept rows, numbers, keeping and change-log triggers; the labels from before the numbers given theirs (LBL.5).
        labels::start(&conn).context("creating the labels' kept rows and numbers")?;
        // C55: the artists from before the numbers given theirs, in the order they were made.
        artists::number_all(&conn).context("numbering the artists of one name")?;
        // A folder in use before ids for life: its place is its id from now on.
        conn.execute_batch("UPDATE folders SET home = id WHERE id >= 0 AND home IS NULL;")?;
        // Once, before any copy takes another's track: a file came when its track was born, the one date there was. After
        // that every row carries its own, and a date from a track would be another copy's.
        let came: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = 'came'", [], |r| r.get(0)).optional()?;
        if came.is_none() {
            conn.execute("UPDATE files SET came = COALESCE((SELECT born FROM tracks WHERE id = files.track), ?1) WHERE came IS NULL", [now()])?;
            conn.execute_batch("INSERT OR REPLACE INTO meta (key, value) VALUES ('came', 'filled');")?;
        }
        fill_meters(&conn).context("working out the time signatures")?;
        // Once: the tags no query reads go, the unnamed ones (lyrics, pictures' text: 63,000 rows of 455,000 here) and the
        // index by name and value (73 MB of a 200 MB catalogue), so what is read fits in a small container's memory.
        // Their pages are reused by what is written next.
        conn.execute_batch("DROP INDEX IF EXISTS tags_by_name;")?;
        let slim: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = 'tags'", [], |r| r.get(0)).optional()?;
        if slim.as_deref() != Some("named") {
            conn.execute_batch("DELETE FROM tags WHERE name IS NULL; INSERT OR REPLACE INTO meta (key, value) VALUES ('tags', 'named');")?;
        }
        move_analysis_shapes(&conn)?;
        index_log::start(&conn).context("starting the library's change log")?;
        conn.execute_batch(facts::SCHEMA).context("creating the facts with no home")?;
        conn.execute_batch(bandcamp_pages::SCHEMA).context("creating the Bandcamp pages' counts")?;
        conn.execute_batch(bandcamp_credits::SCHEMA).context("creating the Bandcamp pages' artists")?;
        conn.execute_batch(credits::SCHEMA).context("creating the records' credits")?;
        conn.execute_batch(covers::SCHEMA).context("creating the records' kept covers")?;
        record_log::start(&conn).context("starting what the records owe the change log")?;
        // Last: its triggers are on the records' tables too.
        changed_files::start(&conn).context("starting the marks of what changed of the files (S4.14)")?;
        // Track ids are this catalogue's own: one made afresh numbers them anew, and what holds ids from the old one (the sync's
        // agreed lists) can tell by this. Given where none is, on the file's own connection before any reader: never where a read
        // failed, as a new generation is every id it gave lost (0101).
        let made = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        conn.execute("INSERT OR IGNORE INTO meta (key, value) VALUES (?1, ?2)", params![GENERATION, made.to_string()])?;
        let facts_written = Arc::new(AtomicU64::new(0));
        let facts_writes = Arc::new(FactsWrites::default());
        count_facts_writes(&conn, facts_written.clone(), facts_writes.clone())?;
        let cat = Self {
            store: cratarr_core::db::Store::new(cratarr_domain::store::StoreName::Catalogue, file, conn)?,
            folders: RwLock::new(InUse::default()),
            progress: Mutex::default(),
            passed: Default::default(),
            poke: Default::default(),
            reread: Default::default(),
            told: Default::default(),
            worked: Default::default(),
            facts: Mutex::default(),
            facts_building: Mutex::default(),
            facts_built: std::sync::Condvar::new(),
            facts_writes,
            facts_failed: Mutex::default(),
            facts_hook: std::sync::OnceLock::new(),
            facts_swapped: Mutex::default(),
            folder_rules: RwLock::default(),
            kinds: RwLock::default(),
            facts_written,
            facts_need_mb: AtomicU64::new(0),
            ids_lost: Default::default(),
            moving: Default::default(),
            read_half_way: Default::default(),
            signals: signals::SignalsStore::beside(file),
            library: Default::default(),
            missing_kept: super::super::KeptList::default(),
            server: Default::default(),
            #[cfg(any(test, feature = "test-utils"))]
            held: Default::default(),
            #[cfg(any(test, feature = "test-utils"))]
            readers: Default::default(),
            #[cfg(any(test, feature = "test-utils"))]
            missing_makings: Default::default(),
            #[cfg(any(test, feature = "test-utils"))]
            pokes: Default::default(),
            #[cfg(any(test, feature = "test-utils"))]
            missing_hold: Mutex::default(),
        };
        // A better reader may read what an older one could not.
        if cat.meta("reader").as_deref() != Some(&tags::READER_VERSION.to_string()) {
            let was = cat.meta("reader").and_then(|v| v.parse::<u32>().ok());
            // SE1 by type: the files due again for the newer reader, and its version, in one transaction.
            cat.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| cratarr_catalogue::files::read_again(tx, was))?;
        }
        Ok(cat)
    }

    /// Each of `paths` an id for life (CU17, R3/R4): a folder's own where it has a row (in use, or parked with its `home`); else a
    /// parked row of its own whose `home` is an id never given before (above `folder_top`, raised with it), so a library chosen whose
    /// folder never placed, or whose mount is down, is named by an id from now on, and its files come under it when they appear. One
    /// transaction; a path given again takes the same id.
    pub fn give_ids(&self, paths: &[String]) -> Result<()> {
        self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| cratarr_catalogue::folders::ids_given(tx, paths))
    }

    /// Which catalogue this is: set when it is made, the same for as long as its track ids are.
    pub fn generation(&self) -> String {
        self.meta(GENERATION).unwrap_or_default()
    }

    /// Whether its track ids were lost (`set_ids_lost`): no ids are given out until it is restored or started afresh.
    pub fn ids_lost(&self) -> bool {
        self.ids_lost.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn set_ids_lost(&self, lost: bool) {
        self.ids_lost.store(lost, std::sync::atomic::Ordering::Relaxed);
    }

    /// The highest id it gave out, of any kind in `IDS_FOR_LIFE`. Blocking. A reader it can't have is an error, never none given
    /// (0 would read as a catalogue made anew: its ids lost).
    pub fn top_id(&self) -> Result<i64> {
        self.store.read_blocking("top_id", |db| {
            let top = |table: &str| {
                let seq: Option<i64> = db.query_row("SELECT seq FROM sqlite_sequence WHERE name = ?1", [table], |r| r.get(0)).optional().ok().flatten();
                let max: Option<i64> = db.query_row(&format!("SELECT MAX(id) FROM {table}"), [], |r| r.get(0)).ok().flatten();
                seq.unwrap_or(0).max(max.unwrap_or(0))
            };
            Ok(IDS_FOR_LIFE.iter().map(|t| top(t)).max().unwrap_or(0))
        })
    }

    /// Its next ids of every kind numbered above `floor` (a fresh start after lost ids: an old id then names something
    /// missing, never something else, and `al-12` in a favourite must not quietly become another album). The maps of ids
    /// that moved are kept in this same file, so a lost catalogue takes them with it: an old id has nowhere left to go,
    /// which is why it must name nothing. Blocking.
    pub fn number_above(&self, floor: i64) -> Result<()> {
        // SE1: every table raised or none, in one transaction.
        self.store.write_blocking(|tx| {
            for table in IDS_FOR_LIFE {
                if tx.execute("UPDATE sqlite_sequence SET seq = MAX(seq, ?1) WHERE name = ?2", params![floor, table])? == 0 {
                    tx.execute("INSERT INTO sqlite_sequence (name, seq) VALUES (?1, ?2)", params![table, floor])?;
                }
            }
            Ok(())
        })
    }

    /// Its writer held bare, for the tests alone (SE1 by type: every write of the catalogue's goes through `self.store`'s
    /// `write_blocking`; H1: every read through a reader).
    #[cfg(any(test, feature = "test-utils"))]
    #[track_caller]
    pub(crate) fn db(&self) -> cratarr_core::db::Writing<'_> {
        self.store.writer_for_tests()
    }

    /// How many readers it has opened (`reader`).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn readers_for_tests(&self) -> usize {
        self.readers.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Search's missing albums of it as kept between searches (`KeptList`): one making at a time, whoever asks.
    pub fn missing_kept(&self) -> &super::super::KeptList {
        &self.missing_kept
    }

    /// How many times the background loop was poked for a pass (`poke`), since it was opened.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn pokes_for_tests(&self) -> usize {
        self.pokes.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// How many times its missing albums were made (`missing_everywhere`), since it was opened.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn missing_makings_for_tests(&self) -> usize {
        self.missing_makings.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Holds the next making of its missing albums (`missing_everywhere`) before it reads, until the sender is used or dropped: a
    /// test sees what a search does while it is made.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn hold_missing_for_tests(&self) -> std::sync::mpsc::Sender<()> {
        let (tx, rx) = std::sync::mpsc::channel();
        *self.missing_hold.lock().unwrap_or_else(|p| p.into_inner()) = Some(rx);
        tx
    }

    /// The writer's lock, held by a test as a build holds it for its record pass.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn writer_for_tests(&self) -> cratarr_core::db::Writing<'_> {
        self.store.writer_for_tests()
    }

    /// One of the catalogue's kept readers, for reads that must not hold up its writer (WAL lets it read beside the writer): taken,
    /// or waited for (SCENARIOS-ST1.2); a catalogue in memory reads on its writer. Never opened per call.
    #[track_caller]
    pub fn reader(&self) -> Result<cratarr_core::db::Reading<'_>> {
        #[cfg(any(test, feature = "test-utils"))]
        self.readers.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.store.reader_blocking("catalogue")
    }

    /// A reader for a read that answers a plain value (S4.5: `track_of`, `files_of`, `track_of_source`, `meta`, `named_now`), none if it cannot open, said in the log: those
    /// reads answer none on any failure, as they did on the writer.
    #[track_caller]
    pub(crate) fn plain_reader(&self) -> Option<cratarr_core::db::Reading<'_>> {
        self.reader().inspect_err(|e| tracing::warn!(target: "store", "the catalogue's reader: {e:#}")).ok()
    }

    /// A note the catalogue keeps (its `meta` table), by key.
    pub fn meta(&self, key: &str) -> Option<String> {
        // SE2: catalogue.meta here, made as the catalogue, its file's owner.
        let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
        // On a reader (S4.5): none on any failure, as ever.
        self.plain_reader()?.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn set_meta(&self, key: &str, value: &str) {
        // SE2: catalogue.meta here, made as the catalogue, its file's owner.
        let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
        let _ = self.store.write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![key, value])?));
    }
}
