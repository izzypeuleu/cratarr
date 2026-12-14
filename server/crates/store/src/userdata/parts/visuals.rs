use cratarr_domain::ids::AccountId;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use super::super::{UserData, Stale, now, now_ms};

/// A look of the visuals kept to come back to (decision 0046, amended): whatever shaped the picture when it was saved,
/// as the page sent it (its JSON, opaque here), and a small picture of it (a data URL), where the page took one.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "VisualsSnapshot"))]
#[cfg_attr(test, ts(export))]
pub struct Snapshot {
    pub id: String,
    pub name: String,
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "Record<string, unknown>"))]
    pub settings: serde_json::Value,
    /// Epoch seconds.
    pub created: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub picture: Option<String>,
    /// Another account's (the owner's library, the owner: "available to all users"): recalled, never changed here.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<bool>", optional))]
    pub shared: bool,
}

/// One of the owner's thumbs on the visuals as they were (decision 0048): up or down, and what the page sent with it
/// (what the visuals did over the 20 seconds before it, the settings, the track, what it changed: opaque here).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Thumb {
    /// Epoch milliseconds, the server's.
    pub at: i64,
    pub thumb: String,
    #[serde(flatten)]
    pub body: serde_json::Map<String, serde_json::Value>,
}

/// What the visuals' governor learned from the thumbs (decision 0048): its limits as the page keeps them (opaque here),
/// as of `at` (the page's epoch milliseconds), and the version they were kept at (the clock's milliseconds or after, so
/// it never goes back across a restart).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Learned {
    pub version: i64,
    pub limits: serde_json::Value,
    pub at: i64,
}

/// One of the owner's pairwise ratings of two behaviours of the visuals (the governor's calibration, decision 0046,
/// amended): what was shown as A and as B (their recipes, opaque here), which was preferred ("a", "b", "same" or
/// "neither"), the track it played on, and anything else the rating page noted.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Rating {
    /// Epoch milliseconds.
    pub at: i64,
    pub a: serde_json::Value,
    pub b: serde_json::Value,
    pub choice: String,
    pub track: Option<String>,
    pub context: serde_json::Value,
}

/// A `visual_snapshot` row's (id, name, settings, created, picture); settings that no longer read as JSON read as null.
fn snapshot_of(r: &rusqlite::Row) -> rusqlite::Result<Snapshot> {
    let settings: String = r.get(2)?;
    Ok(Snapshot {
        id: r.get(0)?,
        name: r.get(1)?,
        settings: serde_json::from_str(&settings).unwrap_or(serde_json::Value::Null),
        created: r.get(3)?,
        picture: r.get(4)?,
        // Only where the query asks for it (`snapshots`): whether the row is another account's.
        shared: r.get::<_, bool>(5).unwrap_or(false),
    })
}

const SNAPSHOT_COLUMNS: &str = "id, name, settings, created, picture";

impl UserData {

