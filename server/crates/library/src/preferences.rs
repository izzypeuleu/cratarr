//! The accounts' preferences (decision 0101 point 14: per key the latest change wins, the whole value) and their own settings
//! (decision 0051: kept over a version). The served's tables (SE2): every statement on them is here, the user data's methods call
//! into it with the values as text.

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

/// `account`'s preferences: (key, value, changed).
pub fn all(conn: &Connection, account: &str) -> Result<Vec<(String, String, i64)>> {
    let mut st = conn.prepare_cached("SELECT key, value, changed FROM preference WHERE account = ?1")?;
    Ok(st.query_map([account], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?)
}

/// Every account's preferences: (account, key, value), in order.
pub fn every(conn: &Connection) -> Result<Vec<(String, String, String)>> {
    let mut st = conn.prepare("SELECT account, key, value FROM preference ORDER BY account, key")?;
    Ok(st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?)
}

/// Every account's value of `key`: (account, value).
pub fn of_key(conn: &Connection, key: &str) -> Result<Vec<(String, String)>> {
    let mut st = conn.prepare("SELECT account, value FROM preference WHERE key = ?1")?;
    Ok(st.query_map([key], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
}

/// `account`'s `key` as kept: its value and when it changed.
pub fn kept_of(conn: &Connection, account: &str, key: &str) -> Result<Option<(String, i64)>> {
    let mut st = conn.prepare_cached("SELECT value, changed FROM preference WHERE account = ?1 AND key = ?2")?;
    Ok(st.query_row(params![account, key], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
}

/// `value` kept as `account`'s `key` where `changed` is later than the kept change (a tie keeps what is kept): whether it was,
/// and what is kept afterwards.
pub fn keep_if_newer(conn: &Connection, account: &str, key: &str, value: &str, changed: i64) -> Result<(bool, String, i64)> {
    // SE2: the preferences and settings are the served's.
    let _served = cratarr_core::db::owned::acting::<crate::Mark>();
    let kept = conn.execute(
        "INSERT INTO preference (account, key, value, changed) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT (account, key) DO UPDATE SET value = excluded.value, changed = excluded.changed \
         WHERE excluded.changed > preference.changed",
        params![account, key, value, changed],
    )? > 0;
    let (value, changed) = kept_of(conn, account, key)?.unwrap_or_default();
    Ok((kept, value, changed))
}

/// `value` kept as `account`'s `key`, changed at `changed`, whatever was kept.
pub fn put(conn: &Connection, account: &str, key: &str, value: &str, changed: i64) -> Result<()> {
    // SE2: the preferences and settings are the served's.
    let _served = cratarr_core::db::owned::acting::<crate::Mark>();
    conn.execute(
        "INSERT INTO preference (account, key, value, changed) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT (account, key) DO UPDATE SET value = excluded.value, changed = excluded.changed",
        params![account, key, value, changed],
    )?;
    Ok(())
}

/// `account`'s kept `key` made `value`, changed at `changed`; none kept, nothing.
pub fn set(conn: &Connection, account: &str, key: &str, value: &str, changed: i64) -> Result<()> {
    // SE2: the preferences and settings are the served's.
    let _served = cratarr_core::db::owned::acting::<crate::Mark>();
    conn.execute("UPDATE preference SET value = ?3, changed = ?4 WHERE account = ?1 AND key = ?2", params![account, key, value, changed])?;
    Ok(())
}

/// `user`'s own settings as kept: their version and their text.
pub fn settings_of(conn: &Connection, user: &str) -> Result<Option<(i64, String)>> {
    Ok(conn.query_row("SELECT version, settings FROM user_settings WHERE user = ?1", [user], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
}

/// Every user's settings: (user, version, text).
pub fn every_settings(conn: &Connection) -> Result<Vec<(String, i64, String)>> {
    let mut st = conn.prepare("SELECT user, version, settings FROM user_settings")?;
    Ok(st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?)
}

/// `user`'s settings kept as `settings` at `version`, written at `at` (epoch s).
pub fn put_settings(conn: &Connection, user: &str, version: i64, settings: &str, at: i64) -> Result<()> {
    // SE2: the preferences and settings are the served's.
    let _served = cratarr_core::db::owned::acting::<crate::Mark>();
    conn.execute(
        "INSERT INTO user_settings (user, version, settings, at) VALUES (?1, ?2, ?3, ?4)
           ON CONFLICT (user) DO UPDATE SET version = excluded.version, settings = excluded.settings, at = excluded.at",
        params![user, version, settings, at],
    )?;
    Ok(())
}

/// `user`'s kept settings made `settings` at `version`; none kept, nothing.
pub fn set_settings(conn: &Connection, user: &str, version: i64, settings: &str) -> Result<()> {
    // SE2: the preferences and settings are the served's.
    let _served = cratarr_core::db::owned::acting::<crate::Mark>();
    conn.execute("UPDATE user_settings SET version = ?2, settings = ?3 WHERE user = ?1", params![user, version, settings])?;
    Ok(())
}
