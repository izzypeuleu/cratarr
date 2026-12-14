//! Signed-in devices (decision 0039): each sign-in on Cratarr's sign-in page is a session, which the browser keeps as a
//! cookie. As OWASP's Session Management Cheat Sheet advises: the token is 256 bits from the operating system's random
//! source, and only its SHA-256 is stored, so a copy of the database signs nobody in; a session ends after [IDLE]
//! without use and [LIFETIME] after its sign-in, at sign-out, when it is signed out from Settings → Authentication, and
//! when its account's password changes. Kept apart from the user data (which goes into backups), in an owner-only file.

use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

/// A session not used for this long has ended.
pub const IDLE: i64 = 90 * 24 * 3600;
/// Nor does one last longer than this after its sign-in (browsers keep a cookie at most 400 days).
pub const LIFETIME: i64 = 400 * 24 * 3600;
/// When a session was last used is written at most this often.
const TOUCH_EVERY: i64 = 3600;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Session {
    /// Names the session in Settings (never the token).
    pub id: String,
    pub user: String,
    /// What signed in, as its browser told ("Firefox on Windows", "Cratarr app on Android").
    pub device: String,
    pub created: i64,
    pub last_used: i64,
}

pub struct Sessions {
    /// Its writer and its one kept WAL reader (SE0, SCENARIOS-S3: every store a `db::Store`).
    store: cratarr_core::db::Store,
    /// The requirement (decision 0043) as kept, read at every request: kept here too.
    required: std::sync::RwLock<Option<bool>>,
    /// This install's id, made once and read at the start (SCENARIOS-ST1.3: health reads no store).
    instance: String,
    /// The tests' failed read: the next setting read fails, as an I/O error or a busy store would make it.
    #[cfg(test)]
    fail_next_read: std::sync::atomic::AtomicBool,
}

/// `bytes` from the operating system's random source, in hex.
pub fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).expect("the operating system's random source");
    hex(&buf)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

const COLUMNS: &str = "id, user, device, created, last_used";

fn session(r: &rusqlite::Row) -> rusqlite::Result<Session> {
    Ok(Session { id: r.get(0)?, user: r.get(1)?, device: r.get(2)?, created: r.get(3)?, last_used: r.get(4)? })
}