    /// A user's snapshots of the visuals and, another's, those of `library` (the owner's: every account's presets),
    /// marked shared; the user's own first, each the newest first.
    pub fn snapshots(&self, user: &AccountId, library: Option<&str>) -> Result<Vec<Snapshot>> {
        // SE2: the playing's visual_snapshot read here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        let db = self.reader()?;
        let library = library.filter(|l| *l != user.as_str()).unwrap_or(user.as_str());
        let mut st = db.prepare_cached(&format!(
            "SELECT {SNAPSHOT_COLUMNS}, user <> ?1 FROM visual_snapshot WHERE user = ?1 OR user = ?2 ORDER BY user <> ?1, created DESC, rowid DESC"
        ))?;
        let rows = st.query_map(params![user.as_str(), library], snapshot_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A snapshot kept, under a new id.
    pub fn add_snapshot(&self, user: &AccountId, name: &str, settings: &serde_json::Value, picture: Option<&str>) -> Result<Snapshot> {
        // SE2: the playing's visual_snapshot written here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).map_err(|e| anyhow::anyhow!("random: {e}"))?;
        let id: String = b.iter().map(|x| format!("{x:02x}")).collect();
        let created = now();
        self.store.write_blocking(|tx| Ok(tx.execute(
            "INSERT INTO visual_snapshot (user, id, name, settings, created, picture) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![user.as_str(), id, name, settings.to_string(), created, picture],
        )?))?;
        Ok(Snapshot { id, name: name.to_string(), settings: settings.clone(), created, picture: picture.map(str::to_string), shared: false })
    }

    /// A snapshot renamed, given another picture, or saved over with other settings (whichever are given; its time kept);
    /// `None` where the user has none by that id.
    pub fn change_snapshot(&self, user: &AccountId, id: &str, name: Option<&str>, picture: Option<&str>, settings: Option<&serde_json::Value>) -> Result<Option<Snapshot>> {
        // SE2: the playing's visual_snapshot written here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        // SE1: changed and read back, in one transaction.
        self.store.write_blocking(|tx| {
            let changed = tx.execute(
                "UPDATE visual_snapshot SET name = coalesce(?3, name), picture = coalesce(?4, picture), settings = coalesce(?5, settings)
                   WHERE user = ?1 AND id = ?2",
                params![user.as_str(), id, name, picture, settings.map(|s| s.to_string())],
            )?;
            if changed == 0 {
                return Ok(None);
            }
            Ok(tx
                .query_row(&format!("SELECT {SNAPSHOT_COLUMNS} FROM visual_snapshot WHERE user = ?1 AND id = ?2"), params![user.as_str(), id], snapshot_of)
                .optional()?)
        })
    }

    /// A rating kept.
    pub fn add_rating(&self, user: &AccountId, r: &Rating) -> Result<()> {
        // SE2: the playing's visual_rating written here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        self.store.write_blocking(|tx| Ok(tx.execute(
            "INSERT INTO visual_rating (user, at, a, b, choice, track, context) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![user.as_str(), r.at, r.a.to_string(), r.b.to_string(), r.choice, r.track, r.context.to_string()],
        )?))?;
        Ok(())
    }

    /// A user's ratings, the oldest first (as they were given).
    pub fn ratings(&self, user: &AccountId) -> Result<Vec<Rating>> {
        // SE2: the playing's visual_rating read here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT at, a, b, choice, track, context FROM visual_rating WHERE user = ?1 ORDER BY at, rowid")?;
        let json = |s: String| serde_json::from_str(&s).unwrap_or(serde_json::Value::Null);
        let rows = st.query_map([user.as_str()], |r| {
            Ok(Rating { at: r.get(0)?, a: json(r.get(1)?), b: json(r.get(2)?), choice: r.get(3)?, track: r.get(4)?, context: json(r.get(5)?) })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A thumb kept, at the server's time now.
    pub fn add_thumb(&self, user: &AccountId, thumb: &str, body: &serde_json::Map<String, serde_json::Value>) -> Result<Thumb> {
        // SE2: the playing's visual_thumb written here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        let at = now_ms();
        self.store.write_blocking(|tx| Ok(tx.execute(
            "INSERT INTO visual_thumb (user, at, thumb, body) VALUES (?1, ?2, ?3, ?4)",
            params![user.as_str(), at, thumb, serde_json::Value::Object(body.clone()).to_string()],
        )?))?;
        Ok(Thumb { at, thumb: thumb.to_string(), body: body.clone() })
    }

    /// A user's thumbs, the oldest first.
    pub fn thumbs(&self, user: &AccountId) -> Result<Vec<Thumb>> {
        // SE2: the playing's visual_thumb read here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT at, thumb, body FROM visual_thumb WHERE user = ?1 ORDER BY at, rowid")?;
        let rows = st.query_map([user.as_str()], |r| {
            let body: String = r.get(2)?;
            let body = match serde_json::from_str(&body) {
                Ok(serde_json::Value::Object(m)) => m,
                _ => serde_json::Map::new(),
            };
            Ok(Thumb { at: r.get(0)?, thumb: r.get(1)?, body })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What a user's governor learned, if anything.
    pub fn learned(&self, user: &AccountId) -> Result<Option<Learned>> {
        // SE2: the playing's visual_limits read here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        let db = self.reader()?;
        Ok(db
            .query_row("SELECT version, limits, at FROM visual_limits WHERE user = ?1", [user.as_str()], |r| {
                let limits: String = r.get(1)?;
                Ok(Learned { version: r.get(0)?, limits: serde_json::from_str(&limits).unwrap_or(serde_json::Value::Null), at: r.get(2)? })
            })
            .optional()?)
    }

    /// What was learned, kept over the version `base` (0: where nothing is kept yet); the new version, or `Stale` where
    /// `base` is not the one kept. Read and written under the one connection's lock, so of two at once one wins.
    pub fn put_learned(&self, user: &AccountId, base: i64, limits: &serde_json::Value, at: i64) -> Result<std::result::Result<i64, Stale>> {
        // SE2: the playing's visual_limits written here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        // SE1: compared with what is kept and written, in one transaction.
        self.store.write_blocking(|tx| {
            let kept: Option<i64> = tx.query_row("SELECT version FROM visual_limits WHERE user = ?1", [user.as_str()], |r| r.get(0)).optional()?;
            if kept.unwrap_or(0) != base {
                return Ok(Err(Stale));
            }
            let version = now_ms().max(base + 1);
            tx.execute(
                "INSERT INTO visual_limits (user, version, limits, at) VALUES (?1, ?2, ?3, ?4)
                   ON CONFLICT (user) DO UPDATE SET version = excluded.version, limits = excluded.limits, at = excluded.at",
                params![user.as_str(), version, limits.to_string(), at],
            )?;
            Ok(Ok(version))
        })
    }

    /// What was learned, forgotten: the next keeps over version 0.
    pub fn forget_learned(&self, user: &AccountId) -> Result<()> {
        // SE2: the playing's visual_limits written here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        self.store.write_blocking(|tx| Ok(tx.execute("DELETE FROM visual_limits WHERE user = ?1", [user.as_str()])?))?;
        Ok(())
    }

    /// Whether there was such a snapshot to delete.
    pub fn delete_snapshot(&self, user: &AccountId, id: &str) -> Result<bool> {
        // SE2: the playing's visual_snapshot written here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        Ok(self.store.write_blocking(|tx| Ok(tx.execute("DELETE FROM visual_snapshot WHERE user = ?1 AND id = ?2", params![user.as_str(), id])?))? > 0)
    }
}
