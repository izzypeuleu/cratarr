//! The one table of Changes (SCENARIOS-GF §0; DOMAIN-CORE §11): every command on the one path keeps its Change here, in the
//! journal's file beside RN's job rows and DI01's, on its one connection. A row is kept for good; what undoing it needs
//! (`data`) goes with its kind's window (T-GF-11). Its id is never handed out again (AUTOINCREMENT), and its token is `j<id>`.
//!
//! - **Write-ahead** (`intend_change`): written before its command applies, as `waiting` (its job not started) or `running`;
//!   then `change_applied` with the rev its own change-log rows took (CP9), or `forget_change`: it never happened.
//! - **One outcome at a time**, each a compare-and-set on its `state`: a job's `start_change` against an Undo's
//!   `cancel_change` (CP8), two Undos' `claim_undo` (CP3); the loser changes nothing.
//! - **A resend finds its Change** by its account and key (`change_by_key`; `intend_change` answers the one already kept).
//! - Named apart from the album events' `intend`, `applied` and `forget` (`journal.rs`), which GF's rest folds into this table.

use cratarr_domain::ids::AccountId;
use anyhow::{Result, anyhow};
use cratarr_domain::change::{Change, ChangeId, ChangeKind, Step, UndoState};
use cratarr_domain::steps::{Planned, Row as StepRow, State as StepState, StepKind};
use rusqlite::{OptionalExtension, Row, params};

use crate::journal::Journal;

/// The table, made when missing: safe at every open.
pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS entries (
  id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, account TEXT, at INTEGER NOT NULL, object TEXT NOT NULL,
  name TEXT NOT NULL, data TEXT NOT NULL, steps TEXT NOT NULL DEFAULT '[]', state TEXT NOT NULL, key TEXT, rev INTEGER,
  answer TEXT, undone_at INTEGER, undone_by TEXT, undo_rev INTEGER);
CREATE UNIQUE INDEX IF NOT EXISTS entries_key ON entries (coalesce(account, ''), key) WHERE key IS NOT NULL;
CREATE TABLE IF NOT EXISTS change_steps (
  change INTEGER NOT NULL, place INTEGER NOT NULL, kind TEXT NOT NULL, what TEXT NOT NULL, data TEXT NOT NULL,
  state TEXT NOT NULL DEFAULT 'pending', why TEXT, tries INTEGER NOT NULL DEFAULT 0, next_at INTEGER NOT NULL DEFAULT 0, cause TEXT,
  PRIMARY KEY (change, place)) WITHOUT ROWID;
";

/// Written ahead, or the one its account's key found (`intend_change`, `intend_with_steps`): its id, and whether it is new.
fn intend_in(tx: &rusqlite::Connection, c: &Change) -> Result<(ChangeId, bool)> {
    // SE2: the base's tables written here, made as the base.
    let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
    let made = tx.execute(
        "INSERT OR IGNORE INTO entries (kind, account, at, object, name, data, steps, state, key) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![c.kind.name(), c.who, c.at, c.object, c.name, c.data, serde_json::to_string(&c.steps)?, state_of(c), c.key],
    )? == 1;
    if made {
        return Ok((ChangeId(tx.last_insert_rowid()), true));
    }
    let id: i64 = tx.query_row(
        "SELECT id FROM entries WHERE coalesce(account, '') = coalesce(?1, '') AND key = ?2",
        params![c.who, c.key],
        |r| r.get(0),
    )?;
    Ok((ChangeId(id), false))
}

/// A change's step as kept (SE1b): its place, state, tries and when it is due (what `steps::next` reads), and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepKept {
    pub change: ChangeId,
    pub row: StepRow,
    pub kind: StepKind,
    pub what: String,
    pub data: String,
    /// Its last failed try's cause.
    pub cause: Option<String>,
}

const STEP_COLUMNS: &str = "change, place, kind, what, data, state, why, tries, next_at, cause";

