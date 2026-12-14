//! What a part may read and write, checked on its statements themselves (SCENARIOS-S3 K3): a test puts a [`Fence`] on a store
//! (`Store::fence_for_tests`), and while the guard it gets lives, every statement any of the store's connections prepares is asked
//! of it by SQLite's authorizer, beside SE2's owners (`owned::check`): a read of a table it keeps out, or a write outside the
//! tables it lets be written, is refused there. Whatever a statement read and wrote, what was refused, and how many statements
//! ran ([`Seen`]) the guard holds for the test to read. Tests only: nothing here is in a release build.
//!
//! - **Asked at prepare, so the caches are emptied:** a statement cached before the fence went up (`prepare_cached`) would not be
//!   asked again; the store's writer and its free readers drop their cached statements as the fence goes up and as it comes down.
//! - **Every connection:** the authorizer is each connection's; it reads the store's one slot, so a reader opened while the fence
//!   is up is fenced too.
//! - **Runs by the store the thread holds:** SQLite's trace, which sees each run, takes a plain function (rusqlite's `trace_v2`)
//!   and names no connection, so a store lending a connection marks its thread with its slot while it is lent ([`hold`]), and a
//!   run counts to the store the thread holds last ([`ran`]). One thread holding two stores at once while a fence is up on either
//!   would count its runs to the later, so it panics instead, naming both ([`hold`]): a count never silently wrong.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

use cratarr_domain::store::StoreName;
use rusqlite::hooks::AuthAction;

/// What a part may touch: the tables it may not read, and the only ones it may write (`None`: any).
#[derive(Debug, Clone, Copy, Default)]
pub struct Fence {
    pub read_not: &'static [&'static str],
    pub write_only: Option<&'static [&'static str]>,
}

/// What the store's statements did while the fence was up: the tables read and written, the columns read (`table.column`), each
/// use refused (`read t`, `write t`), and the statements run (each run, cached or not; a trigger's own not counted).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    pub read: BTreeSet<String>,
    /// Each column a statement read, as `table.column`: what a part's condition reads (K3: present files read by their
    /// `gone_at`, `trashed` and `folder`), said by SQLite as it prepares the statement.
    pub columns: BTreeSet<String>,
    pub written: BTreeSet<String>,
    pub refused: Vec<String>,
    pub runs: usize,
}

/// A store's fence while one is up, and what it saw: one slot, every connection's authorizer reading it.
pub(crate) type Slot = Arc<Mutex<Option<(Fence, Arc<Mutex<Seen>>)>>>;

std::thread_local! {
    /// The stores this thread holds now (a writer or a reader lent it), by the store's mark, with their fence slots and names.
    static HOLDING: RefCell<Vec<((usize, bool), Slot, StoreName)>> = const { RefCell::new(Vec::new()) };
}

/// A fence up on a store, until dropped.
#[must_use = "the fence is up only while its guard lives"]
pub struct Fenced<'s> {
    store: &'s super::Store,
    seen: Arc<Mutex<Seen>>,
}

impl Fenced<'_> {
    /// What the store's statements did so far.
    pub fn seen(&self) -> Seen {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl Drop for Fenced<'_> {
    fn drop(&mut self) {
        *self.store.fence_slot().lock().unwrap_or_else(PoisonError::into_inner) = None;
        // A statement refused under it, cached since, asked again.
        self.store.flush_cached_for_tests();
    }
}

impl super::Store {
    /// K3: `fence` put on this store until the guard drops: on its writer and every reader, open now or opened while it is up.
    pub fn fence_for_tests(&self, fence: Fence) -> Fenced<'_> {
        let seen = Arc::new(Mutex::new(Seen::default()));
        *self.fence_slot().lock().unwrap_or_else(PoisonError::into_inner) = Some((fence, seen.clone()));
        // A statement cached before it, asked under it.
        self.flush_cached_for_tests();
        Fenced { store: self, seen }
    }
}

