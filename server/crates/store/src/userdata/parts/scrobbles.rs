use cratarr_domain::ids::AccountId;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use super::super::{UserData, now};

/// A play waiting to be sent to a listening service (app::scrobble).
#[derive(Debug, Clone, PartialEq)]
pub struct Queued {
    pub id: i64,
    pub user: AccountId,
    pub target: String,
    pub song: String,
    pub at: i64,
    pub tries: i64,
    /// A play the library does not know, handed over by a device (`scrobbles::Named` as JSON); `song` is then empty.
    pub named: Option<String>,
}

/// A listening service plays are sent to: one set, named as the page names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub enum ScrobbleService {
    #[serde(rename = "listenbrainz")]
    ListenBrainz,
    #[serde(rename = "lastfm")]
    LastFm,
}

impl ScrobbleService {
    /// Every one.
    pub const ALL: &[Self] = &[ScrobbleService::ListenBrainz, ScrobbleService::LastFm];

    /// Its name as `scrobble_target.target` keeps it.
    pub fn as_str(self) -> &'static str {
        match self {
            ScrobbleService::ListenBrainz => "listenbrainz",
            ScrobbleService::LastFm => "lastfm",
        }
    }

    /// The service of a kept name; none for one Cratarr does not know.
    pub fn of(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|s| s.as_str() == name)
    }
}

/// A listening service an account sends its plays to, as Connections shows it (never its secret).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct ScrobbleTarget {
    pub target: ScrobbleService,
    /// The account on the service.
    pub name: String,
    /// Why it stopped sending, until connected again.
    pub broken: Option<String>,
    /// Switched on (sending), or off with its sign-in kept.
    pub on: bool,
    /// Plays waiting to be sent, and why the last try failed.
    pub queued: u64,
    pub waiting: Option<String>,
}

impl UserData {

    /// A listening service connected (or connected again) for `user`: its account there and what it signs in with.
    pub fn set_scrobble_target(&self, user: &AccountId, target: &str, name: &str, secret: &str) -> Result<()> {
        // SE2: listening's scrobble_queue, scrobble_target written here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        // SE1: the target and its queue told, in one transaction.
        self.store.write_blocking(|tx| {
            tx.execute(
                "INSERT INTO scrobble_target (user, target, name, secret, broken, at) VALUES (?1, ?2, ?3, ?4, NULL, ?5)
                 ON CONFLICT (user, target) DO UPDATE SET name = excluded.name, secret = excluded.secret, broken = NULL, at = excluded.at",
                params![user.as_str(), target, name, secret, now()],
            )?;
            // What waited while it was stopped goes now.
            tx.execute("UPDATE scrobble_queue SET next = 0, tries = 0 WHERE user = ?1 AND target = ?2", params![user.as_str(), target])?;
            Ok(())
        })
    }

    /// A listening service switched on or off (its sign-in kept): off, nothing more is queued for it, and what waits
    /// stays until it is on again.
    pub fn set_scrobble_on(&self, user: &AccountId, target: &str, on: bool) -> Result<bool> {
        // SE2: listening's scrobble_queue, scrobble_target written here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        // SE1: the target and its queue told, in one transaction.
        self.store.write_blocking(|tx| {
            let n = tx.execute("UPDATE scrobble_target SET off = ?3 WHERE user = ?1 AND target = ?2", params![user.as_str(), target, i64::from(!on)])?;
            if on {
                tx.execute("UPDATE scrobble_queue SET next = 0, tries = 0 WHERE user = ?1 AND target = ?2", params![user.as_str(), target])?;
            }
            Ok(n > 0)
        })
    }

    /// A listening service disconnected: it and its waiting plays go.
    pub fn forget_scrobble_target(&self, user: &AccountId, target: &str) -> Result<()> {
        // SE2: listening's scrobble_queue, scrobble_target written here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        // SE1: it and its waiting plays, in one transaction.
        self.store.write_blocking(|tx| {
            tx.execute("DELETE FROM scrobble_target WHERE user = ?1 AND target = ?2", params![user.as_str(), target])?;
            tx.execute("DELETE FROM scrobble_queue WHERE user = ?1 AND target = ?2", params![user.as_str(), target])?;
            Ok(())
        })
    }