impl Sessions {
    /// The sessions kept in `path` (`None`: in memory only).
    pub fn open(path: Option<&Path>) -> Result<Self> {
        let db = cratarr_core::db::open(path)?;
        #[cfg(unix)]
        if let Some(p) = path {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600)).with_context(|| format!("cannot make {} the owner's only", p.display()))?;
        }
        // M1 (SE0): WAL, so its reader reads beside the writer. After the file is the owner's only: SQLite makes its `-wal` and
        // `-shm` with the file's own mode, so they hold the token hashes as privately; any left from before are made so too.
        if let Some(p) = path {
            db.execute_batch("PRAGMA journal_mode = WAL;").context("putting the sessions in WAL")?;
            #[cfg(unix)]
            for end in ["-wal", "-shm"] {
                use std::os::unix::fs::PermissionsExt;
                let mut side = p.as_os_str().to_owned();
                side.push(end);
                let side = std::path::PathBuf::from(side);
                if side.exists() {
                    std::fs::set_permissions(&side, std::fs::Permissions::from_mode(0o600))
                        .with_context(|| format!("cannot make {} the owner's only", side.display()))?;
                }
            }
        }
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                token_hash TEXT NOT NULL UNIQUE,
                user TEXT NOT NULL,
                device TEXT NOT NULL,
                created INTEGER NOT NULL,
                last_used INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS api_keys (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                key_hash TEXT NOT NULL UNIQUE,
                created INTEGER NOT NULL,
                last_used INTEGER
            );
            CREATE TABLE IF NOT EXISTS settings (
                name TEXT PRIMARY KEY,
                value TEXT NOT NULL
            )",
        )?;
        // Keys made before they had an owner and a scope (decision 0051): the owner's, controlling, as they were.
        for (column, ddl) in [
            ("owner", "ALTER TABLE api_keys ADD COLUMN owner TEXT"),
            ("scope", "ALTER TABLE api_keys ADD COLUMN scope TEXT NOT NULL DEFAULT 'control'"),
            // What a key is for (the owner, 2026-10-24: keys live with what uses them, not in Authentication); the key
            // named Home Assistant before it had one is Home Assistant's.
            ("purpose", "ALTER TABLE api_keys ADD COLUMN purpose TEXT; UPDATE api_keys SET purpose = 'home_assistant' WHERE name = 'Home Assistant'"),
        ] {
            let has: bool = db.prepare("SELECT 1 FROM pragma_table_info('api_keys') WHERE name = ?1")?.exists(params![column])?;
            if !has {
                db.execute_batch(ddl)?;
            }
        }
        let required = db
            .query_row("SELECT value FROM settings WHERE name = 'sign_in_required'", [], |r| r.get::<_, String>(0))
            .optional()?
            .map(|v| v == "1");
        let instance = match db.query_row("SELECT value FROM settings WHERE name = 'instance_id'", [], |r| r.get::<_, String>(0)).optional()? {
            Some(id) => id,
            None => {
                let id = random_hex(16);
                db.execute("INSERT INTO settings (name, value) VALUES ('instance_id', ?1)", params![id])?;
                id
            }
        };
        let store = cratarr_core::db::Store::new(cratarr_domain::store::StoreName::Sessions, path, db)?;
        // SE0: its reader opened with it, as its one connection was before.
        store.open_readers_now()?;
        Ok(Self {
            store,
            required: std::sync::RwLock::new(required),
            instance,
            #[cfg(test)]
            fail_next_read: std::sync::atomic::AtomicBool::new(false),
        })
    }

    /// Its writer held bare: the SE0 test's job holding it. Every write goes through `write_blocking` (SE1: by type).
    #[cfg(test)]
    #[track_caller]
    fn db(&self) -> cratarr_core::db::Writing<'_> {
        self.store.writer_for_tests()
    }

    /// Its kept reader (SE0): a read beside the writer, never waiting on a write.
    #[track_caller]
    fn reader(&self) -> Result<cratarr_core::db::Reading<'_>> {
        self.store.reader_blocking("sessions")
    }

    fn prune(db: &Connection, now: i64) -> Result<()> {
        db.execute("DELETE FROM sessions WHERE last_used < ?1 OR created < ?2", params![now - IDLE, now - LIFETIME])?;
        Ok(())
    }

    /// A new session for `user`: its token (for the cookie, never kept) and the session.
    pub fn create(&self, user: &str, device: &str, now: i64) -> Result<(String, Session)> {
        let token = random_hex(32);
        let s = Session { id: random_hex(16), user: user.to_string(), device: device.to_string(), created: now, last_used: now };
        // SE1: the expired pruned and this one made, in one transaction.
        self.store.owned::<crate::Mark>().write_blocking(|tx| {
            Self::prune(tx, now)?;
            tx.execute(
                "INSERT INTO sessions (id, token_hash, user, device, created, last_used) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                params![s.id, hash(&token), s.user, s.device, now],
            )?;
            Ok((token, s))
        })
    }

    /// The session a token belongs to, while it lasts; its use is noted.
    pub fn check(&self, token: &str, now: i64) -> Option<Session> {
        // SE1 by type: read on the reader (every request checks), and only an end or a touch takes the writer.
        let found = self
            .reader()
            .and_then(|db| Ok(db.query_row(&format!("SELECT {COLUMNS} FROM sessions WHERE token_hash = ?1"), params![hash(token)], session).optional()?))
            .unwrap_or_else(|e| {
                tracing::warn!("sessions: cannot read: {e}");
                None
            })?;
        if now - found.last_used > IDLE || now - found.created > LIFETIME {
            let _ = self.store.owned::<crate::Mark>().write_blocking(|tx| Ok(tx.execute("DELETE FROM sessions WHERE id = ?1", params![found.id])?));
            return None;
        }
        if now - found.last_used >= TOUCH_EVERY {
            let _ = self.store.owned::<crate::Mark>().write_blocking(|tx| Ok(tx.execute("UPDATE sessions SET last_used = ?2 WHERE id = ?1", params![found.id, now])?));
        }
        Some(found)
    }

    /// The sessions that last, the last used first.
    pub fn list(&self, now: i64) -> Result<Vec<Session>> {
        // SE1: the expired pruned and the rest read, in one transaction.
        self.store.owned::<crate::Mark>().write_blocking(|tx| {
            Self::prune(tx, now)?;
            let mut q = tx.prepare(&format!("SELECT {COLUMNS} FROM sessions ORDER BY last_used DESC, created DESC"))?;
            Ok(q.query_map([], session)?.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// Ends the session with this id (Settings → Authentication); whether there was one.
    pub fn revoke(&self, id: &str) -> Result<bool> {
        Ok(self.store.owned::<crate::Mark>().write_blocking(|tx| Ok(tx.execute("DELETE FROM sessions WHERE id = ?1", params![id])?))? > 0)
    }

    /// Ends the session a token belongs to (signing out).
    pub fn end(&self, token: &str) -> Result<()> {
        self.store.owned::<crate::Mark>().write_blocking(|tx| Ok(tx.execute("DELETE FROM sessions WHERE token_hash = ?1", params![hash(token)])?))?;
        Ok(())
    }

    /// Ends every session of `user` but `keep` (its password changed, from that session).
    pub fn revoke_user(&self, user: &str, keep: Option<&str>) -> Result<usize> {
        Ok(self.store.owned::<crate::Mark>().write_blocking(|tx| Ok(tx.execute("DELETE FROM sessions WHERE user = ?1 AND id IS NOT ?2", params![user, keep])?))?)
    }

    /// A new API key named `name` (decision 0043) for `owner`, reading or controlling (`scope`, decision 0051), for
    /// what uses it (`purpose`: `home_assistant`): the key (shown once, never kept) and its entry.
    pub fn new_key(&self, name: &str, owner: Option<&str>, scope: &str, purpose: Option<&str>, now: i64) -> Result<(String, ApiKey)> {
        let key = format!("{KEY_PREFIX}{}", random_hex(32));
        let scope = if scope == "read" { "read" } else { "control" };
        let k = ApiKey {
            id: random_hex(8),
            name: name.trim().to_string(),
            created: now,
            last_used: None,
            owner: owner.map(str::to_string),
            scope: scope.into(),
            purpose: purpose.map(str::to_string),
        };
        self.store.owned::<crate::Mark>().write_blocking(|tx| Ok(tx.execute(
            "INSERT INTO api_keys (id, name, key_hash, created, owner, scope, purpose) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![k.id, k.name, hash(&key), now, k.owner, k.scope, k.purpose],
        )?))?;
        Ok((key, k))
    }

    /// Whether the keys for `purpose` are switched off (Connections, the owner 2026-10-24): kept, but refused.
    pub fn purpose_off(&self, purpose: &str) -> bool {
        // SE0: on its reader; a reader it can't have reads as today's failed read did (not off).
        self.reader()
            .ok()
            .and_then(|db| db.query_row("SELECT 1 FROM settings WHERE name = ?1", params![format!("off:{purpose}")], |_| Ok(())).optional().ok().flatten())
            .is_some()
    }

    /// The keys for `purpose` switched on or off.
    pub fn set_purpose_on(&self, purpose: &str, on: bool) -> Result<()> {
        let name = format!("off:{purpose}");
        if on {
            self.store.owned::<crate::Mark>().write_blocking(|tx| Ok(tx.execute("DELETE FROM settings WHERE name = ?1", params![name])?))?;
        } else {
            self.store.owned::<crate::Mark>().write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO settings (name, value) VALUES (?1, '1')", params![name])?))?;
        }
        Ok(())
    }

    /// The API key `key` is, while it is not revoked and what it is for is not switched off; its use is noted.
    pub fn check_key(&self, key: &str, now: i64) -> Option<ApiKey> {
        if !key.starts_with(KEY_PREFIX) {
            return None;
        }
        // SE1 by type: read on the reader, and only a touch takes the writer.
        let found = self
            .reader()
            .and_then(|db| Ok(db.query_row(&format!("SELECT {KEY_COLUMNS} FROM api_keys WHERE key_hash = ?1"), params![hash(key)], api_key).optional()?))
            .unwrap_or_else(|e| {
                tracing::warn!("sessions: cannot read the keys: {e}");
                None
            })?;
        if found.purpose.as_deref().is_some_and(|p| self.purpose_off(p)) {
            return None;
        }
        if found.last_used.is_none_or(|t| now - t >= TOUCH_EVERY) {
            let _ = self.store.owned::<crate::Mark>().write_blocking(|tx| Ok(tx.execute("UPDATE api_keys SET last_used = ?2 WHERE id = ?1", params![found.id, now])?));
        }
        Some(found)
    }

    /// The API keys, the newest first.
    pub fn keys(&self) -> Result<Vec<ApiKey>> {
        let db = self.reader()?;
        let mut q = db.prepare(&format!("SELECT {KEY_COLUMNS} FROM api_keys ORDER BY created DESC"))?;
        Ok(q.query_map([], api_key)?.collect::<rusqlite::Result<_>>()?)
    }

    /// Revokes the API key with this id; whether there was one.
    pub fn revoke_key(&self, id: &str) -> Result<bool> {
        Ok(self.store.owned::<crate::Mark>().write_blocking(|tx| Ok(tx.execute("DELETE FROM api_keys WHERE id = ?1", params![id])?))? > 0)
    }

    /// A kept setting: none where it was never set, an error where reading failed or no reader could be had (never taken
    /// for "none").
    fn setting(&self, name: &str) -> Result<Option<String>> {
        #[cfg(test)]
        if self.fail_next_read.swap(false, std::sync::atomic::Ordering::SeqCst) {
            anyhow::bail!("the tests' failed read");
        }
        Ok(self.reader()?.query_row("SELECT value FROM settings WHERE name = ?1", params![name], |r| r.get(0)).optional()?)
    }

    fn set_setting(&self, name: &str, value: &str) -> Result<()> {
        self.store.owned::<crate::Mark>().write_blocking(|tx| Ok(tx.execute("INSERT INTO settings (name, value) VALUES (?1, ?2) ON CONFLICT(name) DO UPDATE SET value = ?2", params![name, value])?))?;
        Ok(())
    }

    /// Whether a sign-in is required on every request (decision 0043); `None` before it was ever set.
    pub fn required(&self) -> Option<bool> {
        *self.required.read().unwrap_or_else(|p| p.into_inner())
    }

    pub fn set_required(&self, on: bool) -> Result<()> {
        self.set_setting("sign_in_required", if on { "1" } else { "0" })?;
        *self.required.write().unwrap_or_else(|p| p.into_inner()) = Some(on);
        Ok(())
    }

    /// The secret signed links are signed with (decision 0043): made once, from the operating system's random source.
    /// A failed read fails (signing then sends the link unsigned, and a signed request is refused) and never makes a new one; a
    /// new one is kept only where none is, then read back, so a race or a retry never replaces the kept one (the audit, M1).
    pub fn link_secret(&self) -> Result<Vec<u8>> {
        if let Some(s) = self.setting("link_secret").context("reading the link secret")? {
            return Ok(s.into_bytes());
        }
        let made = random_hex(32);
        self.store.owned::<crate::Mark>().write_blocking(|tx| {
            Ok(tx.execute("INSERT INTO settings (name, value) VALUES ('link_secret', ?1) ON CONFLICT(name) DO NOTHING", params![made])?)
        })?;
        let kept = self.setting("link_secret").context("reading the link secret back")?;
        Ok(kept.context("the link secret was not kept")?.into_bytes())
    }

    /// This install's id, made once (no secret: the health check shows it to anyone): the app learns it at the public
    /// address and binds its bridge to the local one only when that answers with it too.
    /// Made at the first start and read at each start: no lock taken here (ST1.3), so health never waits on the store.
    pub fn instance_id(&self) -> &str {
        &self.instance
    }
}

/// Every API key starts with this, so one is known for what it is wherever it turns up.
pub const KEY_PREFIX: &str = "cratarr_";

/// An API key's entry (never the key).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct ApiKey {
    pub id: String,
    /// What it is for ("Home Assistant").
    pub name: String,
    pub created: i64,
    pub last_used: Option<i64>,
    /// The account it acts for (decision 0051); `None`: the owner (a key made before keys had one, as Home
    /// Assistant's).
    pub owner: Option<String>,
    /// `read`, or `control` (reading and the players).
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "\"read\" | \"control\""))]
    pub scope: String,
    /// What uses it: `home_assistant`, `mcp` (0.13), shown with its connection; none for a key made before keys had one.
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "\"home_assistant\" | \"mcp\" | null"))]
    pub purpose: Option<String>,
}

