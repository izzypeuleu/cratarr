use cratarr_domain::ids::{AccountId, AlbumKey};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use super::super::{UserData, now, put_migration_part};

/// An album asked for (decision 0070), as kept.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct Request {
    pub id: i64,
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "string"))]
    pub user: AccountId,
    /// The suggestion's key and its artist's (app::discover), so it leaves that account's Discover.
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "string"))]
    pub album_key: AlbumKey,
    pub artist_key: String,
    pub release_group: Option<String>,
    pub album: String,
    pub artist: String,
    pub year: Option<i32>,
    pub cover: Option<String>,
    pub at: i64,
    /// `pending`, `approved`, `declined` or `cancelled`; `rejected`, its arrival deleted (W4); `delivered`, done for its asker and
    /// closed (AL02.8).
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "\"pending\" | \"approved\" | \"declined\" | \"cancelled\" | \"rejected\" | \"delivered\""))]
    pub status: String,
    /// Why it was declined, if a reason was given.
    pub reason: Option<String>,
    pub decided_by: Option<String>,
    pub decided_at: Option<i64>,
    /// What the fetcher (Lidarr) said when it was handed the request.
    pub fetched: Option<String>,
    /// The record asked for (C49a), the catalogue's: what its names and references come from. None only before 0.17's step.
    pub record: Option<i64>,
}

/// Whose request `id` is, where `written` (a write changed it): read in the write's own transaction.
fn whose_if(tx: &Connection, id: i64, written: bool) -> rusqlite::Result<Option<String>> {
    if !written {
        return Ok(None);
    }
    tx.query_row("SELECT user FROM request WHERE id = ?1", [id], |r| r.get(0)).optional()
}

/// An account's requests changed (0.19.4): one made, answered, withdrawn or closed, told to that account's pages alone, which read
/// what they show of them again (a Bandcamp album's Want on another device).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestsChanged {
    pub account: AccountId,
}

const REQUEST_COLUMNS: &str =
    "id, user, album_key, artist_key, release_group, album, artist, year, cover, at, status, reason, decided_by, decided_at, fetched, record";

/// The account's other open request of `record` beside request `id`, `id` open too (W6): the one kept where `id` is closed as asked
/// twice, the oldest where there are several.
fn open_beside(db: &Connection, id: i64, record: i64) -> Result<Option<i64>> {
    // SE2: the requests' tables read here, made as the requests.
    let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
    Ok(db
        .query_row(
            "SELECT o.id FROM request r JOIN request o ON o.id != r.id AND o.user = r.user AND o.record = ?2 AND o.status IN ('pending', 'approved')
             WHERE r.id = ?1 AND r.status IN ('pending', 'approved') ORDER BY o.id LIMIT 1",
            params![id, record],
            |r| r.get(0),
        )
        .optional()?)
}

fn request_row(r: &rusqlite::Row) -> rusqlite::Result<Request> {
    Ok(Request {
        id: r.get(0)?,
        user: AccountId::from_raw(r.get::<_, String>(1)?),
        album_key: AlbumKey::from_raw(r.get::<_, String>(2)?),
        artist_key: r.get(3)?,
        release_group: r.get(4)?,
        album: r.get(5)?,
        artist: r.get(6)?,
        year: r.get(7)?,
        cover: r.get(8)?,
        at: r.get(9)?,
        status: r.get(10)?,
        reason: r.get(11)?,
        decided_by: r.get(12)?,
        decided_at: r.get(13)?,
        fetched: r.get(14)?,
        record: r.get(15)?,
    })
}

impl UserData {
    /// Every account whose requests a write changes from now on (`RequestsChanged`).
    pub fn subscribe_requests(&self) -> tokio::sync::broadcast::Receiver<RequestsChanged> {
        self.requests_changed.subscribe()
    }

    /// `account`'s requests changed, told once the write is kept (none: nothing written).
    fn tell_requests(&self, account: Option<String>) {
        if let Some(account) = account {
            let _ = self.requests_changed.send(RequestsChanged { account: AccountId::from_raw(account) });
        }
    }

