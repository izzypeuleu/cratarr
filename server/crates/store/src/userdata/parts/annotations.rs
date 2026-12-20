use cratarr_domain::ids::FolderKey;
use cratarr_domain::ids::AccountId;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use super::super::{UserData, Starred, now, scrobbles};

/// How a heard track ended (decision 0064).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "PlayEnded"))]
#[serde(rename_all = "snake_case")]
pub enum Ended {
    /// Played to its end (or as a Subsonic app counts it: all it tells).
    Finished,
    /// Left for another track.
    Skipped,
    /// Playing stopped on it.
    Stopped,
}

impl Ended {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Ended::Finished => "finished",
            Ended::Skipped => "skipped",
            Ended::Stopped => "stopped",
        }
    }

    pub(crate) fn of(s: &str) -> Self {
        match s {
            "skipped" => Ended::Skipped,
            "stopped" => Ended::Stopped,
            _ => Ended::Finished,
        }
    }
}

/// A track heard, as a player tells it (decision 0064): when it started (epoch seconds), how much of it was heard and
/// how long it is, how it ended, whether it counts as a play (0022: the player says), where it sounded and what
/// started it, and the player's own id for the report.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub at: i64,
    pub heard_secs: Option<f64>,
    pub length_secs: Option<f64>,
    pub ended: Ended,
    pub counts: bool,
    pub player: Option<String>,
    pub output: Option<String>,
    pub context: Option<String>,
    pub event: Option<String>,
    /// Heard while following another listener (the owner, 2026-10-30): in the history, scrobbled and counted in the
    /// library's play counts, but not in one's own plays (`Annotation::own_count`), which the taste, Discover, Home's
    /// picks and the radio read.
    pub followed: bool,
}

impl Heard {
    /// A counted play and nothing more known (a Subsonic app's scrobble, a player from before 0064).
    pub fn counted(at: i64) -> Self {
        Heard { at, heard_secs: None, length_secs: None, ended: Ended::Finished, counts: true, player: None, output: None, context: None, event: None, followed: false }
    }
}

/// A row of the log, as the history reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct Logged {
    pub song: String,
    pub at: i64,
    pub heard_secs: Option<f64>,
    pub length_secs: Option<f64>,
    pub ended: Ended,
    pub counted: bool,
    pub context: Option<String>,
    /// Heard while following another listener: the history shows it, the taste leaves it out (the owner, 2026-10-30).
    pub followed: bool,
}

/// A row of the log as read.
fn logged(r: &rusqlite::Row) -> rusqlite::Result<Logged> {
    Ok(Logged {
        song: r.get(0)?,
        at: r.get(1)?,
        heard_secs: r.get(2)?,
        length_secs: r.get(3)?,
        ended: Ended::of(&r.get::<_, String>(4)?),
        counted: r.get(5)?,
        context: r.get(6)?,
        followed: r.get::<_, Option<bool>>(7)?.unwrap_or(false),
    })
}

/// What an annotation is about.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    #[default]
    Song,
    Album,
    Artist,
    /// A playlist by its name (a favourite playlist, as Finamp's hearts; decision 0023).
    Playlist,
    /// A label by its id for life (`la-<n>`, SCENARIOS-DC3 LBL.6): its heart.
    Label,
}

impl Kind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Kind::Song => "song",
            Kind::Album => "album",
            Kind::Artist => "artist",
            Kind::Playlist => "playlist",
            Kind::Label => "label",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Annotation {
    /// Every counted play, followed ones too (the owner, 2026-10-30): what the library shows, sorts by and syncs.
    pub play_count: u32,
    /// Epoch seconds.
    pub play_date: Option<i64>,
    /// One's own plays only, none heard while following another listener: what the picks read (Discover, Home's
    /// looks, the radio). Never more than `play_count`.
    pub own_count: u32,
    /// The last of them, epoch seconds.
    pub own_date: Option<i64>,
    /// 0 (none) to 5.
    pub rating: u8,
    /// Epoch seconds, when starred.
    pub starred_at: Option<i64>,
}

impl Annotation {
    /// Two items' data as one, where they turn out to be one thing: plays added up (all and one's own), the later last-played,
    /// the better rating, a star when either has one, the first of two.
    pub fn combined(&self, other: &Annotation) -> Annotation {
        Annotation {
            play_count: self.play_count + other.play_count,
            play_date: self.play_date.max(other.play_date),
            own_count: self.own_count + other.own_count,
            own_date: self.own_date.max(other.own_date),
            rating: self.rating.max(other.rating),
            starred_at: match (self.starred_at, other.starred_at) {
                // A star with no date reads as 0, which says nothing of when.
                (Some(x), Some(y)) if x == 0 || y == 0 => Some(x.max(y)),
                (Some(x), Some(y)) => Some(x.min(y)),
                (x, y) => x.or(y),
            },
        }
    }
}

