//! `spotify.sqlite` (decision 0073): each account's own app and sign-in, its lists as each way brought them, and what
//! MusicBrainz answered about Spotify's ids (kept for everyone: an ISRC is the same recording whoever saved it).

use std::path::Path;

use anyhow::Result;
use rusqlite::{OptionalExtension, params};

use super::Lists;

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
CREATE TABLE IF NOT EXISTS accounts (account TEXT PRIMARY KEY, client_id TEXT, refresh TEXT, user TEXT, name TEXT,
  since INTEGER, sync_at INTEGER, sync_error TEXT);
CREATE TABLE IF NOT EXISTS lists (account TEXT NOT NULL, way TEXT NOT NULL, at INTEGER NOT NULL, file TEXT,
  body TEXT NOT NULL, PRIMARY KEY (account, way));
CREATE TABLE IF NOT EXISTS mb (key TEXT PRIMARY KEY, value TEXT NOT NULL, at INTEGER NOT NULL);
";

/// The lists' two ways in.
pub const LIVE: &str = "live";
pub const IMPORT: &str = "import";

/// An account's connection as kept.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Account {
    pub client_id: Option<String>,
    pub refresh: Option<String>,
    pub user: Option<String>,
    pub name: Option<String>,
    pub since: Option<i64>,
    pub sync_at: Option<i64>,
    pub sync_error: Option<String>,
}

/// Its writer and its one kept WAL reader (SE0, SCENARIOS-S3: every store a `db::Store`; named by its path, as this type is
/// called `Store` too).
pub struct Store(cratarr_core::db::Store);

impl Store {
    pub fn open(path: Option<&Path>) -> Result<Self> {
        // SE0: opened as every store is (`db::open`: its temporary storage in memory, as the image has no /tmp).
        let conn = cratarr_core::db::open(path)?;
        conn.execute_batch(SCHEMA)?;
        let store = cratarr_core::db::Store::new(cratarr_domain::store::StoreName::Spotify, path, conn)?;
        // SE0: its reader opened with it, as its one connection was before.
        store.open_readers_now()?;
        Ok(Self(store))
    }

