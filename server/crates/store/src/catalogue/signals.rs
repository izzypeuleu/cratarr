//! The visuals' signals in their own file (SCENARIOS-AN2): `signals.sqlite` beside the catalogue, keyed by `(folder, rel)` with the
//! file's size and mtime, as `beat_this` keeps its rows (Q-AN2-1, Q-AN2-2). 0.18's step moves them out of `analysis_shape.bands` and
//! compacts the catalogue, both before the catalogue opens (`before_open`): the move in batches by bytes, safe to cut off; the
//! compaction a copy and a swap with no connection open on either file. The rule of what is carried is the domain's
//! (`upgrade_signals::carry`).

use cratarr_domain::ids::FolderKey;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// The signals' file beside the catalogue.
pub const FILE: &str = "signals.sqlite";
/// The step's marks in the catalogue's `meta`: the move done (with its report), the compaction done.
pub const MOVED: &str = "018:signals";
pub const COMPACTED: &str = "018:compacted";
/// A batch's budget, in bytes of signals (Q-AN2-3): one large row never makes a large batch.
pub const BUDGET: usize = 32 * 1024 * 1024;
/// Said in the log every this many bytes moved.
const SAID_EVERY: u64 = 100 * 1024 * 1024;

pub const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS signals (
  folder INTEGER NOT NULL, rel TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, signals BLOB NOT NULL,
  PRIMARY KEY (folder, rel)) WITHOUT ROWID;";

/// What the move did, for the migration report (AN2.2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moved {
    pub carried: u64,
    /// Signals not carried: stale (the file changed since) or of an older format; their rows stay for their other parts.
    pub left: u64,
    /// Rows gone whole: no file row (Drop NoFile).
    pub dropped: u64,
    pub bytes: u64,
}

/// The move's counts so far, kept in the catalogue with each batch's own commit: a run cut off goes on counting from them.
const SO_FAR: &str = "018:signals_so_far";

impl Moved {
    fn nothing(&self) -> bool {
        *self == Moved::default()
    }
}

/// The signals' file beside a catalogue file.
pub fn file_beside(catalogue: &Path) -> PathBuf {
    catalogue.with_file_name(FILE)
}

/// Opens the signals' file, made where missing, with its journal limited (ST1's 8 MiB).
pub fn open(file: Option<&Path>) -> Result<Connection> {
    let conn = cratarr_core::db::open(file)?;
    if file.is_some() {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "journal_size_limit", 8 * 1024 * 1024)?;
    }
    conn.execute_batch(SCHEMA)?;
    Ok(conn)
}

/// The visuals' signals as the catalogue keeps and reads them (AN2.5): their own file beside it, never attached to it, opened when
/// the visuals first ask (AN2.7), not at the start. Its path is the catalogue's own, given at its open; a file that can't be opened says
/// so once and keeps none (the visuals work them out again), never a reason to read `bands`.
pub struct SignalsStore {
    file: Option<PathBuf>,
    /// Its writer and its one kept WAL reader (SE0, SCENARIOS-S3: every store a `db::Store`), opened when first asked; none
    /// where the file can't be opened.
    conn: std::sync::OnceLock<Option<cratarr_core::db::Store>>,
}

impl SignalsStore {
    /// Beside the catalogue at `catalogue`; in memory for a catalogue in memory.
    pub fn beside(catalogue: Option<&Path>) -> Self {
        Self { file: catalogue.map(file_beside), conn: std::sync::OnceLock::new() }
    }

    /// The store, opened when first asked; none where it can't be.
    fn store(&self) -> Option<&cratarr_core::db::Store> {
        self.conn
            .get_or_init(|| match open(self.file.as_deref()).and_then(|c| cratarr_core::db::Store::new(cratarr_domain::store::StoreName::Signals, self.file.as_deref(), c)).and_then(|s| s.open_readers_now().map(|()| s)) {
                Ok(s) => Some(s),
                Err(e) => {
                    tracing::warn!(target: "library", "the visuals' signals can't be kept or read ({e:#}): they are worked out again");
                    None
                }
            })
            .as_ref()
    }