/// What an import last brought in for one item: the server's values then, so the next import adds only what changed
/// since (decision 0030, amended 2026-10-15).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Imported {
    /// The server's id of the item it came from.
    pub server_item: Option<String>,
    pub plays: u32,
    /// Epoch seconds.
    pub played: Option<i64>,
    pub starred: bool,
    pub rating: u8,
}

/// What an import's undo took back (decision 0067): the plays, the stars and ratings, of how many items it had brought.
#[derive(Debug, Default, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "ImportUndone"))]
#[cfg_attr(test, ts(export))]
pub struct Undone {
    pub items: usize,
    pub plays: u64,
    pub unstarred: usize,
    pub unrated: usize,
}

/// Whose import: the Cratarr account it goes into, the source (its id in the settings) and the account on the server.
#[derive(Debug, Clone, Copy)]
pub struct ImportKey<'a> {
    pub account: &'a AccountId,
    pub source: &'a str,
    pub server_user: &'a str,
}

/// One item's change from an import.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportChange {
    pub kind: Kind,
    pub item: String,
    /// Songs: the persistent id, so the record follows the song when the catalogue renumbers its tracks.
    pub pid: Option<String>,
    /// Plays to add; for a song on its album and artists too, as a play is counted (`count_play`).
    pub add_plays: u32,
    /// Last played, kept when later than the one there.
    pub played: Option<i64>,
    pub album: Option<String>,
    pub artists: Vec<String>,
    /// Star (with when, else now) or unstar.
    pub star: Option<(bool, Option<i64>)>,
    pub rating: Option<u8>,
    /// What the server said, kept for the next import.
    pub now: Imported,
}

/// An Incoming album promoted (kept into Music) or rejected (deleted) by its id: what was done, and the key that
/// undoes it (Incoming's own undo, decision 0026).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    /// The album id it was asked by (its Incoming id).
    pub album: String,
    /// The catalogue folder of the copy that waited: a later copy of the record, elsewhere, is not reviewed by this (Q24).
    pub folder: FolderKey,
    /// "promoted" or "rejected".
    pub state: String,
    /// Epoch seconds.
    pub at: i64,
    /// `None` while a Keep waits for its conversion.
    pub undo: Option<String>,
    pub name: String,
    pub album_artist: String,
}

/// The `folder` of what was kept by record before a record had copies: it goes for every copy.
pub(crate) const NO_FOLDER: i64 = -1;

/// An `imported` row's (server_item, plays, played, starred, rating).
fn imported_of(r: &rusqlite::Row) -> rusqlite::Result<Imported> {
    Ok(Imported {
        server_item: r.get(0)?,
        plays: r.get::<_, i64>(1)?.max(0) as u32,
        played: r.get(2)?,
        starred: r.get::<_, i64>(3)? != 0,
        rating: r.get::<_, i64>(4)?.clamp(0, 5) as u8,
    })
}

impl UserData {