    /// Its writer held bare: the SE0 test's job holding it. Every write goes through `write_blocking` (SE1: by type).
    #[cfg(test)]
    #[track_caller]
    fn db(&self) -> cratarr_core::db::Writing<'_> {
        self.0.writer_for_tests()
    }

    /// Its kept reader (SE0): a read beside the writer, never waiting on a write.
    #[track_caller]
    fn reader(&self) -> Result<cratarr_core::db::Reading<'_>> {
        self.0.reader_blocking("spotify")
    }

    pub fn account(&self, account: &str) -> Result<Account> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        Ok(self
            .reader()?
            .query_row("SELECT client_id, refresh, user, name, since, sync_at, sync_error FROM accounts WHERE account = ?1", [account], |r| {
                Ok(Account { client_id: r.get(0)?, refresh: r.get(1)?, user: r.get(2)?, name: r.get(3)?, since: r.get(4)?, sync_at: r.get(5)?, sync_error: r.get(6)? })
            })
            .optional()?
            .unwrap_or_default())
    }

    /// The accounts signed in to Spotify (with a sign-in kept), and when their lists were last read.
    pub fn connected(&self) -> Result<Vec<(String, Option<i64>)>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT account, sync_at FROM accounts WHERE refresh IS NOT NULL AND client_id IS NOT NULL")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The account's own app: a new one forgets the sign-in and the live lists (they were another app's).
    pub fn set_client(&self, account: &str, client_id: Option<&str>) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.0.write_blocking(|tx| {
            tx.execute(
                "INSERT INTO accounts (account, client_id) VALUES (?1, ?2)
                 ON CONFLICT (account) DO UPDATE SET client_id = ?2, refresh = NULL, user = NULL, name = NULL, since = NULL,
                   sync_at = NULL, sync_error = NULL",
                params![account, client_id],
            )?;
            tx.execute("DELETE FROM lists WHERE account = ?1 AND way = ?2", params![account, LIVE])?;
            Ok(())
        })
    }

    pub fn signed_in(&self, account: &str, refresh: &str, user: &str, name: &str, at: i64) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.0.write_blocking(|tx| {
            tx.execute(
                "UPDATE accounts SET refresh = ?2, user = ?3, name = ?4, since = ?5, sync_error = NULL WHERE account = ?1",
                params![account, refresh, user, name, at],
            )?;
            Ok(())
        })
    }

    /// Spotify handed out a new refresh token with a new access token: the old one may stop working.
    pub fn refreshed(&self, account: &str, refresh: &str) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.0.write_blocking(|tx| {
            tx.execute("UPDATE accounts SET refresh = ?2 WHERE account = ?1", params![account, refresh])?;
            Ok(())
        })
    }

    /// Disconnected: the sign-in and the live lists forgotten, the app's id kept.
    pub fn disconnect(&self, account: &str) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.0.write_blocking(|tx| {
            tx.execute(
                "UPDATE accounts SET refresh = NULL, user = NULL, name = NULL, since = NULL, sync_at = NULL, sync_error = NULL WHERE account = ?1",
                [account],
            )?;
            tx.execute("DELETE FROM lists WHERE account = ?1 AND way = ?2", params![account, LIVE])?;
            Ok(())
        })
    }

    /// A read of the live lists ended: when, and what went wrong (none: it went well).
    pub fn synced(&self, account: &str, at: i64, error: Option<&str>) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.0.write_blocking(|tx| {
            tx.execute("UPDATE accounts SET sync_at = ?2, sync_error = ?3 WHERE account = ?1", params![account, at, error])?;
            Ok(())
        })
    }

    /// The lists one way brought, replacing what it brought before.
    pub fn put_lists(&self, account: &str, way: &str, at: i64, file: Option<&str>, lists: &Lists) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let body = serde_json::to_string(lists)?;
        self.0.write_blocking(|tx| {
            tx.execute("INSERT OR REPLACE INTO lists (account, way, at, file, body) VALUES (?1, ?2, ?3, ?4, ?5)", params![account, way, at, file, body])?;
            Ok(())
        })
    }

    pub fn forget_lists(&self, account: &str, way: &str) -> Result<bool> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.0.write_blocking(|tx| Ok(tx.execute("DELETE FROM lists WHERE account = ?1 AND way = ?2", params![account, way])? > 0))
    }

    /// When a way's lists came, and from what file.
    pub fn lists_at(&self, account: &str, way: &str) -> Result<Option<(i64, Option<String>)>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        Ok(self.reader()?.query_row("SELECT at, file FROM lists WHERE account = ?1 AND way = ?2", params![account, way], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }

    pub fn lists(&self, account: &str, way: &str) -> Result<Option<Lists>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let body: Option<String> = self.reader()?.query_row("SELECT body FROM lists WHERE account = ?1 AND way = ?2", params![account, way], |r| r.get(0)).optional()?;
        Ok(body.map(|b| serde_json::from_str(&b)).transpose()?)
    }

    /// Every account's lists, either way: what MusicBrainz is asked about.
    pub fn all_lists(&self) -> Result<Vec<Lists>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT body FROM lists")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|b| b.ok().and_then(|b| serde_json::from_str(&b).ok())).collect())
    }

    /// A MusicBrainz answer kept (`isrc:…`, `upc:…`, `name:…`), as JSON; "null" for none found.
    pub fn put_mb(&self, key: &str, value: &str, at: i64) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        self.0.write_blocking(|tx| {
            tx.execute("INSERT OR REPLACE INTO mb (key, value, at) VALUES (?1, ?2, ?3)", params![key, value, at])?;
            Ok(())
        })
    }

    /// Every kept answer, for matching many items at once.
    pub fn all_mb(&self) -> Result<std::collections::HashMap<String, String>> {
        // SE2: the requests' tables read here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT key, value FROM mb")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// An account removed (0051): its Spotify forgotten.
    #[allow(dead_code)]
    pub fn forget_account(&self, account: &str) -> Result<()> {
        // SE2: the requests' tables written here, made as the requests.
        let _requests = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Requests>();
        // SE1: the account and its lists, in one transaction.
        self.0.write_blocking(|tx| {
            tx.execute("DELETE FROM accounts WHERE account = ?1", [account])?;
            tx.execute("DELETE FROM lists WHERE account = ?1", [account])?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SE1 (SCENARIOS-S3: writes only inside `write(|tx| …)`, atomic by construction), tables cleared together
    /// (`forget_account`: the account, then its lists). The fault hook fails the second write. RED before SE1: the account is
    /// gone and its lists outlive it.
    #[test]
    fn se1_an_account_forgotten_part_way_leaves_it_whole() {
        let store = Store::open(None).unwrap();
        store.set_client("acc", Some("app")).unwrap();
        store.signed_in("acc", "refresh", "someone", "Someone", 1).unwrap();
        assert_eq!(store.connected().unwrap().len(), 1, "connected before");
        store.0.fail_write_at_for_tests(Some(2));
        assert!(store.forget_account("acc").is_err(), "its second write was failed");
        store.0.fail_write_at_for_tests(None);
        assert_eq!(store.connected().unwrap().len(), 1, "the account is kept whole: forgotten with its lists or not at all");
    }

    /// SE0 (SCENARIOS-S3: every store a `db::Store`, its reads on its WAL reader): a read answers while a job holds the
    /// Spotify store's writer. RED before SE0: its one connection is its writer, so `connected` waits the job out.
    #[test]
    fn se0_a_read_answers_while_the_writer_is_held() {
        let dir = std::env::temp_dir().join(format!("cratarr-se0-spotify-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open(Some(&dir.join("spotify.sqlite"))).unwrap();
        let holding = std::sync::Barrier::new(2);
        std::thread::scope(|s| {
            s.spawn(|| {
                let _job = store.db();
                holding.wait();
                std::thread::sleep(std::time::Duration::from_millis(1_500));
            });
            holding.wait();
            let t = std::time::Instant::now();
            assert!(store.connected().unwrap().is_empty());
            assert!(t.elapsed() < std::time::Duration::from_millis(500), "the read waited {:?} for the writer", t.elapsed());
        });
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_app_forgets_the_sign_in_and_the_live_lists_but_not_the_export() {
        let s = Store::open(None).unwrap();
        s.set_client("me", Some("abc")).unwrap();
        s.signed_in("me", "r1", "u", "U", 10).unwrap();
        s.put_lists("me", LIVE, 11, None, &Lists::default()).unwrap();
        s.put_lists("me", IMPORT, 12, Some("my_spotify_data.zip"), &Lists::default()).unwrap();
        assert_eq!(s.connected().unwrap(), vec![("me".to_string(), None)]);
        s.set_client("me", Some("def")).unwrap();
        assert_eq!(s.account("me").unwrap().refresh, None);
        assert!(s.lists("me", LIVE).unwrap().is_none());
        assert_eq!(s.lists_at("me", IMPORT).unwrap(), Some((12, Some("my_spotify_data.zip".into()))));
        s.signed_in("me", "r2", "u", "U", 13).unwrap();
        s.disconnect("me").unwrap();
        assert_eq!(s.account("me").unwrap().client_id.as_deref(), Some("def"));
        assert!(s.connected().unwrap().is_empty());
    }
}