/// A step row read back; `None` for a kind this build doesn't know.
fn step_kept(r: &Row) -> rusqlite::Result<Option<StepKept>> {
    let Some(kind) = StepKind::of(&r.get::<_, String>(2)?) else { return Ok(None) };
    let state = match r.get::<_, String>(5)?.as_str() {
        "done" => StepState::Done,
        "undone" => StepState::Undone,
        "not_undone" => StepState::NotUndone(r.get::<_, Option<String>>(6)?.unwrap_or_default()),
        "dropped" => StepState::Dropped,
        _ => StepState::Pending,
    };
    Ok(Some(StepKept {
        change: ChangeId(r.get(0)?),
        row: StepRow { place: r.get(1)?, state, tries: r.get(7)?, next_at: r.get(8)? },
        kind,
        what: r.get(3)?,
        data: r.get(4)?,
        cause: r.get(9)?,
    }))
}

/// A Change as kept, with what its command answered (a resend gets it again) and the rev its Undo took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub change: Change,
    /// Its command's result, as answered (JSON); none before it applied.
    pub answer: Option<String>,
    pub undo_rev: Option<i64>,
}

const COLUMNS: &str = "id, kind, account, at, object, name, data, steps, state, key, rev, answer, undone_at, undone_by, undo_rev";

fn state_of(c: &Change) -> &'static str {
    match c.state {
        UndoState::Waiting => "waiting",
        UndoState::Running => "running",
        UndoState::Open => "open",
        UndoState::Undoing { .. } => "undoing",
        UndoState::Undone { .. } => "undone",
        UndoState::NoLonger => "no_longer",
    }
}

/// A row read back; `None` for a kind this build doesn't know (it can't be undone here).
fn kept(r: &Row) -> rusqlite::Result<Option<Kept>> {
    let kind: String = r.get(1)?;
    let Some(kind) = ChangeKind::of(&kind) else { return Ok(None) };
    let (state, undone_at, by): (String, Option<i64>, Option<String>) = (r.get(8)?, r.get(12)?, r.get(13)?);
    let state = match state.as_str() {
        "waiting" => UndoState::Waiting,
        "running" => UndoState::Running,
        "open" => UndoState::Open,
        "undoing" => UndoState::Undoing { by },
        "undone" => UndoState::Undone { at: undone_at.unwrap_or_default(), by },
        _ => UndoState::NoLonger,
    };
    let steps: String = r.get(7)?;
    let change = Change {
        id: ChangeId(r.get(0)?),
        kind,
        who: r.get(2)?,
        at: r.get(3)?,
        object: r.get(4)?,
        name: r.get(5)?,
        data: r.get(6)?,
        steps: serde_json::from_str::<Vec<Step>>(&steps).unwrap_or_default(),
        state,
        key: r.get(9)?,
        rev: r.get(10)?,
    };
    Ok(Some(Kept { change, answer: r.get(11)?, undo_rev: r.get(14)? }))
}

impl Journal {
    /// Write-ahead (§0's `intend`): `c` kept before its command applies, `waiting` or `running` as its state says, its id
    /// given now (the token the answer carries at once). A Change already kept with its account's key is that one: the id
    /// and `false`.
    pub fn intend_change(&self, c: &Change) -> Result<(ChangeId, bool)> {
        if !matches!(c.state, UndoState::Waiting | UndoState::Running) {
            return Err(anyhow!("a Change is intended waiting or running"));
        }
        // SE1: written ahead, or the one its key found, in one transaction.
        self.write_blocking(|tx| intend_in(tx, c))
    }

