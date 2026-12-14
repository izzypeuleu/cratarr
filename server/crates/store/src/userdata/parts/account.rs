use cratarr_domain::ids::AccountId;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use super::super::{UserData, Stale, now, now_ms};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppQueue {
    /// The app that saved it (Subsonic's `c`); every install of an app shares its name.
    pub client: String,
    pub songs: Vec<String>,
    /// The place of the song that plays (0-based): a song can be in the queue twice.
    pub current: Option<usize>,
    pub position_ms: u64,
    /// Epoch seconds.
    pub changed: i64,
}

/// A position kept in a song (OpenSubsonic `createBookmark`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    pub item: String,
    pub position_ms: u64,
    pub comment: String,
    /// Epoch seconds.
    pub created: i64,
    pub changed: i64,
    pub changed_by: Option<String>,
}

impl UserData {

    /// Every account's preferences of these keys as kept: (account, key, value). Blocking.
    pub fn preference_rows(&self, keys: &[&str]) -> Result<Vec<(String, String, serde_json::Value)>> {
        let rows = cratarr_library::preferences::every(&*self.reader()?)?;
        Ok(rows.into_iter().filter(|(_, k, _)| keys.contains(&k.as_str())).filter_map(|(a, k, v)| Some((a, k, serde_json::from_str(&v).ok()?))).collect())
    }