    /// Its writer (SE0: the store's, logged when held long); none where the file can't be opened.
    #[cfg(test)]
    #[track_caller]
    fn conn(&self) -> Option<cratarr_core::db::Writing<'_>> {
        self.store().map(cratarr_core::db::Store::writer_for_tests)
    }

    /// Its kept reader (SE0): a read beside the writer, never waiting on a write; none where the file can't be opened.
    #[track_caller]
    fn reader(&self) -> Option<Result<cratarr_core::db::Reading<'_>>> {
        self.store().map(|s| s.reader_blocking("signals"))
    }

    /// Whether the visuals opened it yet: a sweep before that has nothing to sweep.
    pub fn opened(&self) -> bool {
        self.conn.get().is_some_and(Option::is_some)
    }

    /// A file's signals kept for it as it is now (`size`, `mtime`): none where none is, or kept of it as it was.
    pub fn get(&self, folder: FolderKey, rel: &str, size: i64, mtime: i64) -> Option<Vec<u8>> {
        // SE0: on its reader; a reader it can't have reads as today's failed read did (none).
        self.reader()?
            .ok()?
            .query_row("SELECT signals FROM signals WHERE folder = ?1 AND rel = ?2 AND size = ?3 AND mtime = ?4", params![folder.number(), rel, size, mtime], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    /// A file's signals kept, as it is now; false where the file can't be kept.
    pub fn put(&self, folder: FolderKey, rel: &str, size: i64, mtime: i64, signals: &[u8]) -> Result<bool> {
        let Some(store) = self.store() else { return Ok(false) };
        store.owned::<cratarr_media::Mark>().write_blocking(|tx| {
            tx.execute(
                "INSERT INTO signals (folder, rel, size, mtime, signals) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (folder, rel) DO UPDATE SET size = excluded.size, mtime = excluded.mtime, signals = excluded.signals",
                params![folder.number(), rel, size, mtime, signals],
            )?;
            Ok(true)
        })
    }

    /// Files that moved (from, to), after the catalogue's own commit: their signals by the new key. Best effort: a row left behind is
    /// served for no file, and swept.
    pub fn rekey(&self, moves: &[((i64, String), (i64, String))]) {
        if moves.is_empty() || !self.opened() && self.file.as_ref().is_none_or(|f| !f.exists()) {
            return;
        }
        let Some(store) = self.store() else { return };
        let done = store.owned::<cratarr_media::Mark>().write_blocking(|tx| {
            for ((ff, fr), (tf, tr)) in moves {
                tx.execute("UPDATE OR REPLACE signals SET folder = ?3, rel = ?4 WHERE folder = ?1 AND rel = ?2", params![ff, fr, tf, tr])?;
            }
            Ok(())
        });
        if let Err(e) = done {
            tracing::warn!(target: "library", "moved files' signals not followed ({e:#}): worked out again when they play");
        }
    }

    /// Files copied (original, copy), after the catalogue's own commit: the copy's signals made from the original's. Best effort.
    pub fn copy(&self, copies: &[((i64, String), (i64, String))]) {
        if copies.is_empty() || !self.opened() && self.file.as_ref().is_none_or(|f| !f.exists()) {
            return;
        }
        let Some(store) = self.store() else { return };
        let done = store.owned::<cratarr_media::Mark>().write_blocking(|tx| {
            for ((ff, fr), (tf, tr)) in copies {
                tx.execute(
                    "INSERT OR REPLACE INTO signals (folder, rel, size, mtime, signals) SELECT ?3, ?4, size, mtime, signals FROM signals WHERE folder = ?1 AND rel = ?2",
                    params![ff, fr, tf, tr],
                )?;
            }
            Ok(())
        });
        if let Err(e) = done {
            tracing::warn!(target: "library", "copied files' signals not copied ({e:#}): worked out again when they play");
        }
    }

    /// Every key kept, and those of them gone (`gone` says which), dropped (AN2.5's sweep). Only once the visuals opened it. How many.
    pub fn sweep(&self, gone: &mut dyn FnMut(i64, &str) -> bool) -> usize {
        if !self.opened() {
            return 0;
        }
        let Some(store) = self.store() else { return 0 };
        // SE1: every key gone dropped in one transaction, or none: a failed delete stops the sweep and is said (the next
        // sweep tries again), never passed over.
        let swept = store.owned::<cratarr_media::Mark>().write_blocking(|tx| {
            let mut st = tx.prepare("SELECT folder, rel FROM signals")?;
            let keys = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
            drop(st);
            let mut dropped = 0;
            for (folder, rel) in keys.iter().filter(|(f, r)| gone(*f, r)) {
                dropped += tx.execute("DELETE FROM signals WHERE folder = ?1 AND rel = ?2", params![folder, rel])?;
            }
            Ok(dropped)
        });
        swept.unwrap_or_else(|e| {
            tracing::warn!(target: "library", "the visuals' signals of files gone weren't swept ({e:#}): the next sweep tries again");
            0
        })
    }
}

/// The compaction that waits for room (Q-AN2-4), in bytes it needs: Health says so until the next start compacts.
static WAITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How many bytes the catalogue's compaction waits for, if it waits.
pub fn compaction_waits() -> Option<u64> {
    match WAITS.load(std::sync::atomic::Ordering::Relaxed) {
        0 => None,
        n => Some(n),
    }
}

/// AN2.2: every `analysis_shape` row's signals moved, once, in batches of at most `budget` bytes of signals (one row larger alone),
/// each committed in the signals' file first, then cleared (or the row gone, with no file row) in the catalogue; the rows with no file
/// row and no signals gone at the end; the mark with its report last. Resumed by what is left: a batch cut off between its two commits
/// is done again, its rows found in the signals' file and left. `after` is heard after each batch (a test's cut-off). None: done
/// before.
pub fn move_signals(cat: &mut Connection, sig: &mut Connection, budget: usize, format: u8, after: &dyn Fn(usize) -> Result<()>) -> Result<Option<Moved>> {
    use cratarr_domain::upgrade_signals::{Analysed, Carry, FileNow, carry};
    let meta = |c: &Connection, key: &str| -> Result<Option<String>> {
        Ok(c.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    };
    if meta(cat, MOVED)?.is_some() {
        return Ok(None);
    }
    tracing::info!(target: "library", "0.18's step, part signals");
    let mut moved: Moved = meta(cat, SO_FAR)?.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
    let mut said = moved.bytes / SAID_EVERY;
    let mut batch = 0;
    loop {
        // The rows still holding signals, in key order, up to the budget (one at least).
        let keys: Vec<(i64, String)> = {
            let mut st = cat.prepare("SELECT folder, rel, length(bands) FROM analysis_shape WHERE bands IS NOT NULL ORDER BY folder, rel")?;
            let mut rows = st.query([])?;
            let (mut keys, mut total) = (Vec::new(), 0usize);
            while let Some(r) = rows.next()? {
                let len = usize::try_from(r.get::<_, i64>(2)?.max(0)).unwrap_or(usize::MAX);
                if !keys.is_empty() && total.saturating_add(len) > budget {
                    break;
                }
                keys.push((r.get(0)?, r.get(1)?));
                total = total.saturating_add(len);
            }
            keys
        };
        if keys.is_empty() {
            break;
        }
        // Each with its file's row and its analysis' as they are now, and what the rule makes of it.
        let mut decided: Vec<(i64, String, Carry, Vec<u8>, Option<FileNow>)> = Vec::with_capacity(keys.len());
        {
            let mut st = cat.prepare_cached(
                "SELECT s.bands, f.size, f.mtime, f.gone_at IS NOT NULL, a.size, a.mtime FROM analysis_shape s
                   LEFT JOIN files f ON f.folder = s.folder AND f.rel = s.rel
                   LEFT JOIN analysis a ON a.folder = s.folder AND a.rel = s.rel
                 WHERE s.folder = ?1 AND s.rel = ?2",
            )?;
            for (folder, rel) in keys {
                let (blob, file, analysed) = st.query_row(params![folder, rel], |r| {
                    let file = match r.get::<_, Option<i64>>(1)? {
                        Some(size) => Some(FileNow { size, mtime: r.get(2)?, gone: r.get(3)? }),
                        None => None,
                    };
                    let analysed = match r.get::<_, Option<i64>>(4)? {
                        Some(size) => Some(Analysed { size, mtime: r.get(5)? }),
                        None => None,
                    };
                    Ok((r.get::<_, Vec<u8>>(0)?, file, analysed))
                })?;
                let what = carry(Some(&blob), file, analysed, format);
                decided.push((folder, rel, what, blob, file));
            }
        }
        // The signals' file first: what is carried is there before the catalogue lets it go.
        {
            let tx = sig.transaction()?;
            {
                let mut put = tx.prepare_cached("INSERT OR IGNORE INTO signals (folder, rel, size, mtime, signals) VALUES (?1, ?2, ?3, ?4, ?5)")?;
                for (folder, rel, what, blob, file) in &decided {
                    if let (Carry::Carry, Some(f)) = (what, file) {
                        put.execute(params![folder, rel, f.size, f.mtime, blob])?;
                    }
                }
            }
            tx.commit()?;
        }
        {
            let tx = cat.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            {
                let mut clear = tx.prepare_cached("UPDATE analysis_shape SET bands = NULL WHERE folder = ?1 AND rel = ?2")?;
                let mut drop_row = tx.prepare_cached("DELETE FROM analysis_shape WHERE folder = ?1 AND rel = ?2")?;
                for (folder, rel, what, blob, _) in &decided {
                    match what {
                        Carry::Carry => {
                            moved.carried += 1;
                            moved.bytes += blob.len() as u64;
                            clear.execute(params![folder, rel])?;
                        }
                        Carry::Leave => {
                            moved.left += 1;
                            clear.execute(params![folder, rel])?;
                        }
                        Carry::Drop(_) => {
                            moved.dropped += 1;
                            drop_row.execute(params![folder, rel])?;
                        }
                    }
                }
            }
            tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![SO_FAR, serde_json::to_string(&moved)?])?;
            tx.commit()?;
        }
        batch += 1;
        if moved.bytes / SAID_EVERY > said {
            said = moved.bytes / SAID_EVERY;
            tracing::info!(target: "library", carried = moved.carried, megabytes = moved.bytes / (1024 * 1024), "0.18's step: signals moved so far");
        }
        after(batch)?;
    }
    // The rows with no file row and no signals (the rest of the orphans), then the mark with the report.
    let tx = cat.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    moved.dropped += tx.execute(
        "DELETE FROM analysis_shape WHERE NOT EXISTS (SELECT 1 FROM files f WHERE f.folder = analysis_shape.folder AND f.rel = analysis_shape.rel)",
        [],
    )? as u64;
    tx.execute("INSERT INTO meta (key, value) VALUES (?1, ?2)", params![MOVED, serde_json::to_string(&moved)?])?;
    tx.execute("DELETE FROM meta WHERE key = ?1", [SO_FAR])?;
    tx.commit()?;
    tracing::info!(target: "migration", "0.18's signals: {}", serde_json::to_string(&moved).unwrap_or_default());
    Ok(Some(moved))
}

/// What the compaction did (AN2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compacted {
    /// The catalogue was written compacted and took the old file's place: its size before and after.
    Done { before: u64, after: u64 },
    /// Too little room in the data folder: tried again at the next start (Q-AN2-4); how many bytes it needs.
    Waits { needs: u64 },
    /// Done before, or nothing was moved (a fresh install).
    Nothing,
}

