use cratarr_domain::ids::AccountId;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use super::super::{UserData, now};
use cratarr_library::change_log::{ChangeKind, Op, log};

/// One account's row of an item (`annotation`), whole: what a join of two artists merges and its Undo puts back (MATCH.8).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AnnotationRow {
    pub user: AccountId,
    pub pid: Option<String>,
    pub play_count: i64,
    pub play_date: Option<i64>,
    pub rating: i64,
    pub starred: i64,
    pub starred_at: Option<i64>,
    pub own_count: i64,
    pub own_date: Option<i64>,
}

/// What a join of two artists changed in the user data (MATCH.8), for its Undo: each account's row of `from`, its row of `into`
/// before (none: none), and the row the join wrote; each Out entry of `from` (account, name, time, whether `into` had one).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UserJoined {
    pub from: String,
    pub into: String,
    pub annotations: Vec<(AnnotationRow, Option<AnnotationRow>, AnnotationRow)>,
    pub outs: Vec<(String, String, i64, bool)>,
}

/// An artist excluded everywhere (decision 0083): their key (the artist's id, `ar-<n>`, or a name's key: NAMES.17), their name as it
/// was said (shown by the artist's one name where it is one: `out::named_list`), since when (epoch s), and an entry kept as its own
/// list's records (OQ-DC3-6 (b)).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct ExcludedArtist {
    pub key: String,
    pub name: String,
    pub at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub records: Option<Vec<String>>,
}

impl UserData {

