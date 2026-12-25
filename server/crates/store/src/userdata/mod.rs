//! What each user did with the music (decision 0030): plays, last played, ratings, stars, the saved play queue, and
//! when an album was first added where that is known better than the catalogue does (imported from a media server).
//! Its own SQLite file, never derived from anything: it belongs in backups. Nothing here is removed when a file goes
//! missing; a song comes back to its data by its id, or by its persistent id once the catalogue renumbered its tracks.
//! An import from a media server also keeps what it last brought in per item (`imported`), so the next one adds only
//! what changed on the server since (`serve::import`).
//!
//! The annotation table is Navidrome's (`db/migrations`, `persistence/sql_annotations.go`,
//! https://github.com/navidrome/navidrome, GPL-3.0-or-later, Copyright the Navidrome authors), translated: one row per
//! user and item with plays, last played, rating and star, unique on (user, item, kind). Changed: songs also keep
//! their persistent id; the play queue holds song ids as text. Bookmarks (a position kept in a song) are Navidrome's
//! too (`persistence/sql_bookmarks.go`), one per user and song; changed: they follow the song by its persistent id, as
//! its annotation does.

#![allow(dead_code)] // the endpoints that use it come next (decision 0030, plan step 2)

pub mod albums;
pub mod artists;
pub mod labels;
mod moved;
pub mod offline;
pub mod overrides;
pub mod playlists;
pub mod preferences;
pub mod scrobbles;
pub mod tags;
pub mod words;
pub mod works;

use cratarr_domain::ids::AccountId;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};

pub use moved::Moves;