const KEY_COLUMNS: &str = "id, name, created, last_used, owner, scope, purpose";

fn api_key(r: &rusqlite::Row) -> rusqlite::Result<ApiKey> {
    Ok(ApiKey { id: r.get(0)?, name: r.get(1)?, created: r.get(2)?, last_used: r.get(3)?, owner: r.get(4)?, scope: r.get(5)?, purpose: r.get(6)? })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SE0 (SCENARIOS-S3: every store a `db::Store`, its reads on its WAL reader): a read answers while a job holds the
    /// sessions store's writer. RED before SE0: its one connection is its writer, so `keys` waits the job out.
    #[test]
    fn se0_a_read_answers_while_the_writer_is_held() {
        let dir = std::env::temp_dir().join(format!("cratarr-se0-sessions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = Sessions::open(Some(&dir.join("sessions.sqlite"))).unwrap();
        let holding = std::sync::Barrier::new(2);
        std::thread::scope(|s| {
            s.spawn(|| {
                let _job = store.db();
                holding.wait();
                std::thread::sleep(std::time::Duration::from_millis(1_500));
            });
            holding.wait();
            let t = std::time::Instant::now();
            assert!(store.keys().unwrap().is_empty());
            assert!(t.elapsed() < std::time::Duration::from_millis(500), "the read waited {:?} for the writer", t.elapsed());
        });
        // M1: its file in WAL, so its reader reads beside the writer (RED before M1: a rollback journal).
        let mode: String = store.db().query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
        assert_eq!(mode, "wal", "the file is in WAL");
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// SE0's M1 (SCENARIOS-S3 SE0: "A WAL file keeps its store's secrecy"): sessions.sqlite holds the sessions' token hashes and is
    /// the owner's only (0600); in WAL its `-wal` and `-shm` hold the same rows, and are the owner's only too. RED before M1: the
    /// file is a rollback journal, and no `-wal` is ever made.
    #[cfg(unix)]
    #[test]
    fn se0_the_wal_files_are_the_owners_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("cratarr-se0-sessions-mode-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sessions.sqlite");
        let store = Sessions::open(Some(&file)).unwrap();
        store.set_setting("written", "1").unwrap();
        for end in ["-wal", "-shm"] {
            let side = dir.join(format!("sessions.sqlite{end}"));
            let mode = std::fs::metadata(&side).unwrap_or_else(|e| panic!("{} missing: {e}", side.display())).permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "{} is the owner's only", side.display());
        }
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }

    const NOW: i64 = 1_800_000_000;

    #[test]
    fn a_session_is_its_token_and_only_the_tokens_hash_is_kept() {
        let s = Sessions::open(None).unwrap();
        let (token, made) = s.create("me", "Firefox on Windows", NOW).unwrap();
        assert_eq!(token.len(), 64, "256 bits");
        assert_eq!(s.check(&token, NOW + 5), Some(made.clone()));
        assert_eq!(s.check("0".repeat(64).as_str(), NOW), None);
        let kept: String = s.db().query_row("SELECT token_hash FROM sessions", [], |r| r.get(0)).unwrap();
        assert_ne!(kept, token);
        assert_eq!(kept, hash(&token));
        let (other, _) = s.create("me", "Cratarr app on Android", NOW).unwrap();
        assert_ne!(other, token, "a new token each sign-in");
    }

    #[test]
    fn a_session_ends_unused_after_idle_and_at_most_after_its_lifetime() {
        let s = Sessions::open(None).unwrap();
        let (token, _) = s.create("me", "d", NOW).unwrap();
        assert!(s.check(&token, NOW + IDLE).is_some(), "used just in time");
        assert!(s.check(&token, NOW + 2 * IDLE - 1).is_some(), "each use counts");
        assert!(s.check(&token, NOW + 3 * IDLE + 1).is_none(), "then unused too long");
        assert!(s.check(&token, NOW + 2 * IDLE - 1).is_none(), "and gone");
        let (token, _) = s.create("me", "d", NOW).unwrap();
        let mut t = NOW;
        while t + IDLE / 2 <= NOW + LIFETIME {
            t += IDLE / 2;
            assert!(s.check(&token, t).is_some());
        }
        assert!(s.check(&token, NOW + LIFETIME + 1).is_none(), "used all along, still not past its lifetime");
    }

    #[test]
    fn sessions_end_one_by_one_by_sign_out_and_by_account() {
        let s = Sessions::open(None).unwrap();
        let (a, sa) = s.create("me", "a", NOW).unwrap();
        let (b, sb) = s.create("me", "b", NOW + 1).unwrap();
        let (c, _) = s.create("you", "c", NOW + 2).unwrap();
        assert_eq!(s.list(NOW + 3).unwrap().iter().map(|x| x.device.as_str()).collect::<Vec<_>>(), ["c", "b", "a"]);
        assert!(s.revoke(&sb.id).unwrap());
        assert!(!s.revoke(&sb.id).unwrap());
        assert!(s.check(&b, NOW + 4).is_none());
        s.end(&c).unwrap();
        assert!(s.check(&c, NOW + 4).is_none());
        let (d, _) = s.create("me", "d", NOW + 5).unwrap();
        assert_eq!(s.revoke_user("me", Some(&sa.id)).unwrap(), 1, "all of the account's but the one kept");
        assert!(s.check(&a, NOW + 6).is_some());
        assert!(s.check(&d, NOW + 6).is_none());
        assert_eq!(s.revoke_user("me", None).unwrap(), 1);
        assert!(s.list(NOW + 7).unwrap().is_empty());
    }

    #[test]
    fn an_api_key_is_kept_as_its_hash_used_and_revoked_alone() {
        let s = Sessions::open(None).unwrap();
        let (key, made) = s.new_key(" Home Assistant ", None, "control", Some("home_assistant"), NOW).unwrap();
        assert!(key.starts_with(KEY_PREFIX) && key.len() == KEY_PREFIX.len() + 64);
        assert_eq!(made.name, "Home Assistant");
        let (other, _) = s.new_key("scripts", None, "control", None, NOW).unwrap();
        assert_eq!(s.check_key(&key, NOW + 5).map(|k| k.id), Some(made.id.clone()));
        assert_eq!(s.keys().unwrap().iter().find(|k| k.id == made.id).unwrap().last_used, Some(NOW + 5));
        assert!(s.check_key("cratarr_nothing", NOW).is_none());
        assert!(s.check_key(&key[KEY_PREFIX.len()..], NOW).is_none(), "the bare hex is no key");
        let kept: Vec<String> = s.db().prepare("SELECT key_hash FROM api_keys").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert!(!kept.contains(&key) && kept.contains(&hash(&key)));
        assert!(s.revoke_key(&made.id).unwrap());
        assert!(s.check_key(&key, NOW + 6).is_none());
        assert!(s.check_key(&other, NOW + 6).is_some(), "the other key still works");
    }

    #[test]
    fn the_requirement_and_the_link_secret_are_kept() {
        let s = Sessions::open(None).unwrap();
        assert_eq!(s.required(), None);
        s.set_required(true).unwrap();
        assert_eq!(s.required(), Some(true));
        s.set_required(false).unwrap();
        assert_eq!(s.required(), Some(false));
        let secret = s.link_secret().unwrap();
        assert_eq!(secret.len(), 64);
        assert_eq!(s.link_secret().unwrap(), secret, "made once");
    }

    /// The audit of 0.18.8 (M1): one failed read of the secret made a new one and wrote it over the kept one, so every signed
    /// link in flight died (Kodi's playlist for up to 12 h). A failed read fails, and the kept secret stays.
    #[test]
    fn a_failed_read_never_replaces_the_link_secret() {
        let s = Sessions::open(None).unwrap();
        let secret = s.link_secret().unwrap();
        s.fail_next_read.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Ok(read) = s.link_secret() {
            assert_eq!(read, secret, "a failed read answers the kept secret or fails, never a new one");
        }
        assert_eq!(s.link_secret().unwrap(), secret, "the kept secret stays");
    }

    /// A second making (two first calls at once, or a retry) keeps the first secret: it is kept only where none is.
    #[test]
    fn a_second_making_keeps_the_first_link_secret() {
        let s = Sessions::open(None).unwrap();
        let first = s.link_secret().unwrap();
        s.db().execute("INSERT INTO settings (name, value) VALUES ('link_secret', 'other') ON CONFLICT(name) DO NOTHING", []).unwrap();
        assert_eq!(s.link_secret().unwrap(), first);
    }

    #[test]
    fn the_instance_id_is_made_once_and_kept() {
        let s = Sessions::open(None).unwrap();
        let id = s.instance_id().to_string();
        assert_eq!(id.len(), 32);
        assert_eq!(s.instance_id(), id);
    }

    /// ST1.3: the instance id is read once, at the start; asking for it takes no lock (the store's writer held all along here).
    #[test]
    fn the_instance_id_is_read_once() {
        let dir = std::env::temp_dir().join(format!("cratarr-instance-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sessions.sqlite");
        let made = Sessions::open(Some(&file)).unwrap().instance_id().to_string();
        let s = std::sync::Arc::new(Sessions::open(Some(&file)).unwrap());
        assert_eq!(s.instance_id(), made, "kept across a start");
        let held = s.db();
        let (tx, rx) = std::sync::mpsc::channel();
        let asking = s.clone();
        std::thread::spawn(move || tx.send(asking.instance_id().to_string()).unwrap());
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(2)).expect("answered with the writer held"), made);
        drop(held);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sessions_last_across_a_restart() {
        let dir = std::env::temp_dir().join(format!("cratarr-sessions-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sessions.sqlite");
        let (token, made) = Sessions::open(Some(&path)).unwrap().create("me", "d", NOW).unwrap();
        assert_eq!(Sessions::open(Some(&path)).unwrap().check(&token, NOW + 1), Some(made));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
