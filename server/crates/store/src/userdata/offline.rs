//! What offline writes need kept (0.12, decision 0087): the plays counted, and the first answer to each change sent
//! with a key, each for 30 days, so a play or a change a device sends again (late, after a restart) is counted or made
//! once; when each favourite and rating last changed, so an older change sent late does not undo a newer one; and the
//! change log, so a device asks what changed since it last looked instead of reading everything again; and the
//! playlist operations applied, for playlist edits made offline (the entries' ids are the playlists' own:
//! `super::playlists`).

use cratarr_domain::ids::AccountId;
use std::collections::{HashMap, HashSet};

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

use super::UserData;

// SE2: the change log is the served's, in its library crate.
use cratarr_library::change_log::{ChangeKind, Op, Since, log};
use cratarr_library::change_log;

pub const SCHEMA: &str = "
-- The plays counted (decision 0087): the player's id for each, and when it came (epoch s).
CREATE TABLE IF NOT EXISTS play_seen (id TEXT PRIMARY KEY, at INTEGER NOT NULL) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS play_seen_at ON play_seen (at);
-- A change's first answer by its `Idempotency-Key` (crate::idempotent): whose key, the change it came with (method and
-- path), the answer's status, content type and body, and when (epoch s).
CREATE TABLE IF NOT EXISTS kept_answer (
  user TEXT NOT NULL, key TEXT NOT NULL, asked TEXT NOT NULL, status INTEGER NOT NULL, kind TEXT, body BLOB NOT NULL,
  at INTEGER NOT NULL, PRIMARY KEY (user, key)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS kept_answer_at ON kept_answer (at);
-- When an account's favourite or rating of an item last changed (epoch ms, the device's time of the change): a write
-- older than it changes nothing (the last change wins). `item` as the change log names it (`track:<source>/<id>`).
CREATE TABLE IF NOT EXISTS change_at (
  account TEXT NOT NULL, kind TEXT NOT NULL, item TEXT NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (account, kind, item)) WITHOUT ROWID;
-- The change log: one counter per server, never handed out again (AUTOINCREMENT: not even once its newest rows are
-- pruned), and an item's latest change only (its earlier row goes). `account`: whose (a playlist's: its owner's
-- folder, '' the first administrator's); `shared`: a playlist others see (shared then, or its sharing changed); `at`:
-- when it was logged (epoch ms); `seen_by`: one other account's row alone ('' for the usual rows): a shared playlist
-- gone from its sight (unshared, deleted, renamed away). Its unique index is made in `migrate`.
CREATE TABLE IF NOT EXISTS change_log (
  rev INTEGER PRIMARY KEY AUTOINCREMENT, account TEXT NOT NULL, kind TEXT NOT NULL, item TEXT NOT NULL, op TEXT NOT NULL,
  at INTEGER NOT NULL, shared INTEGER NOT NULL DEFAULT 0, seen_by TEXT NOT NULL DEFAULT '');