    /// A user's listening services, each with how many plays wait.
    pub fn scrobble_targets(&self, user: &AccountId) -> Result<Vec<ScrobbleTarget>> {
        // SE2: listening's scrobble_queue, scrobble_target read here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let db = self.reader()?;
        let mut st = db.prepare_cached(
            "SELECT t.target, t.name, t.broken, t.off,
                    (SELECT count(*) FROM scrobble_queue q WHERE q.user = t.user AND q.target = t.target),
                    (SELECT why FROM scrobble_queue q WHERE q.user = t.user AND q.target = t.target AND q.why IS NOT NULL ORDER BY q.at LIMIT 1)
             FROM scrobble_target t WHERE t.user = ?1 ORDER BY t.target",
        )?;
        let rows = st.query_map([user.as_str()], |r| {
            let kept: String = r.get(0)?;
            Ok((kept, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? == 0, r.get::<_, i64>(4)?.max(0) as u64, r.get(5)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (kept, name, broken, on, queued, waiting) = row?;
            // A service Cratarr does not know is no row Connections can show: said in the log, and left out.
            let Some(target) = ScrobbleService::of(&kept) else {
                tracing::warn!(target: "scrobble", "a listening service Cratarr does not know: {kept}");
                continue;
            };
            out.push(ScrobbleTarget { target, name, broken, on, queued, waiting });
        }
        Ok(out)
    }

    /// What a user's service signs in with (JSON), while it is on and not stopped.
    pub fn scrobble_secret(&self, user: &AccountId, target: &str) -> Result<Option<String>> {
        // SE2: listening's scrobble_target read here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        Ok(self
            .reader()?
            .query_row("SELECT secret FROM scrobble_target WHERE user = ?1 AND target = ?2 AND broken IS NULL AND off = 0", params![user.as_str(), target], |r| r.get(0))
            .optional()?)
    }

    /// What a user's service signs in with (JSON), stopped or not: to sign in again with what was given before.
    pub fn scrobble_secret_any(&self, user: &AccountId, target: &str) -> Result<Option<String>> {
        // SE2: listening's scrobble_target read here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        Ok(self.reader()?.query_row("SELECT secret FROM scrobble_target WHERE user = ?1 AND target = ?2", params![user.as_str(), target], |r| r.get(0)).optional()?)
    }

    /// Plays due to be sent now, oldest first, of services not stopped.
    pub fn due_scrobbles(&self, now: i64, limit: usize) -> Result<Vec<Queued>> {
        // SE2: listening's scrobble_queue, scrobble_target read here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let db = self.reader()?;
        let mut st = db.prepare_cached(
            "SELECT q.id, q.user, q.target, q.song, q.at, q.tries, q.named FROM scrobble_queue q
             JOIN scrobble_target t ON t.user = q.user AND t.target = q.target AND t.broken IS NULL AND t.off = 0
             WHERE q.next <= ?1 ORDER BY q.at LIMIT ?2",
        )?;
        let rows = st.query_map(params![now, limit as i64], |r| {
            Ok(Queued { id: r.get(0)?, user: AccountId::from_raw(r.get::<_, String>(1)?), target: r.get(2)?, song: r.get(3)?, at: r.get(4)?, tries: r.get(5)?, named: r.get(6)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Plays sent (or gone): out of the queue.
    pub fn scrobbled(&self, ids: &[i64]) -> Result<()> {
        // SE2: listening's scrobble_queue written here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        self.store.write_blocking(|tx| {
            {
                let mut st = tx.prepare_cached("DELETE FROM scrobble_queue WHERE id = ?1")?;
                for id in ids {
                    st.execute([id])?;
                }
            }
            Ok(())
        })
    }

    /// Plays not sent this time: tried again at `next`, `why` kept.
    pub fn scrobbles_wait(&self, ids: &[i64], next: i64, why: &str) -> Result<()> {
        // SE2: listening's scrobble_queue written here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        self.store.write_blocking(|tx| {
            {
                let mut st = tx.prepare_cached("UPDATE scrobble_queue SET tries = tries + 1, next = ?2, why = ?3 WHERE id = ?1")?;
                for id in ids {
                    st.execute(params![id, next, why])?;
                }
            }
            Ok(())
        })
    }

    /// A service's login refused: it stops (its plays wait) until connected again.
    pub fn scrobble_broken(&self, user: &AccountId, target: &str, why: &str) -> Result<()> {
        // SE2: listening's scrobble_target written here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        self.store.write_blocking(|tx| Ok(tx.execute("UPDATE scrobble_target SET broken = ?3 WHERE user = ?1 AND target = ?2", params![user.as_str(), target, why])?))?;
        Ok(())
    }

    /// The plays waiting to be sent for an account, taken away (its play history switched off).
    pub fn forget_scrobbles(&self, user: &AccountId) -> Result<usize> {
        // SE2: listening's scrobble_queue written here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        Ok(self.store.write_blocking(|tx| Ok(tx.execute("DELETE FROM scrobble_queue WHERE user = ?1", [user.as_str()])?))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The listening services are one set, named as the page names them.
    #[test]
    fn the_listening_services_are_one_set_named_as_the_page_names_them() {
        assert_eq!(serde_json::to_value(ScrobbleService::ALL).unwrap(), serde_json::json!(["listenbrainz", "lastfm"]));
    }
}
