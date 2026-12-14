//! The change log (decision 0087): what changed, by kind and item, under a counter never handed out again, so a device asks
//! what changed since it last looked instead of reading everything again; when each account's favourite and rating last
//! changed, so an older change sent late does not undo a newer one; and the floors below which a device reads everything
//! again. The served's tables (SE2): every statement on them is here, the user data's methods call into it.

use anyhow::Result;
use cratarr_domain::ids::AccountId;
use rusqlite::{Connection, OptionalExtension, params};

/// The most rows the change log keeps of its 0087 kinds; past them the oldest go, as do those older than `KEEP_SECS`.
pub const LOG_MOST: i64 = 50_000;

/// The most record rows it keeps, apart (LV12): one a record, its latest, so a library's every record once.
pub const RECORDS_MOST: i64 = 50_000;

/// What changed, as the change log names it (decision 0087).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "test-utils", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    /// A playlist's lines, name or sharing; its id is its key (`Store::key`).
    Playlist,
    /// A favourite: `track:<source>/<id>`, `album:<source>/<id>`, `artist:<source>/<name>`, `playlist:<id>`.
    Favourite,
    /// A rating: `album:<source>/<id>` (a Subsonic app's on a song or an artist: `track:`, `artist:`).
    Rating,
    /// What is excluded everywhere: `tracks`, `artists` or `labels` (LBL.7).
    Excluded,
    /// A record a view shows (LV1, DC1): `al-<n>`, logged for everyone (`account` ''), pruned apart (LV12). Asked for by name
    /// alone: 0087's kinds, and the app's answers, stay as they were (LV13).
    Record,
    /// An artist a view shows (SCENARIOS-DC3 LVA.1): `ar-<n>`, logged for everyone (`account` '') where the artist changed, and for
    /// one account alone where its heart or Out entry did. Asked for by name alone, as `record`.
    Artist,
    /// A label a view shows (SCENARIOS-DC3 LVA.1, the label twin): `la-<n>`, logged for everyone where the label changed, and for one
    /// account alone where its heart did. Asked for by name alone, as `record`.
    Label,
    /// One of an account's crates (SCENARIOS-DC1b CT6, LV13's one named exception): the crate's id, logged for its account alone
    /// whenever anything kept of it changes (`changed`), or when one's own is deleted (`deleted`). Asked for by name, as `record`.
    Crate,
}

impl ChangeKind {
    /// 0087's kinds: what is read where none are named.
    pub const ALL: [ChangeKind; 4] = [ChangeKind::Playlist, ChangeKind::Favourite, ChangeKind::Rating, ChangeKind::Excluded];

    pub fn as_str(self) -> &'static str {
        match self {
            ChangeKind::Playlist => "playlist",
            ChangeKind::Favourite => "favourite",
            ChangeKind::Rating => "rating",
            ChangeKind::Excluded => "excluded",
            ChangeKind::Record => "record",
            ChangeKind::Artist => "artist",
            ChangeKind::Label => "label",
            ChangeKind::Crate => "crate",
        }
    }

    pub fn of(s: &str) -> Option<Self> {
        Self::ALL.into_iter().chain([ChangeKind::Record, ChangeKind::Artist, ChangeKind::Label, ChangeKind::Crate]).find(|k| k.as_str() == s)
    }
}

/// How it changed: there (a favourite now, rated, made or edited), or no longer (not a favourite, no stars, deleted).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "test-utils", derive(ts_rs::TS))]
#[cfg_attr(feature = "test-utils", ts(rename = "ChangeOp"))]
#[serde(rename_all = "lowercase")]
pub enum Op {
    Changed,
    Deleted,
}

impl Op {
    pub fn as_str(self) -> &'static str {
        match self {
            Op::Changed => "changed",
            Op::Deleted => "deleted",
        }
    }

    /// A mark set (`true`: changed) or taken off (deleted).
    pub fn of(on: bool) -> Self {
        if on { Op::Changed } else { Op::Deleted }
    }
}

/// An item's id in the change log: `track:<source>/<id>`.
pub fn item_id(what: &str, source: &str, id: &str) -> String {
    format!("{what}:{source}/{id}")
}

/// One change as the log has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logged {
    pub rev: i64,
    pub kind: ChangeKind,
    /// As the log keeps it (a playlist's: its key, `Store::key`).
    pub item: String,
    pub op: Op,
    /// A record merged into another: that one (`al-<n>`); its row is `deleted`.
    pub into: Option<String>,
}

/// What changed since a device last looked (`changes_since`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Since {
    /// Not known from there (asked without a rev, from before what is kept, or from ahead of this server's counter):
    /// read everything again, and go on from `rev`.
    Reset { rev: i64 },
    /// The changes after it, oldest first; `more`: ask again from `rev` (the last one's).
    Changes { rev: i64, changes: Vec<Logged>, more: bool },
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// The log's counter now: the rev of its last change.
pub fn rev(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT seq FROM sqlite_sequence WHERE name = 'change_log'", [], |r| r.get(0)).optional()?.unwrap_or(0))
}

