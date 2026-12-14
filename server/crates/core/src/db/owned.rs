//! A store's file as one owner reaches it (SCENARIOS-S3 SE2's first part; its rulings Q1, Q2). An owner crate takes its file
//! through [`Owned`], and every statement made through it is made as that owner; a function handed another owner's
//! transaction (one write spanning owners in one file) runs its statements in [`as_owner`].
//!
//! Under `test-utils`, every connection of a store carries an SQLite authorizer that asks `cratarr_domain::owners` of each
//! statement as it is prepared: one using a table its owner may not touch is refused there, so every suite holds the rule as it
//! runs. A trigger's statements are its table's (the trigger is the schema's); temporary tables are the connection's own.
//! A statement prepared once and cached (`prepare_cached`) is not asked again: each owner's statements are its own text.

use std::marker::PhantomData;

use anyhow::Result;
use cratarr_domain::owners::Owner;
use rusqlite::{Connection, Transaction};

use super::{Store, Turns};

/// An owner crate's mark: one type per owner, so a handle says whose it is.
pub trait Owns {
    const OWNER: Owner;
}

/// A store's file as owner `O` reaches it: the store's calls, each made as `O`.
pub struct Owned<'s, O: Owns> {
    store: &'s Store,
    owner: PhantomData<fn() -> O>,
}

impl Store {
    /// This file as owner `O` reaches it.
    pub fn owned<O: Owns>(&self) -> Owned<'_, O> {
        Owned { store: self, owner: PhantomData }
    }
}

impl<O: Owns> Owned<'_, O> {
    /// [`Store::read_blocking`], made as `O`.
    #[track_caller]
    pub fn read_blocking<R>(&self, what: &'static str, f: impl FnOnce(&Connection) -> Result<R>) -> Result<R> {
        let _as = Acting::now(O::OWNER);
        self.store.read_blocking(what, f)
    }

    /// [`Store::read_or_default`], made as `O`.
    #[track_caller]
    pub fn read_or_default<R: Default>(&self, what: &'static str, f: impl FnOnce(&Connection) -> R) -> R {
        let _as = Acting::now(O::OWNER);
        self.store.read_or_default(what, f)
    }

    /// [`Store::write_blocking`], made as `O`.
    #[track_caller]
    pub fn write_blocking<R>(&self, f: impl FnOnce(&Transaction) -> Result<R>) -> Result<R> {
        let _as = Acting::now(O::OWNER);
        self.store.write_blocking(f)
    }

    /// [`Store::try_write_blocking`], made as `O`.
    #[track_caller]
    pub fn try_write_blocking<R>(&self, f: impl FnOnce(&Transaction) -> Result<R>) -> Option<Result<R>> {
        let _as = Acting::now(O::OWNER);
        self.store.try_write_blocking(f)
    }

    /// [`Store::write_step`], made as `O`.
    #[track_caller]
    pub fn write_step<R>(&self, change: i64, place: i64, f: impl FnOnce(&Transaction) -> Result<R>) -> Result<Option<R>> {
        let _as = Acting::now(O::OWNER);
        self.store.write_step(change, place, f)
    }

    /// [`Store::write_in_turns`], made as `O`.
    #[track_caller]
    pub fn write_in_turns(&self, job: &crate::run::job::Job, unit: impl FnMut(&Transaction) -> Result<bool>) -> Result<Turns> {
        let _as = Acting::now(O::OWNER);
        self.store.write_in_turns(job, unit)
    }
}

/// `f` made as owner `O`: an owner's function handed a transaction another owner opened (one write spanning owners in one
/// file, SE2; the index pass's records through its sink, Q2).
pub fn as_owner<O: Owns, R>(f: impl FnOnce() -> R) -> R {
    let _as = Acting::now(O::OWNER);
    f()
}

/// This thread's statements made as owner `O` while the mark lives: an owner's function, whoever calls it, its first line.
pub fn acting<O: Owns>() -> Acting {
    Acting::now(O::OWNER)
}