// journal_size_limit: as the catalogue's (the log's file cut back after a checkpoint).
const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
-- What the user data remembers of elsewhere (0101): which catalogue its track ids are of, and the highest id given out.
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
PRAGMA journal_size_limit = 8388608;
PRAGMA synchronous = NORMAL;
CREATE TABLE IF NOT EXISTS annotation (
  user TEXT NOT NULL, item TEXT NOT NULL, kind TEXT NOT NULL, pid TEXT,
  play_count INTEGER NOT NULL DEFAULT 0, play_date INTEGER, rating INTEGER NOT NULL DEFAULT 0,
  starred INTEGER NOT NULL DEFAULT 0, starred_at INTEGER,
  PRIMARY KEY (user, item, kind)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS annotation_starred ON annotation (user, kind, starred, starred_at);
CREATE INDEX IF NOT EXISTS annotation_played ON annotation (user, kind, play_date);
CREATE INDEX IF NOT EXISTS annotation_plays ON annotation (user, kind, play_count);
CREATE INDEX IF NOT EXISTS annotation_pid ON annotation (pid);
CREATE TABLE IF NOT EXISTS play_queue (
  user TEXT PRIMARY KEY, songs TEXT NOT NULL, current TEXT, position_ms INTEGER NOT NULL DEFAULT 0,
  changed INTEGER NOT NULL, changed_by TEXT);
CREATE TABLE IF NOT EXISTS app_queue (
  user TEXT NOT NULL, client TEXT NOT NULL, songs TEXT NOT NULL, current INTEGER, position_ms INTEGER NOT NULL DEFAULT 0,
  changed INTEGER NOT NULL, PRIMARY KEY (user, client)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS added (album TEXT PRIMARY KEY, at INTEGER NOT NULL, origin TEXT NOT NULL);
-- The 0.16 first start's migration report (decision 0101's one-way migration), one row per part (`playlists`, `records`,
-- `libraries`): when it ran (epoch s), and what it found as JSON (`put_migration_part`).
CREATE TABLE IF NOT EXISTS migration_report (part TEXT PRIMARY KEY, at INTEGER NOT NULL, report TEXT NOT NULL) WITHOUT ROWID;
-- What was said of a copy that waited in Incoming: `folder` is its catalogue folder, -1 from before records had copies.
CREATE TABLE IF NOT EXISTS album_review (album TEXT NOT NULL, folder INTEGER NOT NULL DEFAULT -1, base TEXT NOT NULL, state TEXT NOT NULL, at INTEGER NOT NULL, undo TEXT,
  name TEXT NOT NULL, album_artist TEXT NOT NULL, PRIMARY KEY (album, folder));
CREATE INDEX IF NOT EXISTS album_review_by_base ON album_review (base);
CREATE TABLE IF NOT EXISTS imported (
  account TEXT NOT NULL, source TEXT NOT NULL, server_user TEXT NOT NULL, kind TEXT NOT NULL, item TEXT NOT NULL,
  server_item TEXT, pid TEXT, plays INTEGER NOT NULL DEFAULT 0, played INTEGER, starred INTEGER NOT NULL DEFAULT 0,
  rating INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL,
  PRIMARY KEY (account, source, server_user, kind, item)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS imported_pid ON imported (pid);
CREATE TABLE IF NOT EXISTS import_choices (source TEXT PRIMARY KEY, choice TEXT NOT NULL);
-- A background read or matching its source refused (asked Cratarr to wait, out of reach, switched off), by its key: when last, how
-- many times in a row (SCENARIOS-S2.3: it waits before it is due again). An answer clears it.
CREATE TABLE IF NOT EXISTS refusals (key TEXT PRIMARY KEY, at INTEGER NOT NULL, times INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS bookmark (
  user TEXT NOT NULL, item TEXT NOT NULL, pid TEXT, position_ms INTEGER NOT NULL, comment TEXT NOT NULL DEFAULT '',
  created INTEGER NOT NULL, changed INTEGER NOT NULL, changed_by TEXT,
  PRIMARY KEY (user, item)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS bookmark_pid ON bookmark (pid);
CREATE TABLE IF NOT EXISTS visual_snapshot (
  user TEXT NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL, settings TEXT NOT NULL, created INTEGER NOT NULL, picture TEXT,
  PRIMARY KEY (user, id));
CREATE TABLE IF NOT EXISTS visual_rating (
  user TEXT NOT NULL, at INTEGER NOT NULL, a TEXT NOT NULL, b TEXT NOT NULL, choice TEXT NOT NULL, track TEXT,
  context TEXT);
CREATE TABLE IF NOT EXISTS visual_thumb (user TEXT NOT NULL, at INTEGER NOT NULL, thumb TEXT NOT NULL, body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS visual_limits (
  user TEXT PRIMARY KEY, version INTEGER NOT NULL, limits TEXT NOT NULL, at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS user_settings (user TEXT PRIMARY KEY, version INTEGER NOT NULL, settings TEXT NOT NULL, at INTEGER NOT NULL);
-- Every track heard (decision 0064): only added to, kept forever. `event`: the player's own id for it, so a report sent
-- again is one row.
CREATE TABLE IF NOT EXISTS plays (
  user TEXT NOT NULL, song TEXT NOT NULL, pid TEXT, at INTEGER NOT NULL, heard_secs REAL, length_secs REAL,
  ended TEXT NOT NULL, counted INTEGER NOT NULL, player TEXT, output TEXT, context TEXT, event TEXT);
CREATE INDEX IF NOT EXISTS plays_by_user ON plays (user, at);
CREATE UNIQUE INDEX IF NOT EXISTS plays_by_event ON plays (event) WHERE event IS NOT NULL;
-- The listening services an account sends its plays to (app::scrobble): the service's user, what it needs to sign in
-- (JSON), and why it stopped (its login refused) until connected again; `off`: switched off in Connections (the owner,
-- 2026-10-24), its sign-in kept and nothing queued meanwhile.
CREATE TABLE IF NOT EXISTS scrobble_target (
  user TEXT NOT NULL, target TEXT NOT NULL, name TEXT NOT NULL, secret TEXT NOT NULL, broken TEXT, at INTEGER NOT NULL,
  PRIMARY KEY (user, target)) WITHOUT ROWID;
-- Plays to send, one per service, oldest first; `next` when to try again, `why` the last failure.
CREATE TABLE IF NOT EXISTS scrobble_queue (
  id INTEGER PRIMARY KEY, user TEXT NOT NULL, target TEXT NOT NULL, song TEXT NOT NULL, at INTEGER NOT NULL,
  tries INTEGER NOT NULL DEFAULT 0, next INTEGER NOT NULL DEFAULT 0, why TEXT);
CREATE INDEX IF NOT EXISTS scrobble_queue_due ON scrobble_queue (next, at);
-- Discover (decision 0069): each account's suggestions as last looked up (JSON, app::discover::Found), and the albums
-- it answered: `no` (Not interested: never again, and an artist twice so is left out), `hidden` (Hide: gone from the
-- list, nothing said of the artist; the owner, 2026-10-24) or `wanted` (asked of Lidarr, before 0.9's requests).
CREATE TABLE IF NOT EXISTS discover_found (user TEXT PRIMARY KEY, at INTEGER NOT NULL, found TEXT NOT NULL) WITHOUT ROWID;
-- Discover's Around artists you play (0.9.7): each account's seeds shown, the group showing and the next (JSON,
-- app::around::State).
CREATE TABLE IF NOT EXISTS discover_around (user TEXT PRIMARY KEY, state TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS discover_answer (
  user TEXT NOT NULL, album TEXT NOT NULL, artist TEXT NOT NULL, answer TEXT NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (user, album)) WITHOUT ROWID;
-- Requests (decision 0070): an album asked for, by whom and when, its own status (pending, approved, declined,
-- cancelled) with who decided and why, and what the fetcher said of it (the rights are the account's, serve::users).
CREATE TABLE IF NOT EXISTS request (
  id INTEGER PRIMARY KEY AUTOINCREMENT, user TEXT NOT NULL, album_key TEXT NOT NULL, artist_key TEXT NOT NULL,
  release_group TEXT, album TEXT NOT NULL, artist TEXT NOT NULL, year INTEGER, cover TEXT,
  at INTEGER NOT NULL, status TEXT NOT NULL, reason TEXT, decided_by TEXT, decided_at INTEGER, fetched TEXT);
CREATE INDEX IF NOT EXISTS request_status ON request (status, at);
-- Discover's discographies (decision 0069 amended, 0.9): an artist's albums and EPs as MusicBrainz lists them (JSON),
-- by the artist's MusicBrainz id, and when they were read; the same for every account.
CREATE TABLE IF NOT EXISTS discography (artist TEXT PRIMARY KEY, at INTEGER NOT NULL, groups TEXT NOT NULL) WITHOUT ROWID;
-- Related artists to explore (0.9.2): an artist's (by MusicBrainz id) as last looked up (JSON), the same for every account.
CREATE TABLE IF NOT EXISTS related_artists (artist TEXT PRIMARY KEY, at INTEGER NOT NULL, found TEXT NOT NULL) WITHOUT ROWID;
-- An album's page on Bandcamp as found when the album was opened (0.9.3; none: not found), by the album's key (its
-- release group, else its artist's and its name's), and when; the same for every account.
CREATE TABLE IF NOT EXISTS bandcamp_found (album TEXT PRIMARY KEY, at INTEGER NOT NULL, page TEXT) WITHOUT ROWID;
-- An album's original year as MusicBrainz gives it (0.9.5): its release's release group's first release year (none:
-- MusicBrainz knew none), by the MusicBrainz release, and when it was asked.
CREATE TABLE IF NOT EXISTS original_years (release TEXT PRIMARY KEY, year INTEGER, at INTEGER NOT NULL) WITHOUT ROWID;
-- An album's release type (0.9.6): its primary type (album, ep, single, other; none: not known there) and its
-- secondary types (joined by U+001F), by `mb:<MusicBrainz release>` (its release group's) or `dc:<album id>` (Discogs'
-- format descriptions), and when it was asked.
CREATE TABLE IF NOT EXISTS release_types (key TEXT PRIMARY KEY, primary_type TEXT, secondary TEXT NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
-- The albums a renumber look matched to a release (0.9.6): their gaps are tracks the library does not hold, not wrong
-- numbers (Health leaves them out), and when.
CREATE TABLE IF NOT EXISTS renumber_matched (album TEXT PRIMARY KEY, at INTEGER NOT NULL) WITHOUT ROWID;
-- A release group's cover for albums not in the library (0.9.5): the Cover Art Archive's, else Discogs' (none: neither
-- has one), and when it was looked for.
CREATE TABLE IF NOT EXISTS rg_covers (rg TEXT PRIMARY KEY, url TEXT, at INTEGER NOT NULL) WITHOUT ROWID;
-- Discogs' genres and styles for a library album whose files carry none (0.9.5; joined by U+001F, empty: none found),
-- by the album's id, and when they were asked.
CREATE TABLE IF NOT EXISTS discogs_genres (album TEXT PRIMARY KEY, genres TEXT NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
-- Sleep is no longer kept (the owner, 2026-10-24: not something that should be in Cratarr at all).
DROP TABLE IF EXISTS asleep;
";

/// Until 2026-10-16 the album panel's heart starred the album's id as a song's, where no Subsonic app looked; it is the
/// album's star now. Moves those (the album ids, `al-`) over, keeping the first star's time. Safe to repeat.
const ALBUM_HEARTS: &str = "
INSERT INTO annotation (user, item, kind, starred, starred_at)
  SELECT user, item, 'album', 1, starred_at FROM annotation WHERE kind = 'song' AND item LIKE 'al-%' AND starred = 1
  ON CONFLICT (user, item, kind) DO UPDATE SET starred = 1, starred_at = coalesce(annotation.starred_at, excluded.starred_at);
DELETE FROM annotation WHERE kind = 'song' AND item LIKE 'al-%';
";

/// The week before a user's log began, from the songs' last plays (the owner, 2026-10-23, for 74.3.1: the log began
/// with 74.3, the week before it was only in `annotation`). One row per song last played in the seven days before the
/// user's first row a player told: finished, counted (it was, in `annotation` already: nothing is counted again),
/// context `backfill:annotation`, its own event so running it again adds nothing. Only the last play of each song is
/// known. Run once, as the file opens (`week_before_the_log`).
const WEEK_BEFORE_THE_LOG: &str = "
INSERT INTO plays (user, song, pid, at, heard_secs, length_secs, ended, counted, player, output, context, event)
  SELECT a.user, a.item, a.pid, a.play_date, NULL, NULL, 'finished', 1, NULL, NULL, 'backfill:annotation',
         'backfill:annotation:' || a.user || ':' || a.item || ':' || a.play_date
  FROM annotation a
  JOIN (SELECT user, min(at) AS first FROM plays
        WHERE coalesce(context, '') NOT IN ('listenbrainz', 'lastfm') AND coalesce(context, '') NOT LIKE 'backfill:%' AND coalesce(context, '') NOT LIKE 'file:%' GROUP BY user) f
    ON f.user = a.user
  WHERE a.kind = 'song' AND a.play_date >= f.first - 604800 AND a.play_date < f.first
  ON CONFLICT DO NOTHING;
";

/// Once for a data folder, and every install has had it since 74.3.1: its event names a song by the id it had, and a merge moves
/// the play and leaves the event, so told over it would count the play again.
fn week_before_the_log(conn: &Connection) -> Result<()> {
    const WRITTEN: &str = "week_before_the_log";
    if !conn.prepare("SELECT 1 FROM meta WHERE key = ?1")?.exists([WRITTEN])? {
        conn.execute_batch(WEEK_BEFORE_THE_LOG)?;
        conn.execute("INSERT INTO meta (key, value) VALUES (?1, 'written')", [WRITTEN])?;
    }
    Ok(())
}

/// What followed songs to new ids at a fresh start (`UserData::follow_pids`): the annotations moved, and the rows left where their
/// key named two songs (T-COU-18: counted, never moved).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Followed {
    pub moved: usize,
    pub apart: usize,
}

/// Learned limits not kept: the page's version was not the one kept (another device learned meanwhile).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stale;

/// The meta key of whether the server is short of space (AL03), and its value while it is (`room::space` keeps them).
pub const SHORT_OF_SPACE: &str = "room:short-of-space";
pub const SHORT: &str = "short";

pub struct UserData {
    /// Its writer and its kept readers (SCENARIOS-ST1.1).
    store: cratarr_core::db::Store,
    /// Whether the server is short of space, as last kept (SCENARIOS-ST1.3: health reads this, never the store): read from the
    /// meta at open, set by `room::space` each time it reads the disks.
    short: std::sync::atomic::AtomicBool,
    /// Every change of favourites, as `set_starred` makes it (`subscribe_starred`).
    starred: tokio::sync::broadcast::Sender<Starred>,
    /// Every kept change of a preference (`subscribe_preferences`).
    preferences: tokio::sync::broadcast::Sender<preferences::PreferenceChanged>,
    /// The libraries each account has off, as read (`hidden_libraries_kept`).
    hidden: Mutex<std::collections::HashMap<String, std::sync::Arc<Vec<String>>>>,
    /// Every artist one account's view of changed, as logged for it alone (`subscribe_artists_for`, LVA.2: a heart, an Out entry).
    artists_for: tokio::sync::broadcast::Sender<ArtistFor>,
    /// Every account whose requests a write changed (`subscribe_requests`, 0.19.4).
    requests_changed: tokio::sync::broadcast::Sender<RequestsChanged>,
}

/// An artist one account's view of changed (LVA.2: its heart, its Out entry), logged for it alone at `rev`: the live channel tells
/// that account's pages only (app/events.rs `changed`, `store: "userdata"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistFor {
    pub user: AccountId,
    pub rev: i64,
    pub artist: String,
}

/// A change of favourites (stars) as `set_starred` made it, whichever way it came: a page, a Subsonic app, Home
/// Assistant's API (the owner, 2026-10-25: a favourite said to Assist showed in the app only later). The live channel
/// tells every open page of `user` (app/events.rs `favourite`), so each heart shows it at once.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Starred {
    #[serde(skip)]
    pub user: AccountId,
    /// `song`, `album`, `artist` or `playlist`.
    pub kind: &'static str,
    /// Their ids.
    pub items: Vec<String>,
    pub on: bool,
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// One queue per account was kept before (`play_queue`); each moves to the app that saved it, the song that played
/// found by its id (the first copy: all that was known).
fn move_old_play_queues(conn: &Connection) -> Result<()> {
    // SE2: the playing's app_queue, play_queue written here, made as the playing.
    let _playing = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playing>();
    let old: Vec<(String, String, Option<String>, i64, i64, Option<String>)> = conn
        .prepare("SELECT user, songs, current, position_ms, changed, changed_by FROM play_queue")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (user, songs, current, position_ms, changed, by) in old {
        let current = current.and_then(|c| songs.split(',').position(|s| s == c)).map(|i| i as i64);
        conn.execute(
            "INSERT OR IGNORE INTO app_queue (user, client, songs, current, position_ms, changed) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![user, by.unwrap_or_default(), songs, current, position_ms, changed],
        )?;
        conn.execute("DELETE FROM play_queue WHERE user = ?1", [&user])?;
    }
    Ok(())
}

/// Where the user data names records, artists and labels by their ids for life, (table, column): what `top_named`,
/// `artists_named`, `records_named` and `labels_named` read.
const NAMING: [(&str, &str); 21] = [
    ("annotation", "item"),
    // An Out entry kept by artist (NAMES.17; ENT.5).
    ("excluded_artist", "key"),
    // A label's Out entry (LBL.7, LBL.8): kept, the label keeps its id, so the entry still names it when its music comes back.
    ("excluded_label", "label"),
    ("added", "album"),
    ("imported", "item"),
    ("album_review", "album"),
    ("album_tags", "album"),
    ("record_overrides", "album"),
    ("album_matches", "album"),
    ("album_complete", "album"),
    ("intake_heard", "album"),
    ("record_references", "album"),
    ("discogs_genres", "album"),
    ("renumber_matched", "album"),
    ("release_types", "key"),
    ("words", "subject"),
    ("words_asked", "subject"),
    ("discogs_facts", "subject"),
    ("change_at", "item"),
    ("preference", "value"),
    ("related_artists", "found"),
];

/// Reviews from before a record had copies: by album alone, the key a table cannot change in place. Each stands for its
/// whole record (`NO_FOLDER`). Safe to repeat.
fn add_review_folder(conn: &Connection) -> Result<()> {
    let has: bool = conn.prepare("SELECT 1 FROM pragma_table_info('album_review') WHERE name = 'folder'")?.exists([])?;
    if !has {
        conn.execute_batch(
            "BEGIN;
             ALTER TABLE album_review RENAME TO album_review_by_album;
             CREATE TABLE album_review (album TEXT NOT NULL, folder INTEGER NOT NULL DEFAULT -1, base TEXT NOT NULL, state TEXT NOT NULL, at INTEGER NOT NULL, undo TEXT,
               name TEXT NOT NULL, album_artist TEXT NOT NULL, PRIMARY KEY (album, folder));
             INSERT INTO album_review (album, base, state, at, undo, name, album_artist) SELECT album, base, state, at, undo, name, album_artist FROM album_review_by_album;
             DROP TABLE album_review_by_album;
             CREATE INDEX IF NOT EXISTS album_review_by_base ON album_review (base);
             COMMIT;",
        )?;
    }
    Ok(())
}

/// Requests from before they named their record (0.17, C49a) get the column, empty, and its index: 0.17's step gives each its
/// record. Safe to repeat.
fn add_request_record(conn: &Connection) -> Result<()> {
    let has: bool = conn.prepare("SELECT 1 FROM pragma_table_info('request') WHERE name = 'record'")?.exists([])?;
    if !has {
        conn.execute_batch("ALTER TABLE request ADD COLUMN record INTEGER")?;
    }
    conn.execute_batch("CREATE INDEX IF NOT EXISTS request_record ON request (record)")?;
    // One open request of an account's for a record (W6, H): a second one from before the index is closed as asked twice, the
    // approved kept over the pending, the older over the newer; then the index holds it so.
    conn.execute(
        "UPDATE request SET status = 'cancelled', reason = 'Asked twice', decided_at = ?1
         WHERE record IS NOT NULL AND status IN ('pending', 'approved') AND EXISTS (SELECT 1 FROM request o WHERE o.id != request.id
           AND o.user = request.user AND o.record = request.record AND o.status IN ('pending', 'approved')
           AND (o.status = 'approved' AND request.status = 'pending' OR o.status = request.status AND o.id < request.id))",
        [now()],
    )?;
    conn.execute_batch("CREATE UNIQUE INDEX IF NOT EXISTS request_open_once ON request (user, record) WHERE record IS NOT NULL AND status IN ('pending', 'approved')")?;
    Ok(())
}

/// Listening services from before they could be switched off: on. Safe to repeat.
fn add_scrobble_off(conn: &Connection) -> Result<()> {
    // SE2: listening's scrobble_target written here, made as listening.
    let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
    let has: bool = conn.prepare("SELECT 1 FROM pragma_table_info('scrobble_target') WHERE name = 'off'")?.exists([])?;
    if !has {
        conn.execute_batch("ALTER TABLE scrobble_target ADD COLUMN off INTEGER NOT NULL DEFAULT 0")?;
    }
    Ok(())
}

/// Discover's answers from before their names were kept (0.9.3) get the columns, empty. Safe to repeat.
fn add_answer_names(conn: &Connection) -> Result<()> {
    let has: bool = conn.prepare("SELECT 1 FROM pragma_table_info('discover_answer') WHERE name = 'name'")?.exists([])?;
    if !has {
        conn.execute_batch(
            "ALTER TABLE discover_answer ADD COLUMN name TEXT; ALTER TABLE discover_answer ADD COLUMN artist_name TEXT;
             ALTER TABLE discover_answer ADD COLUMN year INTEGER; ALTER TABLE discover_answer ADD COLUMN cover TEXT;",
        )?;
    }
    Ok(())
}

/// Plays from before following (the owner, 2026-10-30) get the column: none was heard while following. Safe to repeat.
fn add_plays_followed(conn: &Connection) -> Result<()> {
    // SE2: listening's plays written here, made as listening.
    let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
    let has: bool = conn.prepare("SELECT 1 FROM pragma_table_info('plays') WHERE name = 'followed'")?.exists([])?;
    if !has {
        conn.execute_batch("ALTER TABLE plays ADD COLUMN followed INTEGER NOT NULL DEFAULT 0")?;
    }
    Ok(())
}

/// Counts from before one's own plays were kept apart from followed ones (the owner, 2026-10-30) get the columns,
/// filled from the counts: until then every counted play was one's own (a followed play was counted nowhere). Safe to
/// repeat.
fn add_annotation_own(conn: &Connection) -> Result<()> {
    let has: bool = conn.prepare("SELECT 1 FROM pragma_table_info('annotation') WHERE name = 'own_count'")?.exists([])?;
    if !has {
        conn.execute_batch(
            "ALTER TABLE annotation ADD COLUMN own_count INTEGER NOT NULL DEFAULT 0; ALTER TABLE annotation ADD COLUMN own_date INTEGER;
             UPDATE annotation SET own_count = play_count, own_date = play_date;",
        )?;
    }
    conn.execute_batch("CREATE INDEX IF NOT EXISTS annotation_own_played ON annotation (user, kind, own_date);")?;
    Ok(())
}

/// Release types from before their rule was kept get the column: rule 0. Safe to repeat.
fn add_release_types_rule(conn: &Connection) -> Result<()> {
    let has: bool = conn.prepare("SELECT 1 FROM pragma_table_info('release_types') WHERE name = 'rule'")?.exists([])?;
    if !has {
        conn.execute_batch("ALTER TABLE release_types ADD COLUMN rule INTEGER NOT NULL DEFAULT 0")?;
    }
    Ok(())
}

/// The artists an account excluded everywhere (decision 0083, the owner 2026-10-30), kept by artist and shown by name (NAMES.17):
/// `key` the artist's id (`ar-<n>`), or the key of a name no artist here has (`app::excluded_artists::key`, T-NAMES-8), with the
/// name as it was said and when; `records`, an entry the upgrade kept as its own list (OQ-DC3-6 (b)): the records it hides, `al-<n>`
/// joined by ",". A user data file from before it gets the table, empty, and the column. Safe to repeat.
fn add_excluded_artists(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS excluded_artist (
           user TEXT NOT NULL, key TEXT NOT NULL, name TEXT NOT NULL, at INTEGER NOT NULL,
           PRIMARY KEY (user, key)) WITHOUT ROWID;",
    )?;
    let has: bool = conn.prepare("SELECT 1 FROM pragma_table_info('excluded_artist') WHERE name = 'records'")?.exists([])?;
    if !has {
        conn.execute_batch("ALTER TABLE excluded_artist ADD COLUMN records TEXT")?;
    }
    Ok(())
}

/// A playlist line carries its song's persistent key (COU.9, T-COU-19), as the other rows keyed to a song do, so it follows its song
/// at a fresh start: lines from before get the column, empty until the next build fills it (`UserData::carry_pids`). Safe to repeat.
fn add_playlist_item_pid(conn: &Connection) -> Result<()> {
    // SE2: the playlists' playlist_item written here, made as the playlists.
    let _playlists = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Playlists>();
    let has: bool = conn.prepare("SELECT 1 FROM pragma_table_info('playlist_item') WHERE name = 'pid'")?.exists([])?;
    if !has {
        conn.execute_batch("ALTER TABLE playlist_item ADD COLUMN pid TEXT")?;
    }
    Ok(())
}

/// Snapshots made before they had pictures (preview 63) get the column, empty. Safe to repeat.
fn add_snapshot_pictures(conn: &Connection) -> Result<()> {
    let has: bool = conn.prepare("SELECT 1 FROM pragma_table_info('visual_snapshot') WHERE name = 'picture'")?.exists([])?;
    if !has {
        conn.execute_batch("ALTER TABLE visual_snapshot ADD COLUMN picture TEXT")?;
    }
    Ok(())
}

/// One part of the 0.16 first start's migration report (decision 0101: rehearsed on staging, the report compared with
/// production's copy), written in the caller's transaction where it has one, last in it. Every part reads alike: a common
/// core, `tables` (`[{name, before, after}]`, each table's rows) and `unmatched` (`[{what, count, sample}]`, what found no
/// match, with up to ten samples), the part's own fields beside them. Written again, a part replaces itself.
pub(crate) fn put_migration_part(conn: &Connection, part: &str, report: &serde_json::Value) -> Result<()> {
    // SE2: the base's tables written here, made as the base.
    let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
    conn.execute(
        "INSERT OR REPLACE INTO migration_report (part, at, report) VALUES (?1, ?2, ?3)",
        params![part, now(), report.to_string()],
    )?;
    Ok(())
}

/// What 0.17's step carries (`app::step_017`), each table as 0.16 kept it: (key, when, what it holds, as JSON or a page).
#[derive(Debug, Default)]
pub struct KeptFor017 {
    /// `record_references`: (album, 0.14's choices).
    pub chosen: Vec<(String, String)>,
    /// `album_matches`: (album, when, the match; none: looked for in vain).
    pub matches: Vec<(String, i64, Option<String>)>,
    /// `discogs_facts` of albums: (`album:<record>`, when, the facts; none: asked in vain).
    pub discogs: Vec<(String, i64, Option<String>)>,
    /// `bandcamp_found`: (release group or `key(artist)|key(album)`, when, the page; none: a miss).
    pub pages: Vec<(String, i64, Option<String>)>,
    /// `mb_releases` MusicBrainz knew: (release, when, what was read).
    pub releases: Vec<(String, i64, String)>,
    /// `request`s with no record yet (C49a): (id, album key, release group, album, artist, year, cover, when asked).
    #[allow(clippy::type_complexity)]
    pub requests: Vec<(i64, String, Option<String>, String, String, Option<i32>, Option<String>, i64)>,
    /// `discography` (C48b): (artist's MusicBrainz id, when read, its release groups as JSON).
    pub discographies: Vec<(String, i64, String)>,
    /// `related_artists`' finds (JSON), for the names of the artists in them, by MusicBrainz id.
    pub related: Vec<String>,
}

impl UserData {
    /// What 0.17's step carries, read under one hold of the database, each table in its keys' order. Blocking.
    pub fn kept_for_017(&self) -> Result<KeptFor017> {
        let db = self.reader()?;
        fn rows<T>(db: &Connection, sql: &str, row: impl FnMut(&rusqlite::Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
            let mut st = db.prepare(sql)?;
            let out = st.query_map([], row)?.collect::<rusqlite::Result<_>>()?;
            Ok(out)
        }
        let three = |r: &rusqlite::Row| Ok((r.get(0)?, r.get(1)?, r.get(2)?));
        Ok(KeptFor017 {
            chosen: rows(&db, "SELECT album, chosen FROM record_references ORDER BY album", |r| Ok((r.get(0)?, r.get(1)?)))?,
            matches: rows(&db, "SELECT album, at, found FROM album_matches ORDER BY album", three)?,
            discogs: rows(&db, "SELECT subject, at, facts FROM discogs_facts WHERE subject GLOB 'album:*' ORDER BY subject", three)?,
            pages: rows(&db, "SELECT album, at, page FROM bandcamp_found ORDER BY album", three)?,
            releases: rows(&db, "SELECT release, at, facts FROM mb_releases WHERE found <> 0 ORDER BY release", |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?,
            discographies: rows(&db, "SELECT artist, at, groups FROM discography ORDER BY artist", |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?,
            related: rows(&db, "SELECT found FROM related_artists ORDER BY artist", |r| r.get(0))?,
            requests: rows(&db, "SELECT id, album_key, release_group, album, artist, year, cover, at FROM request WHERE record IS NULL ORDER BY id", |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?))
            })?,
        })
    }

    /// A part of the migration report (`put_migration_part`), in a transaction of its own.
    pub fn set_migration_part(&self, part: &str, report: &serde_json::Value) -> Result<()> {
        self.store.write_blocking(|tx| Ok(put_migration_part(tx, part, report)?))
    }

    /// One part of the migration report, where it was written: a step part's mark kept in the user data (0.18's `artists`).
    pub fn migration_part(&self, part: &str) -> Result<Option<serde_json::Value>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let text: Option<String> = self.reader()?.query_row("SELECT report FROM migration_report WHERE part = ?1", [part], |r| r.get(0)).optional()?;
        Ok(text.map(|t| serde_json::from_str(&t).unwrap_or(serde_json::Value::Null)))
    }

    /// 0.18's step, its Out store (`app::core::artists::step_018_artists`): each account's 0.17 entry of `key` (by a name's key) becomes
    /// an entry for each of `artists` (ids), keeping its name said and its time, and, where `list` holds any, an entry kept as its own
    /// list (its key and name, those records); an entry neither touches stays by name (T-NAMES-8). One transaction, the report's part
    /// `part` its last write (the step's mark). Blocking.
    pub fn step_018_out(&self, part: &str, entries: &[(String, String, Vec<String>, Vec<String>)], report: &serde_json::Value) -> Result<()> {
        // SE2: the crates' tables written here, made as the crates.
        let _crates = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Crates>();
        self.store.write_blocking(|tx| {
            let mut users: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
            for (user, key, artists, list) in entries {
                if artists.is_empty() && list.is_empty() {
                    continue;
                }
                let Some((name, at)): Option<(String, i64)> =
                    tx.prepare_cached("SELECT name, at FROM excluded_artist WHERE user = ?1 AND key = ?2 AND records IS NULL")?.query_row(params![user, key], |r| Ok((r.get(0)?, r.get(1)?))).optional()?
                else {
                    continue;
                };
                tx.execute("DELETE FROM excluded_artist WHERE user = ?1 AND key = ?2", params![user, key])?;
                for artist in artists {
                    tx.execute("INSERT OR IGNORE INTO excluded_artist (user, key, name, at) VALUES (?1, ?2, ?3, ?4)", params![user, artist, name, at])?;
                }
                if !list.is_empty() {
                    tx.execute("INSERT INTO excluded_artist (user, key, name, at, records) VALUES (?1, ?2, ?3, ?4, ?5)", params![user, key, name, at, list.join(",")])?;
                }
                users.insert(user);
            }
            for user in users {
                cratarr_library::change_log::log(tx, &AccountId::from_raw(user) /* I2: store next */, cratarr_library::change_log::ChangeKind::Excluded, "artists", cratarr_library::change_log::Op::Changed, false)?;
            }
            put_migration_part(tx, part, report)?;
            Ok(())
        })
    }

    /// 0.18's step, the preferences' part (UPG.4: the filters and the crate drafts by id): these values written, each changed now (the
    /// latest change wins, so a device's copy from before never wins the names back), `after` heard after them and before the report,
    /// the part's mark, its last write; one IMMEDIATE transaction. Blocking.
    pub fn step_018_preferences(&self, part: &str, rows: &[(String, String, serde_json::Value)], report: &serde_json::Value, after: &dyn Fn() -> Result<()>) -> Result<()> {
        self.store.write_blocking(|tx| {
            let now = now_ms();
            for (account, key, value) in rows {
                cratarr_library::preferences::set(tx, account, key, &value.to_string(), now)?;
            }
            after()?;
            put_migration_part(tx, part, report)?;
            Ok(())
        })
    }

    /// 0.18's step, the stamps' part (UPG.5): the stamps of `gone` (account, kind, item) and their change-log rows gone; each of `kept`
    /// (account, kind, item, at) the item's one stamp, the latest of it and any it had, logged anew so a device reading since before
    /// gets the artist's row by id; `after` heard before the report, the part's mark, its last write; one IMMEDIATE transaction.
    /// Blocking.
    pub fn step_018_stamps(&self, part: &str, gone: &[(String, String, String)], kept: &[(String, String, String, i64)], report: &serde_json::Value, after: &dyn Fn() -> Result<()>) -> Result<()> {
        self.store.write_blocking(|tx| {
            // SE2: the served's tables written here, made as the served.
            let served = cratarr_core::db::owned::acting::<cratarr_library::Mark>();
            for (account, kind, item) in gone {
                tx.execute("DELETE FROM change_at WHERE account = ?1 AND kind = ?2 AND item = ?3", params![account, kind, item])?;
                tx.execute("DELETE FROM change_log WHERE account = ?1 AND kind = ?2 AND item = ?3", params![account, kind, item])?;
            }
            for (account, kind, item, at) in kept {
                tx.execute(
                    "INSERT INTO change_at (account, kind, item, at) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT (account, kind, item) DO UPDATE SET at = max(change_at.at, excluded.at)",
                    params![account, kind, item, at],
                )?;
                if let Some(k) = cratarr_library::change_log::ChangeKind::of(kind) {
                    cratarr_library::change_log::log(tx, &AccountId::from_raw(account.clone()) /* I2: store next */, k, item, cratarr_library::change_log::Op::Changed, false)?;
                }
            }
            drop(served);
            after()?;
            put_migration_part(tx, part, report)?;
            Ok(())
        })
    }

    /// 0.18's step, the Discogs facts' part (UPG.8): each row of `moves` (its subject, and the subjects it goes to) kept under each of
    /// them as it was (its time and facts), and gone from its old subject; a row moved to none stays; `after` heard before the report,
    /// the part's mark, its last write; one IMMEDIATE transaction. Blocking.
    pub fn step_018_discogs(&self, part: &str, moves: &[(String, Vec<String>)], report: &serde_json::Value, after: &dyn Fn() -> Result<()>) -> Result<()> {
        // SE2: the records' Discogs facts written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| {
            for (from, to) in moves.iter().filter(|(_, to)| !to.is_empty()) {
                for subject in to {
                    tx.execute("INSERT OR REPLACE INTO discogs_facts (subject, at, facts) SELECT ?2, at, facts FROM discogs_facts WHERE subject = ?1", params![from, subject])?;
                }
                tx.execute("DELETE FROM discogs_facts WHERE subject = ?1", [from])?;
            }
            after()?;
            put_migration_part(tx, part, report)?;
            Ok(())
        })
    }

    /// Fields added to a part of the migration report written before (what a later step of it found); none: nothing.
    pub fn add_to_migration_part(&self, part: &str, fields: &serde_json::Map<String, serde_json::Value>) -> Result<()> {
        // SE2: the base's tables written here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        // SE1: the report read and extended, in one transaction.
        self.store.write_blocking(|tx| {
            let Some(text) = tx.query_row("SELECT report FROM migration_report WHERE part = ?1", [part], |r| r.get::<_, String>(0)).optional()? else {
                return Ok(());
            };
            let mut report: serde_json::Value = serde_json::from_str(&text)?;
            if let Some(map) = report.as_object_mut() {
                map.extend(fields.clone());
            }
            tx.execute("UPDATE migration_report SET report = ?2 WHERE part = ?1", params![part, report.to_string()])?;
            Ok(())
        })
    }

    /// Every part of the migration report, by part: when it ran (epoch s) and what it found.
    pub fn migration_report(&self) -> Result<std::collections::BTreeMap<String, (i64, serde_json::Value)>> {
        // SE2: the base's tables read here, made as the base.
        let _base = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Base>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT part, at, report FROM migration_report")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?;
        let mut out = std::collections::BTreeMap::new();
        for row in rows {
            let (part, at, report) = row?;
            out.insert(part, (at, serde_json::from_str(&report).unwrap_or(serde_json::Value::Null)));
        }
        Ok(out)
    }

    /// `file`: the database; `None` keeps it in memory.
    pub fn open(file: Option<&Path>) -> Result<Self> {
        let conn = cratarr_core::db::open(file)?;
        conn.busy_timeout(Duration::from_secs(15))?;
        conn.execute_batch(SCHEMA).context("creating the user data tables")?;
        conn.execute_batch(tags::SCHEMA).context("creating the album tag table")?;
        conn.execute_batch(words::SCHEMA).context("creating the words' tables")?;
        conn.execute_batch(works::SCHEMA).context("creating the works' tables")?;
        // A record's facts set by hand (0.13), the classical marks among them.
        conn.execute_batch(overrides::SCHEMA).context("creating the records' facts set by hand")?;
        overrides::move_classical_marks(&conn).context("moving the classical marks to the facts set by hand")?;
        // Offline writes (0.12, decision 0087): what is counted and made once, kept 30 days.
        conn.execute_batch(offline::SCHEMA).context("keeping the plays counted and the changes made")?;
        offline::migrate(&conn).context("bringing the change log up to date")?;
        // The playlists (0.16, decision 0101): in the database, their `.m3u` files brought in once by the store.
        conn.execute_batch(playlists::SCHEMA).context("creating the playlists' tables")?;
        // The person's preferences on the account (0.16, decision 0101 point 14).
        conn.execute_batch(preferences::SCHEMA).context("creating the preferences' table")?;
        conn.execute_batch(ALBUM_HEARTS).context("moving the panel's album hearts to the albums' stars")?;
        move_old_play_queues(&conn).context("moving the saved play queues to their apps")?;
        add_snapshot_pictures(&conn).context("giving the visuals' snapshots their pictures")?;
        add_playlist_item_pid(&conn).context("keying the playlists' lines to their songs")?;
        add_scrobble_off(&conn)?;
        add_request_record(&conn)?;
        add_review_folder(&conn).context("keeping reviews by the copy that waited")?;
        words::add_heard_folder(&conn).context("keeping what was heard by the copy it was heard of")?;
        conn.execute_batch(scrobbles::SCHEMA).context("keeping the plays devices hand over")?;
        scrobbles::add_named(&conn).context("queueing plays the library does not know")?;
        add_answer_names(&conn)?;
        add_plays_followed(&conn)?;
        add_annotation_own(&conn).context("keeping one's own plays apart from followed ones")?;
        add_release_types_rule(&conn)?;
        words::add_album_complete_discs(&conn).context("keeping the discs an album's tracks are on")?;
        add_excluded_artists(&conn).context("keeping the artists excluded everywhere")?;
        labels::start(&conn).context("keeping the labels excluded everywhere")?;
        week_before_the_log(&conn).context("writing the week before the log from the last plays")?;
        // Last: the triggers read the tables as every step above leaves them (an older review table gains its folder above).
        offline::record_triggers(&conn).context("logging the records' views' changes")?;
        let short = conn.query_row("SELECT value FROM meta WHERE key = ?1", [SHORT_OF_SPACE], |r| r.get::<_, String>(0)).optional()?.as_deref() == Some(SHORT);
        Ok(Self {
            short: std::sync::atomic::AtomicBool::new(short),
            store: cratarr_core::db::Store::new(cratarr_domain::store::StoreName::Userdata, file, conn)?,
            starred: tokio::sync::broadcast::channel(64).0,
            preferences: tokio::sync::broadcast::channel(64).0,
            hidden: Mutex::default(),
            artists_for: tokio::sync::broadcast::channel(64).0,
            requests_changed: tokio::sync::broadcast::channel(64).0,
        })
    }

    /// Its writer held bare, for the tests alone (SE1 by type: every write goes through `self.store.write_blocking`).
    #[cfg(any(test, feature = "test-utils"))]
    #[track_caller]
    fn db(&self) -> cratarr_core::db::Writing<'_> {
        self.store.writer_for_tests()
    }

    /// One of its kept readers (SCENARIOS-ST1.2), for a long read beside the writer.
    #[track_caller]
    pub fn reader(&self) -> Result<cratarr_core::db::Reading<'_>> {
        self.store.reader_blocking("userdata")
    }

    /// Read-only from now on, as a disk gone read-only leaves it: nothing more is written (`PRAGMA query_only`).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn read_only_for_tests(&self) {
        self.db().execute_batch("PRAGMA query_only = ON").unwrap();
    }

    /// A value the user data remembers (`set_meta`). Blocking.
    /// Whether the server is short of space, as last kept: no store read (ST1.3).
    pub fn short_kept(&self) -> bool {
        self.short.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Whether the server is short of space, as `room::space` read it now.
    pub fn keep_short(&self, short: bool) {
        self.short.store(short, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        // SE2: the user data's meta here, made as the store, its file's owner.
        let _store = cratarr_core::db::owned::acting::<crate::Mark>();
        Ok(self.reader()?.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        // SE2: the user data's meta here, made as the store, its file's owner.
        let _store = cratarr_core::db::owned::acting::<crate::Mark>();
        self.store.write_blocking(|tx| Ok(tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![key, value])?))?;
        Ok(())
    }

    /// The highest record or artist id for life the user data names (`ids::highest_named`), 0 for none: with the JSON stores,
    /// what a fresh start of lost ids must number above. Blocking.
    pub fn top_named(&self) -> Result<i64> {
        let db = self.reader()?;
        let mut top = 0;
        for (table, column) in NAMING {
            let mut st = db.prepare(&format!("SELECT DISTINCT {column} FROM {table} WHERE {column} LIKE '%al-%' OR {column} LIKE '%ar-%'"))?;
            for text in st.query_map([], |r| r.get::<_, String>(0))? {
                top = top.max(cratarr_library::ids::highest_named(&text?));
            }
        }
        Ok(top)
    }

    /// Every artist the user data names by their id for life (`ids::artists_named`), wherever `NAMING` looks: a favourite, plays
    /// or a rating, what an import brought, their words, a preference, a related artist (RT01b: never forgotten while it does).
    /// Blocking.
    pub fn artists_named(&self) -> Result<std::collections::BTreeSet<i64>> {
        self.named_by("ar-", |text| cratarr_library::ids::artists_named(text).collect())
    }

    /// Every record the user data names by its id for life (`ids::records_named`), wherever `NAMING` looks: a heart, plays or a
    /// rating, its words and tags, a review, what an import brought (Z5: a record not had is never forgotten while it does, as an
    /// artist is not). Blocking.
    pub fn records_named(&self) -> Result<std::collections::BTreeSet<i64>> {
        self.named_by("al-", |text| cratarr_library::ids::records_named(text).collect())
    }

    /// Every label the user data names by its id for life (`ids::labels_named`), wherever `NAMING` looks: a heart, an Out entry, a
    /// preference, what changed when (LBL.9, T-DC3-33: a label is never forgotten while it does). Blocking.
    pub fn labels_named(&self) -> Result<std::collections::BTreeSet<i64>> {
        self.named_by("la-", |text| cratarr_library::ids::labels_named(text).collect())
    }

    /// The ids for life of one kind the user data names wherever `NAMING` looks, `prefix` theirs (`al-`, `ar-`), each value read
    /// by `read`.
    fn named_by(&self, prefix: &str, read: fn(&str) -> Vec<i64>) -> Result<std::collections::BTreeSet<i64>> {
        let db = self.reader()?;
        let mut named = std::collections::BTreeSet::new();
        for (table, column) in NAMING {
            let mut st = db.prepare(&format!("SELECT DISTINCT {column} FROM {table} WHERE {column} LIKE '%{prefix}%'"))?;
            for text in st.query_map([], |r| r.get::<_, String>(0))? {
                named.extend(read(&text?));
            }
        }
        Ok(named)
    }

    /// Every change of favourites from now on (`Starred`), whoever made it.
    pub fn subscribe_starred(&self) -> tokio::sync::broadcast::Receiver<Starred> {
        self.starred.subscribe()
    }

    /// Every artist an account's view of changes from now on, for that account alone (LVA.2).
    pub fn subscribe_artists_for(&self) -> tokio::sync::broadcast::Receiver<ArtistFor> {
        self.artists_for.subscribe()
    }

    /// `WEEK_BEFORE_THE_LOG` over a test's own rows: the file has run it at its open, before they were there.
    #[cfg(any(test, feature = "test-utils"))]
    fn backfill_week(&self) -> Result<()> {
        // SE2: listening's plays written here, made as listening.
        let _listening = cratarr_core::db::owned::acting::<cratarr_core::db::marks::Listening>();
        Ok(self.store.write_blocking(|tx| Ok(tx.execute_batch(WEEK_BEFORE_THE_LOG)?))?)
    }

    /// Everything keyed to a song follows its persistent key to its new song id (the catalogue was rebuilt; COU.9, T-COU-19): its
    /// annotations (plays, hearts, stars, ratings), what imports brought in, its bookmarks, its play history and the playlist lines on
    /// it. `moves` is (persistent key, song id now). A key two songs have moves no row to either: each such row is counted
    /// (T-COU-18). Ids are for life, so what lies on one of `songs`, the ids of tracks alive, listed or away with their library, stays.
    /// Where the new id has rows of its own, the old id's fold into them by each table's rule (`moved::follow_songs`, 0101).
    pub fn follow_pids(&self, moves: &[(String, String)], songs: &std::collections::HashSet<String>) -> Result<Followed> {
        let mut to: std::collections::HashMap<&str, Option<&str>> = std::collections::HashMap::new();
        for (pid, item) in moves {
            to.entry(pid.as_str()).and_modify(|now| *now = now.filter(|n| *n == item.as_str())).or_insert(Some(item.as_str()));
        }
        self.store.write_blocking(|tx| {
            let mut apart = 0;
            // Where each old id goes, by the keys its rows carry: (old id, new id), once per table that names it.
            let mut found: Vec<(String, String)> = Vec::new();
            for (table, column, of_songs) in [
                ("annotation", "item", " AND kind = 'song'"),
                ("imported", "item", " AND kind = 'song'"),
                ("bookmark", "item", ""),
                ("plays", "song", ""),
                ("playlist_item", "track", ""),
            ] {
                // SE2 (Q1): each table's rows as its owner's.
                let _owner = cratarr_core::db::owned::acting_for(table);
                let mut rows = tx.prepare_cached(&format!("SELECT DISTINCT pid, {column} FROM {table} WHERE pid IS NOT NULL AND {column} IS NOT NULL{of_songs}"))?;
                let rows: Vec<(String, String)> = rows.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
                for (pid, item) in rows.into_iter().filter(|(_, item)| !songs.contains(item)) {
                    match to.get(pid.as_str()) {
                        Some(Some(now)) if *now != item.as_str() => found.push((item, now.to_string())),
                        Some(None) => apart += 1,
                        _ => {}
                    }
                }
            }
            // An old id goes to the one new id its rows' keys name; named two ways, it goes to neither and is counted (T-COU-18).
            let mut to_new: std::collections::HashMap<&str, Option<&str>> = std::collections::HashMap::new();
            for (old, new) in &found {
                to_new.entry(old.as_str()).and_modify(|to| *to = to.filter(|t| *t == new.as_str())).or_insert(Some(new.as_str()));
            }
            apart += found.iter().filter(|(old, _)| to_new[old.as_str()].is_none()).count();
            let pairs: std::collections::HashMap<String, String> =
                to_new.into_iter().filter_map(|(old, new)| Some((old.to_string(), new?.to_string()))).collect();
            let moved = moved::follow_songs(tx, &pairs)? as usize;
            Ok(Followed { moved, apart })
        })
    }

    /// The rows on each song carry its persistent key now (T-COU-6): at every build, so a handover (Replace's take-over, a better
    /// copy, a track back) gives the rows on a track its key, and a fresh start finds them by it. `keys` is (persistent key, song id).
    /// How many rows took a new key.
    pub fn carry_pids(&self, keys: &[(String, String)]) -> Result<usize> {
        self.store.write_blocking(|tx| {
            tx.execute_batch("CREATE TEMP TABLE IF NOT EXISTS song_keys (song TEXT PRIMARY KEY, pid TEXT NOT NULL) WITHOUT ROWID; DELETE FROM temp.song_keys;")?;
            {
                let mut put = tx.prepare_cached("INSERT OR REPLACE INTO temp.song_keys (song, pid) VALUES (?1, ?2)")?;
                for (pid, song) in keys {
                    put.execute(params![song, pid])?;
                }
            }
            let mut n = 0;
            for (table, column, of_songs) in [("annotation", "item", " AND kind = 'song'"), ("imported", "item", " AND kind = 'song'"), ("bookmark", "item", ""), ("plays", "song", ""), ("playlist_item", "track", "")] {
                // SE2 (Q1): each table's rows as its owner's.
                let _owner = cratarr_core::db::owned::acting_for(table);
                n += tx.execute(
                    &format!(
                        "UPDATE {table} SET pid = (SELECT k.pid FROM temp.song_keys k WHERE k.song = {table}.{column})
                          WHERE {column} IN (SELECT song FROM temp.song_keys){of_songs}
                            AND pid IS NOT (SELECT k.pid FROM temp.song_keys k WHERE k.song = {table}.{column})"
                    ),
                    [],
                )?;
            }
            tx.execute_batch("DELETE FROM temp.song_keys;")?;
            Ok(n)
        })
    }
}

mod parts;
pub use self::parts::annotations::{Ended, Heard, Logged, Kind, Annotation, Imported, Undone, ImportKey, ImportChange, Review};
pub use self::parts::account::{AppQueue, Bookmark};
pub use self::parts::visuals::{Snapshot, Thumb, Learned, Rating};
pub use self::parts::discover::Answer;
pub use self::parts::exclusions::{AnnotationRow, UserJoined, ExcludedArtist};
pub use self::parts::scrobbles::{Queued, ScrobbleTarget};
pub use self::parts::library_facts::RELEASE_TYPES_RULE;
pub use self::parts::requests::Request;
pub use self::parts::requests::RequestsChanged;
pub use self::parts::bandcamp_found::is_mbid;
use self::parts::annotations::NO_FOLDER;

#[cfg(test)]
mod tests {
    use super::*;

    /// 0101: what the user data remembers, and where it names tracks (a fresh start's report and its floor).
    #[test]
    fn it_remembers_and_finds_where_it_names_tracks() {
        let u = UserData::open(None).unwrap();
        assert_eq!(u.meta("catalogue").unwrap(), None);
        u.set_meta("catalogue", "g1").unwrap();
        assert_eq!(u.meta("catalogue").unwrap().as_deref(), Some("g1"));
        {
            let db = u.db();
            db.execute("INSERT INTO annotation (user, item, kind) VALUES ('a', 'tr-7', 'song'), ('a', 'al-x', 'album')", []).unwrap();
            db.execute("INSERT INTO app_queue (user, client, songs, changed) VALUES ('a', 'p', 'tr-3,tr-40', 0)", []).unwrap();
        }
        let (rows, top) = u.track_references().unwrap();
        assert_eq!(rows, vec![("annotation", 1), ("app_queue", 1)], "an album's id is no track's");
        assert_eq!(top, 40);
    }

    /// CR3: every kind of place an album id for life is written, so none is left to name another album after a fresh start.
    #[test]
    fn the_highest_album_id_is_found_wherever_the_user_data_names_one() {
        let u = UserData::open(None).unwrap();
        assert_eq!(u.top_named().unwrap(), 0);
        let named = |sql: &str, top: i64| {
            u.db().execute(sql, []).unwrap();
            assert_eq!(u.top_named().unwrap(), top, "{sql}");
        };
        named("INSERT INTO annotation (user, item, kind) VALUES ('a', 'al-5vcUvYmuWJAgyxLXEUmaPz', 'album')", 0);
        named("INSERT INTO annotation (user, item, kind) VALUES ('a', 'al-12', 'album')", 12);
        named("INSERT INTO album_tags (album, tag, at) VALUES ('al-20', 't', 0)", 20);
        named("INSERT INTO record_overrides (album, field, value, at) VALUES ('al-30', 'year', '1', 0)", 30);
        named("INSERT INTO release_types (key, secondary, at) VALUES ('dc:al-40', '', 0)", 40);
        named("INSERT INTO words_asked (subject, source, at, ok) VALUES ('album:al-50', 's', 0, 1)", 50);
        named("INSERT INTO change_at (account, kind, item, at) VALUES ('a', 'favourite', 'album:cratarr/al-60', 0)", 60);
        named("INSERT INTO annotation (user, item, kind) VALUES ('a', 'ar-70', 'artist')", 70);
        named(r#"INSERT INTO related_artists (artist, at, found) VALUES ('mbid', 0, '{"artists":[{"id":"ar-80"}]}')"#, 80);
    }

    #[test]
    fn discogs_genres_and_covers_are_kept_and_an_album_without_any_waits() {
        let u = UserData::open(None).unwrap();
        u.set_discogs_genres(&[("al-1".into(), vec!["Electronic".into(), "Dub".into()]), ("al-2".into(), Vec::new())], 100).unwrap();
        assert_eq!(u.discogs_genres().unwrap(), [("al-1".to_string(), vec!["Electronic".to_string(), "Dub".to_string()])].into());
        assert_eq!(u.discogs_genres_asked(200).unwrap(), ["al-1".to_string()].into(), "one without genres asked again later");
        u.set_rg_cover("rg-1", None, 5).unwrap();
        assert_eq!(u.rg_cover("rg-1").unwrap(), Some((5, None)));
        assert_eq!(u.rg_cover("rg-2").unwrap(), None);
    }

    #[test]
    fn tracking_off_reads_no_plays_and_deleting_the_history_keeps_what_was_said() {
        let u = UserData::open(None).unwrap();
        assert!(u.tracking(&AccountId::from_raw("me")), "on unless set off");
        u.count_play(&AccountId::from_raw("me"), ("tr-1", "p1"), "al-1", &[], 100).unwrap();
        u.count_play(&AccountId::from_raw("me"), ("tr-2", "p2"), "al-1", &[], 200).unwrap();
        u.set_starred(&AccountId::from_raw("me"), Kind::Song, &["tr-2".to_string()], true).unwrap();
        assert_eq!(u.heard_since(&AccountId::from_raw("me"), 0).unwrap().len(), 2);
        u.put_settings(&AccountId::from_raw("me"), 0, &serde_json::json!({ "tracking": false })).unwrap().ok().unwrap();
        assert!(!u.tracking(&AccountId::from_raw("me")));
        assert!(u.heard_since(&AccountId::from_raw("me"), 0).unwrap().is_empty());
        assert!(u.used(&AccountId::from_raw("me"), Kind::Song).unwrap().values().all(|a| a.play_count == 0), "no counts read");
        assert_eq!(u.forget_history(&AccountId::from_raw("me")).unwrap(), 2);
        assert_eq!(u.starred(&AccountId::from_raw("me"), Kind::Song).unwrap(), ["tr-2".to_string()], "the favourite stays");
        let (version, _) = u.settings_of(&AccountId::from_raw("me")).unwrap();
        u.put_settings(&AccountId::from_raw("me"), version, &serde_json::json!({ "tracking": true })).unwrap().ok().unwrap();
        assert!(u.heard_since(&AccountId::from_raw("me"), 0).unwrap().is_empty(), "the history gone");
    }

    #[test]
    fn release_types_are_kept_by_their_key_and_one_without_a_type_waits() {
        let u = UserData::open(None).unwrap();
        u.set_release_types(&[("mb:a".into(), Some("ep".into()), vec!["live".into()]), ("mb:b".into(), None, Vec::new()), ("dc:al-1".into(), Some("single".into()), Vec::new())], 100).unwrap();
        let all = u.release_types().unwrap();
        assert_eq!(all.get("mb:a"), Some(&(Some("ep".to_string()), vec!["live".to_string()])));
        assert!(!all.contains_key("mb:b"), "nothing known");
        assert_eq!(u.release_types_asked("mb:", 200).unwrap(), ["a".to_string()].into(), "b asked again after a while");
        assert_eq!(u.release_types_asked("mb:", 50).unwrap().len(), 2);
        assert_eq!(u.release_types_asked("dc:", 50).unwrap(), ["al-1".to_string()].into());
    }

    #[test]
    fn release_types_an_older_rule_found_are_asked_again_where_the_rule_changed_and_kept_until_then() {
        let u = UserData::open(None).unwrap();
        let found: [(String, Option<String>, Vec<String>); 3] = [
            ("mb:ep".into(), Some("ep".into()), Vec::new()),
            ("mb:album".into(), Some("album".into()), Vec::new()),
            ("dc:al-1".into(), Some("single".into()), Vec::new()),
        ];
        u.set_release_types(&found, 100).unwrap();
        u.db().execute("UPDATE release_types SET rule = 1", []).unwrap();
        assert!(u.release_types_asked("mb:", 0).unwrap().is_empty(), "every one of MusicBrainz's asked again (an edition kept an album)");
        assert_eq!(u.release_types_asked("dc:", 0).unwrap().len(), 1, "Discogs' as rule 1 found them");
        u.db().execute("UPDATE release_types SET rule = 0", []).unwrap();
        assert!(u.release_types_asked("dc:", 0).unwrap().is_empty(), "Discogs' before rule 1 asked again");
        assert_eq!(u.release_types().unwrap().get("dc:al-1"), Some(&(Some("single".to_string()), Vec::new())), "kept until then");
        u.set_release_types(&found, 200).unwrap();
        assert_eq!(u.release_types_asked("mb:", 0).unwrap().len(), 2, "asked by this rule: done");
        assert_eq!(u.release_types_asked("dc:", 0).unwrap().len(), 1);
    }

    #[test]
    fn original_years_are_kept_and_a_release_without_one_waits() {
        let u = UserData::open(None).unwrap();
        u.set_original_years(&[("rel-a".into(), Some(2008)), ("rel-b".into(), None)], 100).unwrap();
        assert_eq!(u.original_years().unwrap(), [("rel-a".to_string(), 2008)].into());
        let asked = |since| u.original_years_asked(since).unwrap().into_iter().collect::<std::collections::BTreeSet<_>>();
        assert_eq!(asked(50), ["rel-a".to_string(), "rel-b".to_string()].into());
        assert_eq!(asked(200), ["rel-a".to_string()].into(), "one MusicBrainz knew no year for, asked again later");
    }

    #[test]
    fn play_stats_are_a_users_count_and_last_play() {
        let u = UserData::open(None).unwrap();
        u.count_play(&AccountId::from_raw("me"), ("tr-1", "pid1"), "al-1", &[], 100).unwrap();
        u.count_play(&AccountId::from_raw("me"), ("tr-1", "pid1"), "al-1", &[], 200).unwrap();
        let s = u.play_stats(&AccountId::from_raw("me"), &["tr-1".to_string(), "tr-2".to_string()]).unwrap();
        assert_eq!(s.get("tr-1"), Some(&(2, Some(200))));
        assert!(!s.contains_key("tr-2"), "never played");
    }

    #[test]
    fn every_track_heard_is_logged_once_and_only_a_counted_one_counts() {
        let u = UserData::open(None).unwrap();
        assert_eq!(u.heard_from(&AccountId::from_raw("me")).unwrap(), None, "the log starts empty");
        let skip = Heard { ended: Ended::Skipped, counts: false, heard_secs: Some(12.0), length_secs: Some(240.0), event: Some("e1".into()), ..Heard::counted(100) };
        assert!(u.record(&AccountId::from_raw("me"), ("tr-1", "pid1"), "al-1", &[], &skip).unwrap());
        assert!(!u.record(&AccountId::from_raw("me"), ("tr-1", "pid1"), "al-1", &[], &skip).unwrap(), "the same report again: one row");
        u.count_play(&AccountId::from_raw("me"), ("tr-2", "pid2"), "al-1", &[], 200).unwrap();
        let log = u.heard_since(&AccountId::from_raw("me"), 0).unwrap();
        assert_eq!(log.iter().map(|l| (l.song.as_str(), l.ended, l.counted)).collect::<Vec<_>>(), [("tr-1", Ended::Skipped, false), ("tr-2", Ended::Finished, true)]);
        assert_eq!(log[0].heard_secs, Some(12.0));
        let s = u.play_stats(&AccountId::from_raw("me"), &["tr-1".to_string(), "tr-2".to_string()]).unwrap();
        assert!(!s.contains_key("tr-1"), "a skip is no play");
        assert_eq!(s.get("tr-2"), Some(&(1, Some(200))));
        assert_eq!(u.heard_from(&AccountId::from_raw("me")).unwrap(), Some(100));
        let imported = Heard { counts: false, context: Some("listenbrainz".into()), event: Some("lb".into()), ..Heard::counted(10) };
        u.record(&AccountId::from_raw("me"), ("tr-1", "pid1"), "al-1", &[], &imported).unwrap();
        assert_eq!(u.heard_from(&AccountId::from_raw("me")).unwrap(), Some(100), "an import's older rows are no live history");
        assert!(u.heard_since(&AccountId::from_raw("me"), 150).unwrap().len() == 1 && u.heard_since(&AccountId::from_raw("you"), 0).unwrap().is_empty());
    }

    /// The owner, 2026-12-20 ("Count, scrobble past floor"): a play cut short by a tap after a second counts in the history, as
    /// played for the time it got (2026-11-02), but is not scrobbled; one heard past the services' floor is. Red first: both went.
    #[test]
    fn a_play_cut_after_a_second_counts_but_never_scrobbles() {
        let u = UserData::open(None).unwrap();
        let me = AccountId::from_raw("me");
        u.set_scrobble_target(&me, "listenbrainz", "me", "{}").unwrap();
        let cut = Heard { event: Some("c1".into()), heard_secs: Some(1.0), length_secs: Some(209.0), ended: Ended::Stopped, ..Heard::counted(500) };
        assert!(u.record(&me, ("tr-1", "pid1"), "al-1", &[], &cut).unwrap());
        assert_eq!(u.heard_since(&me, 0).unwrap().iter().map(|l| l.counted).collect::<Vec<_>>(), [true], "counted in the history");
        assert!(u.due_scrobbles(i64::MAX, 10).unwrap().is_empty(), "never scrobbled");
        let heard = Heard { event: Some("c2".into()), heard_secs: Some(120.0), length_secs: Some(209.0), ended: Ended::Stopped, ..Heard::counted(800) };
        assert!(u.record(&me, ("tr-1", "pid1"), "al-1", &[], &heard).unwrap());
        assert_eq!(u.due_scrobbles(i64::MAX, 10).unwrap().len(), 1, "heard past half: scrobbled");
    }

    #[test]
    fn a_play_heard_while_following_is_logged_sent_and_counted_but_not_as_ones_own() {
        let u = UserData::open(None).unwrap();
        u.set_scrobble_target(&AccountId::from_raw("me"), "listenbrainz", "me", "{}").unwrap();
        let along = Heard { event: Some("f1".into()), followed: true, ..Heard::counted(500) };
        assert!(u.record(&AccountId::from_raw("me"), ("tr-1", "pid1"), "al-1", &["ar-1".to_string()], &along).unwrap());
        let log = u.heard_since(&AccountId::from_raw("me"), 0).unwrap();
        assert_eq!(log.iter().map(|l| (l.song.as_str(), l.counted, l.followed)).collect::<Vec<_>>(), [("tr-1", true, true)], "in the history");
        assert_eq!(u.due_scrobbles(i64::MAX, 10).unwrap().len(), 1, "scrobbled");
        assert_eq!(u.play_stats(&AccountId::from_raw("me"), &["tr-1".to_string()]).unwrap().get("tr-1"), Some(&(1, Some(500))), "counted on the song");
        let counts = |kind, item: &str| {
            let a = u.get(&AccountId::from_raw("me"), kind, &[item.to_string()]).unwrap().remove(item).unwrap_or_default();
            (a.play_count, a.play_date, a.own_count, a.own_date)
        };
        for (kind, item) in [(Kind::Song, "tr-1"), (Kind::Album, "al-1"), (Kind::Artist, "ar-1")] {
            assert_eq!(counts(kind, item), (1, Some(500), 0, None), "{item}: in the play count, not one's own");
        }
        assert!(u.own_song_plays(&AccountId::from_raw("me")).unwrap().is_empty(), "nothing played as one's own");
        // One's own play adds to both; the followed one stays out of the own count and its date.
        u.count_play(&AccountId::from_raw("me"), ("tr-1", "pid1"), "al-1", &["ar-1".to_string()], 400).unwrap();
        assert_eq!(counts(Kind::Song, "tr-1"), (2, Some(500), 1, Some(400)));
        assert_eq!(counts(Kind::Artist, "ar-1"), (2, Some(500), 1, Some(400)));
        assert_eq!(u.own_song_plays(&AccountId::from_raw("me")).unwrap().get("tr-1"), Some(&(1, Some(400))));
        u.count_play(&AccountId::from_raw("me"), ("tr-2", "pid2"), "al-1", &[], 600).unwrap();
        assert!(!u.heard_since(&AccountId::from_raw("me"), 0).unwrap()[2].followed);
        assert_eq!(counts(Kind::Song, "tr-2"), (1, Some(600), 1, Some(600)), "one's own: both");
        assert_eq!(u.forget_history(&AccountId::from_raw("me")).unwrap(), 3);
        assert!(u.get(&AccountId::from_raw("me"), Kind::Song, &["tr-1".into()]).unwrap().is_empty(), "both counts gone with the history");
    }

    #[test]
    fn counts_from_before_are_ones_own() {
        let dir = std::env::temp_dir().join(format!("cratarr-own-counts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("u.db");
        let _ = std::fs::remove_file(&file);
        // The annotation table as it was before one's own plays were kept apart.
        let old = Connection::open(&file).unwrap();
        old.execute_batch(
            "CREATE TABLE annotation (
               user TEXT NOT NULL, item TEXT NOT NULL, kind TEXT NOT NULL, pid TEXT,
               play_count INTEGER NOT NULL DEFAULT 0, play_date INTEGER, rating INTEGER NOT NULL DEFAULT 0,
               starred INTEGER NOT NULL DEFAULT 0, starred_at INTEGER,
               PRIMARY KEY (user, item, kind)) WITHOUT ROWID;
             INSERT INTO annotation (user, item, kind, pid, play_count, play_date) VALUES ('me', 'tr-1', 'song', 'p1', 5, 300);
             INSERT INTO annotation (user, item, kind, rating) VALUES ('me', 'al-1', 'album', 4);",
        )
        .unwrap();
        drop(old);
        let u = UserData::open(Some(&file)).unwrap();
        let a = &u.get(&AccountId::from_raw("me"), Kind::Song, &["tr-1".into()]).unwrap()["tr-1"];
        assert_eq!((a.play_count, a.play_date, a.own_count, a.own_date), (5, Some(300), 5, Some(300)), "filled from the counts");
        let b = &u.get(&AccountId::from_raw("me"), Kind::Album, &["al-1".into()]).unwrap()["al-1"];
        assert_eq!((b.own_count, b.own_date, b.rating), (0, None, 4));
        // Opened again after a followed play: nothing filled twice.
        let along = Heard { event: Some("f1".into()), followed: true, ..Heard::counted(400) };
        u.record(&AccountId::from_raw("me"), ("tr-1", "p1"), "al-1", &[], &along).unwrap();
        drop(u);
        let u = UserData::open(Some(&file)).unwrap();
        let a = &u.get(&AccountId::from_raw("me"), Kind::Song, &["tr-1".into()]).unwrap()["tr-1"];
        assert_eq!((a.play_count, a.play_date, a.own_count, a.own_date), (6, Some(400), 5, Some(300)));
        drop(u);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_week_before_the_log_is_written_once_from_the_last_plays_and_counted_nothing_again() {
        let u = UserData::open(None).unwrap();
        let day = 86_400;
        let first = 30 * day;
        // Last plays: one in the week before the log, one before that, one after the log began (told by a player too).
        u.count_play(&AccountId::from_raw("me"), ("tr-1", "pid1"), "al-1", &[], first - 2 * day).unwrap();
        u.count_play(&AccountId::from_raw("me"), ("tr-2", "pid2"), "al-1", &[], first - 9 * day).unwrap();
        u.db().execute("DELETE FROM plays", []).unwrap();
        let told = Heard { event: Some("e1".into()), ..Heard::counted(first) };
        u.record(&AccountId::from_raw("me"), ("tr-3", "pid3"), "al-1", &[], &told).unwrap();
        u.backfill_week().unwrap();
        u.backfill_week().unwrap();
        let log = u.heard_since(&AccountId::from_raw("me"), 0).unwrap();
        assert_eq!(log.iter().map(|l| (l.song.as_str(), l.at, l.context.as_deref())).collect::<Vec<_>>(), [("tr-1", first - 2 * day, Some("backfill:annotation")), ("tr-3", first, None)], "once, only the week before");
        assert!(log[0].counted && log[0].ended == Ended::Finished);
        assert_eq!(u.heard_from(&AccountId::from_raw("me")).unwrap(), Some(first), "the log as told still begins with the player's row");
        let s = u.play_stats(&AccountId::from_raw("me"), &["tr-1".to_string()]).unwrap();
        assert_eq!(s.get("tr-1"), Some(&(1, Some(first - 2 * day))), "counted nothing again");
    }

    #[test]
    fn the_albums_used_are_those_played_or_rated() {
        let u = UserData::open(None).unwrap();
        u.count_play(&AccountId::from_raw("me"), ("tr-1", "pid1"), "al-1", &[], 100).unwrap();
        u.set_rating(&AccountId::from_raw("me"), Kind::Album, "al-2", 4).unwrap();
        let mut told = u.subscribe_starred();
        u.set_starred(&AccountId::from_raw("me"), Kind::Album, &["al-3".to_string()], true).unwrap();
        // Every change told, whoever made it (the live channel passes it on to the account's pages).
        assert_eq!(told.try_recv().unwrap(), Starred { user: AccountId::from_raw("me"), kind: "album", items: vec!["al-3".into()], on: true });
        let used = u.used(&AccountId::from_raw("me"), Kind::Album).unwrap();
        assert_eq!((used["al-1"].play_count, used["al-1"].play_date, used["al-1"].rating), (1, Some(100), 0));
        assert_eq!((used["al-2"].play_count, used["al-2"].rating), (0, 4));
        assert!(!used.contains_key("al-3"), "only starred: not used");
        assert!(u.used(&AccountId::from_raw("you"), Kind::Album).unwrap().is_empty(), "per user");
    }

    #[test]
    fn stars_keep_their_first_time_and_go_on_unstar() {
        let u = UserData::open(None).unwrap();
        let ids = vec!["tr-1".to_string()];
        u.set_starred(&AccountId::from_raw("me"), Kind::Song, &ids, true).unwrap();
        let first = u.get(&AccountId::from_raw("me"), Kind::Song, &ids).unwrap()["tr-1"].starred_at;
        assert!(first.is_some());
        u.set_starred(&AccountId::from_raw("me"), Kind::Song, &ids, true).unwrap();
        assert_eq!(u.get(&AccountId::from_raw("me"), Kind::Song, &ids).unwrap()["tr-1"].starred_at, first);
        assert_eq!(u.starred(&AccountId::from_raw("me"), Kind::Song).unwrap(), ids);
        u.set_starred(&AccountId::from_raw("me"), Kind::Song, &ids, false).unwrap();
        assert!(u.starred(&AccountId::from_raw("me"), Kind::Song).unwrap().is_empty());
        assert!(u.get(&AccountId::from_raw("you"), Kind::Song, &ids).unwrap().is_empty(), "per user");
    }

    #[test]
    fn a_play_counts_on_song_album_and_artists() {
        let u = UserData::open(None).unwrap();
        u.count_play(&AccountId::from_raw("me"), ("tr-1", "pid1"), "al-x", &["ar-a".into()], 100).unwrap();
        u.count_play(&AccountId::from_raw("me"), ("tr-1", "pid1"), "al-x", &["ar-a".into()], 50).unwrap();
        let song = &u.get(&AccountId::from_raw("me"), Kind::Song, &["tr-1".into()]).unwrap()["tr-1"];
        assert_eq!((song.play_count, song.play_date), (2, Some(100)), "the latest play stays the last played");
        assert_eq!(u.get(&AccountId::from_raw("me"), Kind::Album, &["al-x".into()]).unwrap()["al-x"].play_count, 2);
        assert_eq!(u.get(&AccountId::from_raw("me"), Kind::Artist, &["ar-a".into()]).unwrap()["ar-a"].play_count, 2);
    }

    #[test]
    fn the_panels_album_hearts_become_album_stars() {
        let dir = std::env::temp_dir().join(format!("cratarr-hearts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("u.db");
        let _ = std::fs::remove_file(&file);
        let u = UserData::open(Some(&file)).unwrap();
        u.set_starred(&AccountId::from_raw("me"), Kind::Song, &["al-x".into(), "tr-1".into()], true).unwrap();
        u.set_starred(&AccountId::from_raw("me"), Kind::Song, &["al-y".into()], true).unwrap();
        u.set_starred(&AccountId::from_raw("me"), Kind::Album, &["al-y".into()], true).unwrap();
        drop(u);
        let u = UserData::open(Some(&file)).unwrap();
        let mut albums = u.starred(&AccountId::from_raw("me"), Kind::Album).unwrap();
        albums.sort();
        assert_eq!(albums, ["al-x", "al-y"]);
        assert_eq!(u.starred(&AccountId::from_raw("me"), Kind::Song).unwrap(), ["tr-1"]);
        drop(u);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn data_follows_a_song_to_its_new_id() {
        let u = UserData::open(None).unwrap();
        u.count_play(&AccountId::from_raw("me"), ("tr-1", "pid1"), "al-x", &[], 100).unwrap();
        assert_eq!(u.follow_pids(&[("pid1".into(), "tr-9".into())], &Default::default()).unwrap(), Followed { moved: 1, apart: 0 });
        assert_eq!(u.get(&AccountId::from_raw("me"), Kind::Song, &["tr-9".into()]).unwrap()["tr-9"].play_count, 1);
    }

    /// Changed by design (COU.9, T-COU-18): a key two songs have moves no row to either, counted; before, to the first song.
    #[test]
    fn a_key_two_songs_have_moves_nothing_and_is_counted() {
        let u = UserData::open(None).unwrap();
        u.count_play(&AccountId::from_raw("me"), ("tr-1", "pid1"), "al-x", &[], 100).unwrap();
        let both = [("pid1".to_string(), "tr-5".to_string()), ("pid1".to_string(), "tr-8".to_string())];
        let followed = u.follow_pids(&both, &Default::default()).unwrap();
        assert_eq!(followed.moved, 0, "moved to neither");
        assert!(followed.apart > 0, "counted");
        assert_eq!(u.get(&AccountId::from_raw("me"), Kind::Song, &["tr-1".into()]).unwrap()["tr-1"].play_count, 1, "left where it was");
        assert!(!u.get(&AccountId::from_raw("me"), Kind::Song, &["tr-5".into(), "tr-8".into()]).unwrap().values().any(|a| a.play_count > 0));
    }

    /// COU.9 with 0101's fold: where the new id already has rows of its own, the old id's fold into them by each table's rule,
    /// and none stays on the old id.
    #[test]
    fn rows_following_a_song_to_a_new_id_with_its_own_fold_into_them() {
        let u = UserData::open(None).unwrap();
        let me = AccountId::from_raw("me");
        u.count_play(&me, ("tr-1", "p"), "al-x", &[], 100).unwrap();
        u.count_play(&me, ("tr-1", "p"), "al-x", &[], 200).unwrap();
        u.set_starred(&me, Kind::Song, &["tr-1".into()], true).unwrap();
        u.set_bookmark(&me, "tr-1", Some("p"), 5_000, "", None).unwrap();
        u.count_play(&me, ("tr-9", "p"), "al-x", &[], 300).unwrap();
        u.set_bookmark(&me, "tr-9", Some("p"), 9_000, "", None).unwrap();
        u.follow_pids(&[("p".into(), "tr-9".into())], &std::collections::HashSet::from(["tr-9".to_string()])).unwrap();
        let a = u.get(&me, Kind::Song, &["tr-1".into(), "tr-9".into()]).unwrap();
        assert!(!a.contains_key("tr-1"), "no annotation left on the old id: {a:?}");
        assert_eq!((a["tr-9"].play_count, a["tr-9"].play_date, a["tr-9"].starred_at.is_some()), (3, Some(300), true), "plays added up, the later date, the star kept");
        let marks: Vec<String> = u.bookmarks(&me).unwrap().into_iter().map(|b| b.item).collect();
        assert_eq!(marks, ["tr-9"], "one bookmark, on the new id");
    }

    fn key() -> ImportKey<'static> {
        static ME: std::sync::LazyLock<AccountId> = std::sync::LazyLock::new(|| AccountId::from_raw("me"));
        ImportKey { account: &ME, source: "jellyfin", server_user: "u1" }
    }

    #[test]
    fn imported_plays_add_to_the_song_its_album_and_artists_and_are_remembered() {
        let u = UserData::open(None).unwrap();
        u.count_play(&AccountId::from_raw("me"), ("tr-1", "p"), "al-x", &["ar-a".into()], 500).unwrap();
        let change = ImportChange {
            kind: Kind::Song,
            item: "tr-1".into(),
            pid: Some("p".into()),
            add_plays: 7,
            played: Some(100),
            album: Some("al-x".into()),
            artists: vec!["ar-a".into()],
            star: Some((true, Some(5))),
            rating: Some(4),
            now: Imported { server_item: Some("s1".into()), plays: 7, played: Some(100), starred: true, rating: 4 },
        };
        u.apply_import(key(), &[change.clone()]).unwrap();
        let a = &u.get(&AccountId::from_raw("me"), Kind::Song, &["tr-1".into()]).unwrap()["tr-1"];
        assert_eq!((a.play_count, a.play_date, a.starred_at, a.rating), (8, Some(500), Some(5), 4), "added to Cratarr's own play");
        assert_eq!((a.own_count, a.own_date), (8, Some(500)), "imported plays are one's own");
        assert_eq!(u.get(&AccountId::from_raw("me"), Kind::Album, &["al-x".into()]).unwrap()["al-x"].play_count, 8);
        let artist = &u.get(&AccountId::from_raw("me"), Kind::Artist, &["ar-a".into()]).unwrap()["ar-a"];
        assert_eq!((artist.play_count, artist.own_count), (8, 8));
        assert_eq!(u.imported(key(), Kind::Song, &["tr-1".into(), "tr-2".into()]).unwrap(), [("tr-1".to_string(), change.now.clone())].into());
        assert_eq!(u.imported_starred(key(), Kind::Song).unwrap(), vec![("tr-1".to_string(), change.now.clone())]);
        let other = ImportKey { account: &AccountId::from_raw("you"), ..key() };
        assert!(u.imported(other, Kind::Song, &["tr-1".into()]).unwrap().is_empty(), "per Cratarr account");
        // Unstarring takes the star and its time away; a later star gets the time given.
        let off = ImportChange { star: Some((false, None)), add_plays: 0, played: None, rating: None, ..change.clone() };
        u.apply_import(key(), &[off]).unwrap();
        assert_eq!(u.get(&AccountId::from_raw("me"), Kind::Song, &["tr-1".into()]).unwrap()["tr-1"].starred_at, None);
        // The record follows the song to a new id with its annotation.
        u.follow_pids(&[("p".into(), "tr-9".into())], &Default::default()).unwrap();
        assert!(u.imported(key(), Kind::Song, &["tr-9".into()]).unwrap().contains_key("tr-9"));
        assert_eq!(u.get(&AccountId::from_raw("me"), Kind::Song, &["tr-9".into()]).unwrap()["tr-9"].play_count, 8);
    }

    #[test]
    fn an_import_undone_takes_back_its_plays_stars_and_ratings_where_they_are_still_its_own() {
        let u = UserData::open(None).unwrap();
        u.count_play(&AccountId::from_raw("me"), ("tr-1", "p"), "al-x", &["ar-a".into()], 500).unwrap();
        let change = |item: &str, star: bool, rating: u8| ImportChange {
            kind: Kind::Song,
            item: item.into(),
            pid: None,
            add_plays: 7,
            played: Some(100),
            album: Some("al-x".into()),
            artists: vec!["ar-a".into()],
            star: Some((star, Some(5))),
            rating: Some(rating),
            now: Imported { server_item: Some("s".into()), plays: 7, played: Some(100), starred: star, rating },
        };
        u.apply_import(key(), &[change("tr-1", true, 4), change("tr-2", true, 3)]).unwrap();
        // Since the import: tr-2's rating changed in Cratarr, so it stays.
        u.apply_import(key(), &[ImportChange { add_plays: 0, played: None, star: None, rating: Some(5), now: Imported { rating: 3, ..change("tr-2", true, 3).now }, ..change("tr-2", true, 3) }]).unwrap();
        let undone = u.undo_import(key(), |_| Some(("al-x".into(), vec!["ar-a".into()]))).unwrap();
        assert_eq!(undone, Undone { items: 2, plays: 14, unstarred: 2, unrated: 1 });
        let get = |kind, item: &str| u.get(&AccountId::from_raw("me"), kind, &[item.to_string()]).unwrap().remove(item).unwrap_or_default();
        assert_eq!((get(Kind::Song, "tr-1").play_count, get(Kind::Song, "tr-1").rating), (1, 0), "Cratarr's own play stays");
        assert_eq!(get(Kind::Song, "tr-1").own_count, 1, "and as one's own");
        assert_eq!(get(Kind::Song, "tr-2").rating, 5, "a rating changed since is the user's");
        assert_eq!((get(Kind::Album, "al-x").play_count, get(Kind::Artist, "ar-a").play_count), (1, 1));
        assert_eq!((get(Kind::Album, "al-x").own_count, get(Kind::Artist, "ar-a").own_count), (1, 1));
        assert!(get(Kind::Song, "tr-1").starred_at.is_none());
        assert!(u.imported(key(), Kind::Song, &["tr-1".into()]).unwrap().is_empty(), "forgotten: the next import starts afresh");
    }

    /// SE1 (a write that isn't atomic in effect): an import of the same key landing between the undo's read and its transaction
    /// (`groups` asks the library there, outside the writer) is never forgotten unundone: its plays are taken back, or its row
    /// is kept for a later undo. RED before the fix: the undo deletes every row of the key, the new one's too, and its plays
    /// stay for good.
    #[test]
    fn se1_an_import_landing_during_an_undo_is_never_forgotten_unundone() {
        let u = UserData::open(None).unwrap();
        let change = |item: &str| ImportChange {
            kind: Kind::Song,
            item: item.into(),
            pid: None,
            add_plays: 2,
            played: Some(100),
            album: None,
            artists: Vec::new(),
            star: None,
            rating: None,
            now: Imported { server_item: None, plays: 2, played: Some(100), starred: false, rating: 0 },
        };
        u.apply_import(key(), &[change("tr-1")]).unwrap();
        let landed = std::cell::Cell::new(false);
        u.undo_import(key(), |_| {
            if !landed.replace(true) {
                u.apply_import(key(), &[change("tr-2")]).unwrap();
            }
            None
        })
        .unwrap();
        assert!(landed.get(), "the second import landed during the undo");
        let plays = |item: &str| u.get(&AccountId::from_raw("me"), Kind::Song, &[item.to_string()]).unwrap().remove(item).unwrap_or_default().play_count;
        assert_eq!(plays("tr-1"), 0, "what the undo read is taken back");
        let kept = !u.imported(key(), Kind::Song, &["tr-2".into()]).unwrap().is_empty();
        assert!(plays("tr-2") == 0 || kept, "tr-2's plays taken back, or its row kept for a later undo: never neither");
    }

    #[test]
    fn requests_keep_who_asked_their_status_and_who_answered() {
        let u = UserData::open(None).unwrap();
        let r = |user: &str, album: &str, at: i64| Request {
            record: None,
            id: 0,
            user: AccountId::from_raw(user) /* I2: store next */,
            album_key: cratarr_domain::ids::AlbumKey::from_raw(format!("rg-{album}")),
            artist_key: "air".into(),
            release_group: Some(format!("rg-{album}")),
            album: album.into(),
            artist: "Air".into(),
            year: Some(1998),
            cover: None,
            at,
            status: "pending".into(),
            reason: None,
            decided_by: None,
            decided_at: None,
            fetched: None,
        };
        let a = u.add_request(&r("me", "Moon Safari", 1)).unwrap();
        let b = u.add_request(&r("you", "Talkie Walkie", 2)).unwrap();
        assert_eq!(u.requests(None, Some("pending"), 10).unwrap().len(), 2);
        assert_eq!(u.requests(None, None, 10).unwrap().iter().map(|r| r.id).collect::<Vec<_>>(), vec![b, a], "newest first");
        assert_eq!(u.requests(Some(&AccountId::from_raw("me")), None, 10).unwrap().len(), 1, "each account its own");
        assert!(u.set_request_status(b, "pending", "declined", Some("Not on Soulseek"), Some(&AccountId::from_raw("admin"))).unwrap());
        assert!(!u.set_request_status(b, "pending", "approved", None, Some(&AccountId::from_raw("admin"))).unwrap(), "answered meanwhile: the first answer stays");
        let d = u.request(b).unwrap().unwrap();
        assert_eq!((d.status.as_str(), d.reason.as_deref(), d.decided_by.as_deref()), ("declined", Some("Not on Soulseek"), Some("admin")));
        assert!(d.decided_at.is_some());
        assert_eq!(u.requests(None, Some("pending"), 10).unwrap().iter().map(|r| r.id).collect::<Vec<_>>(), vec![a]);
        u.set_request_fetched(a, "Lidarr is looking for it").unwrap();
        assert_eq!(u.request(a).unwrap().unwrap().fetched.as_deref(), Some("Lidarr is looking for it"));
        assert!(u.request(99).unwrap().is_none());
    }

    /// Issue #2: the page's totals count every request, past any list's cap; a list reads on from the last request shown (a cursor,
    /// never an offset): newest first by time then id, so a request at the same second as the cursor is neither skipped nor shown
    /// twice, and one asked for meanwhile moves nothing. Red first.
    #[test]
    fn requests_count_whole_and_read_on_by_cursor() {
        let u = UserData::open(None).unwrap();
        let r = |user: &str, album: &str, at: i64, status: &str| Request {
            record: None,
            id: 0,
            user: AccountId::from_raw(user),
            album_key: cratarr_domain::ids::AlbumKey::from_raw(format!("rg-{album}")),
            artist_key: "air".into(),
            release_group: Some(format!("rg-{album}")),
            album: album.into(),
            artist: "Air".into(),
            year: None,
            cover: None,
            at,
            status: status.into(),
            reason: None,
            decided_by: None,
            decided_at: None,
            fetched: None,
        };
        let me = AccountId::from_raw("me");
        let a = u.add_request(&r("me", "One", 1, "pending")).unwrap();
        let b = u.add_request(&r("me", "Two", 2, "approved")).unwrap();
        let c = u.add_request(&r("me", "Three", 2, "pending")).unwrap();
        let d = u.add_request(&r("me", "Four", 3, "declined")).unwrap();
        u.add_request(&r("you", "Five", 4, "pending")).unwrap();
        assert_eq!(u.request_count(Some(&me), None).unwrap(), 4, "all the account's");
        assert_eq!(u.request_count(Some(&me), Some("pending")).unwrap(), 2, "the account's waiting");
        assert_eq!(u.request_count(None, Some("pending")).unwrap(), 3, "everyone's waiting");
        let ids = |rs: Vec<Request>| rs.iter().map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(ids(u.requests_before(Some(&me), None, 2, None).unwrap()), vec![d, c], "the newest two");
        // One asked for meanwhile, newer than all: the next page is the same.
        u.add_request(&r("me", "Six", 5, "pending")).unwrap();
        assert_eq!(ids(u.requests_before(Some(&me), None, 2, Some(c)).unwrap()), vec![b, a], "older than the last shown: b at c's second");
        assert_eq!(ids(u.requests_before(Some(&me), None, 2, Some(a)).unwrap()), Vec::<i64>::new(), "the end");
        assert_eq!(ids(u.requests_before(None, Some("pending"), 10, Some(c)).unwrap()), vec![a], "a status's list reads on as well");
    }

    #[test]
    fn discover_keeps_its_answers_and_leaves_out_an_artist_said_no_to_twice() {
        let u = UserData::open(None).unwrap();
        u.answer_discover(&AccountId::from_raw("me"), "rg-1", "bonobo", "no").unwrap();
        u.name_discover_answer(&AccountId::from_raw("me"), "rg-1", "Black Sands", "Bonobo", Some(2010), None).unwrap();
        let kept = u.discover_exclusions(&AccountId::from_raw("me")).unwrap();
        assert_eq!((kept[0].name.as_deref(), kept[0].artist.as_deref(), kept[0].year), (Some("Black Sands"), Some("Bonobo"), Some(2010)), "its names kept with it");
        u.answer_discover(&AccountId::from_raw("me"), "rg-2", "air", "wanted").unwrap();
        let (albums, artists) = u.discover_answered(&AccountId::from_raw("me")).unwrap();
        assert!(albums.contains("rg-1") && albums.contains("rg-2"));
        assert!(artists.is_empty(), "one no is not the artist's");
        u.answer_discover(&AccountId::from_raw("me"), "rg-3", "bonobo", "no").unwrap();
        u.answer_discover(&AccountId::from_raw("me"), "rg-4", "air", "wanted").unwrap();
        let (_, artists) = u.discover_answered(&AccountId::from_raw("me")).unwrap();
        assert_eq!(artists.into_iter().collect::<Vec<_>>(), ["bonobo"], "wanted is no no");
        assert!(u.discover_answered(&AccountId::from_raw("you")).unwrap().0.is_empty(), "each account its own");
        u.set_discover_found(&AccountId::from_raw("me"), 5, "{}").unwrap();
        assert_eq!(u.discover_found(&AccountId::from_raw("me")).unwrap(), Some((5, "{}".into())));
    }

    #[test]
    fn discover_leaves_out_an_artist_said_no_to_as_an_artist_at_once() {
        let u = UserData::open(None).unwrap();
        u.answer_discover(&AccountId::from_raw("me"), "artist:air", "air", "artist").unwrap();
        let (albums, artists) = u.discover_answered(&AccountId::from_raw("me")).unwrap();
        assert!(artists.contains("air"), "once is enough");
        assert!(albums.contains("artist:air"));
        assert_eq!(u.discover_exclusions(&AccountId::from_raw("me")).unwrap().len(), 1, "listed with the exclusions");
        u.unanswer_discover_artist(&AccountId::from_raw("me"), "air").unwrap();
        assert!(u.discover_answered(&AccountId::from_raw("me")).unwrap().1.is_empty(), "taken back");
    }

    #[test]
    fn an_artist_excluded_everywhere_is_kept_once_per_account_apart_from_discovers_no() {
        // Decision 0083.
        let u = UserData::open(None).unwrap();
        assert!(u.exclude_artist(&AccountId::from_raw("me"), "air", "Air").unwrap(), "new");
        assert!(!u.exclude_artist(&AccountId::from_raw("me"), "air", "AIR").unwrap(), "once");
        let listed = u.excluded_artist_list(&AccountId::from_raw("me")).unwrap();
        assert_eq!(listed.iter().map(|a| (a.key.as_str(), a.name.as_str())).collect::<Vec<_>>(), [("air", "AIR")], "the name last said");
        assert!(u.excluded_artists(&AccountId::from_raw("you")).unwrap().is_empty(), "each account its own");
        // Discover's Not interested in an artist stays Discover's, and the everywhere list is not Discover's.
        u.answer_discover(&AccountId::from_raw("me"), "artist:bonobo", "bonobo", "artist").unwrap();
        assert_eq!(u.excluded_artists(&AccountId::from_raw("me")).unwrap().into_iter().collect::<Vec<_>>(), ["air"]);
        assert_eq!(u.discover_answered(&AccountId::from_raw("me")).unwrap().1.into_iter().collect::<Vec<_>>(), ["bonobo"]);
        assert_eq!(u.discover_exclusions(&AccountId::from_raw("me")).unwrap().len(), 1);
        assert!(u.include_artist(&AccountId::from_raw("me"), "air").unwrap(), "taken back");
        assert!(!u.include_artist(&AccountId::from_raw("me"), "air").unwrap(), "gone already");
        assert!(u.excluded_artists(&AccountId::from_raw("me")).unwrap().is_empty());
        assert_eq!(u.discover_answered(&AccountId::from_raw("me")).unwrap().1.len(), 1, "Discover's untouched");
    }

    #[test]
    fn a_user_data_file_from_before_gets_the_everywhere_list() {
        let dir = std::env::temp_dir().join(format!("cratarr-excluded-artists-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("u.db");
        let _ = std::fs::remove_file(&file);
        // A file as one was before the list (the annotation table only).
        let old = Connection::open(&file).unwrap();
        old.execute_batch(
            "CREATE TABLE annotation (
               user TEXT NOT NULL, item TEXT NOT NULL, kind TEXT NOT NULL, pid TEXT,
               play_count INTEGER NOT NULL DEFAULT 0, play_date INTEGER, rating INTEGER NOT NULL DEFAULT 0,
               starred INTEGER NOT NULL DEFAULT 0, starred_at INTEGER,
               PRIMARY KEY (user, item, kind)) WITHOUT ROWID;",
        )
        .unwrap();
        let had = |c: &Connection| c.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'excluded_artist'").unwrap().exists([]).unwrap();
        assert!(!had(&old));
        drop(old);
        let u = UserData::open(Some(&file)).unwrap();
        assert!(had(&u.db()), "the table, empty");
        assert!(u.excluded_artists(&AccountId::from_raw("me")).unwrap().is_empty());
        u.exclude_artist(&AccountId::from_raw("me"), "beck", "Beck").unwrap();
        drop(u);
        // Opened again: kept, nothing made twice.
        let u = UserData::open(Some(&file)).unwrap();
        assert_eq!(u.excluded_artist_list(&AccountId::from_raw("me")).unwrap().len(), 1);
        drop(u);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_counted_play_is_queued_for_each_service_and_an_imported_listen_never() {
        let u = UserData::open(None).unwrap();
        u.set_scrobble_target(&AccountId::from_raw("me"), "listenbrainz", "me-lb", "{}").unwrap();
        u.set_scrobble_target(&AccountId::from_raw("me"), "lastfm", "me-fm", "{}").unwrap();
        u.count_play(&AccountId::from_raw("me"), ("tr-1", "p"), "al-x", &[], 100).unwrap();
        u.count_play(&AccountId::from_raw("you"), ("tr-1", "p"), "al-x", &[], 100).unwrap();
        let imported = Heard { counts: false, context: Some("lastfm".into()), event: Some("e".into()), ..Heard::counted(200) };
        u.record(&AccountId::from_raw("me"), ("tr-2", "p2"), "al-x", &[], &imported).unwrap();
        let due = u.due_scrobbles(1_000, 10).unwrap();
        let mut got: Vec<(String, String)> = due.iter().map(|q| (q.target.clone(), q.song.clone())).collect();
        got.sort();
        assert_eq!(got, [("lastfm".to_string(), "tr-1".to_string()), ("listenbrainz".to_string(), "tr-1".to_string())]);
        assert!(due.iter().all(|q| q.user == AccountId::from_raw("me") && q.song == "tr-1"), "the other user has no service; the import is never sent");
        // Failing waits; a refused login stops the service until it is connected again.
        let fm: Vec<i64> = due.iter().filter(|q| q.target == "lastfm").map(|q| q.id).collect();
        u.scrobbles_wait(&fm, 5_000, "offline").unwrap();
        assert_eq!(u.due_scrobbles(1_000, 10).unwrap().len(), 1, "lastfm waits until 5000");
        u.scrobble_broken(&AccountId::from_raw("me"), "listenbrainz", "token refused").unwrap();
        assert!(u.due_scrobbles(10_000, 10).unwrap().iter().all(|q| q.target == "lastfm"), "a stopped service sends nothing");
        let t = u.scrobble_targets(&AccountId::from_raw("me")).unwrap();
        assert_eq!((t[0].target.as_str(), t[0].queued, t[0].waiting.as_deref()), ("lastfm", 1, Some("offline")));
        assert_eq!(t[1].broken.as_deref(), Some("token refused"));
        u.set_scrobble_target(&AccountId::from_raw("me"), "listenbrainz", "me-lb", "{}").unwrap();
        assert_eq!(u.due_scrobbles(1_000, 10).unwrap().len(), 1, "connected again: what waited goes");
        u.scrobbled(&u.due_scrobbles(10_000, 10).unwrap().iter().map(|q| q.id).collect::<Vec<_>>()).unwrap();
        assert!(u.due_scrobbles(10_000, 10).unwrap().is_empty());
        u.forget_scrobble_target(&AccountId::from_raw("me"), "lastfm").unwrap();
        assert_eq!(u.scrobble_targets(&AccountId::from_raw("me")).unwrap().len(), 1);
    }

    #[test]
    fn bookmarks_are_kept_per_song_and_follow_it() {
        let u = UserData::open(None).unwrap();
        u.set_bookmark(&AccountId::from_raw("me"), "tr-1", Some("p1"), 135_000, "", Some(&AccountId::from_raw("Symfonium"))).unwrap();
        u.set_bookmark(&AccountId::from_raw("me"), "tr-1", None, 140_000, "chorus", None).unwrap();
        u.set_bookmark(&AccountId::from_raw("you"), "tr-2", Some("p2"), 5, "", None).unwrap();
        let mine = u.bookmarks(&AccountId::from_raw("me")).unwrap();
        assert_eq!(mine.len(), 1, "one per song: the second replaced the first");
        assert_eq!((mine[0].position_ms, mine[0].comment.as_str()), (140_000, "chorus"));
        u.follow_pids(&[("p1".into(), "tr-9".into())], &Default::default()).unwrap();
        assert_eq!(u.bookmarks(&AccountId::from_raw("me")).unwrap()[0].item, "tr-9", "kept its persistent id through the update");
        u.delete_bookmark(&AccountId::from_raw("me"), "tr-9").unwrap();
        assert!(u.bookmarks(&AccountId::from_raw("me")).unwrap().is_empty());
        assert_eq!(u.bookmarks(&AccountId::from_raw("you")).unwrap().len(), 1);
    }

    #[test]
    fn a_queue_kept_before_moves_to_its_app() {
        let dir = std::env::temp_dir().join(format!("cratarr-userdata-queue-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("userdata.sqlite");
        {
            let conn = Connection::open(&file).unwrap();
            conn.execute_batch(SCHEMA).unwrap();
            conn.execute(
                "INSERT INTO play_queue (user, songs, current, position_ms, changed, changed_by) VALUES ('me', 'tr-1,tr-2', 'tr-2', 1500, 9, 'Feishin')",
                [],
            )
            .unwrap();
        }
        let u = UserData::open(Some(&file)).unwrap();
        let moved = AppQueue { client: "Feishin".into(), songs: vec!["tr-1".into(), "tr-2".into()], current: Some(1), position_ms: 1500, changed: 9 };
        assert_eq!(u.app_queues(&AccountId::from_raw("me")).unwrap(), vec![moved.clone()]);
        drop(u);
        assert_eq!(UserData::open(Some(&file)).unwrap().app_queues(&AccountId::from_raw("me")).unwrap(), vec![moved], "moved once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn each_app_keeps_its_own_play_queue() {
        let u = UserData::open(None).unwrap();
        let q = |client: &str, current| AppQueue {
            client: client.into(),
            songs: vec!["tr-1".into(), "tr-2".into(), "tr-1".into()],
            current,
            position_ms: 1500,
            changed: 9,
        };
        u.save_app_queue(&AccountId::from_raw("me"), &q("Feishin", Some(2))).unwrap();
        u.save_app_queue(&AccountId::from_raw("me"), &q("DSub", Some(0))).unwrap();
        u.save_app_queue(&AccountId::from_raw("me"), &q("Feishin", Some(1))).unwrap();
        let mut got = u.app_queues(&AccountId::from_raw("me")).unwrap();
        got.sort_by(|a, b| a.client.cmp(&b.client));
        assert_eq!(got, vec![q("DSub", Some(0)), q("Feishin", Some(1))], "one per app, the last save kept");
        assert!(u.app_queues(&AccountId::from_raw("you")).unwrap().is_empty());
        u.save_app_queue(&AccountId::from_raw("me"), &AppQueue { client: "DSub".into(), ..AppQueue::default() }).unwrap();
        assert_eq!(u.app_queues(&AccountId::from_raw("me")).unwrap(), vec![q("Feishin", Some(1))], "a save without songs clears");
        u.set_added("al-x", 200, "jellyfin").unwrap();
        u.set_added("al-x", 100, "jellyfin").unwrap();
        u.set_added("al-x", 300, "jellyfin").unwrap();
        assert_eq!(u.added().unwrap()["al-x"], 100, "the earliest stays");
        assert_eq!(u.import_choice("jellyfin").unwrap(), None);
        u.set_import_choice("jellyfin", "{}").unwrap();
        assert_eq!(u.import_choice("jellyfin").unwrap().as_deref(), Some("{}"));
    }

    #[test]
    fn snapshots_are_kept_per_user_newest_first() {
        let u = UserData::open(None).unwrap();
        let settings = serde_json::json!({ "v": 1, "flash": 0.5, "routes": { "beat|-|size": 0.08 } });
        let a = u.add_snapshot(&AccountId::from_raw("me"), "Oyster Cove", &settings, Some("data:image/jpeg;base64,AAAA")).unwrap();
        let b = u.add_snapshot(&AccountId::from_raw("me"), "Puds", &serde_json::json!({ "v": 1 }), None).unwrap();
        u.add_snapshot(&AccountId::from_raw("you"), "Theirs", &settings, None).unwrap();
        assert_ne!(a.id, b.id);
        let mine = u.snapshots(&AccountId::from_raw("me"), None).unwrap();
        assert_eq!(mine.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Puds", "Oyster Cove"], "the newest first, only mine");
        assert_eq!(mine[1].settings, settings, "kept as sent");
        assert_eq!(mine[1].picture.as_deref(), Some("data:image/jpeg;base64,AAAA"));
        assert_eq!(mine[0].picture, None);
        let renamed = u.change_snapshot(&AccountId::from_raw("me"), &a.id, Some("Golden hour"), None, None).unwrap().unwrap();
        assert_eq!((renamed.name.as_str(), renamed.created), ("Golden hour", a.created));
        assert_eq!(renamed.picture.as_deref(), Some("data:image/jpeg;base64,AAAA"), "a rename keeps the picture");
        let pictured = u.change_snapshot(&AccountId::from_raw("me"), &b.id, None, Some("data:image/png;base64,BBBB"), None).unwrap().unwrap();
        assert_eq!((pictured.name.as_str(), pictured.picture.as_deref()), ("Puds", Some("data:image/png;base64,BBBB")));
        assert!(u.change_snapshot(&AccountId::from_raw("you"), &a.id, Some("Mine now"), None, None).unwrap().is_none(), "another user's is not theirs to rename");
        assert!(!u.delete_snapshot(&AccountId::from_raw("you"), &a.id).unwrap(), "another user's is not theirs to delete");
        let over = serde_json::json!({ "v": 2, "flash": 1.2 });
        let saved = u.change_snapshot(&AccountId::from_raw("me"), &b.id, None, Some("data:image/png;base64,DDDD"), Some(&over)).unwrap().unwrap();
        assert_eq!((saved.name.as_str(), saved.created, &saved.settings), ("Puds", b.created, &over), "saved over: its name and time kept");
        assert_eq!(saved.picture.as_deref(), Some("data:image/png;base64,DDDD"));
        assert!(u.change_snapshot(&AccountId::from_raw("you"), &b.id, None, None, Some(&over)).unwrap().is_none(), "another user's is not theirs to save over");
        assert!(u.delete_snapshot(&AccountId::from_raw("me"), &a.id).unwrap());
        assert_eq!(u.snapshots(&AccountId::from_raw("me"), None).unwrap().len(), 1);
    }

    #[test]
    fn the_owners_snapshots_are_every_accounts_library() {
        let u = UserData::open(None).unwrap();
        u.add_snapshot(&AccountId::from_raw("owner"), "Preset", &serde_json::json!({ "v": 4 }), None).unwrap();
        u.add_snapshot(&AccountId::from_raw("guest"), "Own", &serde_json::json!({ "v": 4 }), None).unwrap();
        let guest = u.snapshots(&AccountId::from_raw("guest"), Some("owner")).unwrap();
        assert_eq!(guest.iter().map(|s| (s.name.as_str(), s.shared)).collect::<Vec<_>>(), [("Own", false), ("Preset", true)], "its own first, then the owner's, marked shared");
        let owner = u.snapshots(&AccountId::from_raw("owner"), Some("owner")).unwrap();
        assert_eq!(owner.iter().map(|s| (s.name.as_str(), s.shared)).collect::<Vec<_>>(), [("Preset", false)], "the owner's own, not shared to itself");
        assert!(u.change_snapshot(&AccountId::from_raw("guest"), &guest[1].id, Some("Mine now"), None, None).unwrap().is_none(), "the owner's stays the owner's");
        assert!(!serde_json::to_string(&owner[0]).unwrap().contains("shared"), "only a shared one says so");
    }

    #[test]
    fn snapshots_saved_before_pictures_get_the_column() {
        let file = std::env::temp_dir().join(format!("cratarr-snapshots-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&file);
        {
            let c = Connection::open(&file).unwrap();
            c.execute_batch(
                "CREATE TABLE visual_snapshot (user TEXT NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL, settings TEXT NOT NULL,
                   created INTEGER NOT NULL, PRIMARY KEY (user, id));
                 INSERT INTO visual_snapshot VALUES ('me', 'a1', 'Kartlav', '{\"v\":1}', 5);",
            )
            .unwrap();
        }
        let u = UserData::open(Some(&file)).unwrap();
        let mine = u.snapshots(&AccountId::from_raw("me"), None).unwrap();
        assert_eq!((mine[0].name.as_str(), mine[0].picture.as_deref()), ("Kartlav", None));
        assert!(u.change_snapshot(&AccountId::from_raw("me"), "a1", None, Some("data:image/jpeg;base64,CC"), None).unwrap().unwrap().picture.is_some());
        drop(u);
        UserData::open(Some(&file)).unwrap();
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn thumbs_are_kept_per_user_in_order_as_sent() {
        let u = UserData::open(None).unwrap();
        let body = |n: i64| serde_json::json!({ "relative": { "motion": 0.6 }, "changed": null, "n": n }).as_object().unwrap().clone();
        let first = u.add_thumb(&AccountId::from_raw("me"), "down", &body(1)).unwrap();
        u.add_thumb(&AccountId::from_raw("you"), "up", &body(9)).unwrap();
        u.add_thumb(&AccountId::from_raw("me"), "up", &body(2)).unwrap();
        let mine = u.thumbs(&AccountId::from_raw("me")).unwrap();
        assert_eq!(mine.iter().map(|t| (t.thumb.as_str(), t.body["n"].as_i64().unwrap())).collect::<Vec<_>>(), [("down", 1), ("up", 2)]);
        assert_eq!(mine[0], first);
        assert!(mine[0].at > 1_700_000_000_000, "the server's time, in milliseconds");
        let sent = serde_json::to_value(&mine[0]).unwrap();
        assert_eq!((sent["thumb"].as_str(), sent["n"].as_i64(), sent["relative"]["motion"].as_f64()), (Some("down"), Some(1), Some(0.6)), "flat, as sent");
    }

    #[test]
    fn learned_limits_keep_a_version_and_refuse_a_stale_one() {
        let u = UserData::open(None).unwrap();
        let limits = serde_json::json!({ "motion": { "value": 0.57, "step": 0.1, "dir": -1 } });
        assert_eq!(u.learned(&AccountId::from_raw("me")).unwrap(), None);
        assert_eq!(u.put_learned(&AccountId::from_raw("me"), 5, &limits, 1).unwrap(), Err(Stale), "nothing kept: only base 0 keeps");
        let first = u.put_learned(&AccountId::from_raw("me"), 0, &limits, 1).unwrap().unwrap();
        assert!(first > 1_700_000_000_000, "versions from the clock, so a restart never goes back");
        assert_eq!(u.put_learned(&AccountId::from_raw("me"), 0, &limits, 2).unwrap(), Err(Stale), "another device kept them meanwhile");
        let looser = serde_json::json!({ "motion": { "value": 0.6, "step": 0.05, "dir": 1 } });
        let second = u.put_learned(&AccountId::from_raw("me"), first, &looser, 3).unwrap().unwrap();
        assert!(second > first);
        assert_eq!(u.learned(&AccountId::from_raw("me")).unwrap(), Some(Learned { version: second, limits: looser, at: 3 }));
        assert_eq!(u.learned(&AccountId::from_raw("you")).unwrap(), None, "each user's own");
        u.forget_learned(&AccountId::from_raw("me")).unwrap();
        assert_eq!(u.learned(&AccountId::from_raw("me")).unwrap(), None);
        assert!(u.put_learned(&AccountId::from_raw("me"), 0, &limits, 4).unwrap().is_ok(), "forgotten: base 0 keeps again");
    }

    #[test]
    fn ratings_are_kept_per_user_in_order() {
        let u = UserData::open(None).unwrap();
        let r = |at: i64, choice: &str| Rating {
            at,
            a: serde_json::json!({ "seed": 1 }),
            b: serde_json::json!({ "seed": 2 }),
            choice: choice.to_string(),
            track: Some("cratarr/tr-1".into()),
            context: serde_json::json!({ "secs": 20 }),
        };
        u.add_rating(&AccountId::from_raw("me"), &r(2, "b")).unwrap();
        u.add_rating(&AccountId::from_raw("me"), &r(1, "a")).unwrap();
        u.add_rating(&AccountId::from_raw("you"), &r(3, "same")).unwrap();
        let mine = u.ratings(&AccountId::from_raw("me")).unwrap();
        assert_eq!(mine.iter().map(|x| (x.at, x.choice.as_str())).collect::<Vec<_>>(), [(1, "a"), (2, "b")]);
        assert_eq!(mine[0].a, serde_json::json!({ "seed": 1 }));
        assert_eq!(mine[0].context, serde_json::json!({ "secs": 20 }));
    }

    fn review(folder: i64, state: &str, at: i64) -> Review {
        Review { album: "al-1".into(), folder: cratarr_domain::ids::FolderKey::of_row(folder), state: state.into(), at, undo: None, name: "A".into(), album_artist: "B".into() }
    }

    /// Keyed by record, a new Incoming copy of a kept record reads "was promoted already" and can never be reviewed (Q24).
    #[test]
    fn a_review_is_of_the_copy_that_waited() {
        let u = UserData::open(None).unwrap();
        u.set_review(&review(2, "promoted", 10)).unwrap();
        assert_eq!(u.review("al-1", Some(cratarr_domain::ids::FolderKey::of_row(2))).unwrap().map(|r| r.state).as_deref(), Some("promoted"));
        assert!(u.review("al-1", Some(cratarr_domain::ids::FolderKey::of_row(3))).unwrap().is_none(), "another Incoming's copy is unreviewed");
        u.set_review(&review(3, "rejected", 20)).unwrap();
        assert_eq!(u.review("al-1", Some(cratarr_domain::ids::FolderKey::of_row(2))).unwrap().map(|r| r.state).as_deref(), Some("promoted"), "each keeps its own");
        assert_eq!(u.review("al-1", None).unwrap().map(|r| r.state).as_deref(), Some("rejected"), "with none waiting, the last word");
        u.clear_review("al-1", cratarr_domain::ids::FolderKey::of_row(3)).unwrap();
        assert!(u.review("al-1", Some(cratarr_domain::ids::FolderKey::of_row(3))).unwrap().is_none());
        assert!(u.review("al-1", Some(cratarr_domain::ids::FolderKey::of_row(2))).unwrap().is_some(), "the other copy's stands");
    }

    /// What was heard is of one copy's files: a new copy of the record has not been heard. From before copies, it goes for any.
    #[test]
    fn what_was_heard_is_of_the_copy_heard() {
        let dir = std::env::temp_dir().join(format!("cratarr-heard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("user.sqlite");
        std::fs::remove_file(&file).ok();
        {
            let u = UserData::open(Some(&file)).unwrap();
            u.db()
                .execute_batch(
                    "DROP TABLE intake_heard;
                     CREATE TABLE intake_heard (album TEXT PRIMARY KEY, at INTEGER NOT NULL, heard TEXT NOT NULL) WITHOUT ROWID;
                     INSERT INTO intake_heard VALUES ('al-old', 1, 'then');",
                )
                .unwrap();
        }
        let u = UserData::open(Some(&file)).unwrap();
        assert_eq!(u.intake_heard("al-old", Some(cratarr_domain::ids::FolderKey::of_row(4))).unwrap(), Some((1, "then".to_string())));
        u.set_intake_heard("al-1", Some(cratarr_domain::ids::FolderKey::of_row(2)), 5, "mp3s").unwrap();
        assert_eq!(u.intake_heard("al-1", Some(cratarr_domain::ids::FolderKey::of_row(2))).unwrap(), Some((5, "mp3s".to_string())));
        assert_eq!(u.intake_heard("al-1", Some(cratarr_domain::ids::FolderKey::of_row(3))).unwrap(), None, "another copy is not heard yet");
        u.set_intake_heard("al-1", Some(cratarr_domain::ids::FolderKey::of_row(3)), 6, "flacs").unwrap();
        assert_eq!(u.intake_heard("al-1", Some(cratarr_domain::ids::FolderKey::of_row(2))).unwrap(), Some((5, "mp3s".to_string())), "each its own");
        assert_eq!(u.intake_heard("al-1", None).unwrap(), Some((6, "flacs".to_string())), "with none named, the last heard");
        drop(u);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A database from before copies: its reviews stand for the whole record, and the table takes more than one per record.
    #[test]
    fn a_review_from_before_copies_goes_for_any_copy() {
        let dir = std::env::temp_dir().join(format!("cratarr-review-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("user.sqlite");
        std::fs::remove_file(&file).ok();
        {
            let u = UserData::open(Some(&file)).unwrap();
            u.db()
                .execute_batch(
                    "DROP TABLE album_review;
                     CREATE TABLE album_review (album TEXT PRIMARY KEY, base TEXT NOT NULL, state TEXT NOT NULL, at INTEGER NOT NULL, undo TEXT, name TEXT NOT NULL, album_artist TEXT NOT NULL);
                     CREATE INDEX album_review_by_base ON album_review (base);
                     INSERT INTO album_review VALUES ('al-1', 'base', 'rejected', 5, 'u', 'A', 'B');",
                )
                .unwrap();
        }
        let u = UserData::open(Some(&file)).unwrap();
        assert_eq!(u.review("al-1", Some(cratarr_domain::ids::FolderKey::of_row(7))).unwrap().map(|r| (r.folder.number(), r.state, r.undo)), Some((NO_FOLDER, "rejected".to_string(), Some("u".to_string()))));
        u.set_review(&review(7, "promoted", 9)).unwrap();
        assert_eq!(u.review("al-1", Some(cratarr_domain::ids::FolderKey::of_row(7))).unwrap().map(|r| r.state).as_deref(), Some("promoted"), "said since, of this copy");
        drop(u);
        UserData::open(Some(&file)).unwrap();
        std::fs::remove_dir_all(&dir).ok();
    }

    /// H1 (SCENARIOS-S3: reads on readers, by type; U1's four pins): the user data's reads go to its kept readers, its writes to
    /// its writer. On a file of its own each: a store in memory keeps no readers (`Turn::Writer`), so only a file shows where a
    /// read goes. A thread lent a reader holds it for a set time, never until the test's own thread says so, so a test that
    /// fails still ends.
    mod h1 {
        use cratarr_domain::ids::AccountId;
        use super::super::{Kind, UserData};
        use cratarr_domain::store::{PATIENCE_MS, readers};
        use std::sync::Barrier;
        use std::time::{Duration, Instant};

        /// A user data on a file of its own, in a folder of its own (`name`), and the folder, removed at the end.
        fn on_file(name: &str) -> (UserData, std::path::PathBuf) {
            let dir = std::env::temp_dir().join(format!("cratarr-h1-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            (UserData::open(Some(&dir.join("userdata.sqlite"))).unwrap(), dir)
        }

        fn star(u: &UserData, item: &str) {
            u.set_starred(&AccountId::from_raw("me"), Kind::Song, &[item.to_string()], true).unwrap();
        }

        /// Its kept readers: the store's set for the user data on a file (four).
        fn kept() -> usize {
            readers(cratarr_domain::store::StoreName::Userdata, false)
        }

        /// H1, pin 1 (green before U1 and after): a write, then a read in one request, sees the write. `set_starred` commits
        /// before it returns, so the read sees it whether the writer reads it (before U1) or a reader does (after).
        #[test]
        fn a_read_after_a_write_sees_it() {
            let (u, dir) = on_file("read-after-write");
            star(&u, "tr-1");
            assert_eq!(u.starred(&AccountId::from_raw("me"), Kind::Song).unwrap(), ["tr-1"]);
            drop(u);
            let _ = std::fs::remove_dir_all(&dir);
        }

        /// H1, pin 2 (green before U1 and after): a long read on a reader holds no write up. A reader kept with its read open for
        /// 1.5 s on another thread, a star is written and committed at once.
        #[test]
        fn a_long_read_holds_no_write_up() {
            let (u, dir) = on_file("long-read");
            let began = Barrier::new(2);
            std::thread::scope(|s| {
                s.spawn(|| {
                    let r = u.reader().unwrap();
                    r.execute_batch("BEGIN").unwrap();
                    let _: i64 = r.query_row("SELECT count(*) FROM annotation", [], |row| row.get(0)).unwrap();
                    began.wait();
                    std::thread::sleep(Duration::from_millis(1_500));
                    r.execute_batch("COMMIT").unwrap();
                });
                began.wait();
                let t = Instant::now();
                star(&u, "tr-2");
                assert!(t.elapsed() < Duration::from_millis(500), "the write waited {:?} for a read", t.elapsed());
            });
            drop(u);
            let _ = std::fs::remove_dir_all(&dir);
        }

        /// H1's red (SCENARIOS-S3 H1: "a request reading its stars answers within 50 ms while a stand-in job holds userdata's
        /// writer"; 500 ms here, against the job's 1.5 s, so a slow machine can't fail it). RED before U1: `starred` takes the
        /// writer and waits the job out. Green with U1, which moves `starred` onto a reader: it answers with what was committed.
        #[test]
        fn a_read_answers_while_a_job_holds_the_writer() {
            let (u, dir) = on_file("writer-held");
            star(&u, "tr-3");
            let holding = Barrier::new(2);
            std::thread::scope(|s| {
                s.spawn(|| {
                    let _job = u.db();
                    holding.wait();
                    std::thread::sleep(Duration::from_millis(1_500));
                });
                holding.wait();
                let t = Instant::now();
                assert_eq!(u.starred(&AccountId::from_raw("me"), Kind::Song).unwrap(), ["tr-3"]);
                assert!(t.elapsed() < Duration::from_millis(500), "the read waited {:?} for the job's writer", t.elapsed());
            });
            drop(u);
            let _ = std::fs::remove_dir_all(&dir);
        }

        /// H1, pin 3, Wait (`Turn::Wait`). RED before U1: `starred` takes the writer, which no reader holds, so it answers at
        /// once. With U1: its four kept readers lent to four reads for 600 ms, the stars read waits its turn and answers once one
        /// is given back, within its patience.
        #[test]
        fn a_read_waits_its_turn_when_every_reader_is_lent() {
            let (u, dir) = on_file("wait");
            star(&u, "tr-4");
            let lent = Barrier::new(kept() + 1);
            std::thread::scope(|s| {
                for _ in 0..kept() {
                    s.spawn(|| {
                        let _r = u.reader().unwrap();
                        lent.wait();
                        std::thread::sleep(Duration::from_millis(600));
                    });
                }
                lent.wait();
                let t = Instant::now();
                assert_eq!(u.starred(&AccountId::from_raw("me"), Kind::Song).unwrap(), ["tr-4"]);
                let waited = t.elapsed();
                assert!(waited >= Duration::from_millis(400), "it took no turn: answered in {waited:?} with every reader lent");
                assert!(waited < Duration::from_millis(PATIENCE_MS), "it waited past its patience: {waited:?}");
            });
            drop(u);
            let _ = std::fs::remove_dir_all(&dir);
        }

        /// H1, pin 3, Late (`Turn::Late`; about 2.6 s). RED before U1, as Wait's. With U1: the readers lent past the read's
        /// patience (`PATIENCE_MS`), it goes on waiting (the log says "store late" once) and answers when one is given back,
        /// never an error and never the writer.
        #[test]
        fn a_read_past_its_patience_goes_on_waiting_and_answers() {
            let (u, dir) = on_file("late");
            star(&u, "tr-5");
            let lent = Barrier::new(kept() + 1);
            std::thread::scope(|s| {
                for _ in 0..kept() {
                    s.spawn(|| {
                        let _r = u.reader().unwrap();
                        lent.wait();
                        std::thread::sleep(Duration::from_millis(PATIENCE_MS + 600));
                    });
                }
                lent.wait();
                let t = Instant::now();
                assert_eq!(u.starred(&AccountId::from_raw("me"), Kind::Song).unwrap(), ["tr-5"]);
                let waited = t.elapsed();
                assert!(waited >= Duration::from_millis(PATIENCE_MS), "it gave up its turn: answered in {waited:?}");
            });
            drop(u);
            let _ = std::fs::remove_dir_all(&dir);
        }

        /// H1, pin 3, Extra (`Turn::Extra`, ST1c1). RED before U1: `starred` asks for the writer this thread already holds, and the
        /// writer's own assert stops it ("the writer asked for … by the thread that holds it"). With U1: the four readers lent
        /// elsewhere and this thread holding the writer (a job's write in progress), its read is given one more reader at once,
        /// as waiting could wait on itself.
        #[test]
        fn a_thread_holding_the_writer_reads_on_an_extra_reader() {
            let (u, dir) = on_file("extra");
            star(&u, "tr-6");
            let lent = Barrier::new(kept() + 1);
            std::thread::scope(|s| {
                for _ in 0..kept() {
                    s.spawn(|| {
                        let _r = u.reader().unwrap();
                        lent.wait();
                        std::thread::sleep(Duration::from_millis(1_000));
                    });
                }
                lent.wait();
                let mine = u.db();
                let t = Instant::now();
                assert_eq!(u.starred(&AccountId::from_raw("me"), Kind::Song).unwrap(), ["tr-6"]);
                assert!(t.elapsed() < Duration::from_millis(300), "it waited {:?} on itself", t.elapsed());
                drop(mine);
            });
            drop(u);
            let _ = std::fs::remove_dir_all(&dir);
        }

        /// H1, pin 4 (green before U1 and after): a user data in memory keeps no readers (`Turn::Writer`): its reads go on the
        /// writer, and no reader is ever opened.
        #[test]
        fn in_memory_the_writer_reads() {
            let u = UserData::open(None).unwrap();
            star(&u, "tr-7");
            assert_eq!(u.starred(&AccountId::from_raw("me"), Kind::Song).unwrap(), ["tr-7"]);
            assert_eq!(u.store.readers_opened(), 0, "a store in memory opened a reader");
        }
    }

    /// SE1 (SCENARIOS-S3: writes only inside `write(|tx| …)`, atomic by construction): a write stopped part-way (the fault
    /// hook failing its second write statement) leaves nothing changed. One red per kind SE1's map found here.
    mod se1 {
        use cratarr_domain::ids::AccountId;
        use super::super::UserData;

        /// A change and its log entry (`exclude_artist`: the exclusion, then its `change_log` row). RED before SE1: the
        /// exclusion stands without its entry, so a device that syncs by the log never hears of it.
        #[test]
        fn an_exclusion_stopped_part_way_leaves_nothing() {
            let u = UserData::open(None).unwrap();
            u.store.fail_write_at_for_tests(Some(2));
            assert!(u.exclude_artist(&AccountId::from_raw("me"), "glass harbour", "Glass Harbour").is_err(), "its second write was failed");
            u.store.fail_write_at_for_tests(None);
            assert!(u.excluded_artists(&AccountId::from_raw("me")).unwrap().is_empty(), "no exclusion without its log entry");
        }

        /// Writes in separate holds of the writer (`set_scrobble_target`: the target, then its queue told). RED before SE1: the
        /// target stands and its queue was never told.
        #[test]
        fn a_scrobble_target_set_part_way_leaves_nothing() {
            let u = UserData::open(None).unwrap();
            u.store.fail_write_at_for_tests(Some(2));
            assert!(u.set_scrobble_target(&AccountId::from_raw("me"), "lastfm", "someone", "{}").is_err(), "its second write was failed");
            u.store.fail_write_at_for_tests(None);
            assert!(u.scrobble_targets(&AccountId::from_raw("me")).unwrap().is_empty(), "no target without its queue told");
        }
    }
}