/// A change logged in `conn` (inside the caller's transaction, where it has one): the item's earlier row replaced, a
/// new rev handed out.
pub fn log(conn: &Connection, account: &AccountId, kind: ChangeKind, item: &str, op: Op, shared: bool) -> Result<()> {
    // SE2: the change log is the served's.
    let _served = cratarr_core::db::owned::acting::<crate::Mark>();
    conn.execute(
        "INSERT OR REPLACE INTO change_log (account, kind, item, op, at, shared) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![account.as_str(), kind.as_str(), item, op.as_str(), now_ms(), shared],
    )?;
    Ok(())
}

/// A shared playlist `id` of `owner` (none: purged) gone from the sight of `others`: a `deleted` for each of them alone, by
/// its id, under its owner.
pub fn gone_for(conn: &Connection, owner: Option<&AccountId>, id: &str, others: &[String]) -> Result<()> {
    // SE2: the change log is the served's.
    let _served = cratarr_core::db::owned::acting::<crate::Mark>();
    let mut st = conn.prepare_cached(
        "INSERT OR REPLACE INTO change_log (account, kind, item, op, at, shared, seen_by) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6)",
    )?;
    for other in others.iter().filter(|o| !o.is_empty()) {
        st.execute(params![owner.map_or("", AccountId::as_str), ChangeKind::Playlist.as_str(), id, Op::Deleted.as_str(), now_ms(), other])?;
    }
    Ok(())
}

/// Rows of a kind logged for everyone (`account` ''): (item, how, and for one joined into another that one), each item's earlier
/// row gone. The rev of the last.
pub fn log_for_everyone(conn: &Connection, kind: ChangeKind, rows: &[(String, Op, Option<String>)]) -> Result<i64> {
    // SE2: the change log is the served's.
    let _served = cratarr_core::db::owned::acting::<crate::Mark>();
    {
        let mut st = conn.prepare_cached(
            "INSERT OR REPLACE INTO change_log (account, kind, item, op, at, shared, into_item) VALUES ('', ?1, ?2, ?3, ?4, 1, ?5)",
        )?;
        for (item, op, into) in rows {
            st.execute(params![kind.as_str(), item, op.as_str(), now_ms(), into])?;
        }
    }
    rev(conn)
}

/// `account`'s `item` changed at `at` (epoch ms): kept as its last change unless a later one is.
pub fn stamp(conn: &Connection, account: &AccountId, kind: ChangeKind, item: &str, at: i64) -> Result<()> {
    // SE2: the change log is the served's.
    let _served = cratarr_core::db::owned::acting::<crate::Mark>();
    conn.execute(
        "INSERT INTO change_at (account, kind, item, at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (account, kind, item) DO UPDATE SET at = max(change_at.at, excluded.at)",
        params![account.as_str(), kind.as_str(), item, at],
    )?;
    Ok(())
}

/// What is past its time at `cut` (epoch ms) let go: the stamps older, and the log's rows older or past `LOG_MOST` (the records'
/// apart, past `RECORDS_MOST`), its floors raised to the last rev gone. How many rows went.
pub fn prune(conn: &Connection, cut: i64) -> Result<usize> {
    // SE2: the change log is the served's.
    let _served = cratarr_core::db::owned::acting::<crate::Mark>();
    let mut n = conn.execute("DELETE FROM change_at WHERE at < ?1", [cut])?;
    // 0087's kinds, by age and count; the records' apart, so a burst of them prunes no other row (LV12).
    let old: Option<i64> = conn.query_row("SELECT max(rev) FROM change_log WHERE kind <> 'record' AND at < ?1", [cut], |r| r.get(0))?;
    let many: Option<i64> = conn
        .query_row("SELECT rev FROM change_log WHERE kind <> 'record' ORDER BY rev DESC LIMIT 1 OFFSET ?1", [LOG_MOST], |r| r.get(0))
        .optional()?;
    if let Some(upto) = old.max(many) {
        n += conn.execute("DELETE FROM change_log WHERE kind <> 'record' AND rev <= ?1", [upto])?;
        conn.execute(
            "INSERT INTO change_log_floor (one, rev) VALUES (1, ?1) ON CONFLICT (one) DO UPDATE SET rev = max(rev, excluded.rev)",
            [upto],
        )?;
    }
    let old: Option<i64> = conn.query_row("SELECT max(rev) FROM change_log WHERE kind = 'record' AND at < ?1", [cut], |r| r.get(0))?;
    let many: Option<i64> = conn
        .query_row("SELECT rev FROM change_log WHERE kind = 'record' ORDER BY rev DESC LIMIT 1 OFFSET ?1", [RECORDS_MOST], |r| r.get(0))
        .optional()?;
    if let Some(upto) = old.max(many) {
        n += conn.execute("DELETE FROM change_log WHERE kind = 'record' AND rev <= ?1", [upto])?;
        conn.execute(
            "INSERT INTO change_log_kind_floor (kind, rev) VALUES ('record', ?1) ON CONFLICT (kind) DO UPDATE SET rev = max(rev, excluded.rev)",
            [upto],
        )?;
    }
    Ok(n)
}