#[cfg(any(test, feature = "test-utils"))]
std::thread_local! {
    /// The owners this thread makes statements as now, the last the one acting.
    static ACTING: std::cell::RefCell<Vec<Owner>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// This thread makes its statements as an owner while the mark lives (tests only: nothing asks it otherwise).
#[must_use = "made as the owner only while the mark lives"]
pub struct Acting;

impl Acting {
    fn now(owner: Owner) -> Self {
        #[cfg(any(test, feature = "test-utils"))]
        ACTING.with(|a| a.borrow_mut().push(owner));
        #[cfg(not(any(test, feature = "test-utils")))]
        let _ = owner;
        Acting
    }
}

impl Drop for Acting {
    fn drop(&mut self) {
        #[cfg(any(test, feature = "test-utils"))]
        ACTING.with(|a| {
            a.borrow_mut().pop();
        });
    }
}

#[cfg(any(test, feature = "test-utils"))]
std::thread_local! {
    /// The bare writers this thread holds for a test (`Store::writer_for_tests`): while one is held, its rows are planted.
    static PLANTING: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The owner of `table` acting while the mark lives, where one claims it (SE2, Q1: one write across owners' tables, each
/// table's rows written as its owner's); none where no one does, the owner acting as it was.
pub fn acting_for(table: &str) -> Option<Acting> {
    #[cfg(any(test, feature = "test-utils"))]
    let owner = claims().owner_of(table);
    #[cfg(not(any(test, feature = "test-utils")))]
    let owner = cratarr_domain::owners::CLAIMS.owner_of(table);
    owner.map(Acting::now)
}

/// A test plants its rows while the mark lives, whoever owns the table (`Store::writer_for_tests`: rows no action makes).
#[cfg(any(test, feature = "test-utils"))]
pub(crate) struct Planting;

#[cfg(any(test, feature = "test-utils"))]
impl Planting {
    pub(crate) fn now() -> Self {
        PLANTING.with(|p| p.set(p.get() + 1));
        Planting
    }
}

#[cfg(any(test, feature = "test-utils"))]
impl Drop for Planting {
    fn drop(&mut self) {
        PLANTING.with(|p| p.set(p.get().saturating_sub(1)));
    }
}

/// The check on `conn` (tests): its statements asked of its store's fence while one is up (K3), then of the owners' claims, as
/// SQLite prepares them.
#[cfg(any(test, feature = "test-utils"))]
pub(crate) fn check(conn: &mut Connection, file: cratarr_domain::store::StoreName, fence: super::fence::Slot) -> Result<()> {
    conn.authorizer(Some(move |ctx: rusqlite::hooks::AuthContext<'_>| {
        // K3: the fence sees every statement of its store, a test's planting too (planting is let through the owners' check
        // alone); a trigger's and a temporary table's are no statement of the store's own.
        if !schema_or_temp(&ctx) && super::fence::refused(&fence, &ctx.action) {
            return rusqlite::hooks::Authorization::Deny;
        }
        asked(file, ctx)
    }))?;
    Ok(())
}

/// A use no check asks: a trigger's (the schema's), a temporary table's (the connection's own), or a test's planting.
#[cfg(any(test, feature = "test-utils"))]
fn exempt(ctx: &rusqlite::hooks::AuthContext<'_>) -> bool {
    schema_or_temp(ctx) || PLANTING.with(std::cell::Cell::get) > 0
}

/// A trigger's use (the schema's) or a temporary table's (the connection's own): no statement of the store's.
#[cfg(any(test, feature = "test-utils"))]
fn schema_or_temp(ctx: &rusqlite::hooks::AuthContext<'_>) -> bool {
    ctx.accessor.is_some() || ctx.database_name == Some("temp")
}

/// One statement's use of a table, asked: refused (an error as it is prepared) where its owner may not.
#[cfg(any(test, feature = "test-utils"))]
fn asked(file: cratarr_domain::store::StoreName, ctx: rusqlite::hooks::AuthContext<'_>) -> rusqlite::hooks::Authorization {
    use cratarr_domain::owners::Access;
    use rusqlite::hooks::{AuthAction, Authorization};
    if exempt(&ctx) {
        return Authorization::Allow;
    }
    let (table, access) = match ctx.action {
        AuthAction::Read { table_name, .. } => (table_name, Access::Read),
        AuthAction::Insert { table_name } | AuthAction::Delete { table_name } | AuthAction::Update { table_name, .. } => (table_name, Access::Write),
        _ => return Authorization::Allow,
    };
    let acting = ACTING.with(|a| a.borrow().last().copied());
    if claims().may(acting, file, table, access) {
        Authorization::Allow
    } else {
        tracing::error!(target: "store", store = file.as_str(), table, acting = ?acting, access = ?access, "a statement refused: not its owner's table (SE2)");
        // SE2: a test's output carries no log, so the refusal says itself there too, with the code that made the statement.
        eprintln!("SE2 refused: {access:?} of `{table}` ({}), made as {acting:?}, at:\n{}", file.as_str(), made_at());
        Authorization::Deny
    }
}

/// The project's frames of where a refused statement was made, innermost first (the check's own and SQLite's left out).
#[cfg(any(test, feature = "test-utils"))]
fn made_at() -> String {
    let trace = std::backtrace::Backtrace::force_capture().to_string();
    let lines: Vec<&str> = trace.lines().map(str::trim).collect();
    let mut frames = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        if l.contains(": cratarr_") && !l.contains("::db::owned::") && frames.len() < 24 {
            frames.push(*l);
            // Its file and line, where the trace has them.
            if let Some(at) = lines.get(i + 1).filter(|n| n.starts_with("at ")) {
                frames.push(*at);
            }
        }
    }
    if frames.is_empty() {
        return trace;
    }
    frames.join("\n")
}

/// The claims the check asks: the owners' (a test of the check sets its own).
#[cfg(any(test, feature = "test-utils"))]
fn claims() -> cratarr_domain::owners::Claims<'static> {
    #[cfg(test)]
    if let Some(c) = CLAIMS_FOR_TESTS.with(std::cell::Cell::get) {
        return c;
    }
    cratarr_domain::owners::CLAIMS
}

