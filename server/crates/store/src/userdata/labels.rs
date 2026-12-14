//! A label put out everywhere by an account (SCENARIOS-DC3 LBL.7, LBL.8; decision 0083's way, as an artist's): kept by the label's id for
//! life (`la-<n>`) with when, never by a name; and what a hand join of two labels moves of each account's (MATCH.8 (e)): its heart and
//! its Out entry, as the domain's `label::joined` says, with what its Undo needs to put them back.

use cratarr_domain::ids::AccountId;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use super::{UserData, now};
use cratarr_library::change_log::{ChangeKind, Op, log};

/// The table, empty in a user data file from before it (0.17 kept no label's Out: LBL.8 (d)). Safe to repeat.
pub(super) fn start(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS excluded_label (
           user TEXT NOT NULL, label TEXT NOT NULL, at INTEGER NOT NULL,
           PRIMARY KEY (user, label)) WITHOUT ROWID;",
    )?;
    Ok(())
}

/// A label on an account's everywhere list: its id (`la-<n>`) and since when (epoch s).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExcludedLabel {
    pub label: String,
    pub at: i64,
}

/// What a label join moved of one account's: its heart and its Out entry on each label before (`cratarr_domain::label::Kept`), and
/// what it left on the remaining one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LabelUserJoined {
    pub from: String,
    pub into: String,
    /// (account, what it kept of `from`, of `into`, what the join left on `into`).
    pub accounts: Vec<(AccountId, Kept, Kept, Kept)>,
}

/// One account's of one label, as the domain reads it (its heart's stamp, its Out entry's).
pub type Kept = cratarr_domain::label::Kept;

fn kept_in(tx: &Connection, user: &AccountId, label: &str) -> Result<Kept> {
    // SE2: the crates' tables read here, made as the crates.
    let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
    let heart: Option<Option<i64>> = tx
        .prepare_cached("SELECT starred_at FROM annotation WHERE user = ?1 AND item = ?2 AND kind = 'label' AND starred = 1")?
        .query_row(params![user.as_str(), label], |r| r.get(0))
        .optional()?;
    let out: Option<i64> = tx.prepare_cached("SELECT at FROM excluded_label WHERE user = ?1 AND label = ?2")?.query_row(params![user.as_str(), label], |r| r.get(0)).optional()?;
    Ok(Kept { heart: heart.map(|at| at.unwrap_or(0)), out })
}

/// An account's heart and Out entry of `label` set to `k`, in the caller's transaction: its Out list's change logged where it moved.
fn put_in(tx: &Connection, user: &AccountId, label: &str, k: Kept, was: Kept) -> Result<()> {
    // SE2: the crates' tables written here, made as the crates.
    let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
    // SE2: the heart's annotation row made as its owner's (the listening's); the Out row below as its own.
    let heart = cratarr_core::db::owned::acting_for("annotation");
    match k.heart {
        Some(at) => {
            tx.prepare_cached(
                "INSERT INTO annotation (user, item, kind, starred, starred_at) VALUES (?1, ?2, 'label', 1, ?3)
                 ON CONFLICT (user, item, kind) DO UPDATE SET starred = 1, starred_at = excluded.starred_at",
            )?
            .execute(params![user.as_str(), label, at])?;
        }
        None => {
            tx.prepare_cached("UPDATE annotation SET starred = 0, starred_at = NULL WHERE user = ?1 AND item = ?2 AND kind = 'label'")?.execute(params![user.as_str(), label])?;
        }
    }
    drop(heart);
    match k.out {
        Some(at) => {
            tx.prepare_cached("INSERT INTO excluded_label (user, label, at) VALUES (?1, ?2, ?3) ON CONFLICT (user, label) DO UPDATE SET at = excluded.at")?.execute(params![user.as_str(), label, at])?;
        }
        None => {
            tx.prepare_cached("DELETE FROM excluded_label WHERE user = ?1 AND label = ?2")?.execute(params![user.as_str(), label])?;
        }
    }
    if k.out != was.out {
        log(tx, user, ChangeKind::Excluded, "labels", Op::Changed, false)?;
    }
    if k.heart != was.heart {
        log(tx, user, ChangeKind::Label, label, Op::Changed, false)?;
    }
    Ok(())
}