/// The rev of `user`'s crate `id`'s last change logged, if one is kept, and the log's floor for crates (rows at or below it
/// pruned).
pub fn crate_logged(conn: &Connection, user: &AccountId, id: &str) -> Result<(Option<i64>, i64)> {
    let mut st = conn.prepare_cached("SELECT rev FROM change_log WHERE account = ?1 AND kind = 'crate' AND item = ?2 AND seen_by = ''")?;
    let logged = st.query_row(params![user.as_str(), id], |r| r.get(0)).optional()?;
    let floor: i64 = conn.query_row("SELECT rev FROM change_log_floor WHERE one = 1", [], |r| r.get(0)).optional()?.unwrap_or(0);
    let own: i64 = conn.query_row("SELECT rev FROM change_log_kind_floor WHERE kind = 'crate'", [], |r| r.get(0)).optional()?.unwrap_or(0);
    Ok((logged, floor.max(own)))
}

/// The changes after `since` (none: `Reset`) that `user` may see, of these kinds, at most `most`: their own, and the playlists of
/// `folder` (their playlists' folder, '' the first administrator's) and those shared.
pub fn since(db: &Connection, since: Option<i64>, user: &AccountId, folder: &str, kinds: &[ChangeKind], most: usize) -> Result<Since> {
    let rev: i64 = db
        .query_row("SELECT seq FROM sqlite_sequence WHERE name = 'change_log'", [], |r| r.get(0))
        .optional()?
        .unwrap_or(0);
    let floor: i64 = db.query_row("SELECT rev FROM change_log_floor WHERE one = 1", [], |r| r.get(0)).optional()?.unwrap_or(0);
    // A kind pruned apart has its own floor, which only those asking for it meet (LV12).
    let mut floor = floor;
    for kind in kinds {
        let own: Option<i64> = db.query_row("SELECT rev FROM change_log_kind_floor WHERE kind = ?1", [kind.as_str()], |r| r.get(0)).optional()?;
        floor = floor.max(own.unwrap_or(0));
    }
    let Some(since) = since.filter(|&s| s >= floor && s <= rev) else { return Ok(Since::Reset { rev }) };
    if kinds.is_empty() {
        return Ok(Since::Changes { rev, changes: Vec::new(), more: false });
    }
    // The kinds' names are this module's own, never what was asked: safe in the statement.
    let kinds = kinds.iter().map(|k| format!("'{}'", k.as_str())).collect::<Vec<_>>().join(", ");
    let mut st = db.prepare(&format!(
        "SELECT rev, kind, item, op, into_item FROM change_log WHERE rev > ?1 AND kind IN ({kinds})
           AND ((kind = 'playlist' AND ((seen_by = '' AND (account = ?3 OR shared = 1)) OR seen_by = ?2))
             OR (kind IN ('record', 'artist', 'label') AND account = '')
             OR (kind <> 'playlist' AND account = ?2))
         ORDER BY rev LIMIT ?4"
    ))?;
    let rows = st.query_map(params![since, user.as_str(), folder, most as i64 + 1], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?))
    })?;
    let mut changes = Vec::new();
    for row in rows {
        let (rev, kind, item, op, into) = row?;
        let Some(kind) = ChangeKind::of(&kind) else { continue };
        changes.push(Logged { rev, kind, item, op: if op == Op::Deleted.as_str() { Op::Deleted } else { Op::Changed }, into });
    }
    let more = changes.len() > most;
    changes.truncate(most);
    let rev = match (more, changes.last()) {
        (true, Some(last)) => last.rev,
        _ => rev,
    };
    Ok(Since::Changes { rev, changes, more })
}

/// Whether `account`'s `item` changed later than `at` (epoch ms) already. One at the same time is not older.
pub fn is_older(conn: &Connection, account: &AccountId, kind: ChangeKind, item: &str, at: i64) -> Result<bool> {
    let mut st = conn.prepare_cached("SELECT at FROM change_at WHERE account = ?1 AND kind = ?2 AND item = ?3")?;
    let kept: Option<i64> = st.query_row(params![account.as_str(), kind.as_str(), item], |r| r.get(0)).optional()?;
    Ok(kept.is_some_and(|k| k > at))
}