/// AN2.3: the catalogue at `file` written compacted to a new file in its folder (`VACUUM INTO`, no temporary database) and swapped in
/// by rename, its WAL checkpointed whole and gone first, with no connection open on either; a partial copy from a cut-off removed and
/// made again; the mark set in the new file only. `free` the data folder's free bytes. Done only after a move that moved something.
pub fn compact(file: &Path, free: u64) -> Result<Compacted> {
    let partial = partial_of(file);
    let c = cratarr_core::db::open(Some(file))?;
    let meta = |key: &str| -> Result<Option<String>> { Ok(c.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional()?) };
    if meta(COMPACTED)?.is_some() {
        return Ok(Compacted::Nothing);
    }
    let Some(moved) = meta(MOVED)?.map(|v| serde_json::from_str::<Moved>(&v).unwrap_or_default()) else { return Ok(Compacted::Nothing) };
    if moved.nothing() {
        // A fresh install's, or one with nothing to move: nothing to compact (never a copy and a swap of an empty file).
        c.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, '0')", [COMPACTED])?;
        return Ok(Compacted::Nothing);
    }
    // Room for the compacted copy: its pages in use, a tenth more for margin.
    let page = |pragma: &str| -> Result<u64> { Ok(c.query_row(&format!("PRAGMA {pragma}"), [], |r| r.get::<_, i64>(0))?.max(0) as u64) };
    let in_use = page("page_size")? * page("page_count")?.saturating_sub(page("freelist_count")?);
    let needs = in_use + in_use / 10;
    if free < needs {
        tracing::warn!(target: "migration", needs_mb = needs / (1024 * 1024), free_mb = free / (1024 * 1024), "0.18's step: the catalogue isn't compacted yet, too little room: tried again at the next start");
        return Ok(Compacted::Waits { needs });
    }
    tracing::info!(target: "library", "0.18's step, the catalogue compacted");
    let before = std::fs::metadata(file)?.len();
    // A cut-off's partial copy first gone, its journal and WAL with it (AN2.4's kill inside the compaction left a `-journal`), then the
    // copy made whole and marked in itself.
    for side in ["", "-journal", "-wal", "-shm"] {
        let _ = std::fs::remove_file(PathBuf::from(format!("{}{side}", partial.display())));
    }
    c.execute("VACUUM INTO ?1", [partial.to_string_lossy()]).context("compacting the catalogue")?;
    {
        let copy = cratarr_core::db::open(Some(&partial))?;
        copy.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![COMPACTED, before.to_string()])?;
    }
    // The old file's WAL checkpointed whole and gone, its connection closed, before the copy takes its place.
    c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    c.pragma_update(None, "journal_mode", "DELETE")?;
    drop(c);
    for side in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(PathBuf::from(format!("{}{side}", file.display())));
    }
    std::fs::rename(&partial, file).context("putting the compacted catalogue in place")?;
    let after = std::fs::metadata(file)?.len();
    tracing::info!(target: "migration", before_mb = before / (1024 * 1024), after_mb = after / (1024 * 1024), "0.18's catalogue compacted");
    Ok(Compacted::Done { before, after })
}