    /// A request kept (decision 0070): its id.
    pub fn add_request(&self, r: &Request) -> Result<i64> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        // SE1: the request and its id, in one transaction.
        let id = self.store.write_blocking(|tx| {
            tx.execute(
                "INSERT INTO request (user, album_key, artist_key, release_group, album, artist, year, cover, at, status, reason, decided_by, decided_at, fetched, record)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![r.user.as_str(), r.album_key.as_str(), r.artist_key, r.release_group, r.album, r.artist, r.year, r.cover, r.at, r.status, r.reason, r.decided_by, r.decided_at, r.fetched, r.record],
            )?;
            Ok(tx.last_insert_rowid())
        })?;
        self.tell_requests(Some(r.user.as_str().to_string()));
        Ok(id)
    }

    /// Requests, newest first: `user`'s own, or everyone's (`None`); only those of `status` when given.
    pub fn requests(&self, user: Option<&AccountId>, status: Option<&str>, limit: usize) -> Result<Vec<Request>> {
        self.requests_before(user, status, limit, None)
    }

    /// Requests as `requests` reads them, older than request `before` (the last one shown: a cursor, never an offset), at most
    /// `limit`; none given, the newest (issue #2).
    /// The cursor is the shown request's place in that order (its time, then its id), so one at the same second is neither skipped
    /// nor shown twice; a cursor no longer kept reads none.
    pub fn requests_before(&self, user: Option<&AccountId>, status: Option<&str>, limit: usize, before: Option<i64>) -> Result<Vec<Request>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let db = self.reader()?;
        let mut st = db.prepare_cached(&format!(
            "SELECT {REQUEST_COLUMNS} FROM request WHERE (?1 IS NULL OR user = ?1) AND (?2 IS NULL OR status = ?2)
             AND (?4 IS NULL OR (at, id) < (SELECT at, id FROM request WHERE id = ?4)) ORDER BY at DESC, id DESC LIMIT ?3"
        ))?;
        let rows = st.query_map(params![user.map(AccountId::as_str), status, limit as i64, before], request_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// How many requests there are, as `requests` would read them with no limit (issue #2: the page's totals).
    pub fn request_count(&self, user: Option<&AccountId>, status: Option<&str>) -> Result<usize> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let n: i64 = self.reader()?.query_row(
            "SELECT COUNT(*) FROM request WHERE (?1 IS NULL OR user = ?1) AND (?2 IS NULL OR status = ?2)",
            params![user.map(AccountId::as_str), status],
            |r| r.get(0),
        )?;
        Ok(usize::try_from(n).unwrap_or(0))
    }

    pub fn request(&self, id: i64) -> Result<Option<Request>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        Ok(self.reader()?.query_row(&format!("SELECT {REQUEST_COLUMNS} FROM request WHERE id = ?1"), [id], request_row).optional()?)
    }

    /// A request answered, withdrawn or closed: its status, why, by whom (now), where it still has the status it was read with
    /// (`from`, W6): an answer meanwhile wins. Whether it was written.
    pub fn set_request_status(&self, id: i64, from: &str, status: &str, reason: Option<&str>, by: Option<&AccountId>) -> Result<bool> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let changed = self.store.write_blocking(|tx| {
            let n = tx.execute(
                "UPDATE request SET status = ?2, reason = ?3, decided_by = ?4, decided_at = ?5 WHERE id = ?1 AND status = ?6",
                params![id, status, reason, by.map(AccountId::as_str), now(), from],
            )?;
            Ok(whose_if(tx, id, n > 0)?)
        })?;
        let written = changed.is_some();
        self.tell_requests(changed);
        Ok(written)
    }

    /// A request a Delete closed, put back by its Undo as it was (Y4): its status, why, by whom and when, where it still has the
    /// status the Delete gave it (`from`): an answer since wins, and so does a newer open request of the account's of its record (one
    /// open request a record, W6), quietly (V9). Whether it was written.
    pub fn restore_request_status(&self, id: i64, from: &str, status: &str, reason: Option<&str>, by: Option<&AccountId>, at: Option<i64>) -> Result<bool> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let changed = self.store.write_blocking(|tx| {
            let n = tx.execute(
                "UPDATE request SET status = ?2, reason = ?3, decided_by = ?4, decided_at = ?5 WHERE id = ?1 AND status = ?6
                 AND NOT (?2 IN ('pending', 'approved') AND record IS NOT NULL AND EXISTS (SELECT 1 FROM request o WHERE o.user = request.user
                   AND o.record = request.record AND o.id != request.id AND o.status IN ('pending', 'approved')))",
                params![id, status, reason, by.map(AccountId::as_str), at, from],
            )?;
            Ok(whose_if(tx, id, n > 0)?)
        })?;
        let written = changed.is_some();
        self.tell_requests(changed);
        Ok(written)
    }

    /// The account's open request (pending or approved) of a record, else of an album's key (W6): looked for by these among all its
    /// requests, not its newest.
    pub fn open_request(&self, user: &AccountId, record: Option<i64>, key: &AlbumKey) -> Result<Option<Request>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        Ok(self
            .reader()?
            .query_row(
                &format!("SELECT {REQUEST_COLUMNS} FROM request WHERE user = ?1 AND status IN ('pending', 'approved') AND (record = ?2 OR album_key = ?3) ORDER BY record = ?2 DESC, id LIMIT 1"),
                params![user.as_str(), record, key.as_str()],
                request_row,
            )
            .optional()?)
    }

    /// What the fetcher said of a request it was handed.
    pub fn set_request_fetched(&self, id: i64, said: &str) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.store.write_blocking(|tx| Ok(tx.execute("UPDATE request SET fetched = ?2 WHERE id = ?1", params![id, said])?))?;
        Ok(())
    }

    /// The release group a request was handed to Lidarr by, kept where it was asked with none (X1): what Lidarr is told to stop by.
    pub fn keep_request_group(&self, id: i64, group: &str) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.store.write_blocking(|tx| Ok(tx.execute("UPDATE request SET release_group = ?2 WHERE id = ?1 AND release_group IS NULL", params![id, group])?))?;
        Ok(())
    }

    /// A request's record (C49a), where it has none yet: 0.17's step's, given once. Whether it was given, and the request it was
    /// closed beside as asked twice, where it was (W6; X7: the step's report lists it).
    pub fn give_request_record(&self, id: i64, record: i64) -> Result<(bool, Option<i64>)> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        // SE1: the second request closed and the record given together, in one transaction.
        self.store.write_blocking(|tx| {
            // A second open request of the account's for that record is closed as asked twice first (W6, as `set_request_record`).
            let kept = open_beside(tx, id, record)?;
            let closed = tx.execute(
                "UPDATE request SET status = 'cancelled', reason = 'Asked twice', decided_at = ?3 WHERE id = ?1 AND record IS NULL AND status IN ('pending', 'approved')
                 AND EXISTS (SELECT 1 FROM request o WHERE o.id != ?1 AND o.user = request.user AND o.record = ?2 AND o.status IN ('pending', 'approved'))",
                params![id, record, now()],
            )? > 0;
            let given = tx.execute("UPDATE request SET record = ?2 WHERE id = ?1 AND record IS NULL", params![id, record])? > 0;
            Ok((given, kept.filter(|_| closed), whose_if(tx, id, given || closed)?))
        })
        .map(|(given, kept, whose)| {
            self.tell_requests(whose);
            (given, kept)
        })
    }

    /// Every request's record, as (request, record): none where it has none. Blocking.
    pub fn request_records(&self) -> Result<Vec<(i64, Option<i64>)>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT id, record FROM request ORDER BY id")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A request given its record again (R19): the one it named is gone from the catalogue. The request it was closed beside as asked
    /// twice, where it was (W6; X7: the step's report lists it). Blocking.
    pub fn set_request_record(&self, id: i64, record: i64) -> Result<Option<i64>> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        // SE1: the second request closed and the record set together, in one transaction.
        self.store.write_blocking(|tx| {
            // A second open request of the account's for that record (the step finding two of one album) is closed as asked twice first
            // (W6: one open request of an account's for a record).
            let kept = open_beside(tx, id, record)?;
            let closed = tx.execute(
                "UPDATE request SET status = 'cancelled', reason = 'Asked twice', decided_at = ?3 WHERE id = ?1 AND status IN ('pending', 'approved')
                 AND EXISTS (SELECT 1 FROM request o WHERE o.id != ?1 AND o.user = request.user AND o.record = ?2 AND o.status IN ('pending', 'approved'))",
                params![id, record, now()],
            )? > 0;
            let set = tx.execute("UPDATE request SET record = ?2 WHERE id = ?1", params![id, record])? > 0;
            Ok((kept.filter(|_| closed), whose_if(tx, id, set || closed)?))
        })
        .map(|(kept, whose)| {
            self.tell_requests(whose);
            kept
        })
    }

    /// The request rows' covers that fail `kept` taken off (0.17's step, Y5: 0.16 kept a Want's cover from any address, and the
    /// Requests page drew it for every viewer), and the migration report's `part` written in the same transaction, listing each as
    /// "<request> <address>": its mark, so it is done once and its list is never lost. The lines. Blocking.
    pub fn drop_request_covers(&self, kept: impl Fn(&str) -> bool, part: &str) -> Result<Vec<String>> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.store.write_blocking(|tx| {
            let covers: Vec<(i64, String)> =
                tx.prepare("SELECT id, cover FROM request WHERE cover IS NOT NULL ORDER BY id")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            let mut dropped = Vec::new();
            for (id, cover) in covers.into_iter().filter(|(_, c)| !kept(c.as_str())) {
                tx.execute("UPDATE request SET cover = NULL WHERE id = ?1", [id])?;
                dropped.push(format!("{id} {cover}"));
            }
            put_migration_part(tx, part, &serde_json::json!({ "request_covers_dropped": dropped }))?;
            Ok(dropped)
        })
    }

    /// A clause a fetcher's word on requests (`fetched`) says no more, taken off wherever it is, with the "; " that joins it to
    /// another, the word gone where nothing else is left (0.17's step, R29). How many.
    pub fn clear_fetched_clause(&self, clause: &str) -> Result<usize> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        Ok(self.store.write_blocking(|tx| Ok(tx.execute(
            "UPDATE request SET fetched = NULLIF(replace(replace(replace(fetched, '; ' || ?1, ''), ?1 || '; ', ''), ?1, ''), '') WHERE instr(fetched, ?1) > 0",
            [clause],
        )?))?)
    }

    /// How many requests wait for an answer (Health).
    /// The refusal kept for `key` (SCENARIOS-S2.3): when last, how many times in a row. None: none kept.
    pub fn refusal(&self, key: &str) -> Result<Option<(i64, u32)>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        Ok(self.reader()?.query_row("SELECT at, times FROM refusals WHERE key = ?1", [key], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }

    /// `key` refused again at `at`: one more time in a row.
    pub fn refused(&self, key: &str, at: i64) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.store.write_blocking(|tx| Ok(tx.execute(
            "INSERT INTO refusals (key, at, times) VALUES (?1, ?2, 1) ON CONFLICT(key) DO UPDATE SET at = excluded.at, times = times + 1",
            params![key, at],
        )?))?;
        Ok(())
    }

    /// The keys of the refusals kept under `prefix` (an arrival's, `arrival:`).
    pub fn refusals_under(&self, prefix: &str) -> Result<Vec<String>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let db = self.reader()?;
        let mut q = db.prepare("SELECT key FROM refusals WHERE substr(key, 1, length(?1)) = ?1")?;
        let keys = q.query_map([prefix], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(keys)
    }

    /// `key` answered (found or none): its refusal cleared.
    pub fn answered(&self, key: &str) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.store.write_blocking(|tx| Ok(tx.execute("DELETE FROM refusals WHERE key = ?1", [key])?))?;
        Ok(())
    }
}