-- The highest rev pruned: asked for changes since before it, a device reads everything again.
CREATE TABLE IF NOT EXISTS change_log_floor (one INTEGER PRIMARY KEY CHECK (one = 1), rev INTEGER NOT NULL);
-- A kind pruned on its own (LV12: the records', so a burst of them prunes no other kind's rows): the highest of its revs pruned.
CREATE TABLE IF NOT EXISTS change_log_kind_floor (kind TEXT PRIMARY KEY, rev INTEGER NOT NULL) WITHOUT ROWID;
-- The playlist operations applied or refused, by the account and the operation's id: one sent again is not applied
-- again, and a refused one is refused again (`why`, none when applied). Kept as long as the change log (epoch ms).
CREATE TABLE IF NOT EXISTS playlist_op (account TEXT NOT NULL, op_id TEXT NOT NULL, at INTEGER NOT NULL, why TEXT,
  PRIMARY KEY (account, op_id)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS playlist_op_at ON playlist_op (at);
";

/// Tables made by an earlier build of 0.12 get what came since: the change log's rows for one account alone
/// (`seen_by`, and its unique index with it), and a refused operation's reason. Safe to repeat.
pub(super) fn migrate(conn: &Connection) -> Result<()> {
    // SE2: the playlists' playlist_op written here, made as the playlists.
    let _playlists = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playlists>();
    let has = |table: &str, column: &str| -> Result<bool> {
        Ok(conn.prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name = ?1"))?.exists([column])?)
    };
    if !has("change_log", "seen_by")? {
        conn.execute_batch("ALTER TABLE change_log ADD COLUMN seen_by TEXT NOT NULL DEFAULT ''")?;
    }
    conn.execute_batch(
        "DROP INDEX IF EXISTS change_log_item;
         CREATE UNIQUE INDEX IF NOT EXISTS change_log_one ON change_log (account, kind, item, seen_by);",
    )?;
    if !has("playlist_op", "why")? {
        conn.execute_batch("ALTER TABLE playlist_op ADD COLUMN why TEXT")?;
    }
    // A merged record's row names the record it went into (LV, RV3).
    if !has("change_log", "into_item")? {
        conn.execute_batch("ALTER TABLE change_log ADD COLUMN into_item TEXT")?;
    }
    Ok(())
}

/// The user data's tables a record view reads (LV1), by `album` (`al-<n>`), each with the columns an update must change to show:
/// the facts set by hand, an arrival's review and its checks heard.
const RECORD_TABLES: [(&str, &[&str]); 3] = [("record_overrides", &["field", "value"]), ("album_review", &["folder", "state", "undo"]), ("intake_heard", &["folder", "heard"])];

/// A record's row in the change log, for everyone, by a trigger on a table its view reads: its earlier row gone, a new rev (not
/// `INSERT OR REPLACE`: inside a trigger the conflict handling is the statement's that fired it).
fn record_logged(at: &str) -> String {
    format!(
        "DELETE FROM change_log WHERE account = '' AND kind = 'record' AND item = {at}.album AND seen_by = '';
         INSERT INTO change_log (account, kind, item, op, at, shared) VALUES ('', 'record', {at}.album, 'changed', CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER), 1);"
    )
}

/// Whether the row `at`'s album is a record's id, `al-<n>`: never an album's id from before records (0.15's `al-<hash>`), which
/// the first start moves off (`albums`).
fn a_record(at: &str) -> String {
    format!("({at}.album GLOB 'al-[0-9]*' AND NOT substr({at}.album, 4) GLOB '*[^0-9]*')")
}

/// The triggers that log a record's view's changes written here (LV1): no writer has to remember. Written again at each opening.
pub(super) fn record_triggers(conn: &Connection) -> Result<()> {
    let mut sql = String::from("BEGIN;");
    for (table, columns) in RECORD_TABLES {
        let differ = columns.iter().map(|c| format!("OLD.{c} IS NOT NEW.{c}")).collect::<Vec<_>>().join(" OR ");
        for (on, at, when) in [("INSERT", "NEW", a_record("NEW")), ("DELETE", "OLD", a_record("OLD")), ("UPDATE", "NEW", format!("{} AND ({differ})", a_record("NEW")))] {
            let name = format!("record_logged_{table}_{}", on.to_lowercase());
            sql.push_str(&format!("DROP TRIGGER IF EXISTS {name}; CREATE TRIGGER {name} AFTER {on} ON {table} WHEN {when} BEGIN {} END;", record_logged(at)));
        }
    }
    sql.push_str("COMMIT;");
    conn.execute_batch(&sql)?;
    Ok(())
}

/// How long what is kept here is kept (s): a device gives a play or a change up after 30 days.
pub const KEEP_SECS: i64 = 30 * 24 * 3600;

/// A change's first answer, as kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptAnswer {
    /// The change it came with: method and path.
    pub asked: String,
    pub status: u16,
    /// Its content type.
    pub kind: Option<String>,
    pub body: Vec<u8>,
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// A shared playlist gone from the sight of `others` (unshared, deleted): a `deleted` for each of them alone, by its id,
/// under its owner.
pub(super) fn log_gone_for(conn: &Connection, id: &str, others: &[String]) -> Result<()> {
    let owner = super::playlists::owner_of(conn, id)? /* I2: None = a playlist purged: its rows go under '' (account is NOT NULL) */;
    change_log::gone_for(conn, owner.as_ref(), id, others)
}

impl UserData {
    /// Which of `account`'s playlist operations were applied (`None`) or refused (why), by their ids.
    pub fn ops_applied(&self, account: &AccountId, ops: &[String]) -> Result<HashMap<String, Option<String>>> {
        // SE2: the playlists' playlist_op read here, made as the playlists.
        let _playlists = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playlists>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT why FROM playlist_op WHERE account = ?1 AND op_id = ?2")?;
        let mut out = HashMap::new();
        for op in ops {
            if let Some(why) = st.query_row(params![account.as_str(), op], |r| r.get::<_, Option<String>>(0)).optional()? {
                out.insert(op.clone(), why);
            }
        }
        Ok(out)
    }

    /// A shared playlist (by its id) gone from the sight of `others`, the accounts other than its owner: each is told
    /// it as deleted (decision 0087).
    pub fn playlist_gone_for(&self, id: &str, others: &[String]) -> Result<()> {
        self.store.write_blocking(|tx| Ok(log_gone_for(tx, id, others)?))
    }

    /// The change log's counter now: the rev of its last change.
    pub fn change_rev(&self) -> Result<i64> {
        change_log::rev(&*self.reader()?)
    }

    /// Records a view shows changed (LV1, `Catalogue::owed_records`), each `al-<n>` and how: changed, or deleted (forgotten, or
    /// merged into the record named), for every account. Their earlier rows go; one transaction. The rev of the last.
    pub fn log_records(&self, rows: &[(String, Op, Option<String>)]) -> Result<i64> {
        self.store.write_blocking(|tx| change_log::log_for_everyone(tx, ChangeKind::Record, rows))
    }

    /// Artists a view shows that changed (LVA.1), into the change log at one rev, for everyone: (`ar-<n>`, how, and for one joined
    /// into another that one, MATCH.8: its row `deleted`, naming where it went). The rev.
    pub fn log_artists(&self, rows: &[(String, Op, Option<String>)]) -> Result<i64> {
        self.store.write_blocking(|tx| change_log::log_for_everyone(tx, ChangeKind::Artist, rows))
    }

    /// An artist's view changed for `user` alone (LVA.1: their heart, their Out entry).
    pub fn artist_changed_for(&self, user: &AccountId, artist: &str) -> Result<()> {
        // SE1 by type: its log entry, and the rev it took, in one transaction.
        let rev = self.store.write_blocking(|tx| {
            log(tx, user, ChangeKind::Artist, artist, Op::Changed, false)?;
            change_log::rev(tx)
        })?;
        // Told to that account's pages alone (LVA.2).
        let _ = self.artists_for.send(super::ArtistFor { user: user.clone(), rev, artist: artist.to_string() });
        Ok(())
    }

    /// Labels a view shows that changed (LVA.1, the label twin), into the change log at one rev, for everyone: (`la-<n>`, how, and for
    /// one joined into another that one, MATCH.8 (e), LVA.3: its row `deleted`, naming where it went). The rev.
    pub fn log_labels(&self, rows: &[(String, Op, Option<String>)]) -> Result<i64> {
        self.store.write_blocking(|tx| change_log::log_for_everyone(tx, ChangeKind::Label, rows))
    }

    /// A label's view changed for `user` alone (LVA.1, LBL.6: their heart).
    pub fn label_changed_for(&self, user: &AccountId, label: &str) -> Result<()> {
        self.store.write_blocking(|tx| Ok(log(tx, user, ChangeKind::Label, label, Op::Changed, false)?))
    }

    /// `user`'s crates a write changed (CT6): each by its id, changed or deleted, its earlier row gone, one transaction. The rev of
    /// the last.
    pub fn crates_changed(&self, user: &AccountId, rows: &[(String, Op)]) -> Result<i64> {
        self.store.write_blocking(|tx| {
            for (id, op) in rows {
                log(tx, user, ChangeKind::Crate, id, *op, false)?;
            }
            change_log::rev(tx)
        })
    }

    /// The rev of `user`'s crate `id`'s last change logged, if one is kept, and the log's floor for crates (rows at or below it
    /// pruned): CT6's stale edit (T-DC1b-19), a pruned row never read as no change.
    pub fn crate_logged(&self, user: &AccountId, id: &str) -> Result<(Option<i64>, i64)> {
        change_log::crate_logged(&*self.reader()?, user, id)
    }

    /// What `user` excluded everywhere changed: `tracks` or `artists`.
    pub fn excluded_changed(&self, user: &AccountId, what: &str) -> Result<()> {
        self.store.write_blocking(|tx| Ok(log(tx, user, ChangeKind::Excluded, what, Op::Changed, false)?))
    }

    /// The changes after `since` (none: `Reset`) that `user` may see, of these kinds, at most `most`: their own, and
    /// the playlists of `folder` (their playlists' folder, '' the first administrator's) and those shared.
    pub fn changes_since(&self, since: Option<i64>, user: &AccountId, folder: &str, kinds: &[ChangeKind], most: usize) -> Result<Since> {
        change_log::since(&*self.reader()?, since, user, folder, kinds, most)
    }

    /// Whether `account`'s `item` changed later than `at` (epoch ms) already: a write made at `at` then changes
    /// nothing. One at the same time is not older (the same write sent again).
    pub fn change_is_older(&self, account: &AccountId, kind: ChangeKind, item: &str, at: i64) -> Result<bool> {
        change_log::is_older(&*self.reader()?, account, kind, item, at)
    }

    /// Tests elsewhere: `account`'s last-change stamps, (kind, item, at), in order.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn stamps_for_tests(&self, account: &str) -> Vec<(String, String, i64)> {
        let db = self.db();
        let mut st = db.prepare("SELECT kind, item, at FROM change_at WHERE account = ?1 ORDER BY kind, item").unwrap();
        st.query_map([account], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    }

    /// Tests elsewhere: statements run as given.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn exec_for_tests(&self, sql: &str) {
        self.db().execute_batch(sql).unwrap();
    }

    /// Tests elsewhere: a table's every row, each as its columns' text, in order.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn dump_for_tests(&self, table: &str) -> Vec<String> {
        let db = self.db();
        let mut st = db.prepare(&format!("SELECT * FROM {table}")).unwrap();
        let n = st.column_count();
        let mut rows: Vec<String> = st
            .query_map([], |r| Ok((0..n).map(|i| format!("{:?}", r.get_ref(i).map(|v| v.as_str().map(str::to_string).unwrap_or_else(|_| format!("{v:?}"))))).collect::<Vec<_>>().join("|")))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        rows.sort();
        rows
    }

    /// `account`'s `item` changed (`op`) at `at` (epoch ms; the device's time, or now): kept as its last change unless
    /// a later one is, and logged.
    pub fn mark_changed(&self, account: &AccountId, kind: ChangeKind, item: &str, op: Op, at: i64) -> Result<()> {
        self.store.write_blocking(|tx| {
            change_log::stamp(tx, account, kind, item, at)?;
            log(tx, account, kind, item, op, false)
        })
    }

    /// Which of these plays were counted.
    pub fn plays_seen(&self, ids: &[String]) -> Result<HashSet<String>> {
        // SE2: listening's play_seen read here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT 1 FROM play_seen WHERE id = ?1")?;
        let mut out = HashSet::new();
        for id in ids {
            if st.exists([id])? {
                out.insert(id.clone());
            }
        }
        Ok(out)
    }

    /// Plays counted, by id, and when they came (epoch s). Safe to repeat.
    pub fn add_plays_seen(&self, seen: &[(String, i64)]) -> Result<()> {
        // SE2: listening's play_seen written here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        self.store.write_blocking(|tx| {
            {
                let mut st = tx.prepare_cached("INSERT OR IGNORE INTO play_seen (id, at) VALUES (?1, ?2)")?;
                for (id, at) in seen {
                    st.execute(params![id, at])?;
                }
            }
            Ok(())
        })
    }

    /// The first answer to `user`'s change with this key, if kept.
    pub fn kept_answer(&self, user: &AccountId, key: &str) -> Result<Option<KeptAnswer>> {
        // SE2: the API's kept_answer read here, made as the API.
        let _api = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Api>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT asked, status, kind, body FROM kept_answer WHERE user = ?1 AND key = ?2")?;
        Ok(st
            .query_row(params![user.as_str(), key], |r| {
                Ok(KeptAnswer { asked: r.get(0)?, status: r.get::<_, i64>(1)?.clamp(100, 999) as u16, kind: r.get(2)?, body: r.get(3)? })
            })
            .optional()?)
    }

    /// Keeps the first answer to `user`'s change with this key. A key kept already keeps its first.
    pub fn keep_answer(&self, user: &AccountId, key: &str, a: &KeptAnswer) -> Result<()> {
        // SE2: the API's kept_answer written here, made as the API.
        let _api = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Api>();
        self.store.write_blocking(|tx| Ok(tx.execute(
            "INSERT OR IGNORE INTO kept_answer (user, key, asked, status, kind, body, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![user.as_str(), key, a.asked, a.status as i64, a.kind, a.body, now()],
        )?))?;
        Ok(())
    }

    /// Forgets what is kept here past its time (as of `now`, epoch s): older than `KEEP_SECS`, and the change log
    /// past `LOG_MOST` rows, its floor raised to the last rev gone. Returns how many rows went.
    pub fn forget_old_offline(&self, now: i64) -> Result<usize> {
        self.store.write_blocking(|tx| {
            let n = Self::forget_old_offline_in(tx, now)?;
            Ok(n)
        })
    }

    /// Whether anything kept here is past its time at `now`: what `forget_old_offline` would forget, worked out and let go of (its
    /// transaction rolled back). The runner's schedule asks it without a job (SCENARIOS-RN2 RN2.1: a round only where something is due).
    pub fn offline_past(&self, now: i64) -> Result<bool> {
        // SE1 by type: the prune rehearsed, never kept.
        Ok(self.store.dry_run_blocking(|tx| Self::forget_old_offline_in(tx, now))? > 0)
    }

    /// `forget_old_offline` in `tx`: how many rows went.
    fn forget_old_offline_in(tx: &rusqlite::Transaction<'_>, now: i64) -> Result<usize> {
        // SE2: listening's play_seen written here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let cut = now - KEEP_SECS;
        let mut n = tx.execute("DELETE FROM play_seen WHERE at < ?1", [cut])?;
        n += {
            // SE2: the kept answers as their owner's, once claimed.
            let _owner = cratarr_core::db::owned::acting_for("kept_answer");
            tx.execute("DELETE FROM kept_answer WHERE at < ?1", [cut])?
        };
        n += UserData::forget_old_scrobble_seen(tx, cut)?;
        n += super::playlists::forget_old(tx, cut * 1000)?;
        n += {
            // SE2: the playlists' ops as their owner's, once claimed.
            let _owner = cratarr_core::db::owned::acting_for("playlist_op");
            tx.execute("DELETE FROM playlist_op WHERE at < ?1", [cut * 1000])?
        };
        n += change_log::prune(tx, cut * 1000)?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cratarr_library::change_log::{RECORDS_MOST, item_id};

    /// A made playlist's key, by its id.
    fn key(id: &str) -> cratarr_domain::ids::PlaylistKey {
        cratarr_domain::ids::PlaylistKey::Id(cratarr_domain::ids::PlaylistId::from_raw(id))
    }

    #[test]
    fn plays_counted_are_kept_and_forgotten_after_thirty_days() {
        let u = UserData::open(None).unwrap();
        u.add_plays_seen(&[("p1".into(), 1_000), ("p2".into(), 1_000 + KEEP_SECS)]).unwrap();
        u.add_plays_seen(&[("p1".into(), 5_000)]).unwrap();
        let ids = ["p1".to_string(), "p2".to_string(), "p3".to_string()];
        assert_eq!(u.plays_seen(&ids).unwrap(), ["p1".to_string(), "p2".to_string()].into());
        assert_eq!(u.forget_old_offline(1_001 + KEEP_SECS).unwrap(), 1, "p1 came first, at 1000: it goes");
        assert_eq!(u.plays_seen(&ids).unwrap(), ["p2".to_string()].into());
    }

    #[test]
    fn the_last_change_wins_by_its_time_per_account_and_item() {
        let u = UserData::open(None).unwrap();
        let fav = ChangeKind::Favourite;
        let item = item_id("track", "cratarr", "tr-1");
        assert!(!u.change_is_older(&AccountId::from_raw("me"), fav, &item, 100).unwrap(), "nothing kept: made");
        u.mark_changed(&AccountId::from_raw("me"), fav, &item, Op::Changed, 200).unwrap();
        assert!(u.change_is_older(&AccountId::from_raw("me"), fav, &item, 150).unwrap(), "older than the one kept: not made");
        assert!(!u.change_is_older(&AccountId::from_raw("me"), fav, &item, 200).unwrap(), "the same, sent again: made");
        assert!(!u.change_is_older(&AccountId::from_raw("me"), fav, &item, 250).unwrap());
        // An older one marked does not move the time back.
        u.mark_changed(&AccountId::from_raw("me"), fav, &item, Op::Deleted, 120).unwrap();
        assert!(u.change_is_older(&AccountId::from_raw("me"), fav, &item, 150).unwrap());
        assert!(!u.change_is_older(&AccountId::from_raw("you"), fav, &item, 150).unwrap(), "per account");
        assert!(!u.change_is_older(&AccountId::from_raw("me"), ChangeKind::Rating, &item, 150).unwrap(), "per kind");
        assert_eq!(ChangeKind::of("rating"), Some(ChangeKind::Rating));
        // The crates' kind (SCENARIOS-DC1b CT6) is one now, asked for by name; a name no kind has is none.
        assert_eq!(ChangeKind::of("crate"), Some(ChangeKind::Crate));
        assert_eq!(ChangeKind::of("queue"), None);
    }

    fn changes(s: Since) -> (i64, Vec<(i64, &'static str, String, &'static str)>, bool) {
        match s {
            Since::Changes { rev, changes, more } => (rev, changes.into_iter().map(|c| (c.rev, c.kind.as_str(), c.item, c.op.as_str())).collect(), more),
            Since::Reset { rev } => panic!("reset at {rev}"),
        }
    }

    #[test]
    fn the_change_log_gives_each_account_its_own_changes_and_the_playlists_it_sees() {
        let u = UserData::open(None).unwrap();
        let all = ChangeKind::ALL;
        assert_eq!(u.changes_since(None, &AccountId::from_raw("me"), "", &all, 10).unwrap(), Since::Reset { rev: 0 }, "asked without a rev: read everything");
        let fav = item_id("track", "cratarr", "tr-1");
        u.mark_changed(&AccountId::from_raw("me"), ChangeKind::Favourite, &fav, Op::Changed, 100).unwrap(); // 1
        u.mark_changed(&AccountId::from_raw("you"), ChangeKind::Favourite, &fav, Op::Changed, 100).unwrap(); // 2
        let evening = u.create_playlist(&AccountId::from_raw(""), "Evening", &[], &Default::default()).unwrap().unwrap();
        let morning = u.create_playlist(&AccountId::from_raw("you"), "Morning", &[], &Default::default()).unwrap().unwrap();
        u.playlist_changed(&key(&evening), Op::Changed, false).unwrap(); // 3: the first administrator's
        u.playlist_changed(&key(&morning), Op::Changed, false).unwrap(); // 4
        u.excluded_changed(&AccountId::from_raw("me"), "tracks").unwrap(); // 5
        let (rev, got, more) = changes(u.changes_since(Some(0), &AccountId::from_raw("me"), "", &all, 10).unwrap());
        assert_eq!(rev, 5);
        assert!(!more);
        assert_eq!(
            got,
            vec![(1, "favourite", fav.clone(), "changed"), (3, "playlist", evening.clone(), "changed"), (5, "excluded", "tracks".into(), "changed")]
        );
        // Shared, another's playlist is seen; its sharing taken back is seen too, once.
        u.set_playlist_shared(&key(&morning), true).unwrap(); // 6
        let (_, got, _) = changes(u.changes_since(Some(5), &AccountId::from_raw("me"), "", &all, 10).unwrap());
        assert_eq!(got, vec![(6, "playlist", morning.clone(), "changed")]);
        // Only the latest change of an item is kept: unstarred, the star's row goes.
        u.mark_changed(&AccountId::from_raw("me"), ChangeKind::Favourite, &fav, Op::Deleted, 200).unwrap(); // 7
        let (rev, got, _) = changes(u.changes_since(Some(0), &AccountId::from_raw("me"), "", &[ChangeKind::Favourite], 10).unwrap());
        assert_eq!((rev, got), (7, vec![(7, "favourite", fav.clone(), "deleted")]));
        // At most `most` at once; the rest from the last one's rev.
        let (rev, got, more) = changes(u.changes_since(Some(0), &AccountId::from_raw("me"), "", &all, 2).unwrap());
        assert_eq!((rev, got.len(), more), (5, 2, true));
        let (rev, got, more) = changes(u.changes_since(Some(rev), &AccountId::from_raw("me"), "", &all, 2).unwrap());
        assert_eq!((rev, got.iter().map(|c| c.0).collect::<Vec<_>>(), more), (7, vec![6, 7], false));
        // From ahead of the counter: read everything again.
        assert_eq!(u.changes_since(Some(99), &AccountId::from_raw("me"), "", &all, 10).unwrap(), Since::Reset { rev: 7 });
    }

    #[test]
    fn a_shared_playlist_gone_from_sight_is_deleted_for_each_other_account_alone() {
        let u = UserData::open(None).unwrap();
        let all = ChangeKind::ALL;
        let morning = u.create_playlist(&AccountId::from_raw("you"), "Morning", &[], &Default::default()).unwrap().unwrap();
        u.set_playlist_shared(&key(&morning), true).unwrap(); // 1
        // Unshared: its owner sees it changed; "me" and "them" each see it deleted, under its own row.
        assert!(u.set_playlist_shared(&key(&morning), false).unwrap()); // 2: the owner's
        u.playlist_gone_for(&morning, &["me".to_string(), "them".to_string()]).unwrap(); // 3, 4
        let (_, got, _) = changes(u.changes_since(Some(0), &AccountId::from_raw("me"), "", &all, 10).unwrap());
        assert_eq!(got, vec![(3, "playlist", morning.clone(), "deleted")]);
        let (_, got, _) = changes(u.changes_since(Some(0), &AccountId::from_raw("you"), "you", &all, 10).unwrap());
        assert_eq!(got, vec![(2, "playlist", morning.clone(), "changed")]);
        // Edited since, unshared: the others' deletes stay.
        u.playlist_changed(&key(&morning), Op::Changed, false).unwrap(); // 5
        let (_, got, _) = changes(u.changes_since(Some(0), &AccountId::from_raw("them"), "them", &all, 10).unwrap());
        assert_eq!(got, vec![(4, "playlist", morning.clone(), "deleted")]);
        assert!(!u.set_playlist_shared(&key(&morning), false).unwrap(), "not shared: nothing to stop");
    }

    #[test]
    fn a_refused_operation_is_kept_with_why() {
        let u = UserData::open(None).unwrap();
        let ops = [("op-1".to_string(), None), ("op-2".to_string(), Some("not found".to_string()))];
        u.create_playlist(&AccountId::from_raw(""), "Evening", &[], &Default::default()).unwrap();
        u.write_playlist_entries(&AccountId::from_raw(""), "Evening", &[], &cratarr_core::playlist_ops::Entries::default(), &AccountId::from_raw("me"), &ops, &Default::default()).unwrap();
        let got = u.ops_applied(&AccountId::from_raw("me"), &["op-1".into(), "op-2".into(), "op-3".into()]).unwrap();
        assert_eq!(got, [("op-1".to_string(), None), ("op-2".to_string(), Some("not found".to_string()))].into());
        assert!(u.ops_applied(&AccountId::from_raw("you"), &["op-1".to_string()]).unwrap().is_empty(), "per account");
    }

    #[test]
    fn the_change_log_is_pruned_by_age_and_a_rev_from_before_it_reads_everything_again() {
        let u = UserData::open(None).unwrap();
        u.excluded_changed(&AccountId::from_raw("me"), "tracks").unwrap(); // 1
        u.excluded_changed(&AccountId::from_raw("me"), "artists").unwrap(); // 2
        // Thirty days and a minute on, both are past their time.
        let later = now() + KEEP_SECS + 60;
        assert!(u.forget_old_offline(later).unwrap() >= 2);
        assert_eq!(u.changes_since(Some(1), &AccountId::from_raw("me"), "", &ChangeKind::ALL, 10).unwrap(), Since::Reset { rev: 2 });
        assert_eq!(changes(u.changes_since(Some(2), &AccountId::from_raw("me"), "", &ChangeKind::ALL, 10).unwrap()), (2, Vec::new(), false));
        // The counter goes on, never handing out a rev again.
        u.excluded_changed(&AccountId::from_raw("me"), "tracks").unwrap();
        assert_eq!(changes(u.changes_since(Some(2), &AccountId::from_raw("me"), "", &ChangeKind::ALL, 10).unwrap()).1[0].0, 3);
    }

    /// LV12 (kind 4): a burst of records keeps the log and the devices whole. Red first: pruned with the rest, past `LOG_MOST`
    /// record rows took the app's playlist rows and raised the one floor, and the app read everything again.
    #[test]
    fn a_burst_of_records_resets_no_device() {
        let u = UserData::open(None).unwrap();
        let app_kinds = ChangeKind::ALL;
        let mine = u.create_playlist(&AccountId::from_raw(""), "Evening", &[], &Default::default()).unwrap().unwrap();
        u.playlist_changed(&key(&mine), Op::Changed, false).unwrap(); // 1
        u.excluded_changed(&AccountId::from_raw("me"), "tracks").unwrap(); // 2
        let read_at = 2;
        // The fold and a record pass touch 11,000 records twice, then a library's worth more past the records' cap.
        let burst = |from: i64, to: i64| -> Vec<(String, Op, Option<String>)> { (from..to).map(|n| (format!("al-{n}"), Op::Changed, None)).collect() };
        u.log_records(&burst(0, 11_000)).unwrap();
        u.log_records(&burst(0, 11_000)).unwrap();
        let rows: i64 = u.db().query_row("SELECT count(*) FROM change_log WHERE kind = 'record'", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 11_000, "one row a record, its latest");
        u.log_records(&burst(11_000, 11_000 + RECORDS_MOST)).unwrap();
        u.forget_old_offline(now()).unwrap();
        // The app reading 0087's kinds from where it was: no reset, its rows all there.
        let (_, got, _) = changes(u.changes_since(Some(read_at), &AccountId::from_raw("me"), "", &app_kinds, 10).unwrap());
        assert!(got.is_empty(), "nothing of its kinds since: {got:?}");
        let (_, got, _) = changes(u.changes_since(Some(0), &AccountId::from_raw("me"), "", &app_kinds, 10).unwrap());
        assert_eq!(got.iter().map(|c| c.0).collect::<Vec<_>>(), [1, 2], "no row of another kind pruned by the burst");
        // Records asked for from before what they kept: read again.
        assert!(matches!(u.changes_since(Some(read_at), &AccountId::from_raw("me"), "", &[ChangeKind::Record], 10).unwrap(), Since::Reset { .. }));
        let left: i64 = u.db().query_row("SELECT count(*) FROM change_log WHERE kind = 'record'", [], |r| r.get(0)).unwrap();
        assert_eq!(left, RECORDS_MOST, "the records' rows kept to their cap");
    }

    /// LV1's user data half: a record's facts set by hand, its arrival's review and a check heard are logged for everyone by the
    /// tables' own triggers, at a new rev each, its latest row alone; an update that changes nothing logs nothing.
    #[test]
    fn record_views_written_here_are_logged() {
        let u = UserData::open(None).unwrap();
        let rows = |u: &UserData| -> Vec<(i64, String, String)> {
            let db = u.db();
            let mut st = db.prepare("SELECT rev, account, item FROM change_log WHERE kind = 'record' ORDER BY rev").unwrap();
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap()
        };
        u.set_overrides(&["al-42".to_string()], &[("year".into(), Some(serde_json::json!(2014)))], 100).unwrap();
        assert_eq!(rows(&u), vec![(1, String::new(), "al-42".to_string())], "a type or a year set by hand");
        u.db().execute("INSERT INTO intake_heard (album, folder, at, heard) VALUES ('al-9', 1, 1, '{}')", []).unwrap();
        u.db().execute("UPDATE intake_heard SET heard = '{\"ok\":true}' WHERE album = 'al-9'", []).unwrap();
        u.db().execute("UPDATE intake_heard SET heard = heard WHERE album = 'al-9'", []).unwrap();
        assert_eq!(rows(&u), vec![(1, String::new(), "al-42".to_string()), (3, String::new(), "al-9".to_string())], "a check heard: its latest row");
        let (_, got, _) = changes(u.changes_since(Some(1), &AccountId::from_raw("bob"), "", &[ChangeKind::Record], 10).unwrap());
        assert_eq!(got, vec![(3, "record", "al-9".to_string(), "changed")], "for every account");
    }

    /// LV9's server half (DC1-F): records are a kind the log answers, to every account, by name only; a merged one names where it
    /// went. 0087's kinds answer as before (LV13).
    #[test]
    fn records_are_a_kind_the_log_answers() {
        let u = UserData::open(None).unwrap();
        u.excluded_changed(&AccountId::from_raw("me"), "tracks").unwrap(); // 1
        let rev = u.log_records(&[("al-42".into(), Op::Changed, None), ("al-21".into(), Op::Deleted, Some("al-20".into()))]).unwrap();
        assert_eq!(rev, 3);
        assert_eq!(ChangeKind::of("record"), Some(ChangeKind::Record));
        assert!(!ChangeKind::ALL.contains(&ChangeKind::Record), "asked by name alone");
        for user in ["me", "you"] {
            let (_, got, _) = changes(u.changes_since(Some(0), &AccountId::from_raw(user) /* I2: store next */, "", &[ChangeKind::Record], 10).unwrap());
            assert_eq!(got, vec![(2, "record", "al-42".to_string(), "changed"), (3, "record", "al-21".to_string(), "deleted")], "{user}");
        }
        let Since::Changes { changes: merged, .. } = u.changes_since(Some(2), &AccountId::from_raw("me"), "", &[ChangeKind::Record], 10).unwrap() else { panic!("a reset") };
        assert_eq!(merged[0].into.as_deref(), Some("al-20"));
        let (_, got, _) = changes(u.changes_since(Some(0), &AccountId::from_raw("me"), "", &ChangeKind::ALL, 10).unwrap());
        assert_eq!(got, vec![(1, "excluded", "tracks".to_string(), "changed")], "0087's kinds as before");
    }

    #[test]
    fn a_kept_answer_is_the_first_and_per_account() {
        let u = UserData::open(None).unwrap();
        let first = KeptAnswer { asked: "POST /api/x".into(), status: 200, kind: Some("application/json".into()), body: b"{\"n\":1}".to_vec() };
        u.keep_answer(&AccountId::from_raw("me"), "k1", &first).unwrap();
        u.keep_answer(&AccountId::from_raw("me"), "k1", &KeptAnswer { body: b"{\"n\":2}".to_vec(), ..first.clone() }).unwrap();
        assert_eq!(u.kept_answer(&AccountId::from_raw("me"), "k1").unwrap(), Some(first));
        assert_eq!(u.kept_answer(&AccountId::from_raw("you"), "k1").unwrap(), None);
    }
}