/// Where a compaction writes its copy, beside the catalogue.
fn partial_of(file: &Path) -> PathBuf {
    PathBuf::from(format!("{}.compacting", file.display()))
}

/// 0.18's step's part `signals` (AN2.2, AN2.3), before the catalogue at `file` opens: the move, then the compaction. A fresh install
/// (no file yet) does nothing. `free` asks the data folder's free bytes.
pub fn before_open(file: &Path, format: u8, free: &dyn Fn(&Path) -> u64) -> Result<(Option<Moved>, Compacted)> {
    if !file.exists() {
        return Ok((None, Compacted::Nothing));
    }
    let moved = {
        let mut cat = cratarr_core::db::open(Some(file))?;
        cat.busy_timeout(std::time::Duration::from_secs(10))?;
        let mut sig = open(Some(&file_beside(file)))?;
        move_signals(&mut cat, &mut sig, BUDGET, format, &|_| Ok(()))?
    };
    let compacted = compact(file, free(file.parent().unwrap_or(Path::new("."))))?;
    if let Compacted::Waits { needs } = compacted {
        WAITS.store(needs, std::sync::atomic::Ordering::Relaxed);
    }
    Ok((moved, compacted))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    /// SE1 (SCENARIOS-S3: writes only inside `write(|tx| …)`, atomic by construction), a statement in a loop (`sweep`: a
    /// DELETE for each file gone). The fault hook fails the second. RED before SE1: the first file's signals are gone, the
    /// second's kept, and the sweep carries on past the failure.
    #[test]
    fn se1_a_sweep_stopped_part_way_sweeps_nothing() {
        let s = SignalsStore::beside(None);
        assert!(s.put(FolderKey::of_row(1), "a.flac", 1, 1, b"a").unwrap());
        assert!(s.put(FolderKey::of_row(1), "b.flac", 1, 1, b"b").unwrap());
        s.store().unwrap().fail_write_at_for_tests(Some(2));
        s.sweep(&mut |_, _| true);
        s.store().unwrap().fail_write_at_for_tests(None);
        assert!(s.get(FolderKey::of_row(1), "a.flac", 1, 1).is_some() && s.get(FolderKey::of_row(1), "b.flac", 1, 1).is_some(), "all swept or none");
    }

    /// SE0 (SCENARIOS-S3: every store a `db::Store`, its reads on its WAL reader): a read answers while a job holds the
    /// signals' file's writer. RED before SE0: its one connection is its writer, so `get` waits the job out.
    #[test]
    fn se0_a_read_answers_while_the_writer_is_held() {
        let dir = std::env::temp_dir().join(format!("cratarr-se0-signals-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = SignalsStore::beside(Some(&dir.join("catalogue.sqlite")));
        let holding = std::sync::Barrier::new(2);
        std::thread::scope(|s| {
            s.spawn(|| {
                let _job = store.conn();
                holding.wait();
                std::thread::sleep(std::time::Duration::from_millis(1_500));
            });
            holding.wait();
            let t = std::time::Instant::now();
            assert!(store.get(FolderKey::of_row(1), "a.flac", 1, 1).is_none());
            assert!(t.elapsed() < std::time::Duration::from_millis(500), "the read waited {:?} for the writer", t.elapsed());
        });
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }

    const FORMAT: u8 = 3;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cratarr-signals-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A catalogue file of `n` shape rows: those with `i % 5 < 3` hold signals (row 7's 2 MB), every row's file present but the
    /// last `orphans`, whose file rows are left out. Made by the catalogue itself, then closed.
    fn catalogue(d: &Path, n: usize, orphans: usize) -> PathBuf {
        let file = d.join("catalogue.sqlite");
        {
            let cat = super::super::Catalogue::open(Some(&file), Vec::new()).unwrap();
            let db = cat.db_for_tests();
            for i in 0..n {
                let rel = format!("A/{i:04}.flac");
                if i < n - orphans {
                    db.execute("INSERT INTO files (folder, rel, size, mtime) VALUES (0, ?1, 10, 5)", [&rel]).unwrap();
                    db.execute(
                        "INSERT INTO analysis (folder, rel, size, mtime, version, analysed_at) VALUES (0, ?1, 10, 5, 1, 1)",
                        [&rel],
                    )
                    .unwrap();
                }
                let signals: Option<Vec<u8>> = (i % 5 < 3).then(|| {
                    let len = if i == 7 { 2 * 1024 * 1024 } else { 1000 };
                    let mut b = vec![FORMAT];
                    b.extend(std::iter::repeat_n((i % 251) as u8, len));
                    b
                });
                db.execute("INSERT INTO analysis_shape (folder, rel, waveform, bands) VALUES (0, ?1, X'00', ?2)", params![rel, signals]).unwrap();
            }
        }
        file
    }

    fn count(c: &Connection, sql: &str) -> i64 {
        c.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    /// AN2.2: the move cut off after its third batch, and again after the next run's second (its fifth): then every key's signals are in
    /// the signals' file exactly once, none left in `bands`, the orphans gone, the counts adding up. (A cut between a batch's two commits
    /// redoes the batch: the signals' file ignores the rows it holds, `INSERT OR IGNORE`, and the counts are the catalogue's commit's.)
    #[test]
    fn signals_move_whole_through_two_cut_offs() {
        let d = dir("move");
        let file = catalogue(&d, 1000, 20);
        let with_signals = {
            let c = Connection::open(&file).unwrap();
            count(&c, "SELECT count(*) FROM analysis_shape WHERE bands IS NOT NULL")
        };
        let budget = 200_000;
        let cut = |at: usize| move |n: usize| if n == at { anyhow::bail!("cut off after batch {n}") } else { Ok(()) };
        let mut cat = Connection::open(&file).unwrap();
        let mut sig = open(Some(&file_beside(&file))).unwrap();
        assert!(move_signals(&mut cat, &mut sig, budget, FORMAT, &cut(3)).is_err(), "cut off after batch 3");
        assert!(move_signals(&mut cat, &mut sig, budget, FORMAT, &cut(2)).is_err(), "cut off again");
        let moved = move_signals(&mut cat, &mut sig, budget, FORMAT, &|_| Ok(())).unwrap().expect("its first whole run");
        assert_eq!(count(&cat, "SELECT count(*) FROM analysis_shape WHERE bands IS NOT NULL"), 0, "none left in bands");
        assert_eq!(count(&sig, "SELECT count(*) FROM signals"), with_signals - 12, "each carried once (the orphans' 12 not)");
        assert_eq!(count(&cat, "SELECT count(*) FROM analysis_shape a WHERE NOT EXISTS (SELECT 1 FROM files f WHERE f.folder = a.folder AND f.rel = a.rel)"), 0, "the orphans gone");
        assert_eq!((moved.carried, moved.dropped), ((with_signals - 12) as u64, 20), "{moved:?}");
        assert!(move_signals(&mut cat, &mut sig, budget, FORMAT, &|_| Ok(())).unwrap().is_none(), "done before: nothing");
        let marked: String = cat.query_row("SELECT value FROM meta WHERE key = ?1", [MOVED], |r| r.get(0)).unwrap();
        assert!(marked.contains("\"carried\""), "{marked}");
    }

    /// AN2.2: no batch holds more than its budget of signals, but for one row larger than it alone.
    #[test]
    fn a_batch_stays_within_its_bytes() {
        let d = dir("bytes");
        let file = catalogue(&d, 40, 0);
        let mut cat = Connection::open(&file).unwrap();
        let mut sig = open(Some(&file_beside(&file))).unwrap();
        let seen = std::cell::RefCell::new(Vec::new());
        let before = std::cell::Cell::new(0i64);
        let budget = 100_000;
        move_signals(&mut cat, &mut sig, budget, FORMAT, &|_| {
            let now = count(&sig_reader(&file), "SELECT COALESCE(sum(length(signals)), 0) FROM signals");
            seen.borrow_mut().push(now - before.get());
            before.set(now);
            Ok(())
        })
        .unwrap();
        let batches = seen.into_inner();
        assert!(batches.iter().all(|b| *b as usize <= budget || *b > 2 * 1024 * 1024), "{batches:?}");
        assert!(batches.iter().any(|b| *b > 2 * 1024 * 1024), "the 2 MB row alone in its batch: {batches:?}");
    }

    fn sig_reader(file: &Path) -> Connection {
        Connection::open(file_beside(file)).unwrap()
    }

    /// AN2.3: after the move, the catalogue is compacted by a copy and a swap: it shrinks to its pages in use within a page's margin,
    /// its integrity is whole, and no `-wal` of the old file is left.
    #[test]
    fn the_catalogue_is_compacted_by_a_copy_and_a_swap() {
        let d = dir("compact");
        let file = catalogue(&d, 300, 5);
        let (moved, compacted) = before_open(&file, FORMAT, &|_| u64::MAX).unwrap();
        assert!(moved.is_some_and(|m| m.carried > 0), "{moved:?}");
        let Compacted::Done { before, after } = compacted else { panic!("{compacted:?}") };
        assert!(after < before / 2, "{before} -> {after}");
        let c = Connection::open(&file).unwrap();
        let (pages, free, size): (i64, i64, i64) =
            (count(&c, "PRAGMA page_count"), count(&c, "PRAGMA freelist_count"), count(&c, "PRAGMA page_size"));
        assert!(free <= 1, "compacted: {free} free of {pages}");
        assert_eq!(std::fs::metadata(&file).unwrap().len() as i64, pages * size);
        assert_eq!(c.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
        assert!(count(&c, &format!("SELECT count(*) FROM meta WHERE key = '{COMPACTED}'")) == 1, "its mark in the new file");
        drop(c);
        assert!(!d.join("catalogue.sqlite.compacting").exists(), "no partial copy left");
        assert_eq!(before_open(&file, FORMAT, &|_| u64::MAX).unwrap(), (None, Compacted::Nothing), "done before");
    }

    /// AN2.3: a compaction cut off (its partial copy left) leaves the catalogue as it was; the next start removes the partial copy and
    /// compacts. Too little room waits for the next start (Q-AN2-4).
    #[test]
    fn a_compaction_cut_off_leaves_the_catalogue_whole() {
        let d = dir("cut-compact");
        let file = catalogue(&d, 200, 0);
        let free_none = |_: &Path| 0u64;
        let (moved, waits) = before_open(&file, FORMAT, &free_none).unwrap();
        assert!(moved.is_some(), "the move needs no room of its own");
        assert!(matches!(waits, Compacted::Waits { needs } if needs > 0), "{waits:?}");
        std::fs::write(d.join("catalogue.sqlite.compacting"), b"half a file").unwrap();
        std::fs::write(d.join("catalogue.sqlite.compacting-journal"), b"its journal").unwrap();
        let c = Connection::open(&file).unwrap();
        assert_eq!(c.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok", "the catalogue as it was");
        drop(c);
        let (_, compacted) = before_open(&file, FORMAT, &|_| u64::MAX).unwrap();
        assert!(matches!(compacted, Compacted::Done { .. }), "{compacted:?}");
        assert!(!d.join("catalogue.sqlite.compacting").exists() && !d.join("catalogue.sqlite.compacting-journal").exists(), "nothing of the cut-off left");
    }

    /// AN2.6: a fresh install has nothing to move: the move marks at once with zeros, and nothing is compacted (no copy and swap of an
    /// empty file).
    #[test]
    fn a_fresh_install_has_nothing_to_move() {
        let d = dir("fresh");
        let file = d.join("catalogue.sqlite");
        assert_eq!(before_open(&file, FORMAT, &|_| u64::MAX).unwrap(), (None, Compacted::Nothing), "no file yet: nothing");
        drop(super::super::Catalogue::open(Some(&file), Vec::new()).unwrap());
        let (moved, compacted) = before_open(&file, FORMAT, &|_| u64::MAX).unwrap();
        assert_eq!(moved, Some(Moved::default()), "marked with zeros");
        assert_eq!(compacted, Compacted::Nothing, "nothing compacted");
        assert!(!d.join("catalogue.sqlite.compacting").exists());
    }

    fn signals(n: u8) -> cratarr_media::analysis::signals::Signals {
        cratarr_media::analysis::signals::Signals(vec![FORMAT, n, n, n])
    }

    fn kept_in_own_file(file: &Path) -> Vec<(i64, String)> {
        let c = Connection::open(file_beside(file)).unwrap();
        let mut st = c.prepare("SELECT folder, rel FROM signals ORDER BY folder, rel").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    }

    /// AN2.5: the visuals keep and read their signals in their own file, never `bands`; a file changed since is not served.
    #[test]
    fn the_visuals_signals_are_kept_in_their_own_file() {
        let d = dir("readers");
        let file = catalogue(&d, 3, 0);
        let cat = super::super::Catalogue::open(Some(&file), Vec::new()).unwrap();
        cat.db_for_tests().execute("UPDATE analysis_shape SET bands = NULL", []).unwrap();
        assert!(cat.store_signals(FolderKey::of_row(0), "A/0001.flac", 10, 5, &signals(9)).unwrap(), "kept for the file as analysed");
        assert_eq!(cat.signals_of(FolderKey::of_row(0), "A/0001.flac").flatten().map(|s| s.0), Some(signals(9).0), "read back");
        assert_eq!(kept_in_own_file(&file), vec![(0, "A/0001.flac".to_string())], "in signals.sqlite");
        let bands: i64 = cat.db_for_tests().query_row("SELECT count(*) FROM analysis_shape WHERE bands IS NOT NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(bands, 0, "never in the catalogue's bands");
        assert!(!cat.store_signals(FolderKey::of_row(0), "A/0002.flac", 11, 5, &signals(1)).unwrap(), "never for a file not analysed as it is now");
        cat.db_for_tests().execute("UPDATE files SET size = 12 WHERE rel = 'A/0001.flac'", []).unwrap();
        assert!(cat.signals_of(FolderKey::of_row(0), "A/0001.flac").flatten().is_none(), "a file changed since: not served");
    }

    /// AN2.5: a folder moved keeps its files' signals, by the new key; a file gone takes its signals with it at the library's next pass.
    #[test]
    fn signals_follow_a_move_and_go_with_a_delete() {
        let d = dir("follow");
        let file = catalogue(&d, 3, 0);
        let cat = super::super::Catalogue::open(Some(&file), Vec::new()).unwrap();
        for rel in ["A/0000.flac", "A/0001.flac"] {
            assert!(cat.store_signals(FolderKey::of_row(0), rel, 10, 5, &signals(2)).unwrap());
        }
        cat.move_files(0, "A", 0, "B").unwrap();
        assert!(cat.signals_of(FolderKey::of_row(0), "B/0000.flac").flatten().is_some(), "followed the move");
        assert_eq!(kept_in_own_file(&file), vec![(0, "B/0000.flac".to_string()), (0, "B/0001.flac".to_string())]);
        cat.db_for_tests().execute("DELETE FROM files WHERE rel = 'B/0001.flac'", []).unwrap();
        cat.identify().unwrap();
        assert_eq!(kept_in_own_file(&file), vec![(0, "B/0000.flac".to_string())], "the gone file's signals swept");
    }

    /// AN2.6: after the step no statement of the catalogue reads or writes `bands` (the column stays in the schema, always NULL), as
    /// 0.17 pinned the old `band_wave`: the visuals' signals are signals.sqlite's alone.
    #[test]
    fn no_statement_reads_or_writes_bands() {
        let code = cratarr_test_utils::code::file(concat!(env!("CARGO_MANIFEST_DIR"), "/src/catalogue/mod.rs")).unwrap() + &cratarr_test_utils::code::module(concat!(env!("CARGO_MANIFEST_DIR"), "/src/catalogue/parts/mod.rs")).unwrap();
        // The column as SQL names it, or as the old shape reads passed it: never a comment's or a log's words ("three bands").
        let as_column = ["\"bands\"", ".bands", "bands =", "bands IS", ", bands", "(bands"];
        let uses: Vec<&str> = code
            .lines()
            .filter(|l| !l.trim_start().starts_with("//") && !l.trim_start().starts_with("--"))
            .filter(|l| as_column.iter().any(|c| l.contains(c)))
            .collect();
        assert!(uses.is_empty(), "the catalogue reads or writes bands: {uses:#?}");
        assert!(code.contains("(\"analysis_shape\", \"bands BLOB\"),"), "the column stays in the schema, always NULL");
    }

    /// AN2.7: the signals' file unopenable (made a folder): the catalogue's other reads answer as ever; the visuals get none, said
    /// once, and never read `bands`.
    #[test]
    fn the_hot_paths_answer_without_the_signals_file() {
        let d = dir("hot");
        let file = catalogue(&d, 3, 0);
        std::fs::create_dir_all(file_beside(&file)).unwrap();
        let cat = super::super::Catalogue::open(Some(&file), Vec::new()).unwrap();
        assert!(cat.beats_of(FolderKey::of_row(0), "A/0000.flac").is_some(), "the shape's other reads answer");
        assert!(cat.signals_of(FolderKey::of_row(0), "A/0000.flac").is_some_and(|s| s.is_none()), "no signals, worked out again");
        assert!(!cat.store_signals(FolderKey::of_row(0), "A/0000.flac", 10, 5, &signals(1)).unwrap(), "none kept");
        cat.identify().unwrap();
    }

    /// AN2.4's driver (not a test of its own; run by hand in a container capped as production is): the step on a copy of production's
    /// catalogue at `CRATARR_REHEARSE`, its figures printed. `CRATARR_REHEARSE_EXPECT=1` checks the carried count against the rows
    /// today's readers would serve, counted first.
    #[test]
    #[ignore = "AN2.4's rehearsal, by hand: CRATARR_REHEARSE=<a copy of catalogue.sqlite>"]
    fn rehearse_the_signals_step_on_a_copy() {
        let Ok(file) = std::env::var("CRATARR_REHEARSE") else { return };
        let file = PathBuf::from(file);
        let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let mb = |b: u64| b / (1024 * 1024);
        let servable = if std::env::var("CRATARR_REHEARSE_EXPECT").is_ok() {
            let c = Connection::open(&file).unwrap();
            Some(count(
                &c,
                &format!(
                    "SELECT count(*) FROM analysis_shape s JOIN files f ON f.folder = s.folder AND f.rel = s.rel
                       JOIN analysis a ON a.folder = s.folder AND a.rel = s.rel
                     WHERE s.bands IS NOT NULL AND (length(s.bands) = 0 OR substr(s.bands, 1, 1) = X'{FORMAT:02X}')
                       AND a.size = f.size AND a.mtime = f.mtime"
                ),
            ))
        } else {
            None
        };
        println!("rehearsal: catalogue {} MB, signals {} MB before", mb(size(&file)), mb(size(&file_beside(&file))));
        let started = std::time::Instant::now();
        let (moved, compacted) = before_open(&file, cratarr_media::analysis::signals::FORMAT, &|_| u64::MAX).unwrap();
        println!("rehearsal: step {} s; moved {moved:?}; compacted {compacted:?}", started.elapsed().as_secs());
        println!("rehearsal: catalogue {} MB, signals {} MB after", mb(size(&file)), mb(size(&file_beside(&file))));
        if let (Some(servable), Some(m)) = (servable, moved) {
            println!("rehearsal: servable before {servable}, carried {}", m.carried);
            assert_eq!(m.carried as i64, servable, "carried = the rows today's readers serve");
        }
        for f in [file.clone(), file_beside(&file)] {
            let c = Connection::open(&f).unwrap();
            assert_eq!(c.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok", "{}", f.display());
        }
        let c = Connection::open(&file).unwrap();
        println!(
            "rehearsal: bands left {}, orphans left {}, signals rows {}",
            count(&c, "SELECT count(*) FROM analysis_shape WHERE bands IS NOT NULL"),
            count(&c, "SELECT count(*) FROM analysis_shape a WHERE NOT EXISTS (SELECT 1 FROM files f WHERE f.folder = a.folder AND f.rel = a.rel)"),
            count(&Connection::open(file_beside(&file)).unwrap(), "SELECT count(*) FROM signals"),
        );
    }
}