#[cfg(test)]
std::thread_local! {
    static CLAIMS_FOR_TESTS: std::cell::Cell<Option<cratarr_domain::owners::Claims<'static>>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use cratarr_domain::owners::Claims;
    use cratarr_domain::store::StoreName;

    struct Cat;
    impl Owns for Cat {
        const OWNER: Owner = Owner::Catalogue;
    }
    struct Rec;
    impl Owns for Rec {
        const OWNER: Owner = Owner::Records;
    }
    struct Med;
    impl Owns for Med {
        const OWNER: Owner = Owner::Media;
    }

    /// This thread's check asks `claims` while the mark lives.
    struct Claiming;
    impl Claiming {
        fn set(claims: Claims<'static>) -> Self {
            CLAIMS_FOR_TESTS.with(|c| c.set(Some(claims)));
            Claiming
        }
    }
    impl Drop for Claiming {
        fn drop(&mut self) {
            CLAIMS_FOR_TESTS.with(|c| c.set(None));
        }
    }

    fn count(c: &Connection, table: &str) -> Result<i64> {
        Ok(c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?)
    }

    /// SE2 (Q1): through its handle an owner writes its own tables and reads a lower owner's it declares; made as another owner, or
    /// as none, a statement on a claimed table is refused as it is prepared. A table no one claims is anyone's; a function handed
    /// another owner's transaction makes its statements as its own owner.
    #[test]
    fn a_statement_on_a_claimed_table_is_made_as_its_owner() {
        let _claims = Claiming::set(Claims {
            owned: &[(Owner::Catalogue, &["tracks"]), (Owner::Records, &["records"])],
            reads: &[(Owner::Records, &["tracks"])],
        });
        let w = super::super::open(None).unwrap();
        w.execute_batch("CREATE TABLE tracks (id INTEGER); CREATE TABLE records (id INTEGER); CREATE TABLE notes (id INTEGER);").unwrap();
        let s = Store::new(StoreName::Catalogue, None, w).unwrap();

        s.owned::<Cat>().write_blocking(|tx| Ok(tx.execute("INSERT INTO tracks VALUES (1)", [])?)).unwrap();
        assert_eq!(s.owned::<Rec>().read_blocking("a read below", |c| count(c, "tracks")).unwrap(), 1, "a read declared, below");
        let refused = s.owned::<Rec>().write_blocking(|tx| Ok(tx.execute("INSERT INTO tracks VALUES (2)", [])?));
        assert!(matches!(&refused, Err(e) if format!("{e:#}").contains("not authorized")), "a write of a lower owner's table: {refused:?}");
        assert!(s.owned::<Med>().read_blocking("a read above", |c| count(c, "tracks")).is_err(), "a read of a higher owner's table");
        assert_eq!(s.read_blocking("made as no owner", |c| count(c, "tracks")).unwrap_or(-1), 1, "a claimed table read, made as no owner");
        assert!(s.write_blocking(|tx| Ok(tx.execute("INSERT INTO tracks VALUES (4)", [])?)).is_err(), "a claimed table written, made as no owner");
        assert_eq!(s.read_blocking("no one's table", |c| count(c, "notes")).unwrap(), 0, "a table no one claims");

        s.owned::<Cat>()
            .write_blocking(|tx| {
                tx.execute("INSERT INTO tracks VALUES (3)", [])?;
                as_owner::<Rec, _>(|| tx.execute("INSERT INTO records VALUES (1)", []))?;
                Ok(())
            })
            .unwrap();
        assert_eq!(s.owned::<Rec>().read_blocking("its own", |c| count(c, "records")).unwrap(), 1, "one write, two owners");
        assert!(
            s.owned::<Cat>().write_blocking(|tx| Ok(tx.execute("INSERT INTO records VALUES (2)", [])?)).is_err(),
            "back as its own owner once the other's function returned"
        );
    }

    /// SE2 (Q1): one write across owners' tables, each table's rows written as its owner's (`acting_for`); a table no one claims
    /// leaves the owner acting as it was, and after it the owner is its own again.
    #[test]
    fn a_write_across_owners_is_made_as_each_tables_owner() {
        let _claims = Claiming::set(Claims { owned: &[(Owner::Media, &["analysis"]), (Owner::Catalogue, &["tracks"])], reads: &[] });
        let w = super::super::open(None).unwrap();
        w.execute_batch("CREATE TABLE tracks (id INTEGER); CREATE TABLE analysis (id INTEGER); CREATE TABLE notes (id INTEGER);").unwrap();
        let s = Store::new(StoreName::Catalogue, None, w).unwrap();
        let wrote = s.owned::<Cat>().write_blocking(|tx| {
            for table in ["tracks", "analysis", "notes"] {
                let _owner = acting_for(table);
                tx.execute(&format!("INSERT INTO {table} VALUES (1)"), [])?;
            }
            Ok(())
        });
        assert!(wrote.is_ok(), "each table as its owner's: {wrote:?}");
        assert!(
            s.owned::<Cat>().write_blocking(|tx| Ok(tx.execute("INSERT INTO analysis VALUES (2)", [])?)).is_err(),
            "the catalogue again, after"
        );
    }

    /// A test plants what it likes through the bare writer (`writer_for_tests`: rows no action makes), whoever owns the table; once
    /// it lets go, the rule holds again.
    #[test]
    fn a_test_plants_through_the_bare_writer() {
        let _claims = Claiming::set(Claims { owned: &[(Owner::Catalogue, &["tracks"])], reads: &[] });
        let w = super::super::open(None).unwrap();
        w.execute_batch("CREATE TABLE tracks (id INTEGER);").unwrap();
        let s = Store::new(StoreName::Catalogue, None, w).unwrap();
        let planted = s.writer_for_tests().execute("INSERT INTO tracks VALUES (1)", []);
        assert!(planted.is_ok(), "planted: {planted:?}");
        assert!(s.write_blocking(|tx| Ok(tx.execute("INSERT INTO tracks VALUES (2)", [])?)).is_err(), "the rule, after");
    }
}
