//! Opening Cratarr's SQLite files. Every connection keeps its temporary storage in memory: the image has no /tmp (FROM
//! scratch), so a sort, an index being built or a statement journal that spills to a temporary file fails with "disk I/O
//! error" (6410, no temporary directory). Crates did, 2026-10-17, on a connection that had lost the setting.

use std::path::Path;

use anyhow::{Context, Result};
use cratarr_domain::store::StoreName;

// K3: what a part may read and write, on its statements (tests).
#[cfg(any(test, feature = "test-utils"))]
pub mod fence;
pub mod marks;
pub mod owned;
pub mod store;
pub use owned::{Owned, Owns, as_owner};
pub use store::{Reading, Store, Turns, Writing};
use rusqlite::{Connection, OpenFlags};

/// A file to read and write (created when missing); `None`: in memory.
pub fn open(file: Option<&Path>) -> Result<Connection> {
    let conn = match file {
        Some(f) => Connection::open(f).with_context(|| format!("opening {}", f.display()))?,
        None => Connection::open_in_memory()?,
    };
    in_memory_temp(conn)
}

/// A file to read beside its writer (WAL), not to change.
pub fn open_read_only(file: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .with_context(|| format!("opening {} to read", file.display()))?;
    in_memory_temp(conn)
}

/// A store's lock or reader as the log sees it (SCENARIOS-ST1, Q-ST1-4: which lock each long read takes, before any store moves).
/// Held or waited for past `store::LONG_MS`, it is said once, at info, with the store, the lock (`writer` or `reader`), the
/// caller's file and line, and the time. Everything else is the connection: it derefs to it.
pub struct Held<C: std::ops::DerefMut<Target = Connection>> {
    conn: C,
    store: StoreName,
    lock: &'static str,
    at: &'static std::panic::Location<'static>,
    since: std::time::Instant,
}

impl<C: std::ops::DerefMut<Target = Connection>> std::ops::Deref for Held<C> {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        &self.conn
    }
}

impl<C: std::ops::DerefMut<Target = Connection>> std::ops::DerefMut for Held<C> {
    fn deref_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }
}

impl<C: std::ops::DerefMut<Target = Connection>> Drop for Held<C> {
    fn drop(&mut self) {
        let held_ms = u64::try_from(self.since.elapsed().as_millis()).unwrap_or(u64::MAX);
        if cratarr_domain::store::long(held_ms) {
            tracing::info!(target: "store", store = self.store.as_str(), lock = self.lock, at = %self.at, held_ms, "store held");
        }
    }
}

/// A store's writer, taken (a poisoned lock is taken as it is), and said in the log when it was waited for or held long: the
/// caller is the store's method that asked (`db()` passes its caller on).
#[track_caller]
pub fn writer(lock: &std::sync::Mutex<Connection>, store: StoreName) -> Held<std::sync::MutexGuard<'_, Connection>> {
    let at = std::panic::Location::caller();
    let asked = std::time::Instant::now();
    let conn = lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let waited_ms = u64::try_from(asked.elapsed().as_millis()).unwrap_or(u64::MAX);
    if cratarr_domain::store::long(waited_ms) {
        tracing::info!(target: "store", store = store.as_str(), lock = "writer", at = %at, waited_ms, "store waited");
    }
    Held { conn, store, lock: "writer", at, since: std::time::Instant::now() }
}

fn in_memory_temp(conn: Connection) -> Result<Connection> {
    conn.pragma_update(None, "temp_store", "MEMORY")?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(c: &Connection) -> i64 {
        c.query_row("PRAGMA temp_store", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn every_connection_keeps_its_temporary_storage_in_memory() {
        let dir = std::env::temp_dir().join(format!("cratarr-db-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("t.sqlite");
        let rw = open(Some(&file)).unwrap();
        rw.execute_batch("PRAGMA journal_mode = WAL; CREATE TABLE t (v TEXT);").unwrap();
        let ro = open_read_only(&file).unwrap();
        assert_eq!((temp_store(&rw), temp_store(&ro), temp_store(&open(None).unwrap())), (2, 2, 2));
        drop((rw, ro));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