/// Whether the fence up in `slot` refuses `action`, said in what it saw; what it lets through, said too.
pub(crate) fn refused(slot: &Slot, action: &AuthAction<'_>) -> bool {
    let (table, column, write) = match *action {
        AuthAction::Read { table_name, column_name } => (table_name, Some(column_name), false),
        AuthAction::Insert { table_name } | AuthAction::Delete { table_name } | AuthAction::Update { table_name, .. } => (table_name, None, true),
        _ => return false,
    };
    // SQLite's own schema, read as any statement is prepared: no part's table.
    if table.starts_with("sqlite_") {
        return false;
    }
    let up = slot.lock().unwrap_or_else(PoisonError::into_inner);
    let Some((fence, seen)) = up.as_ref() else { return false };
    let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
    let kept_out = if write { fence.write_only.is_some_and(|only| !only.contains(&table)) } else { fence.read_not.contains(&table) };
    if kept_out {
        let said = format!("{} {table}", if write { "write" } else { "read" });
        if seen.refused.last() != Some(&said) {
            seen.refused.push(said);
        }
        return true;
    }
    if write {
        seen.written.insert(table.to_string());
    } else {
        seen.read.insert(table.to_string());
        // A column SQLite names (none: a table read whole, as `count(*)` reads it).
        if let Some(column) = column.filter(|c| !c.is_empty()) {
            seen.columns.insert(format!("{table}.{column}"));
        }
    }
    false
}

/// This thread holds the store marked `id` (its `Mark`), named `name`, whose fence slot is `slot`. Panics where it holds another
/// store already and a fence is up on either: a run would be credited to the later store.
pub(crate) fn hold(id: (usize, bool), slot: &Slot, name: StoreName) {
    let up = |s: &Slot| s.lock().unwrap_or_else(PoisonError::into_inner).is_some();
    HOLDING.with(|h| {
        let other = h.borrow().iter().find(|(x, s, _)| x.0 != id.0 && (up(s) || up(slot))).map(|(.., n)| *n);
        if let Some(other) = other {
            panic!("K3: a fence counts runs while this thread holds {other:?} and then {name:?}: a run would be credited to the later store");
        }
        h.borrow_mut().push((id, slot.clone(), name));
    });
}

/// This thread lets go of the store marked `id`.
pub(crate) fn let_go(id: (usize, bool)) {
    HOLDING.with(|h| {
        let mut h = h.borrow_mut();
        if let Some(i) = h.iter().rposition(|(x, ..)| *x == id) {
            h.remove(i);
        }
    });
}