    /// Every account's last-change stamp of an artist (`artist:<source>/<id or name>`): (account, kind, item, at). Blocking.
    pub fn artist_stamps(&self) -> Result<Vec<(String, String, String, i64)>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT account, kind, item, at FROM change_at WHERE item GLOB 'artist:*' ORDER BY account, kind, item")?;
        Ok(st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?)
    }

    /// Where the user data names tracks (0101: what a fresh start of lost track ids leaves pointing at nothing): per
    /// table, the rows that name one, and the highest track id named anywhere. Blocking.
    pub fn track_references(&self) -> Result<(Vec<(&'static str, u64)>, i64)> {
        let db = self.reader()?;
        let one_each: [(&'static str, &str); 7] = [
            ("annotation", "item"),
            ("bookmark", "item"),
            ("imported", "item"),
            ("plays", "song"),
            ("scrobble_queue", "song"),
            ("track_words", "track"),
            ("playlist_item", "track"),
        ];
        let (mut rows, mut top) = (Vec::new(), 0i64);
        for (table, column) in one_each {
            let (n, highest): (i64, Option<i64>) = db.query_row(
                &format!("SELECT COUNT(*), MAX(CAST(SUBSTR({column}, 4) AS INTEGER)) FROM {table} WHERE {column} LIKE 'tr-%'"),
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            if n > 0 {
                rows.push((table, n as u64));
            }
            top = top.max(highest.unwrap_or(0));
        }
        // The apps' queues: a list each.
        let mut st = db.prepare("SELECT songs FROM app_queue")?;
        let mut queues = 0u64;
        for songs in st.query_map([], |r| r.get::<_, String>(0))? {
            let ids: Vec<i64> = songs?.split(',').filter_map(cratarr_rules::ids::track_of).collect();
            if let Some(highest) = ids.iter().max() {
                queues += 1;
                top = top.max(*highest);
            }
        }
        if queues > 0 {
            rows.push(("app_queue", queues));
        }
        Ok((rows, top))
    }

    /// The import choices kept for sources whose id starts with `prefix` (the Subsonic servers imported from, decision
    /// 0067): (source, choice).
    pub fn import_choices(&self, prefix: &str) -> Result<Vec<(String, String)>> {
        // SE2: listening's import_choices read here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT source, choice FROM import_choices WHERE substr(source, 1, length(?1)) = ?1 ORDER BY source")?;
        let rows = st.query_map([prefix], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn import_choice(&self, source: &str) -> Result<Option<String>> {
        // SE2: listening's import_choices read here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        Ok(self.reader()?.query_row("SELECT choice FROM import_choices WHERE source = ?1", [source], |r| r.get(0)).optional()?)
    }

    pub fn set_import_choice(&self, source: &str, choice: &str) -> Result<()> {
        // SE2: listening's import_choices written here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        self.store.write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO import_choices (source, choice) VALUES (?1, ?2)", params![source, choice])?))?;
        Ok(())
    }

    /// The queues the apps of an account saved (Subsonic `savePlayQueue`, decision 0033 step 5), one per app.
    pub fn app_queues(&self, user: &AccountId) -> Result<Vec<AppQueue>> {
        // SE2: the playing's app_queue read here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT client, songs, current, position_ms, changed FROM app_queue WHERE user = ?1")?;
        let rows = st.query_map([user.as_str()], |r| {
            let songs: String = r.get(1)?;
            Ok(AppQueue {
                client: r.get(0)?,
                songs: songs.split(',').filter(|s| !s.is_empty()).map(str::to_string).collect(),
                current: r.get::<_, Option<i64>>(2)?.and_then(|i| usize::try_from(i).ok()),
                position_ms: r.get::<_, i64>(3)?.max(0) as u64,
                changed: r.get(4)?,
            })
        })?;
        rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
    }

    /// Keeps an app's queue in place of the one it saved before; an empty one is taken away (OpenSubsonic: a save
    /// without songs clears).
    pub fn save_app_queue(&self, user: &AccountId, q: &AppQueue) -> Result<()> {
        // SE2: the playing's app_queue written here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        // SE1: the queue kept or taken away, in one transaction.
        self.store.write_blocking(|tx| {
            if q.songs.is_empty() {
                tx.execute("DELETE FROM app_queue WHERE user = ?1 AND client = ?2", params![user.as_str(), q.client])?;
            } else {
                tx.execute(
                    "INSERT OR REPLACE INTO app_queue (user, client, songs, current, position_ms, changed) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![user.as_str(), q.client, q.songs.join(","), q.current.map(|i| i as i64), q.position_ms as i64, q.changed],
                )?;
            }
            Ok(())
        })
    }

    /// Keeps a position in a song (`pid`: its persistent id), replacing the one kept before.
    pub fn set_bookmark(&self, user: &AccountId, item: &str, pid: Option<&str>, position_ms: u64, comment: &str, by: Option<&AccountId>) -> Result<()> {
        // SE2: the playing's bookmark written here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        self.store.write_blocking(|tx| Ok(tx.execute(
            "INSERT INTO bookmark (user, item, pid, position_ms, comment, created, changed, changed_by) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7)
             ON CONFLICT (user, item) DO UPDATE SET pid = coalesce(excluded.pid, bookmark.pid), position_ms = excluded.position_ms,
               comment = excluded.comment, changed = excluded.changed, changed_by = excluded.changed_by",
            params![user.as_str(), item, pid, position_ms as i64, comment, now(), by.map(AccountId::as_str)],
        )?))?;
        Ok(())
    }

    /// A user's bookmarks, the last changed first.
    pub fn bookmarks(&self, user: &AccountId) -> Result<Vec<Bookmark>> {
        // SE2: the playing's bookmark read here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        let db = self.reader()?;
        let mut st = db.prepare_cached(
            "SELECT item, position_ms, comment, created, changed, changed_by FROM bookmark WHERE user = ?1 ORDER BY changed DESC, item",
        )?;
        let rows = st.query_map([user.as_str()], |r| {
            Ok(Bookmark {
                item: r.get(0)?,
                position_ms: r.get::<_, i64>(1)?.max(0) as u64,
                comment: r.get(2)?,
                created: r.get(3)?,
                changed: r.get(4)?,
                changed_by: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_bookmark(&self, user: &AccountId, item: &str) -> Result<()> {
        // SE2: the playing's bookmark written here, made as the playing.
        let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
        self.store.write_blocking(|tx| Ok(tx.execute("DELETE FROM bookmark WHERE user = ?1 AND item = ?2", params![user.as_str(), item])?))?;
        Ok(())
    }

    /// A user's own settings (decision 0051: Radio's and Autoplay's defaults and the like, as the apps keep them) and
    /// their version; version 0 and none while nothing is kept.
    pub fn settings_of(&self, user: &AccountId) -> Result<(i64, serde_json::Value)> {
        let kept = cratarr_library::preferences::settings_of(&*self.reader()?, user.as_str())?;
        Ok(match kept {
            Some((version, s)) => (version, serde_json::from_str(&s).unwrap_or_else(|_| serde_json::json!({}))),
            None => (0, serde_json::json!({})),
        })
    }

    /// A user's settings, kept over the version `base`; the new version, or `Stale` where `base` is not the one kept.
    pub fn put_settings(&self, user: &AccountId, base: i64, settings: &serde_json::Value) -> Result<std::result::Result<i64, Stale>> {
        // SE1: compared with what is kept and written, in one transaction.
        self.store.write_blocking(|tx| {
            let kept = cratarr_library::preferences::settings_of(tx, user.as_str())?.map(|(version, _)| version);
            if kept.unwrap_or(0) != base {
                return Ok(Err(Stale));
            }
            let version = now_ms().max(base + 1);
            cratarr_library::preferences::put_settings(tx, user.as_str(), version, &settings.to_string(), now())?;
            Ok(Ok(version))
        })
    }
}