impl UserData {
    /// A label put on `user`'s everywhere list (`out`) or taken off it, by its id, with its change-log row, in one transaction (the one
    /// path's Change, CP9): the rev that row took; none where it was so already.
    pub fn set_label_out(&self, user: &AccountId, label: &str, out: bool) -> Result<Option<i64>> {
        // SE2: the crates' tables written here, made as the crates.
        let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
        self.store.write_blocking(|tx| {
            let had: bool = tx.prepare_cached("SELECT 1 FROM excluded_label WHERE user = ?1 AND label = ?2")?.exists(params![user.as_str(), label])?;
            if had == out {
                return Ok(None);
            }
            if out {
                tx.execute("INSERT INTO excluded_label (user, label, at) VALUES (?1, ?2, ?3)", params![user.as_str(), label, now()])?;
            } else {
                tx.execute("DELETE FROM excluded_label WHERE user = ?1 AND label = ?2", params![user.as_str(), label])?;
            }
            log(tx, user, ChangeKind::Excluded, "labels", Op::Changed, false)?;
            let rev: i64 = tx.query_row("SELECT seq FROM sqlite_sequence WHERE name = 'change_log'", [], |r| r.get(0))?;
            Ok(Some(rev))
        })
    }

    /// The labels `user` put out everywhere, the newest first.
    pub fn excluded_label_list(&self, user: &AccountId) -> Result<Vec<ExcludedLabel>> {
        // SE2: the crates' tables read here, made as the crates.
        let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT label, at FROM excluded_label WHERE user = ?1 ORDER BY at DESC, label")?;
        let rows = st.query_map([user.as_str()], |r| Ok(ExcludedLabel { label: r.get(0)?, at: r.get(1)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The labels `user` put out everywhere, by their ids, as every pick reads them (`excluded_labels::out_of`).
    pub fn excluded_labels(&self, user: &AccountId) -> Result<std::collections::HashSet<String>> {
        Ok(self.excluded_label_list(user)?.into_iter().map(|l| l.label).collect())
    }

    /// A hand join of two labels in the user data (MATCH.8 (e), LBL.8 (c)): each account's heart and Out entry of `from` (`la-<n>`)
    /// are `into`'s, as the domain's `label::joined` says (the heart the union, its stamp the later; the Out entry where either was);
    /// `from` keeps none. One transaction. What it changed, for its Undo. Blocking.
    pub fn join_labels(&self, from: &str, into: &str) -> Result<LabelUserJoined> {
        // SE2: the crates' tables read here, made as the crates.
        let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
        self.store.write_blocking(|tx| {
            let users: Vec<String> = tx
                .prepare(
                    "SELECT user FROM annotation WHERE item = ?1 AND kind = 'label' AND starred = 1
                     UNION SELECT user FROM excluded_label WHERE label = ?1 ORDER BY 1",
                )?
                .query_map([from], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let mut joined = LabelUserJoined { from: from.to_string(), into: into.to_string(), accounts: Vec::new() };
            for user in users {
                let (f, i) = (kept_in(tx, &AccountId::from_raw(user.clone()) /* I2: store next */, from)?, kept_in(tx, &AccountId::from_raw(user.clone()) /* I2: store next */, into)?);
                let after = cratarr_domain::label::joined(f, i);
                put_in(tx, &AccountId::from_raw(user.clone()) /* I2: store next */, into, after, i)?;
                put_in(tx, &AccountId::from_raw(user.clone()) /* I2: store next */, from, Kept::default(), f)?;
                joined.accounts.push((AccountId::from_raw(user) /* I2: store next */, f, i, after));
            }
            Ok(joined)
        })
    }

    /// A label join's Undo in the user data (MATCH.8 (e), LBL.8 (c)): each account's heart and Out entry back on `from` as they were;
    /// `into`'s as before the join, but for what a later write changed there since, which stays. Blocking.
    pub fn unjoin_labels(&self, joined: &LabelUserJoined) -> Result<()> {
        self.store.write_blocking(|tx| {
            for (user, from, into, after) in &joined.accounts {
                put_in(tx, &user, &joined.from, *from, kept_in(tx, &user, &joined.from)?)?;
                let now = kept_in(tx, &user, &joined.into)?;
                let stays = Kept { heart: if now.heart == after.heart { into.heart } else { now.heart }, out: if now.out == after.out { into.out } else { now.out } };
                put_in(tx, &user, &joined.into, stays, now)?;
            }
            Ok(())
        })
    }
}