/// A statement began on this thread: a run of the fence up on the store it holds last, if one is.
pub(crate) fn ran() {
    HOLDING.with(|h| {
        if let Some((_, slot, _)) = h.borrow().last()
            && let Some((_, seen)) = slot.lock().unwrap_or_else(PoisonError::into_inner).as_ref()
        {
            seen.lock().unwrap_or_else(PoisonError::into_inner).runs += 1;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Store;
    use cratarr_domain::store::StoreName;
    use rusqlite::Connection;

    /// A store in memory with two tables, `a` and `b`.
    fn two_tables() -> Store {
        let w = super::super::open(None).unwrap();
        w.execute_batch("CREATE TABLE a (v INTEGER); CREATE TABLE b (v INTEGER); INSERT INTO a VALUES (1);").unwrap();
        Store::new(StoreName::Catalogue, None, w).unwrap()
    }

    fn count(c: &Connection, table: &str) -> rusqlite::Result<i64> {
        c.prepare_cached(&format!("SELECT count(*) FROM {table}"))?.query_row([], |r| r.get(0))
    }

    /// K3: a table the fence keeps out is refused as its statement is prepared, and said; another is read, and said.
    #[test]
    fn a_fenced_table_is_not_read() {
        let s = two_tables();
        let f = s.fence_for_tests(Fence { read_not: &["a"], write_only: None });
        assert!(s.read_blocking("a", |c| Ok(count(c, "a")?)).is_err(), "a is kept out");
        assert_eq!(s.read_blocking("b", |c| Ok(count(c, "b")?)).unwrap(), 0);
        let seen = f.seen();
        assert_eq!(seen.refused, ["read a"]);
        assert!(seen.read.contains("b") && !seen.read.contains("a"), "{seen:?}");
    }

    /// K3: the columns a statement reads are said, each as `table.column`, a condition's as much as a result's.
    #[test]
    fn the_columns_a_statement_reads_are_said() {
        let s = Store::new(StoreName::Catalogue, None, {
            let w = super::super::open(None).unwrap();
            w.execute_batch("CREATE TABLE a (v INTEGER, w INTEGER, x INTEGER); INSERT INTO a VALUES (1, 2, 3);").unwrap();
            w
        })
        .unwrap();
        let f = s.fence_for_tests(Fence::default());
        let v: i64 = s.read_blocking("a read", |c| Ok(c.query_row("SELECT v FROM a WHERE w = 2", [], |r| r.get(0))?)).unwrap();
        let seen = f.seen();
        drop(f);
        assert_eq!(v, 1);
        assert_eq!(seen.columns, BTreeSet::from(["a.v".to_string(), "a.w".to_string()]), "the result's and the condition's, never x: {seen:?}");
    }

    /// K3: a write outside the tables the fence lets be written is refused; one inside is made, and said.
    #[test]
    fn a_write_outside_the_fence_is_refused() {
        let s = two_tables();
        let f = s.fence_for_tests(Fence { read_not: &[], write_only: Some(&["b"]) });
        assert!(s.write_blocking(|tx| Ok(tx.execute("INSERT INTO a VALUES (2)", [])?)).is_err(), "a may not be written");
        assert_eq!(s.write_blocking(|tx| Ok(tx.execute("INSERT INTO b VALUES (2)", [])?)).unwrap(), 1);
        let seen = f.seen();
        assert_eq!(seen.refused, ["write a"]);
        assert_eq!(seen.written, BTreeSet::from(["b".to_string()]));
    }

    /// K3: a statement cached before the fence went up is asked again under it; the fence down, nothing it refused stays refused.
    #[test]
    fn a_cached_statement_is_asked_again_and_the_fence_comes_down_whole() {
        let s = two_tables();
        assert_eq!(s.read_blocking("before", |c| Ok(count(c, "a")?)).unwrap(), 1, "cached before the fence");
        {
            let f = s.fence_for_tests(Fence { read_not: &["a"], write_only: None });
            assert!(s.read_blocking("under it", |c| Ok(count(c, "a")?)).is_err(), "the cached statement asked again");
            assert_eq!(f.seen().refused, ["read a"]);
        }
        assert_eq!(s.read_blocking("after", |c| Ok(count(c, "a")?)).unwrap(), 1, "the fence down: read again");
    }

    /// K3: a thread holding two stores while a fence is up on one fails loudly, naming both, rather than crediting a run to the
    /// later store.
    #[test]
    #[should_panic(expected = "a run would be credited to the later store")]
    fn two_stores_held_under_a_fence_panic() {
        let (one, two) = (two_tables(), two_tables());
        let _f = one.fence_for_tests(Fence::default());
        let _held = one.writer_for_tests();
        let _ = two.read_blocking("the second", |c| Ok(count(c, "b")?));
    }

    /// K3: every statement run counts, a cached one run again too, on the writer and on a reader; a reader opened while the fence
    /// is up is fenced.
    #[test]
    fn every_run_counts_and_a_reader_opened_later_is_fenced() {
        let dir = std::env::temp_dir().join(format!("cratarr-fence-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.sqlite");
        let w = super::super::open(Some(&file)).unwrap();
        w.execute_batch("PRAGMA journal_mode = WAL; CREATE TABLE a (v INTEGER); CREATE TABLE b (v INTEGER);").unwrap();
        let s = Store::new(StoreName::Catalogue, Some(&file), w).unwrap();
        let f = s.fence_for_tests(Fence { read_not: &["a"], write_only: None });
        for _ in 0..3 {
            assert_eq!(s.read_blocking("b", |c| Ok(count(c, "b")?)).unwrap(), 0);
        }
        assert!(s.read_blocking("a", |c| Ok(count(c, "a")?)).is_err(), "the reader opened under the fence is fenced");
        assert_eq!(f.seen().runs, 3, "three runs of one cached statement");
        drop(f);
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }
}