    /// Write-ahead with its steps (SE1b, SCENARIOS-S3: a change that crosses a boundary): `c` kept as `intend_change` keeps it,
    /// and its steps planned with it in the same transaction, each pending, in their order. A resend (its key kept) plans nothing
    /// anew: the steps are the first's.
    pub fn intend_with_steps(&self, c: &Change, steps: &[Planned]) -> Result<(ChangeId, bool)> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        if !matches!(c.state, UndoState::Waiting | UndoState::Running) {
            return Err(anyhow!("a Change is intended waiting or running"));
        }
        self.write_blocking(|tx| {
            let (id, new) = intend_in(tx, c)?;
            if new {
                let mut put = tx.prepare_cached("INSERT INTO change_steps (change, place, kind, what, data) VALUES (?1, ?2, ?3, ?4, ?5)")?;
                for (place, s) in steps.iter().enumerate() {
                    put.execute(params![id.0, place as i64, s.kind.name(), s.what, s.data])?;
                }
            }
            Ok((id, new))
        })
    }

    /// A change's steps as kept, in their order (none: a change of one store, or none planned). On its reader.
    pub fn steps_of(&self, id: ChangeId) -> Result<Vec<StepKept>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let db = self.reader()?;
        let mut st = db.prepare_cached(&format!("SELECT {STEP_COLUMNS} FROM change_steps WHERE change = ?1 ORDER BY place"))?;
        let rows = st.query_map([id.0], step_kept)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.into_iter().flatten().collect())
    }

    /// A step done (`pending` to `done`): false where it was not pending (done already: its done mark is the first's).
    pub fn step_done(&self, id: ChangeId, place: u32) -> Result<bool> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        self.write_blocking(|tx| {
            Ok(tx.execute("UPDATE change_steps SET state = 'done', cause = NULL WHERE change = ?1 AND place = ?2 AND state = 'pending'", params![id.0, place])?
                == 1)
        })
    }

    /// A step's try failed at `now`, and why: counted, and due again by the steps' rule (`steps::again_at`). Its tries now; none
    /// where it was not pending.
    pub fn step_failed(&self, id: ChangeId, place: u32, cause: &str, now: i64) -> Result<Option<u32>> {
        self.failed(id, place, "pending", cause, now)
    }

    /// A done step's undo failed at `now` (its change dropped), and why: counted and due again as a step's try is. Its tries now;
    /// none where it was not done.
    pub fn undo_failed(&self, id: ChangeId, place: u32, cause: &str, now: i64) -> Result<Option<u32>> {
        self.failed(id, place, "done", cause, now)
    }

    /// A person's Try again on a stuck step (SE1b): due at once (`now`), its tries kept. False where it is neither pending nor done.
    pub fn step_retry(&self, id: ChangeId, place: u32, now: i64) -> Result<bool> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        self.write_blocking(|tx| {
            Ok(tx.execute("UPDATE change_steps SET next_at = ?3 WHERE change = ?1 AND place = ?2 AND state IN ('pending', 'done')", params![id.0, place, now])?
                == 1)
        })
    }

    /// A change dropped by a person (SE1b, `running` to `undoing`, by them), in one transaction: its steps not run never will be
    /// (`dropped`); its done ones are undone next, last first, their tries counted afresh. False where it was no longer running
    /// (one drop goes on).
    pub fn drop_change(&self, id: ChangeId, by: Option<&AccountId>) -> Result<bool> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        self.write_blocking(|tx| {
            if tx.execute("UPDATE entries SET state = 'undoing', undone_by = ?2 WHERE id = ?1 AND state = 'running'", params![id.0, by.map(AccountId::as_str)])? == 0 {
                return Ok(false);
            }
            tx.execute("UPDATE change_steps SET state = 'dropped' WHERE change = ?1 AND state = 'pending'", [id.0])?;
            tx.execute("UPDATE change_steps SET tries = 0, next_at = 0, cause = NULL WHERE change = ?1 AND state = 'done'", [id.0])?;
            Ok(true)
        })
    }

    /// A done step's undo, as it came out: `undone`, or `not_undone` with why. False where it was not done (marked once).
    pub fn step_undone(&self, id: ChangeId, place: u32, outcome: &StepState) -> Result<bool> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let why = match outcome {
            StepState::Undone => None,
            StepState::NotUndone(why) => Some(why.as_str()),
            other => return Err(anyhow!("an undo comes out undone or not undone, not {}", other.name())),
        };
        self.write_blocking(|tx| {
            Ok(tx.execute(
                "UPDATE change_steps SET state = ?3, why = ?4, cause = NULL WHERE change = ?1 AND place = ?2 AND state = 'done'",
                params![id.0, place, outcome.name(), why],
            )? == 1)
        })
    }

    /// A try failed of a step in `state`: counted, its cause kept, due again by the steps' rule.
    fn failed(&self, id: ChangeId, place: u32, state: &str, cause: &str, now: i64) -> Result<Option<u32>> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        self.write_blocking(|tx| {
            let tries: Option<u32> = tx
                .query_row("SELECT tries FROM change_steps WHERE change = ?1 AND place = ?2 AND state = ?3", params![id.0, place, state], |r| r.get(0))
                .optional()?;
            let Some(tries) = tries.map(|t| t + 1) else { return Ok(None) };
            tx.execute(
                "UPDATE change_steps SET tries = ?3, next_at = ?4, cause = ?5 WHERE change = ?1 AND place = ?2",
                params![id.0, place, tries, cratarr_domain::steps::again_at(tries, now), cause],
            )?;
            Ok(Some(tries))
        })
    }

    /// The steps stuck (`steps::stuck`: failed `steps::TRIES_MOST` times or more, pending in a change being applied or done in one
    /// being dropped), oldest change first: what Health shows, with their change and their cause. On its reader.
    pub fn stuck_steps(&self) -> Result<Vec<StepKept>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let db = self.reader()?;
        let mut st = db.prepare_cached(&format!(
            "SELECT {STEP_COLUMNS} FROM change_steps WHERE tries >= ?1 AND (
               (state = 'pending' AND change IN (SELECT id FROM entries WHERE state = 'running'))
               OR (state = 'done' AND change IN (SELECT id FROM entries WHERE state = 'undoing')))
             ORDER BY change, place"
        ))?;
        let rows = st.query_map([cratarr_domain::steps::TRIES_MOST], step_kept)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.into_iter().flatten().collect())
    }

    /// Its job starts (`waiting` to `running`): false when an Undo cancelled it first, and the job doesn't run (CP8).
    pub fn start_change(&self, id: ChangeId) -> Result<bool> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        Ok(self.write_blocking(|tx| Ok(tx.execute("UPDATE entries SET state = 'running' WHERE id = ?1 AND state = 'waiting'", [id.0])?))? == 1)
    }

    /// It applied: open for its Undo, at the rev its own change-log rows took, its command's answer kept. False when it was
    /// not running (cancelled, or settled already).
    pub fn change_applied(&self, id: ChangeId, rev: i64, answer: &str) -> Result<bool> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        Ok(self.write_blocking(|tx| Ok(tx.execute("UPDATE entries SET state = 'open', rev = ?2, answer = ?3 WHERE id = ?1 AND state = 'running'", params![id.0, rev, answer])?))?
            == 1)
    }

    /// It never happened (refused or failed before its store's write, or a stop the start found unapplied): gone.
    pub fn forget_change(&self, id: ChangeId) -> Result<()> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        self.write_blocking(|tx| Ok(tx.execute("DELETE FROM entries WHERE id = ?1 AND state IN ('waiting', 'running')", [id.0])?))?;
        Ok(())
    }

    /// An Undo of it before its job started (`waiting` to `undone`): nothing was applied. False when the job started first.
    pub fn cancel_change(&self, id: ChangeId, at: i64, by: Option<&AccountId>) -> Result<bool> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        Ok(self.write_blocking(|tx| Ok(tx.execute(
            "UPDATE entries SET state = 'undone', undone_at = ?2, undone_by = ?3 WHERE id = ?1 AND state = 'waiting'",
            params![id.0, at, by.map(AccountId::as_str)],
        )?))? == 1)
    }

    /// Take it for undoing (`open` to `undoing`): true for the one Undo that goes on; any other changes nothing (CP3).
    pub fn claim_undo(&self, id: ChangeId, by: Option<&AccountId>) -> Result<bool> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        Ok(self.write_blocking(|tx| Ok(tx.execute("UPDATE entries SET state = 'undoing', undone_by = ?2 WHERE id = ?1 AND state = 'open'", params![id.0, by.map(AccountId::as_str)])?))? == 1)
    }

    /// Hand a claim back (its Undo was refused or failed): it can be undone again.
    pub fn release_undo(&self, id: ChangeId) -> Result<()> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        self.write_blocking(|tx| Ok(tx.execute("UPDATE entries SET state = 'open', undone_by = NULL WHERE id = ?1 AND state = 'undoing'", [id.0])?))?;
        Ok(())
    }

    /// Its Undo done, at the rev it took: undone by whoever claimed it.
    pub fn change_undone(&self, id: ChangeId, at: i64, rev: i64) -> Result<bool> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        Ok(self.write_blocking(|tx| Ok(tx.execute("UPDATE entries SET state = 'undone', undone_at = ?2, undo_rev = ?3 WHERE id = ?1 AND state = 'undoing'", params![id.0, at, rev])?))?
            == 1)
    }

    /// A Change as kept; none when it isn't (never was, forgotten, or a kind this build doesn't know).
    pub fn change_entry(&self, id: ChangeId) -> Result<Option<Kept>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let db = self.reader()?;
        let row = db.query_row(&format!("SELECT {COLUMNS} FROM entries WHERE id = ?1"), [id.0], kept).optional()?;
        Ok(row.flatten())
    }

    /// The Change `account` sent with `key` (an `Idempotency-Key`), if one was: a resend finds it (ID2).
    pub fn change_by_key(&self, account: Option<&AccountId>, key: &str) -> Result<Option<ChangeId>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let db = self.reader()?;
        let id: Option<i64> = db
            .query_row("SELECT id FROM entries WHERE coalesce(account, '') = coalesce(?1, '') AND key = ?2", params![account.map(AccountId::as_str), key], |r| r.get(0))
            .optional()?;
        Ok(id.map(ChangeId))
    }

    /// The Changes a stop left between their intent and their end (`running`), or in their Undo (`undoing`), oldest first: for
    /// the start to settle by what their stores show.
    pub fn unsettled(&self) -> Result<Vec<Kept>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let db = self.reader()?;
        let mut st = db.prepare(&format!("SELECT {COLUMNS} FROM entries WHERE state IN ('running', 'undoing') ORDER BY id"))?;
        let rows = st.query_map([], kept)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.into_iter().flatten().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SE1b (SCENARIOS-S3): a change intended with its steps keeps them pending in their order, in the intent's transaction; a step
    /// is done once (a second done mark changes nothing); a failed try counts and waits by the steps' rule; from its fifth failure
    /// it is stuck (Health's list); a resend by its key plans nothing anew.
    #[test]
    fn se1b_a_changes_steps_are_kept_done_once_failed_with_their_wait_and_stuck_at_the_fifth() {
        let j = Journal::open(None).unwrap();
        let steps = [
            Planned { kind: StepKind::Outside, what: "Lidarr told to stop".into(), data: r#"{"group":"g"}"#.into() },
            Planned { kind: StepKind::Store, what: "the request marked told".into(), data: "{}".into() },
        ];
        let c = change(UndoState::Running, Some("K"));
        let (id, new) = j.intend_with_steps(&c, &steps).unwrap();
        assert!(new);
        let kept = j.steps_of(id).unwrap();
        assert_eq!(kept.iter().map(|s| (s.row.place, s.kind, s.row.state.clone())).collect::<Vec<_>>(), [(0, StepKind::Outside, StepState::Pending), (1, StepKind::Store, StepState::Pending)]);
        assert_eq!(j.intend_with_steps(&c, &steps).unwrap(), (id, false), "a resend: the first's");
        assert_eq!(j.steps_of(id).unwrap().len(), 2, "its steps not planned anew");
        assert!(j.step_done(id, 0).unwrap());
        assert!(!j.step_done(id, 0).unwrap(), "done once");
        assert_eq!(j.step_failed(id, 0, "late", 100).unwrap(), None, "a done step doesn't fail");
        for n in 1..=5 {
            assert_eq!(j.step_failed(id, 1, "Lidarr away", 1_000).unwrap(), Some(n));
        }
        let s = &j.steps_of(id).unwrap()[1];
        assert_eq!((s.row.tries, s.row.next_at, s.cause.as_deref()), (5, cratarr_domain::steps::again_at(5, 1_000), Some("Lidarr away")));
        assert_eq!(j.stuck_steps().unwrap().iter().map(|s| (s.change, s.row.place)).collect::<Vec<_>>(), [(id, 1)], "stuck from the fifth");
        assert!(j.step_done(id, 1).unwrap());
        assert!(j.stuck_steps().unwrap().is_empty(), "done: no longer stuck");
    }

    /// SE1b (f), a person's hand: a stuck step's Try again makes it due at once, its tries kept; a dropped change's steps not run
    /// are dropped (never run, never stuck), its done ones count their undo's tries afresh, stuck from the fifth too; an undo is
    /// marked once; one drop goes on.
    #[test]
    fn se1b_f_a_dropped_changes_steps_not_run_never_run_and_its_undo_counts_afresh() {
        let j = Journal::open(None).unwrap();
        let step = |what: &str| Planned { kind: StepKind::Store, what: what.into(), data: "{}".into() };
        let (id, _) = j.intend_with_steps(&change(UndoState::Running, Some("K")), &[step("one"), step("two"), step("three")]).unwrap();
        assert!(j.step_done(id, 0).unwrap());
        for _ in 0..5 {
            j.step_failed(id, 1, "away", 1_000).unwrap();
        }
        assert_eq!(j.stuck_steps().unwrap().iter().map(|s| (s.change, s.row.place)).collect::<Vec<_>>(), [(id, 1)]);
        assert!(j.step_retry(id, 1, 1_005).unwrap());
        let s = &j.steps_of(id).unwrap()[1];
        assert_eq!((s.row.next_at, s.row.tries), (1_005, 5), "due at once, its tries kept");
        assert!(j.drop_change(id, Some(&AccountId::from_raw("root"))).unwrap());
        assert!(!j.drop_change(id, Some(&AccountId::from_raw("root"))).unwrap(), "one drop goes on");
        let kept = j.steps_of(id).unwrap();
        assert_eq!(
            kept.iter().map(|s| (s.row.state.clone(), s.row.tries)).collect::<Vec<_>>(),
            [(StepState::Done, 0), (StepState::Dropped, 5), (StepState::Dropped, 0)]
        );
        assert!(j.stuck_steps().unwrap().is_empty(), "a dropped step is never stuck");
        for n in 1..=5 {
            assert_eq!(j.undo_failed(id, 0, "held open", 2_000).unwrap(), Some(n));
        }
        assert_eq!(
            j.stuck_steps().unwrap().iter().map(|s| (s.change, s.row.place, s.cause.clone())).collect::<Vec<_>>(),
            [(id, 0, Some("held open".to_string()))],
            "its undo stuck"
        );
        assert!(j.step_undone(id, 0, &StepState::Undone).unwrap());
        assert!(!j.step_undone(id, 0, &StepState::Undone).unwrap(), "undone once");
        assert!(j.step_undone(id, 1, &StepState::Done).is_err(), "an undo never comes out done");
        assert!(j.stuck_steps().unwrap().is_empty());
    }

    fn change(state: UndoState, key: Option<&str>) -> Change {
        Change {
            id: ChangeId(0),
            kind: ChangeKind::ArtistOut,
            who: Some("alice".into()),
            at: 1_800_000_000,
            object: "artist:glass harbour".into(),
            name: "Glass Harbour excluded everywhere".into(),
            data: r#"{"out":true}"#.into(),
            steps: Vec::new(),
            state,
            key: key.map(str::to_string),
            rev: None,
        }
    }

    /// §0's store: write-ahead, then applied at its rev with its answer; a claim taken once (CP3); a start against a cancel, one
    /// outcome (CP8); a resend by its key finds its Change; an id never given twice. Red first: new (no table of Changes; today's
    /// `claim_change` holds the playlists' alone).
    #[test]
    fn a_change_is_kept_claimed_once_and_found_by_its_key() {
        let j = Journal::open(None).unwrap();
        let (id, new) = j.intend_change(&change(UndoState::Running, Some("K"))).unwrap();
        assert!(new);
        assert_eq!(j.intend_change(&change(UndoState::Running, Some("K"))).unwrap(), (id, false), "a resend: the one kept");
        assert_eq!(j.change_by_key(Some(&AccountId::from_raw("alice")), "K").unwrap(), Some(id));
        assert_eq!(j.change_by_key(Some(&AccountId::from_raw("bob")), "K").unwrap(), None, "a key is its account's");
        let (bobs, _) = j.intend_change(&Change { who: Some("bob".into()), ..change(UndoState::Running, Some("K")) }).unwrap();
        assert_ne!(bobs, id, "a key is its account's");
        assert_eq!(j.change_entry(id).unwrap().unwrap().change.state, UndoState::Running);
        assert!(j.change_applied(id, 41, r#"{"key":"glass harbour"}"#).unwrap());
        assert!(!j.change_applied(id, 42, "{}").unwrap(), "applied once");
        let kept = j.change_entry(id).unwrap().unwrap();
        assert_eq!((kept.change.state.clone(), kept.change.rev, kept.answer.as_deref()), (UndoState::Open, Some(41), Some(r#"{"key":"glass harbour"}"#)));
        // Two Undos: one claims, the other changes nothing; a claim handed back can be claimed again.
        assert!(j.claim_undo(id, Some(&AccountId::from_raw("alice"))).unwrap());
        assert!(!j.claim_undo(id, Some(&AccountId::from_raw("alice"))).unwrap());
        assert_eq!(j.change_entry(id).unwrap().unwrap().change.state, UndoState::Undoing { by: Some("alice".into()) });
        j.release_undo(id).unwrap();
        assert!(j.claim_undo(id, Some(&AccountId::from_raw("alice"))).unwrap());
        assert!(j.change_undone(id, 1_800_000_100, 43).unwrap());
        assert!(!j.claim_undo(id, Some(&AccountId::from_raw("alice"))).unwrap(), "undone: no second Undo");
        let kept = j.change_entry(id).unwrap().unwrap();
        assert_eq!((kept.change.state, kept.undo_rev), (UndoState::Undone { at: 1_800_000_100, by: Some("alice".into()) }, Some(43)));
        // A queued Change: its start and an Undo's cancel, one outcome whichever comes first.
        let (queued, _) = j.intend_change(&change(UndoState::Waiting, None)).unwrap();
        assert!(j.cancel_change(queued, 1_800_000_200, Some(&AccountId::from_raw("alice"))).unwrap());
        assert!(!j.start_change(queued).unwrap(), "cancelled: its job never runs");
        let (started, _) = j.intend_change(&change(UndoState::Waiting, None)).unwrap();
        assert!(j.start_change(started).unwrap());
        assert!(!j.cancel_change(started, 1_800_000_200, Some(&AccountId::from_raw("alice"))).unwrap(), "started: no cancel");
        let unsettled: Vec<ChangeId> = j.unsettled().unwrap().iter().map(|k| k.change.id).collect();
        assert_eq!(unsettled, [bobs, started], "running (bob's never applied, and the started one): for the start to settle");
        // Forgotten: gone, and its id never given again.
        j.forget_change(started).unwrap();
        assert!(j.change_entry(started).unwrap().is_none());
        let (next, _) = j.intend_change(&change(UndoState::Running, None)).unwrap();
        assert!(next.0 > started.0, "{next:?} after {started:?}");
        // A kept Change is never forgotten.
        j.forget_change(id).unwrap();
        assert!(j.change_entry(id).unwrap().is_some());
    }
}