    /// Each of these artists' rows across every account (`ar-<n>`): how many star it, rate it, and its plays counted. Blocking.
    pub fn artist_rows(&self, artists: &[String]) -> Result<std::collections::BTreeMap<String, (u64, u64, u64)>> {
        // SE2: the listening's annotation read here, made as the listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT count(CASE WHEN starred <> 0 THEN 1 END), count(CASE WHEN rating > 0 THEN 1 END), coalesce(sum(play_count), 0) FROM annotation WHERE kind = 'artist' AND item = ?1")?;
        let mut out = std::collections::BTreeMap::new();
        for a in artists {
            let row: (i64, i64, i64) = st.query_row([a], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            out.insert(a.clone(), (row.0 as u64, row.1 as u64, row.2 as u64));
        }
        Ok(out)
    }

    /// The annotations of several items of one kind, by item; items without any are left out.
    pub fn get(&self, user: &AccountId, kind: Kind, items: &[String]) -> Result<std::collections::HashMap<String, Annotation>> {
        // SE2: the listening's annotation read here, made as the listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let db = self.reader()?;
        let mut st = db.prepare_cached(
            "SELECT play_count, play_date, rating, starred, starred_at, own_count, own_date FROM annotation WHERE user = ?1 AND kind = ?2 AND item = ?3",
        )?;
        let mut out = std::collections::HashMap::new();
        for item in items {
            let a = st
                .query_row(params![user.as_str(), kind.as_str(), item], |r| {
                    Ok(Annotation {
                        play_count: r.get::<_, i64>(0)?.max(0) as u32,
                        play_date: r.get(1)?,
                        rating: r.get::<_, i64>(2)?.clamp(0, 5) as u8,
                        starred_at: if r.get::<_, i64>(3)? != 0 { Some(r.get::<_, Option<i64>>(4)?.unwrap_or(0)) } else { None },
                        own_count: r.get::<_, i64>(5)?.max(0) as u32,
                        own_date: r.get(6)?,
                    })
                })
                .optional()?;
            if let Some(a) = a {
                out.insert(item.clone(), a);
            }
        }
        Ok(out)
    }

    /// Stars or unstars items. Safe to repeat: a star keeps its first time.
    pub fn set_starred(&self, user: &AccountId, kind: Kind, items: &[String], on: bool) -> Result<()> {
        // SE2: the listening's annotation written here, made as the listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        // SE1 by type: every item in one transaction; told once it commits.
        self.store.write_blocking(|tx| {
            let mut st = tx.prepare_cached(
                "INSERT INTO annotation (user, item, kind, starred, starred_at) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (user, item, kind) DO UPDATE SET
                   starred = excluded.starred,
                   starred_at = CASE WHEN excluded.starred = 0 THEN NULL WHEN annotation.starred = 1 THEN annotation.starred_at ELSE excluded.starred_at END",
            )?;
            for item in items {
                st.execute(params![user.as_str(), item, kind.as_str(), on, on.then(now)])?;
            }
            Ok(())
        })?;
        // Told once written; nobody listening is no error.
        let _ = self.starred.send(Starred { user: AccountId::from_raw(user.to_string()) /* I2: store next */, kind: kind.as_str(), items: items.to_vec(), on });
        Ok(())
    }

    /// Every item of one kind a user played or rated, with its annotation (the Library's orders and filters by plays
    /// and rating; the picks read its own plays): one read for all of them.
    pub fn used(&self, user: &AccountId, kind: Kind) -> Result<std::collections::HashMap<String, Annotation>> {
        // SE2: the listening's annotation read here, made as the listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        // Its play history off (0.9.5): only what it rated, nothing of what it played.
        let keeps = self.tracking(user);
        let db = self.reader()?;
        let mut st = db.prepare_cached(
            "SELECT item, play_count, play_date, rating, starred, starred_at, own_count, own_date FROM annotation
             WHERE user = ?1 AND kind = ?2 AND (play_count > 0 OR play_date IS NOT NULL OR rating > 0)",
        )?;
        let rows = st.query_map(params![user.as_str(), kind.as_str()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                Annotation {
                    play_count: r.get::<_, i64>(1)?.max(0) as u32,
                    play_date: r.get(2)?,
                    rating: r.get::<_, i64>(3)?.clamp(0, 5) as u8,
                    starred_at: if r.get::<_, i64>(4)? != 0 { Some(r.get::<_, Option<i64>>(5)?.unwrap_or(0)) } else { None },
                    own_count: r.get::<_, i64>(6)?.max(0) as u32,
                    own_date: r.get(7)?,
                },
            ))
        })?;
        let all: std::collections::HashMap<String, Annotation> = rows.collect::<rusqlite::Result<_>>()?;
        Ok(match keeps {
            true => all,
            false => all
                .into_iter()
                .filter(|(_, a)| a.rating > 0)
                .map(|(k, a)| (k, Annotation { play_count: 0, play_date: None, own_count: 0, own_date: None, ..a }))
                .collect(),
        })
    }

    /// The items of one kind a user starred, newest star first.
    pub fn starred(&self, user: &AccountId, kind: Kind) -> Result<Vec<String>> {
        // SE2: the listening's annotation read here, made as the listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let db = self.reader()?;
        let mut st = db.prepare_cached(
            "SELECT item FROM annotation WHERE user = ?1 AND kind = ?2 AND starred = 1 ORDER BY starred_at DESC, item",
        )?;
        let rows = st.query_map(params![user.as_str(), kind.as_str()], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Albums in one of the orders only user data decides (`getAlbumList2`): `starred` (newest star first),
    /// `frequent` (most played), `recent` (last played), `highest` (best rated).
    pub fn album_list(&self, user: &AccountId, order: &str, size: usize, offset: usize) -> Result<Vec<String>> {
        // SE2: the listening's annotation read here, made as the listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let (filter, by) = match order {
            "starred" => ("starred = 1", "starred_at DESC"),
            "frequent" => ("play_count > 0", "play_count DESC, play_date DESC"),
            "recent" => ("play_date IS NOT NULL", "play_date DESC"),
            _ => ("rating > 0", "rating DESC, starred_at DESC"),
        };
        let db = self.reader()?;
        let mut st = db.prepare(&format!(
            "SELECT item FROM annotation WHERE user = ?1 AND kind = 'album' AND {filter} ORDER BY {by}, item LIMIT ?2 OFFSET ?3"
        ))?;
        let rows = st.query_map(params![user.as_str(), size as i64, offset as i64], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_rating(&self, user: &AccountId, kind: Kind, item: &str, rating: u8) -> Result<()> {
        // SE2: the listening's annotation written here, made as the listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        self.store.write_blocking(|tx| Ok(tx.execute(
            "INSERT INTO annotation (user, item, kind, rating) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (user, item, kind) DO UPDATE SET rating = excluded.rating",
            params![user.as_str(), item, kind.as_str(), rating.min(5)],
        )?))?;
        Ok(())
    }

    /// One play of a song, counted on the song, its album and its artists in one go, as Navidrome's play tracker does.
    /// `at`: when it was played, epoch seconds.
    pub fn count_play(&self, user: &AccountId, song: (&str, &str), album: &str, artists: &[String], at: i64) -> Result<()> {
        self.record(user, song, album, artists, &Heard::counted(at)).map(|_| ())
    }

    /// A track heard (decision 0064): a row in the log and, when it counts as a play (0022), the play counted on the
    /// song, its album and its artists, together; as one's own too unless heard while following. A report with an
    /// `event` already in the log changes nothing; false then.
    pub fn record(&self, user: &AccountId, song: (&str, &str), album: &str, artists: &[String], h: &Heard) -> Result<bool> {
        // SE2: listening's plays, scrobble_queue written here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        // Its play history off (0.9.5): nothing written, whoever brings it (a player, an import).
        if !self.tracking(user) {
            return Ok(false);
        }
        self.store.write_blocking(|tx| {
            let added = tx.execute(
                "INSERT INTO plays (user, song, pid, at, heard_secs, length_secs, ended, counted, player, output, context, event, followed)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13) ON CONFLICT DO NOTHING",
                params![user.as_str(), song.0, song.1, h.at, h.heard_secs, h.length_secs, h.ended.as_str(), h.counts, h.player, h.output, h.context, h.event, h.followed],
            )?;
            if added == 0 {
                return Ok(false);
            }
            // A counted play goes to the listening services the user connected (app::scrobble), queued in the same
            // transaction (decision 0068), once heard past their floor (`scrobble::scrobbles`: a tap's cut after a second
            // counts here, never there). Imported listens never count, so none of them goes back. Nothing is queued for an
            // account that scrobbles from each device (decision 0091).
            if h.counts && cratarr_domain::scrobble::scrobbles(h.heard_secs, h.length_secs) {
                tx.execute(
                    &format!(
                        "INSERT INTO scrobble_queue (user, target, song, at) SELECT ?1, target, ?2, ?3 FROM scrobble_target
                         WHERE user = ?1 AND broken IS NULL AND off = 0 AND NOT {}",
                        scrobbles::FROM_DEVICE
                    ),
                    params![user.as_str(), song.0, h.at],
                )?;
            }
            // Heard while following (the owner, 2026-10-30): counted, but not as one's own, which the picks read.
            if h.counts {
                let (at, own) = (h.at, i64::from(!h.followed));
                let mut st = tx.prepare_cached(
                    "INSERT INTO annotation (user, item, kind, pid, play_count, play_date, own_count, own_date)
                     VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, CASE WHEN ?6 > 0 THEN ?5 END)
                     ON CONFLICT (user, item, kind) DO UPDATE SET play_count = annotation.play_count + 1,
                       play_date = max(coalesce(annotation.play_date, 0), excluded.play_date),
                       own_count = annotation.own_count + excluded.own_count,
                       own_date = CASE WHEN excluded.own_date IS NULL THEN annotation.own_date
                         ELSE max(coalesce(annotation.own_date, 0), excluded.own_date) END,
                       pid = coalesce(excluded.pid, annotation.pid)",
                )?;
                st.execute(params![user.as_str(), song.0, Kind::Song.as_str(), song.1, at, own])?;
                st.execute(params![user.as_str(), album, Kind::Album.as_str(), Option::<String>::None, at, own])?;
                for a in artists {
                    st.execute(params![user.as_str(), a, Kind::Artist.as_str(), Option::<String>::None, at, own])?;
                }
            }
            Ok(true)
        })
    }

    /// An import from `context` undone (decision 0067): its listens out of the user's history. They never counted, so
    /// the counts stay. How many.
    pub fn forget_heard(&self, user: &AccountId, context: &str) -> Result<usize> {
        // SE2: listening's plays written here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        Ok(self.store.write_blocking(|tx| Ok(tx.execute("DELETE FROM plays WHERE user = ?1 AND context = ?2 AND counted = 0", params![user.as_str(), context])?))?)
    }

    /// What a user heard from `since` on (epoch seconds), oldest first (decision 0064).
    pub fn heard_since(&self, user: &AccountId, since: i64) -> Result<Vec<Logged>> {
        // SE2: listening's plays read here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        // Its play history off (0.9.5): Insights' listening, the taste and the rest read nothing.
        if !self.tracking(user) {
            return Ok(Vec::new());
        }
        let db = self.reader()?;
        let mut st = db.prepare_cached(
            "SELECT song, at, heard_secs, length_secs, ended, counted, context, followed FROM plays WHERE user = ?1 AND at >= ?2 ORDER BY at",
        )?;
        let rows = st.query_map(params![user.as_str(), since], logged)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// When a user's log starts being told as it happens: their first row's time that a player told (an import from
    /// elsewhere, `listenbrainz` and `lastfm`, and the week written from the last plays, `backfill:…`, leave gaps); none before they
    /// heard anything since it exists.
    pub fn heard_from(&self, user: &AccountId) -> Result<Option<i64>> {
        // SE2: listening's plays read here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        Ok(self.reader()?.query_row(
            "SELECT min(at) FROM plays WHERE user = ?1 AND coalesce(context, '') NOT IN ('listenbrainz', 'lastfm') AND coalesce(context, '') NOT LIKE 'backfill:%' AND coalesce(context, '') NOT LIKE 'file:%'",
            [user.as_str()],
            |r| r.get(0),
        )?)
    }

    /// Sets an item's whole annotation for a user (a song taking over another's data, decision 0013), its own plays
    /// never more than all of them. Safe to repeat.
    pub fn set_annotation(&self, user: &AccountId, kind: Kind, item: &str, pid: Option<&str>, a: &Annotation) -> Result<()> {
        // SE2: the listening's annotation written here, made as the listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        self.store.write_blocking(|tx| Ok(tx.execute(
            "INSERT INTO annotation (user, item, kind, pid, play_count, play_date, rating, starred, starred_at, own_count, own_date)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT (user, item, kind) DO UPDATE SET pid = coalesce(excluded.pid, annotation.pid),
               play_count = excluded.play_count, play_date = excluded.play_date, rating = excluded.rating,
               starred = excluded.starred, starred_at = excluded.starred_at,
               own_count = excluded.own_count, own_date = excluded.own_date",
            params![
                user.as_str(),
                item,
                kind.as_str(),
                pid,
                a.play_count,
                a.play_date,
                a.rating,
                a.starred_at.is_some(),
                a.starred_at,
                a.own_count.min(a.play_count),
                a.own_date
            ],
        )?))?;
        Ok(())
    }

    /// What earlier imports brought in for these items, by item; items never imported are left out.
    pub fn imported(&self, key: ImportKey, kind: Kind, items: &[String]) -> Result<std::collections::HashMap<String, Imported>> {
        // SE2: listening's imported read here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let db = self.reader()?;
        let mut st = db.prepare_cached(
            "SELECT server_item, plays, played, starred, rating FROM imported
             WHERE account = ?1 AND source = ?2 AND server_user = ?3 AND kind = ?4 AND item = ?5",
        )?;
        let mut out = std::collections::HashMap::new();
        for item in items {
            if let Some(i) = st.query_row(params![key.account.as_str(), key.source, key.server_user, kind.as_str(), item], imported_of).optional()? {
                out.insert(item.clone(), i);
            }
        }
        Ok(out)
    }

    /// Every item of one kind an earlier import left starred, with what it brought in.
    pub fn imported_starred(&self, key: ImportKey, kind: Kind) -> Result<Vec<(String, Imported)>> {
        // SE2: listening's imported read here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let db = self.reader()?;
        let mut st = db.prepare_cached(
            "SELECT item, server_item, plays, played, starred, rating FROM imported
             WHERE account = ?1 AND source = ?2 AND server_user = ?3 AND kind = ?4 AND starred = 1 ORDER BY item",
        )?;
        let rows = st.query_map(params![key.account.as_str(), key.source, key.server_user, kind.as_str()], |r| {
            let mut i = Imported { server_item: r.get(1)?, ..Imported::default() };
            i.plays = r.get::<_, i64>(2)?.max(0) as u32;
            i.played = r.get(3)?;
            i.starred = r.get::<_, i64>(4)? != 0;
            i.rating = r.get::<_, i64>(5)?.clamp(0, 5) as u8;
            Ok((r.get::<_, String>(0)?, i))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Applies an import's changes to `key.account`'s annotations and keeps what the server said, all or nothing.
    /// Annotations keep Navidrome's shape: plays add up, last played is the later one, a star keeps its first time.
    /// Imported plays are one's own.
    pub fn apply_import(&self, key: ImportKey, changes: &[ImportChange]) -> Result<()> {
        // SE2: listening's imported written here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let user = key.account;
        self.store.write_blocking(|tx| {
            {
                let mut plays = tx.prepare_cached(
                    "INSERT INTO annotation (user, item, kind, pid, play_count, play_date, own_count, own_date) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?5, ?6)
                     ON CONFLICT (user, item, kind) DO UPDATE SET play_count = annotation.play_count + excluded.play_count,
                       play_date = CASE WHEN excluded.play_date IS NULL THEN annotation.play_date
                         ELSE max(coalesce(annotation.play_date, 0), excluded.play_date) END,
                       own_count = annotation.own_count + excluded.own_count,
                       own_date = CASE WHEN excluded.own_date IS NULL THEN annotation.own_date
                         ELSE max(coalesce(annotation.own_date, 0), excluded.own_date) END,
                       pid = coalesce(excluded.pid, annotation.pid)",
                )?;
                let mut star = tx.prepare_cached(
                    "INSERT INTO annotation (user, item, kind, pid, starred, starred_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT (user, item, kind) DO UPDATE SET pid = coalesce(excluded.pid, annotation.pid),
                       starred = excluded.starred,
                       starred_at = CASE WHEN excluded.starred = 0 THEN NULL WHEN annotation.starred = 1 THEN annotation.starred_at ELSE excluded.starred_at END",
                )?;
                let mut rate = tx.prepare_cached(
                    "INSERT INTO annotation (user, item, kind, pid, rating) VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT (user, item, kind) DO UPDATE SET rating = excluded.rating, pid = coalesce(excluded.pid, annotation.pid)",
                )?;
                let mut keep = tx.prepare_cached(
                    "INSERT INTO imported (account, source, server_user, kind, item, server_item, pid, plays, played, starred, rating, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                     ON CONFLICT (account, source, server_user, kind, item) DO UPDATE SET server_item = excluded.server_item,
                       pid = coalesce(excluded.pid, imported.pid), plays = excluded.plays, played = excluded.played,
                       starred = excluded.starred, rating = excluded.rating, at = excluded.at",
                )?;
                let at = now();
                for c in changes {
                    let kind = c.kind;
                    if c.add_plays > 0 || c.played.is_some() {
                        plays.execute(params![user.as_str(), c.item, kind.as_str(), c.pid, c.add_plays, c.played])?;
                        if kind == Kind::Song {
                            let groups = c.album.iter().map(|a| (a, Kind::Album)).chain(c.artists.iter().map(|a| (a, Kind::Artist)));
                            for (item, k) in groups {
                                plays.execute(params![user.as_str(), item, k.as_str(), Option::<String>::None, c.add_plays, c.played])?;
                            }
                        }
                    }
                    if let Some((on, when)) = c.star {
                        star.execute(params![user.as_str(), c.item, kind.as_str(), c.pid, on, on.then(|| when.unwrap_or(at))])?;
                    }
                    if let Some(r) = c.rating {
                        rate.execute(params![user.as_str(), c.item, kind.as_str(), c.pid, r.min(5)])?;
                    }
                    let n = &c.now;
                    keep.execute(params![
                        key.account.as_str(),
                        key.source,
                        key.server_user,
                        kind.as_str(),
                        c.item,
                        n.server_item,
                        c.pid,
                        n.plays,
                        n.played,
                        n.starred,
                        n.rating,
                        at
                    ])?;
                }
            }
            Ok(())
        })
    }

    /// The choices of the last import from a source (the page's JSON), to offer them again.
    /// An import undone as a whole (decision 0067): the plays it added taken off the song, its album and artists
    /// (`groups` names them), the stars and ratings it set taken away where they are still as it set them, and what it
    /// remembered forgotten, so a next import starts afresh. Last played and added dates stay. All or nothing.
    pub fn undo_import(&self, key: ImportKey, groups: impl Fn(&str) -> Option<(String, Vec<String>)>) -> Result<Undone> {
        // SE1: what is undone is what its transaction deletes. The rows are read, their songs' albums and artists asked of the
        // library (`groups`, outside the writer), and the rows read again inside the transaction: an import of the key that
        // landed in between is gone over again with them (at most three times), so no row is forgotten without its plays,
        // stars and ratings taken back.
        let user = key.account;
        for _ in 0..3 {
            let rows = imported_rows(&*self.reader()?, key)?;
            let song = Kind::Song.as_str();
            let of: std::collections::HashMap<&str, (String, Vec<String>)> =
                rows.iter().filter(|r| r.0 == song && r.2 > 0).filter_map(|r| groups(&r.1).map(|g| (r.1.as_str(), g))).collect();
            let mut done = Undone { items: rows.len(), ..Undone::default() };
            let undone = self.store.write_blocking(|tx| {
                // SE2: listening's imported and annotation written here, made as listening; `groups` asks the library as its caller.
                let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
                if imported_rows(tx, key)? != rows {
                    return Ok(None);
                }
                {
                    let mut less = tx.prepare_cached(
                        "UPDATE annotation SET play_count = max(0, play_count - ?4), own_count = max(0, own_count - ?4) WHERE user = ?1 AND item = ?2 AND kind = ?3",
                    )?;
                    let mut unstar = tx.prepare_cached("UPDATE annotation SET starred = 0, starred_at = NULL WHERE user = ?1 AND item = ?2 AND kind = ?3 AND starred = 1")?;
                    let mut unrate = tx.prepare_cached("UPDATE annotation SET rating = 0 WHERE user = ?1 AND item = ?2 AND kind = ?3 AND rating = ?4")?;
                    for (kind, item, plays, starred, rating) in &rows {
                        if *plays > 0 {
                            less.execute(params![user.as_str(), item, kind, plays])?;
                            done.plays += *plays as u64;
                            if let Some((album, artists)) = of.get(item.as_str()) {
                                less.execute(params![user.as_str(), album, Kind::Album.as_str(), plays])?;
                                for a in artists {
                                    less.execute(params![user.as_str(), a, Kind::Artist.as_str(), plays])?;
                                }
                            }
                        }
                        if *starred {
                            done.unstarred += unstar.execute(params![user.as_str(), item, kind])?;
                        }
                        if *rating > 0 {
                            done.unrated += unrate.execute(params![user.as_str(), item, kind, rating])?;
                        }
                    }
                    tx.execute("DELETE FROM imported WHERE account = ?1 AND source = ?2 AND server_user = ?3", params![key.account.as_str(), key.source, key.server_user])?;
                }
                Ok(Some(done))
            })?;
            if let Some(done) = undone {
                return Ok(done);
            }
        }
        Err(anyhow::anyhow!("the import from {} kept changing while it was being undone: try again", key.source))
    }

    /// Whether an account keeps its play history (0.9.5, the owner: Personal › Tracking; its settings' `tracking`, on
    /// unless set off). Off: nothing of its listening is kept, sent or learned from; what it said (favourites, ratings,
    /// exclusions) still counts.
    pub fn tracking(&self, user: &AccountId) -> bool {
        self.settings_of(user).map_or(true, |(_, s)| s.get("tracking").and_then(serde_json::Value::as_bool) != Some(false))
    }

    /// "Delete play history" (0.9.5): an account's plays and what was made of them: its log, its counts (its stars and
    /// ratings stay), the plays waiting to be sent, its last Discover look. How many plays went.
    pub fn forget_history(&self, user: &AccountId) -> Result<usize> {
        // SE2: listening's plays, scrobble_queue written here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        self.store.write_blocking(|tx| {
            let removed = tx.execute("DELETE FROM plays WHERE user = ?1", [user.as_str()])?;
            tx.execute("UPDATE annotation SET play_count = 0, play_date = NULL, own_count = 0, own_date = NULL WHERE user = ?1", [user.as_str()])?;
            tx.execute("DELETE FROM annotation WHERE user = ?1 AND play_count = 0 AND rating = 0 AND starred = 0", [user.as_str()])?;
            tx.execute("DELETE FROM scrobble_queue WHERE user = ?1", [user.as_str()])?;
            {
                // SE2: the last Discover look as its owner's, once claimed.
                let _owner = cratarr_core::db::owned::acting_for("discover_found");
                tx.execute("DELETE FROM discover_found WHERE user = ?1", [user.as_str()])?;
            }
            {
                let _owner = cratarr_core::db::owned::acting_for("discover_around");
                tx.execute("DELETE FROM discover_around WHERE user = ?1", [user.as_str()])?;
            }
            Ok(removed)
        })
    }

    /// The tracks any account holds a play, a heart or a rating on, as served: what is worth finding again on Health's Missing list.
    pub fn songs_held(&self) -> Result<std::collections::HashSet<String>> {
        // SE2: listening's plays read here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT item FROM annotation WHERE kind = 'song' AND (play_count > 0 OR starred != 0 OR rating > 0) UNION SELECT song FROM plays")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every song a user has played at least once (a crate's unplayed tracks are the others).
    pub fn played(&self, user: &AccountId) -> Result<std::collections::HashSet<String>> {
        // SE2: the listening's annotation read here, made as the listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT item FROM annotation WHERE user = ?1 AND kind = ?2 AND play_count > 0")?;
        let rows = st.query_map(params![user.as_str(), Kind::Song.as_str()], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every song a user played: its play count and when it was last played (the playlists' table, decision 0042).
    pub fn song_plays(&self, user: &AccountId) -> Result<std::collections::HashMap<String, (u32, Option<i64>)>> {
        // SE2: the listening's annotation read here, made as the listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT item, play_count, play_date FROM annotation WHERE user = ?1 AND kind = ?2 AND play_count > 0")?;
        let rows = st.query_map(params![user.as_str(), Kind::Song.as_str()], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)?.max(0) as u32, r.get(2)?))))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every song a user played as their own (none heard while following another): its own plays and the last of them,
    /// for what picks (Home's New for you and looks back).
    pub fn own_song_plays(&self, user: &AccountId) -> Result<std::collections::HashMap<String, (u32, Option<i64>)>> {
        // SE2: the listening's annotation read here, made as the listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT item, own_count, own_date FROM annotation WHERE user = ?1 AND kind = ?2 AND own_count > 0")?;
        let rows = st.query_map(params![user.as_str(), Kind::Song.as_str()], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)?.max(0) as u32, r.get(2)?))))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What changes when a user plays anything (how many songs, how many plays, the latest): a cache's key.
    pub fn plays_print(&self, user: &AccountId) -> Result<(i64, i64, i64)> {
        // SE2: the listening's annotation read here, made as the listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let db = self.reader()?;
        Ok(db.query_row(
            "SELECT count(*), total(play_count), COALESCE(max(play_date), 0) FROM annotation WHERE user = ?1 AND kind = ?2 AND play_count > 0",
            params![user.as_str(), Kind::Song.as_str()],
            |r| Ok((r.get(0)?, r.get::<_, f64>(1)? as i64, r.get(2)?)),
        )?)
    }

    /// Each song's play count and when it was last played, for a user (the panel's orders).
    pub fn play_stats(&self, user: &AccountId, songs: &[String]) -> Result<std::collections::HashMap<String, (u32, Option<i64>)>> {
        // SE2: the listening's annotation read here, made as the listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT play_count, play_date FROM annotation WHERE user = ?1 AND kind = ?2 AND item = ?3")?;
        let mut out = std::collections::HashMap::new();
        for song in songs {
            if out.contains_key(song) {
                continue;
            }
            if let Some(v) = st
                .query_row(params![user.as_str(), Kind::Song.as_str(), song], |r| Ok((r.get::<_, i64>(0)?.max(0) as u32, r.get::<_, Option<i64>>(1)?)))
                .optional()?
            {
                out.insert(song.clone(), v);
            }
        }
        Ok(out)
    }

    /// An album's review (promoted or rejected from Incoming) as asked by its id, and the undo key of what was done: of its
    /// copy waiting in catalogue folder `folder`, or with none waiting the last said of it. One from before copies goes for any.
    pub fn review(&self, album: &str, folder: Option<FolderKey>) -> Result<Option<Review>> {
        // SE2: the incoming's album_review read here, made as the incoming.
        let _incoming = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Incoming>();
        let db = self.reader()?;
        let mut st = db.prepare_cached(&format!(
            "SELECT album, folder, state, at, undo, name, album_artist FROM album_review
             WHERE album = ?1 AND (?2 IS NULL OR folder = ?2 OR folder = {NO_FOLDER}) ORDER BY at DESC LIMIT 1"
        ))?;
        Ok(st
            .query_map(params![album, folder.map(FolderKey::number)], |r| {
                Ok(Review {
                    album: r.get(0)?,
                    folder: FolderKey::of_row(r.get(1)?),
                    state: r.get(2)?,
                    at: r.get(3)?,
                    undo: r.get(4)?,
                    name: r.get(5)?,
                    album_artist: r.get(6)?,
                })
            })?
            .next()
            .transpose()?)
    }

    /// `base` stands in the table only for the rows of 0.15, which the first start finds through it: a new one's is the record.
    pub fn set_review(&self, r: &Review) -> Result<()> {
        // SE2: the incoming's album_review written here, made as the incoming.
        let _incoming = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Incoming>();
        self.store.write_blocking(|tx| Ok(tx.execute(
            "INSERT OR REPLACE INTO album_review (album, folder, base, state, at, undo, name, album_artist) VALUES (?1, ?2, ?1, ?3, ?4, ?5, ?6, ?7)",
            params![r.album, r.folder.number(), r.state, r.at, r.undo, r.name, r.album_artist],
        )?))?;
        Ok(())
    }

    /// Back to unreviewed.
    pub fn clear_review(&self, album: &str, folder: FolderKey) -> Result<()> {
        // SE2: the incoming's album_review written here, made as the incoming.
        let _incoming = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Incoming>();
        self.store.write_blocking(|tx| Ok(tx.execute("DELETE FROM album_review WHERE album = ?1 AND folder = ?2", params![album, folder.number()])?))?;
        Ok(())
    }

    /// Answers when the database can be read. For the health check.
    pub fn health(&self) -> Result<()> {
        // SE2: the listening's annotation read here, made as the listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        self.reader()?.query_row("SELECT count(*) FROM annotation", [], |r| r.get::<_, i64>(0))?;
        Ok(())
    }

    /// When albums were first added, where known better than the catalogue (`origin` says from where).
    pub fn set_added(&self, album: &str, at: i64, origin: &str) -> Result<()> {
        self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| Ok(tx.execute(
            "INSERT INTO added (album, at, origin) VALUES (?1, ?2, ?3) ON CONFLICT (album) DO UPDATE SET at = min(added.at, excluded.at)",
            params![album, at, origin],
        )?))?;
        Ok(())
    }

    /// `set_added` for many albums, all or none.
    pub fn set_added_many(&self, albums: &[(String, i64)], origin: &str) -> Result<()> {
        self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| {
            {
                let mut st = tx.prepare_cached(
                    "INSERT INTO added (album, at, origin) VALUES (?1, ?2, ?3) ON CONFLICT (album) DO UPDATE SET at = min(added.at, excluded.at)",
                )?;
                for (album, at) in albums {
                    st.execute(params![album, at, origin])?;
                }
            }
            Ok(())
        })
    }

    pub fn added(&self) -> Result<std::collections::HashMap<String, i64>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT album, at FROM added")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// An import's rows (`imported`), in one order: what it brought of each item, as an undo reads it.
type ImportedRow = (String, String, i64, bool, i64);
fn imported_rows(db: &rusqlite::Connection, key: ImportKey) -> Result<Vec<ImportedRow>> {
    // SE2: listening's imported read here, made as listening.
    let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
    let mut st = db.prepare_cached(
        "SELECT kind, item, plays, starred, rating FROM imported WHERE account = ?1 AND source = ?2 AND server_user = ?3 ORDER BY kind, item",
    )?;
    let rows = st
        .query_map(params![key.account.as_str(), key.source, key.server_user], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)?.max(0), r.get::<_, i64>(3)? != 0, r.get::<_, i64>(4)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}