    /// A hand join of two artists in the user data (MATCH.8): every account's row of `from` (its heart, its plays and rating by
    /// artist, an OpenSubsonic star) is `into`'s, each account's two the union, its heart's time the later (0087); its Out entry
    /// `into`'s. In one transaction. What it changed, for its Undo. Blocking.
    pub fn join_artists(&self, from: &str, into: &str) -> Result<UserJoined> {
        // SE2: the crates' tables written here, made as the crates.
        let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
        self.store.write_blocking(|tx| {
            // SE2: the annotation rows made as their owner's (the listening's); the Out rows after them as their own.
            let annotations = cratarr_core::db::owned::acting_for("annotation");
            let rows = |item: &str| -> Result<Vec<AnnotationRow>> {
                let mut st = tx.prepare_cached("SELECT user, pid, play_count, play_date, rating, starred, starred_at, own_count, own_date FROM annotation WHERE item = ?1 AND kind = 'artist' ORDER BY user")?;
                let rows = st.query_map([item], |r| {
                    Ok(AnnotationRow { user: AccountId::from_raw(r.get::<_, String>(0)?), pid: r.get(1)?, play_count: r.get(2)?, play_date: r.get(3)?, rating: r.get(4)?, starred: r.get(5)?, starred_at: r.get(6)?, own_count: r.get(7)?, own_date: r.get(8)? })
                })?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            };
            let (from_rows, into_rows) = (rows(from)?, rows(into)?);
            let mut joined = UserJoined { from: from.to_string(), into: into.to_string(), ..UserJoined::default() };
            for f in &from_rows {
                let was = into_rows.iter().find(|r| r.user == f.user).cloned();
                let merged = match &was {
                    Some(i) => AnnotationRow {
                        user: f.user.clone(),
                        pid: i.pid.clone().or(f.pid.clone()),
                        play_count: i.play_count + f.play_count,
                        play_date: i.play_date.max(f.play_date),
                        rating: i.rating.max(f.rating),
                        starred: i.starred.max(f.starred),
                        starred_at: if i.starred.max(f.starred) != 0 { i.starred_at.max(f.starred_at) } else { None },
                        own_count: i.own_count + f.own_count,
                        own_date: i.own_date.max(f.own_date),
                    },
                    None => AnnotationRow { user: f.user.clone(), ..f.clone() },
                };
                tx.execute("DELETE FROM annotation WHERE user = ?1 AND item = ?2 AND kind = 'artist'", params![f.user.as_str(), into])?;
                tx.execute(
                    "INSERT INTO annotation (user, item, kind, pid, play_count, play_date, rating, starred, starred_at, own_count, own_date) VALUES (?1, ?2, 'artist', ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![merged.user.as_str(), into, merged.pid, merged.play_count, merged.play_date, merged.rating, merged.starred, merged.starred_at, merged.own_count, merged.own_date],
                )?;
                joined.annotations.push((f.clone(), was, merged));
            }
            tx.execute("DELETE FROM annotation WHERE item = ?1 AND kind = 'artist'", [from])?;
            drop(annotations);
            let outs: Vec<(String, String, i64, bool)> = tx
                .prepare("SELECT o.user, o.name, o.at, EXISTS (SELECT 1 FROM excluded_artist i WHERE i.user = o.user AND i.key = ?2) FROM excluded_artist o WHERE o.key = ?1 ORDER BY o.user")?
                .query_map(params![from, into], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect::<rusqlite::Result<_>>()?;
            for (user, name, at, had) in outs {
                tx.execute("DELETE FROM excluded_artist WHERE user = ?1 AND key = ?2", params![user, from])?;
                if !had {
                    tx.execute("INSERT INTO excluded_artist (user, key, name, at) VALUES (?1, ?2, ?3, ?4)", params![user, into, name, at])?;
                }
                log(tx, &AccountId::from_raw(user.clone()) /* I2: store next */, ChangeKind::Excluded, "artists", Op::Changed, false)?;
                joined.outs.push((user, name, at, had));
            }
            Ok(joined)
        })
    }

    /// A join's Undo in the user data (MATCH.8 (c), (g)): `from`'s rows back as they were; `into`'s as before the join, but for what a
    /// later write changed there since, which stays (carol's heart on `into` after the join), field by field. Blocking.
    pub fn unjoin_artists(&self, joined: &UserJoined) -> Result<()> {
        // SE2: the crates' tables written here, made as the crates.
        let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
        self.store.write_blocking(|tx| {
            // SE2: the annotation rows made as their owner's (the listening's); the Out rows after them as their own.
            let annotations = cratarr_core::db::owned::acting_for("annotation");
            let put = |item: &str, r: &AnnotationRow| -> Result<()> {
                tx.execute(
                    "INSERT OR REPLACE INTO annotation (user, item, kind, pid, play_count, play_date, rating, starred, starred_at, own_count, own_date) VALUES (?1, ?2, 'artist', ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![r.user.as_str(), item, r.pid, r.play_count, r.play_date, r.rating, r.starred, r.starred_at, r.own_count, r.own_date],
                )?;
                Ok(())
            };
            for (from_row, was, merged) in &joined.annotations {
                put(&joined.from, from_row)?;
                let now: Option<AnnotationRow> = tx
                    .prepare_cached("SELECT user, pid, play_count, play_date, rating, starred, starred_at, own_count, own_date FROM annotation WHERE user = ?1 AND item = ?2 AND kind = 'artist'")?
                    .query_row(params![from_row.user.as_str(), joined.into], |r| {
                        Ok(AnnotationRow { user: AccountId::from_raw(r.get::<_, String>(0)?), pid: r.get(1)?, play_count: r.get(2)?, play_date: r.get(3)?, rating: r.get(4)?, starred: r.get(5)?, starred_at: r.get(6)?, own_count: r.get(7)?, own_date: r.get(8)? })
                    })
                    .optional()?;
                // What stays on `into`: field by field, the join's value goes back to what it was there (none: empty), a later write's
                // stays (MATCH.8 (g): carol's heart on `into` after the join); a count keeps what came since, never the moved ones twice.
                let Some(now) = now else { continue };
                let empty = AnnotationRow { user: from_row.user.clone(), pid: None, play_count: 0, play_date: None, rating: 0, starred: 0, starred_at: None, own_count: 0, own_date: None };
                let before = was.as_ref().unwrap_or(&empty);
                let pick = |n: &Option<i64>, m: &Option<i64>, b: &Option<i64>| if n == m { *b } else { *n };
                let stays = if now == *merged {
                    before.clone()
                } else {
                    let heart = (now.starred, now.starred_at) != (merged.starred, merged.starred_at);
                    AnnotationRow {
                        user: from_row.user.clone(),
                        pid: if now.pid == merged.pid { before.pid.clone() } else { now.pid.clone() },
                        play_count: (now.play_count - merged.play_count + before.play_count).max(0),
                        play_date: pick(&now.play_date, &merged.play_date, &before.play_date),
                        rating: if now.rating == merged.rating { before.rating } else { now.rating },
                        starred: if heart { now.starred } else { before.starred },
                        starred_at: if heart { now.starred_at } else { before.starred_at },
                        own_count: (now.own_count - merged.own_count + before.own_count).max(0),
                        own_date: pick(&now.own_date, &merged.own_date, &before.own_date),
                    }
                };
                if stays == empty {
                    tx.execute("DELETE FROM annotation WHERE user = ?1 AND item = ?2 AND kind = 'artist'", params![from_row.user.as_str(), joined.into])?;
                } else {
                    put(&joined.into, &stays)?;
                }
            }
            drop(annotations);
            for (user, name, at, had) in &joined.outs {
                tx.execute("INSERT OR IGNORE INTO excluded_artist (user, key, name, at) VALUES (?1, ?2, ?3, ?4)", params![user, joined.from, name, at])?;
                if !had {
                    tx.execute("DELETE FROM excluded_artist WHERE user = ?1 AND key = ?2 AND at = ?3", params![user, joined.into, at])?;
                }
                log(tx, &AccountId::from_raw(user.clone()) /* I2: store next */, ChangeKind::Excluded, "artists", Op::Changed, false)?;
            }
            Ok(())
        })
    }

    /// An entry kept as its own list put on `user`'s list (OQ-DC3-6 (b)): its key, its name and its records, as 0.18's step keeps one
    /// (an Undo of a 0.17 Out that resolved to one). Whether it was new. Blocking.
    pub fn exclude_listed(&self, user: &AccountId, key: &str, name: &str, records: &[String]) -> Result<bool> {
        // SE2: the crates' tables written here, made as the crates.
        let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
        // SE1: the change and its log entry in one transaction.
        self.store.write_blocking(|tx| {
            let new = tx.execute(
                "INSERT INTO excluded_artist (user, key, name, at, records) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (user, key) DO NOTHING",
                params![user.as_str(), key, name, now(), records.join(",")],
            )? > 0;
            if new {
                log(tx, user, ChangeKind::Excluded, "artists", Op::Changed, false)?;
            }
            Ok(new)
        })
    }

    /// An artist excluded everywhere by `user` (decision 0083), by their key; excluded again, the name is the latest
    /// said and the time the first. Whether it is new.
    pub fn exclude_artist(&self, user: &AccountId, key: &str, name: &str) -> Result<bool> {
        // SE2: the crates' tables written here, made as the crates.
        let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
        // SE1: the change and its log entry in one transaction.
        self.store.write_blocking(|tx| {
            let had: bool = tx.prepare_cached("SELECT 1 FROM excluded_artist WHERE user = ?1 AND key = ?2")?.exists(params![user.as_str(), key])?;
            tx.execute(
                "INSERT INTO excluded_artist (user, key, name, at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (user, key) DO UPDATE SET name = excluded.name",
                params![user.as_str(), key, name, now()],
            )?;
            log(tx, user, ChangeKind::Excluded, "artists", Op::Changed, false)?;
            Ok(!had)
        })
    }

    /// An artist taken back off `user`'s list: picked again. Whether they were on it.
    pub fn include_artist(&self, user: &AccountId, key: &str) -> Result<bool> {
        // SE2: the crates' tables written here, made as the crates.
        let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
        // SE1: the change and its log entry in one transaction.
        self.store.write_blocking(|tx| {
            let gone = tx.execute("DELETE FROM excluded_artist WHERE user = ?1 AND key = ?2", params![user.as_str(), key])? > 0;
            if gone {
                log(tx, user, ChangeKind::Excluded, "artists", Op::Changed, false)?;
            }
            Ok(gone)
        })
    }

    /// An artist put on `user`'s everywhere list (`out`) or taken off it, with its change-log row, in one transaction (the one
    /// path's Change, SCENARIOS-GF CP9): the rev that row took; none where they were so already (put on again, the name is the
    /// latest said and nothing is logged).
    pub fn set_artist_out(&self, user: &AccountId, key: &str, name: &str, out: bool) -> Result<Option<i64>> {
        // SE2: the crates' tables written here, made as the crates.
        let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
        // SE1 by type: one transaction, the change with its change-log row (or the name alone, where it was so already).
        self.store.write_blocking(|tx| {
            let had: bool = tx.prepare_cached("SELECT 1 FROM excluded_artist WHERE user = ?1 AND key = ?2")?.exists(params![user.as_str(), key])?;
            if had == out {
                if out {
                    tx.execute("UPDATE excluded_artist SET name = ?3 WHERE user = ?1 AND key = ?2", params![user.as_str(), key, name])?;
                }
                return Ok(None);
            }
            if out {
                tx.execute("INSERT INTO excluded_artist (user, key, name, at) VALUES (?1, ?2, ?3, ?4)", params![user.as_str(), key, name, now()])?;
            } else {
                tx.execute("DELETE FROM excluded_artist WHERE user = ?1 AND key = ?2", params![user.as_str(), key])?;
            }
            log(tx, user, ChangeKind::Excluded, "artists", Op::Changed, false)?;
            let rev: i64 = tx.query_row("SELECT seq FROM sqlite_sequence WHERE name = 'change_log'", [], |r| r.get(0))?;
            Ok(Some(rev))
        })
    }

    /// The artists `user` excluded everywhere, the newest first.
    pub fn excluded_artist_list(&self, user: &AccountId) -> Result<Vec<ExcludedArtist>> {
        // SE2: the crates' tables read here, made as the crates.
        let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT key, name, at, records FROM excluded_artist WHERE user = ?1 ORDER BY at DESC, key")?;
        let rows = st.query_map([user.as_str()], |r| {
            Ok(ExcludedArtist { key: r.get(0)?, name: r.get(1)?, at: r.get(2)?, records: r.get::<_, Option<String>>(3)?.map(|l| l.split(',').filter(|s| !s.is_empty()).map(str::to_string).collect()) })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What `user` excluded everywhere, as every pick reads it once per pick (`excluded_artists::out_of`): each entry's artist id or
    /// name's key, and an entry kept as its own list's records in its place.
    ///
    /// I2's red: a playlist's name where an account belongs doesn't compile (AccountId has no Borrow, AsRef or Deref):
    ///
    /// ```compile_fail
    /// # fn f(ud: &cratarr_store::userdata::UserData) {
    /// let playlist = String::from("Evening");
    /// let _ = ud.excluded_artists(&playlist);
    /// # }
    /// ```
    ///
    /// and with an account it does:
    ///
    /// ```
    /// # fn f(ud: &cratarr_store::userdata::UserData) {
    /// let ann = cratarr_domain::ids::AccountId::from_raw("ann");
    /// let _ = ud.excluded_artists(&ann);
    /// # }
    /// ```
    pub fn excluded_artists(&self, user: &AccountId) -> Result<std::collections::HashSet<String>> {
        // SE2: the crates' tables read here, made as the crates.
        let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT key, records FROM excluded_artist WHERE user = ?1")?;
        let mut out = std::collections::HashSet::new();
        for row in st.query_map([user.as_str()], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)))? {
            match row? {
                (_, Some(list)) => out.extend(list.split(',').filter(|s| !s.is_empty()).map(str::to_string)),
                (key, None) => {
                    out.insert(key);
                }
            }
        }
        Ok(out)
    }

    /// Every account's entries by a name (T-NAMES-8): (account, key, name), what a build resolves to artists once one of the name
    /// exists. Blocking.
    pub fn excluded_by_name(&self) -> Result<Vec<(String, String, String)>> {
        // SE2: the crates' tables read here, made as the crates.
        let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT user, key, name FROM excluded_artist WHERE records IS NULL AND key NOT LIKE 'ar-%' ORDER BY user, key")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// An entry by a name resolved (T-NAMES-8): in one transaction, `user`'s entry of `key` becomes one entry for each of `artists`
    /// (their ids, `ar-<n>`), each keeping when it was made and the name said; one already on the list stays as it is. Its change-log
    /// row, the account's alone. Whether it was there to resolve. Blocking.
    pub fn resolve_excluded(&self, user: &AccountId, key: &str, artists: &[String]) -> Result<bool> {
        // SE2: the crates' tables written here, made as the crates.
        let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
        self.store.write_blocking(|tx| {
            let Some((name, at)): Option<(String, i64)> =
                tx.prepare_cached("SELECT name, at FROM excluded_artist WHERE user = ?1 AND key = ?2 AND records IS NULL")?.query_row(params![user.as_str(), key], |r| Ok((r.get(0)?, r.get(1)?))).optional()?
            else {
                return Ok(false);
            };
            tx.execute("DELETE FROM excluded_artist WHERE user = ?1 AND key = ?2", params![user.as_str(), key])?;
            for artist in artists {
                tx.execute("INSERT OR IGNORE INTO excluded_artist (user, key, name, at) VALUES (?1, ?2, ?3, ?4)", params![user.as_str(), artist, name, at])?;
            }
            log(tx, user, ChangeKind::Excluded, "artists", Op::Changed, false)?;
            Ok(true)
        })
    }
}
