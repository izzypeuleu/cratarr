//! Reading the library as the API shows it (decision 0030). Lists are read in two phases, Navidrome's pattern
//! (`persistence/sql_search.go`, translated): the page's row numbers first, over an index and without joins, then the
//! details of just those rows. User data (stars, plays, ratings) is added by the caller (`annotate`).

use cratarr_domain::ids::FolderKey;
use std::collections::{HashMap, HashSet};

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params_from_iter};

use super::api::{Album, Artist, ArtistRef, GenreRef, ReplayGain, Song, content_type, iso};
use super::copies::{Copy, Kind, copy_for};
use super::library::{Library, fts_query};
use super::listener::Listener;

const SONG_COLS: &str = "s.n, s.id, s.folder, s.path, s.album_id, s.title, s.artist, s.album, s.album_artist, s.track_no, s.disc_no,
  s.year, s.genre, s.bpm, s.duration_ms, s.size, s.suffix, s.kbps, s.created, s.mbid, s.cover,
  s.rg_track_gain, s.rg_track_peak, s.rg_album_gain, s.rg_album_peak, s.genres, (SELECT a.discs FROM albums a WHERE a.id = s.album_id)";
const ALBUM_COLS: &str = "a.n, a.id, a.name, a.artist, a.artist_id, a.year, a.genre, a.genres, a.song_count, a.duration_ms,
  a.created, a.mbid, a.compilation, a.cover, a.release_type, a.type_from, a.secondary, a.type_why, a.set_fields, a.whole_tracks";

/// An album's length in milliseconds, for a query over `albums a`: its songs' lengths summed, NULL when any song's is
/// unknown or nothing (`albums.duration_ms` counts those as nothing), as `source::total_secs`. Over the songs' album
/// index, in the query that reads the album's format and bitrate.
const ALBUM_LENGTH: &str = "(SELECT CASE WHEN count(*) = count(nullif(s.duration_ms, 0)) THEN sum(s.duration_ms) END FROM songs s WHERE s.album_id = a.id)";

/// What a built album's secondary types were heard from (`Library::secondaries_heard`, VR49): its MusicBrainz release, MusicBrainz's
/// and Discogs' secondaries as kept (none: not asked or not found), and the rule's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Heard {
    pub mbid: Option<String>,
    pub musicbrainz: Option<Vec<String>>,
    pub discogs: Option<Vec<String>>,
    pub rule: Vec<String>,
}

/// A copy as a source's album listing gives it (`Library::albums_in`).
#[derive(Debug, Clone)]
pub struct ListedCopy {
    pub album: Album,
    /// The copy's folder, relative to the catalogue folder.
    pub dir: String,
    pub format: Option<String>,
    /// Its lowest bitrate.
    pub kbps: Option<u32>,
    /// The album's length in seconds.
    pub secs: Option<f64>,
    pub bits: Option<u32>,
    pub rate: Option<u32>,
    /// When its first file came, epoch seconds.
    pub added: Option<i64>,
    /// Its files' bytes, added up.
    pub size: u64,
    /// How many of the record's tracks it holds.
    pub tracks: u32,
}

/// An album as Classical and Other versions read it (0.10, `Library::work_albums`): its id (what its tags and marks are kept
/// under), name, artist, year, MusicBrainz release, its files' genres, its album artists; and (0.13) its tracks, and whether it
/// is a mix of others' (a compilation or a soundtrack).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorkAlbum {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub year: Option<u32>,
    pub release: Option<String>,
    pub genres: Vec<String>,
    pub artists: Vec<WorkArtist>,
    pub tracks: u32,
    pub mixed: bool,
}

/// One of an album's album artists: their library id, name, and MusicBrainz id where the files carry one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorkArtist {
    pub id: String,
    pub name: String,
    pub mbid: Option<String>,
}

/// A song as Other versions reads it (0.10, `Library::work_songs`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorkSong {
    pub id: String,
    pub album: String,
    /// Its MusicBrainz recording (the files' `musicbrainz_trackid`).
    pub recording: Option<String>,
    pub disc: Option<u32>,
    pub track: Option<u32>,
    pub title: String,
    pub artist: String,
    pub year: Option<u32>,
    /// Its length in seconds, where known (0.12, decision 0086: a work's recording shows its length).
    pub duration_secs: Option<f64>,
}

/// A song in Cratarr's ids, with its album's name and album artist (see `Library::song_ids`).
#[allow(dead_code)] // for the pushed player state (decision 0031), which comes next
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SongIds {
    pub song_id: String,
    pub album_id: String,
    pub album: String,
    pub album_artist: String,
}

/// How album lists are ordered (`getAlbumList2`'s types that the library alone decides).
#[derive(Debug, Clone, PartialEq)]
pub enum AlbumOrder {
    Newest,
    ByName,
    ByArtist,
    Random,
    ByYear { from: u32, to: u32 },
    ByGenre(String),
}

/// A song of the genre in parameter `n`: any of its genres, whole, regardless of capitals (as albums are found).
fn any_genre(n: usize) -> String {
    format!("('\u{1f}' || genres || '\u{1f}') LIKE ('%\u{1f}' || ?{n} || '\u{1f}%')")
}

fn song_of(r: &rusqlite::Row) -> rusqlite::Result<Song> {
    let suffix: Option<String> = r.get(16)?;
    let suffix = suffix.unwrap_or_default();
    let created: Option<i64> = r.get(18)?;
    let genre: Option<String> = r.get(12)?;
    let album_id: String = r.get(4)?;
    Ok(Song {
        id: r.get(1)?,
        parent: album_id.clone(),
        is_dir: false,
        title: r.get(5)?,
        album: r.get(7)?,
        artist: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
        track: r.get(9)?,
        year: r.get(11)?,
        // Every genre (OpenSubsonic's list); the one-genre field has the first.
        genres: r.get::<_, String>(25)?.split('\u{1f}').filter(|g| !g.is_empty()).map(|g| GenreRef { name: g.into() }).collect(),
        genre,
        cover_art: r.get::<_, Option<String>>(20)?.unwrap_or_else(|| album_id.clone()),
        size: r.get::<_, i64>(15)?.max(0) as u64,
        content_type: content_type(&suffix).to_string(),
        duration: r.get::<_, Option<i64>>(14)?.map_or(0, |d| (d.max(0) as u64 + 500) / 1000),
        bit_rate: r.get(17)?,
        path: r.get(3)?,
        disc_number: r.get(10)?,
        disc_count: r.get(26)?,
        created: created.map(iso),
        album_id,
        bpm: r.get(13)?,
        music_brainz_id: r.get(19)?,
        display_album_artist: r.get::<_, Option<String>>(8)?.unwrap_or_default(),
        replay_gain: ReplayGain::of(r.get(21)?, r.get(22)?, r.get(23)?, r.get(24)?),
        suffix,
        kind: "music",
        media_type: "song",
        ..Song::default()
    })
}

fn album_of(r: &rusqlite::Row) -> rusqlite::Result<Album> {
    let created: Option<i64> = r.get(10)?;
    let genres: String = r.get(7)?;
    let artist: String = r.get(3)?;
    let id: String = r.get(1)?;
    let mut release = release_of(r.get(14)?, r.get(15)?, r.get::<_, Option<String>>(16)?.as_deref(), r.get(17)?);
    release.set = r.get::<_, String>(18)?.split('\u{1f}').filter(|f| !f.is_empty()).map(str::to_string).collect();
    release.whole_tracks = r.get::<_, Option<i64>>(19)?.map(|t| t.max(0) as u32);
    Ok(Album {
        cover_art: r.get::<_, Option<String>>(13)?.unwrap_or_else(|| id.clone()),
        id,
        name: r.get(2)?,
        display_artist: artist.clone(),
        artist,
        artist_id: r.get(4)?,
        year: r.get(5)?,
        genre: r.get(6)?,
        genres: genres.split('\u{1f}').filter(|g| !g.is_empty()).map(|g| GenreRef { name: g.into() }).collect(),
        song_count: r.get::<_, i64>(8)?.max(0) as u32,
        duration: (r.get::<_, i64>(9)?.max(0) as u64 + 500) / 1000,
        created: created.map(iso),
        music_brainz_id: r.get(11)?,
        is_compilation: r.get(12)?,
        release_types: release.kind.iter().chain(&release.secondary).map(|w| super::library::type_label(w)).collect(),
        release,
        ..Album::default()
    })
}

/// An album's release type as kept (0.9.6; the rule that decided it, 0.13).
fn release_of(kind: Option<String>, from: Option<String>, secondary: Option<&str>, why: Option<String>) -> crate::source::ReleaseType {
    crate::source::ReleaseType {
        kind,
        type_from: from,
        type_why: why,
        secondary: secondary.unwrap_or_default().split('\u{1f}').filter(|s| !s.is_empty()).map(str::to_string).collect(),
        ..Default::default()
    }
}

/// The filter on one catalogue folder for a query on `albums` under the name `table`: an album is in every folder a copy
/// of it is in. Nothing without a folder.
fn album_in_folder(folder: Option<FolderKey>, table: &str) -> String {
    folder.map_or(String::new(), |f| format!(" AND EXISTS (SELECT 1 FROM copies c WHERE c.album = {table}.id AND c.folder = {})", f.number()))
}

/// The same for a query on `songs`: a song is in every folder a file of it is in.
fn song_in_folder(folder: Option<FolderKey>, table: &str) -> String {
    folder.map_or(String::new(), |f| format!(" AND EXISTS (SELECT 1 FROM copy_files c WHERE c.song = {table}.id AND c.folder = {})", f.number()))
}

/// Rows by number, in the order given (the second phase).
fn by_numbers<T>(db: &Connection, table: &str, cols: &str, alias: &str, ns: &[i64], f: fn(&rusqlite::Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
    if ns.is_empty() {
        return Ok(Vec::new());
    }
    let marks = vec!["?"; ns.len()].join(",");
    let mut st = db.prepare(&format!("SELECT {cols} FROM {table} {alias} WHERE {alias}.n IN ({marks})"))?;
    let mut found: HashMap<i64, T> = HashMap::new();
    let rows = st.query_map(params_from_iter(ns.iter()), |r| Ok((r.get::<_, i64>(0)?, f(r)?)))?;
    for row in rows {
        let (n, v) = row?;
        found.insert(n, v);
    }
    Ok(ns.iter().filter_map(|n| found.remove(n)).collect())
}

/// The row numbers of a query's page (the first phase).
fn numbers(db: &Connection, sql: &str, params: &[&dyn rusqlite::ToSql]) -> Result<Vec<i64>> {
    let mut st = db.prepare_cached(sql)?;
    let rows = st.query_map(params, |r| r.get::<_, i64>(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// What `Library::find` found (decision 0072): each with why it was found, where it was not by its own name.
#[derive(Debug, Default)]
pub struct Found {
    pub albums: Vec<(Album, Hit)>,
    pub artists: Vec<(Artist, Hit)>,
    pub tracks: Vec<Song>,
    /// Genres and how many tracks they have.
    pub genres: Vec<(String, u32)>,
    /// How many of each match in all, beyond the `limit` shown.
    pub totals: Totals,
}

/// One track of the Library page's Tracks list (0.9.4): what its row shows. `plays` and `favorite` are the asking
/// account's, filled in by `app::tracks`; `order_title` only orders it.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct TrackRow {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_id: String,
    /// Its record's type and secondary types as the Library list serves them (GOTO.S1): a track's Go to names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<String>>", optional))]
    pub album_secondary: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub track_no: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub disc_no: Option<i64>,
    /// Seconds.
    pub duration: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub year: Option<i64>,
    /// When it came into the library (epoch seconds).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub added: Option<i64>,
    pub plays: u32,
    pub favorite: bool,
    /// Its file's kind (`flac`, `mp3`…) and bitrate (kbps).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub bitrate: Option<i64>,
    /// Its tempo (BPM), its album's artist, and when the asking account last played it (epoch seconds) (0.9.7: the
    /// Tracks table's columns).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub bpm: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album_artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub last_played: Option<i64>,
    #[serde(skip)]
    pub order_title: String,
}

fn track_row(r: &rusqlite::Row) -> rusqlite::Result<TrackRow> {
    Ok(TrackRow {
        id: r.get(0)?,
        title: r.get(1)?,
        artist: r.get(2)?,
        album: r.get(3)?,
        album_id: r.get(4)?,
        track_no: r.get(5)?,
        disc_no: r.get(6)?,
        duration: r.get::<_, Option<i64>>(7)?.map_or(0, |d| (d.max(0) as u64 + 500) / 1000),
        year: r.get(8)?,
        added: r.get(9)?,
        plays: 0,
        favorite: false,
        format: r.get::<_, Option<String>>(10)?.filter(|s| !s.is_empty()),
        bitrate: r.get(11)?,
        order_title: r.get(12)?,
        bpm: r.get::<_, Option<i64>>(13)?.filter(|b| *b > 0),
        album_artist: r.get::<_, Option<String>>(14)?.filter(|a| !a.is_empty()),
        last_played: None,
        album_type: r.get(15)?,
        album_secondary: r.get::<_, Option<String>>(16)?.unwrap_or_default().split('\u{1f}').filter(|s| !s.is_empty()).map(str::to_string).collect(),
    })
}

const TRACK_ROW_COLS: &str = "s.id, s.title, coalesce(s.artist, ''), s.album, s.album_id, s.track_no, s.disc_no, s.duration_ms, s.year, s.created,
  s.suffix, s.kbps, s.order_title, s.bpm, s.album_artist,
  (SELECT a.release_type FROM albums a WHERE a.id = s.album_id), (SELECT a.secondary FROM albums a WHERE a.id = s.album_id)";

/// How many albums, artists, tracks and genres a search matches in all (decision 0072: a group's header counts them).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Totals {
    pub albums: usize,
    pub artists: usize,
    pub tracks: usize,
    pub genres: usize,
}

/// Why something was found: on its `name`, its `artist`, one of its `track`s or `album`s (`text`, and how many).
#[derive(Debug, Clone, Default)]
pub struct Hit {
    pub on: &'static str,
    pub text: String,
    pub count: Option<u32>,
}

/// The FTS5 query for the words, each with the index terms it meets with typos (0.9.7, `search::typo_terms`): the
/// terms of the songs', albums' and artists' indexes that begin with its first letter.
fn typo_fts_query(db: &Connection, words: &[String]) -> Result<Option<String>> {
    let mut typo = Vec::with_capacity(words.len());
    for w in words {
        let Some(first) = w.chars().next().filter(|_| cratarr_core::search::typo_budget(w) > 0) else {
            typo.push(Vec::new());
            continue;
        };
        let from = first.to_string();
        let to = char::from_u32(first as u32 + 1).map_or_else(|| format!("{first}\u{10ffff}"), |c| c.to_string());
        let mut terms: Vec<String> = Vec::new();
        for table in ["songs_vocab", "albums_vocab", "artists_vocab"] {
            let mut st = db.prepare_cached(&format!("SELECT term FROM {table} WHERE term >= ?1 AND term < ?2"))?;
            terms.extend(st.query_map([&from, &to], |r| r.get::<_, String>(0))?.filter_map(Result::ok));
        }
        terms.sort_unstable();
        terms.dedup();
        typo.push(cratarr_core::search::typo_terms(w, terms.iter().map(String::as_str)));
    }
    Ok(cratarr_core::search::fts_with(words, &typo))
}

/// Most candidates a kind's trigram table gives search (0.12), for the matcher to judge.
const TRIGRAM_CANDIDATES: i64 = 200;

/// What a kind's trigram table adds to its FTS hits (0.12: one matcher, search in general; `library::TRIGRAMS`): the
/// names sharing trigrams with the words' letters (`search::trigram_query`), the most alike first by the table's bm25,
/// at most `TRIGRAM_CANDIDATES`; of those, the ones the matcher finds (`matcher::score_name`: exact, a start, or alike
/// at its `FLOOR` or above) that the FTS query `fq` does not (none of `have`, the FTS hits taken; none `fts` matches
/// at all, asked only when one is left). By row number and id, the most alike first. None under three letters.
#[allow(clippy::too_many_arguments)]
/// `on`: what keeps a row `t` of a library switched on (`On`; nothing where none is off).
#[allow(clippy::too_many_arguments)]
fn trigram_extras(db: &Connection, tri: &str, table: &str, column: &str, fts: &str, fq: &str, words: &[String], have: &[i64], on: &str) -> Result<Vec<(i64, String)>> {
    let Some(tq) = cratarr_core::search::trigram_query(words) else { return Ok(Vec::new()) };
    let q = words.join(" ");
    let mut st = db.prepare_cached(&format!(
        "SELECT f.rowid, t.id, t.{column} FROM {tri} f JOIN {table} t ON t.n = f.rowid WHERE {tri} MATCH ?1{on} ORDER BY bm25({tri}) LIMIT ?2"
    ))?;
    let candidates: Vec<(i64, String, String)> =
        st.query_map(rusqlite::params![tq, TRIGRAM_CANDIDATES], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut found: Vec<(i64, String)> = candidates
        .into_iter()
        .filter(|(n, _, _)| !have.contains(n))
        .filter(|(_, _, name)| cratarr_rules::matcher::score_name(&q, &cratarr_rules::matcher::Name::new(name.as_str())).is_some())
        .map(|(n, id, _)| (n, id))
        .collect();
    if !found.is_empty() {
        // Hits of the FTS query beyond those taken are its own (found, ranked, counted there): not added again.
        let all: std::collections::HashSet<i64> = numbers(db, &format!("SELECT rowid FROM {fts} WHERE {fts} MATCH ?1"), &[&fq])?.into_iter().collect();
        found.retain(|(n, _)| !all.contains(n));
    }
    Ok(found)
}

/// How many of a kind's trigram extras (`trigram_extras`, by id) the ids `sql` gives for `q` leave out: what they add to
/// the kind's count. Not asked without any.
fn beyond(db: &Connection, sql: &str, q: &str, extras: &[(i64, String)]) -> Result<usize> {
    if extras.is_empty() {
        return Ok(0);
    }
    let mut st = db.prepare_cached(sql)?;
    let ids: std::collections::HashSet<String> = st.query_map([q], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(extras.iter().filter(|(_, id)| !ids.contains(id)).count())
}

/// What keeps a search's hit of a library switched on (SCENARIOS-DC1b LC7: global search follows the switch), as SQL beside a query's
/// other terms: a record with a copy in a library on, a track with a file in one, an artist with a record in one (LC9's one rule, "a
/// record is on": any of its copies in a library switched on). Nothing where none is off.
struct On(String);

impl On {
    fn of(off: &[i64]) -> Self {
        Self(off.iter().map(i64::to_string).collect::<Vec<_>>().join(","))
    }

    fn album(&self, id: &str) -> String {
        if self.0.is_empty() { String::new() } else { format!(" AND EXISTS (SELECT 1 FROM copies c WHERE c.album = {id} AND c.folder NOT IN ({}))", self.0) }
    }

    fn song(&self, id: &str) -> String {
        if self.0.is_empty() { String::new() } else { format!(" AND EXISTS (SELECT 1 FROM copy_files c WHERE c.song = {id} AND c.folder NOT IN ({}))", self.0) }
    }

    fn artist(&self, id: &str) -> String {
        if self.0.is_empty() {
            String::new()
        } else {
            format!(" AND EXISTS (SELECT 1 FROM album_artists x JOIN copies c ON c.album = x.album_id WHERE x.artist_id = {id} AND c.folder NOT IN ({}))", self.0)
        }
    }
}

/// Search asks the index for this many times what it shows (0.9.7), at most `WIDEST`, and ranks them before the cut.
/// Show all asks for more than `WIDEST` by itself (2,000 at the deepest, `app::search`): then for just that.
const WIDER: usize = 4;
const WIDEST: usize = 200;

/// How many songs `Library::albums_of` asks in one read (far below SQLite's limit on parameters).
const ALBUMS_OF_AT_ONCE: usize = 500;

impl Library {
    /// Fills songs' artists and album artists (OpenSubsonic's lists).
    fn song_artists(&self, db: &Connection, songs: &mut [Song]) -> Result<()> {
        let mut st = db.prepare_cached("SELECT artist_id, name FROM song_artists WHERE song_id = ?1 ORDER BY position")?;
        let mut aa = db.prepare_cached("SELECT artist_id, name FROM album_artists WHERE album_id = ?1 ORDER BY position")?;
        let mut album_cache: HashMap<String, Vec<ArtistRef>> = HashMap::new();
        for s in songs.iter_mut() {
            s.artists = st.query_map([&s.id], |r| Ok(ArtistRef { id: r.get(0)?, name: r.get(1)? }))?.collect::<rusqlite::Result<_>>()?;
            s.display_artist = s.artist.clone();
            if let Some(first) = s.artists.first() {
                s.artist_id = first.id.clone();
            }
            if !album_cache.contains_key(&s.album_id) {
                let refs: Vec<ArtistRef> = aa.query_map([&s.album_id], |r| Ok(ArtistRef { id: r.get(0)?, name: r.get(1)? }))?.collect::<rusqlite::Result<_>>()?;
                album_cache.insert(s.album_id.clone(), refs);
            }
            s.album_artists = album_cache[&s.album_id].clone();
        }
        Ok(())
    }

    fn album_artists(&self, db: &Connection, albums: &mut [Album]) -> Result<()> {
        let mut aa = db.prepare_cached("SELECT artist_id, name FROM album_artists WHERE album_id = ?1 ORDER BY position")?;
        for a in albums.iter_mut() {
            a.artists = aa.query_map([&a.id], |r| Ok(ArtistRef { id: r.get(0)?, name: r.get(1)? }))?.collect::<rusqlite::Result<_>>()?;
        }
        Ok(())
    }

    /// A page of albums in one of the library's own orders; `folder` limits it to one music folder.
    pub fn album_list(&self, order: &AlbumOrder, size: usize, offset: usize, folder: Option<FolderKey>) -> Result<Vec<Album>> {
        let db = self.reader()?;
        let f = album_in_folder(folder, "albums");
        let (filter, by): (String, &str) = match order {
            AlbumOrder::Newest => (String::new(), "created DESC, n"),
            AlbumOrder::ByName => (String::new(), "order_name, n"),
            AlbumOrder::ByArtist => (String::new(), "(SELECT order_name FROM artists WHERE artists.id = albums.artist_id), year, n"),
            AlbumOrder::Random => (String::new(), "random()"),
            AlbumOrder::ByYear { from, to } if from <= to => (format!(" AND year BETWEEN {from} AND {to}"), "year, order_name, n"),
            AlbumOrder::ByYear { from, to } => (format!(" AND year BETWEEN {to} AND {from}"), "year DESC, order_name, n"),
            AlbumOrder::ByGenre(_) => (" AND ('\u{1f}' || genres || '\u{1f}') LIKE ('%\u{1f}' || ?3 || '\u{1f}%')".into(), "order_name, n"),
        };
        let sql = format!("SELECT n FROM albums WHERE 1=1{f}{filter} ORDER BY {by} LIMIT ?1 OFFSET ?2");
        let ns = match order {
            AlbumOrder::ByGenre(g) => numbers(&db, &sql, &[&(size as i64), &(offset as i64), g])?,
            _ => numbers(&db, &sql, &[&(size as i64), &(offset as i64)])?,
        };
        let mut albums = by_numbers(&db, "albums", ALBUM_COLS, "a", &ns, album_of)?;
        self.album_artists(&db, &mut albums)?;
        Ok(albums)
    }

    /// Albums by id, in the order given; unknown ids are left out.
    pub fn albums_by_id(&self, ids: &[String]) -> Result<Vec<Album>> {
        let db = self.reader()?;
        let mut ns = Vec::new();
        {
            let mut st = db.prepare_cached("SELECT n FROM albums WHERE id = ?1")?;
            for id in ids {
                if let Ok(n) = st.query_row([id], |r| r.get::<_, i64>(0)) {
                    ns.push(n);
                }
            }
        }
        let mut albums = by_numbers(&db, "albums", ALBUM_COLS, "a", &ns, album_of)?;
        self.album_artists(&db, &mut albums)?;
        Ok(albums)
    }

    /// Every song's id, in the library's own order (a play of all of it, app::play).
    pub fn all_song_ids(&self) -> Result<Vec<String>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT id FROM songs ORDER BY n")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Songs by id, in the order given; unknown ids are left out.
    pub fn songs_by_id(&self, ids: &[String]) -> Result<Vec<Song>> {
        let db = self.reader()?;
        let mut ns = Vec::new();
        {
            let mut st = db.prepare_cached("SELECT n FROM songs WHERE id = ?1")?;
            for id in ids {
                if let Ok(n) = st.query_row([id], |r| r.get::<_, i64>(0)) {
                    ns.push(n);
                }
            }
        }
        let mut songs = by_numbers(&db, "songs", SONG_COLS, "s", &ns, song_of)?;
        self.song_artists(&db, &mut songs)?;
        Ok(songs)
    }

    /// An album with its songs in disc and track order.
    pub fn album(&self, id: &str) -> Result<Option<Album>> {
        let Some(mut album) = self.albums_by_id(&[id.to_string()])?.pop() else { return Ok(None) };
        let db = self.reader()?;
        // One order (T-COU-4): a song with no place after those with one, by path.
        let ns = numbers(&db, "SELECT n FROM songs WHERE album_id = ?1 ORDER BY coalesce(disc_no, 1), track_no IS NULL, track_no, rel", &[&id])?;
        let mut songs = by_numbers(&db, "songs", SONG_COLS, "s", &ns, song_of)?;
        self.song_artists(&db, &mut songs)?;
        album.song = Some(songs);
        Ok(Some(album))
    }

    /// Every artist credited as an album artist, by name order (`getArtists`).
    pub fn album_artists_index(&self) -> Result<Vec<Artist>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached(
            "SELECT id, name, mbid, album_count, order_name FROM artists WHERE album_count > 0 ORDER BY order_name, n",
        )?;
        let rows = st.query_map([], artist_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every served artist, an album's or only a track's, by name order (Health's Artists perhaps one).
    pub fn artists_every(&self) -> Result<Vec<Artist>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT id, name, mbid, album_count, order_name FROM artists ORDER BY order_name, n")?;
        let rows = st.query_map([], artist_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Tests elsewhere: a served credit of `song` to `artist` (`ar-<n>`) as `name`, as 0.17's build credited a spelling it gave an
    /// artist of its own (MATCH.3's ghost).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn credit_for_tests(&self, song: &str, artist: &str, name: &str) {
        self.writer_for_tests().execute("INSERT OR REPLACE INTO song_artists (song_id, artist_id, name, position, featuring) VALUES (?1, ?2, ?3, 9, 0)", rusqlite::params![song, artist, name]).unwrap();
    }

    /// Tests elsewhere: a served artist (`ar-<n>`) named `name`, as 0.17's library served it (a name the catalogue's name fact would
    /// work out otherwise now).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn artist_named_for_tests(&self, artist: &str, name: &str) {
        self.writer_for_tests().execute("UPDATE artists SET name = ?2 WHERE id = ?1", rusqlite::params![artist, name]).unwrap();
    }

    /// Every artist a song or an album credits, by their number for life: a track's credit is held here, not in the catalogue
    /// (RT01b: never forgotten while credited). Blocking.
    pub fn artists_credited(&self) -> Result<std::collections::BTreeSet<i64>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT artist_id FROM song_artists UNION SELECT artist_id FROM album_artists")?;
        let credited: Vec<String> = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(credited.iter().filter_map(|id| cratarr_library::ids::artist_number(id)).collect())
    }

    /// Every way the songs and albums credit each artist by id, as built (each credit's own spelling: "Sinead O’Connor" beside
    /// "Sinead O'Connor"): what the device's index finds an artist by besides its one name and its aliases. Blocking.
    pub fn credited_spellings(&self) -> Result<HashMap<i64, Vec<String>>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT artist_id, name FROM song_artists UNION SELECT artist_id, name FROM album_artists ORDER BY 1, 2")?;
        let mut out: HashMap<i64, Vec<String>> = HashMap::new();
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (id, name) = row?;
            if let Some(artist) = cratarr_library::ids::artist_number(&id) {
                out.entry(artist).or_default().push(name);
            }
        }
        Ok(out)
    }

    /// An artist with their albums, newest release last.
    /// The songs credited to an artist by id (`song_artists`): what its plays are worked out from (NAMES.25). Blocking.
    pub fn artist_songs(&self, id: &str) -> Result<Vec<String>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT DISTINCT song_id FROM song_artists WHERE artist_id = ?1 ORDER BY song_id")?;
        Ok(st.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn artist(&self, id: &str) -> Result<Option<Artist>> {
        let db = self.reader()?;
        let artist = {
            let mut st = db.prepare_cached("SELECT id, name, mbid, album_count, order_name FROM artists WHERE id = ?1")?;
            let found = st.query_map([id], artist_of)?.next().transpose()?;
            found
        };
        let Some(mut artist) = artist else { return Ok(None) };
        let ns = numbers(
            &db,
            "SELECT a.n FROM album_artists x JOIN albums a ON a.id = x.album_id WHERE x.artist_id = ?1 ORDER BY a.year, a.order_name",
            &[&id],
        )?;
        let mut albums = by_numbers(&db, "albums", ALBUM_COLS, "a", &ns, album_of)?;
        self.album_artists(&db, &mut albums)?;
        artist.album = Some(albums);
        Ok(Some(artist))
    }

    /// An artist's work (the artist panel): the albums credited to them and the albums they only appear on (credited
    /// on a track), both newest first, and the songs credited to them or on their albums, album by album in disc and
    /// track order.
    pub fn artist_works(&self, artist_id: &str) -> Result<(Vec<Album>, Vec<Album>, Vec<Song>)> {
        let db = self.reader()?;
        let own = numbers(
            &db,
            "SELECT a.n FROM album_artists x JOIN albums a ON a.id = x.album_id WHERE x.artist_id = ?1
               ORDER BY a.year DESC, a.order_name, a.n",
            &[&artist_id],
        )?;
        let on = numbers(
            &db,
            "SELECT DISTINCT a.n, a.year, a.order_name FROM song_artists x JOIN songs s ON s.id = x.song_id JOIN albums a ON a.id = s.album_id
               WHERE x.artist_id = ?1 AND NOT EXISTS (SELECT 1 FROM album_artists y WHERE y.album_id = a.id AND y.artist_id = ?1)
               ORDER BY a.year DESC, a.order_name, a.n",
            &[&artist_id],
        )?;
        let songs = numbers(
            &db,
            "SELECT s.n FROM songs s JOIN albums a ON a.id = s.album_id
               WHERE s.album_id IN (SELECT album_id FROM album_artists WHERE artist_id = ?1)
                  OR s.id IN (SELECT song_id FROM song_artists WHERE artist_id = ?1)
               ORDER BY a.year DESC, a.order_name, a.n, coalesce(s.disc_no, 1), s.track_no IS NULL, s.track_no, s.rel",
            &[&artist_id],
        )?;
        let mut own = by_numbers(&db, "albums", ALBUM_COLS, "a", &own, album_of)?;
        let mut on = by_numbers(&db, "albums", ALBUM_COLS, "a", &on, album_of)?;
        self.album_artists(&db, &mut own)?;
        self.album_artists(&db, &mut on)?;
        let songs = by_numbers(&db, "songs", SONG_COLS, "s", &songs, song_of)?;
        Ok((own, on, songs))
    }

    /// Genres with their song and album counts.
    pub fn genres(&self) -> Result<Vec<(String, u32, u32)>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT name, song_count, album_count FROM genres ORDER BY name COLLATE NOCASE")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Random songs, optionally of a genre, in a year range, in a folder.
    pub fn random_songs(&self, size: usize, genre: Option<&str>, years: (Option<u32>, Option<u32>), folder: Option<FolderKey>) -> Result<Vec<Song>> {
        let db = self.reader()?;
        let mut sql = String::from("SELECT n FROM songs WHERE 1=1");
        let mut p: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        if let Some(g) = genre {
            p.push(Box::new(g.to_string()));
            sql.push_str(&format!(" AND {}", any_genre(p.len())));
        }
        if let Some(y) = years.0 {
            sql.push_str(&format!(" AND year >= {y}"));
        }
        if let Some(y) = years.1 {
            sql.push_str(&format!(" AND year <= {y}"));
        }
        sql.push_str(&song_in_folder(folder, "songs"));
        sql.push_str(&format!(" ORDER BY random() LIMIT {size}"));
        let refs: Vec<&dyn rusqlite::ToSql> = p.iter().map(|b| b.as_ref()).collect();
        let ns = numbers(&db, &sql, &refs)?;
        let mut songs = by_numbers(&db, "songs", SONG_COLS, "s", &ns, song_of)?;
        self.song_artists(&db, &mut songs)?;
        Ok(songs)
    }

    /// Songs of a genre, by title.
    pub fn songs_by_genre(&self, genre: &str, size: usize, offset: usize, folder: Option<FolderKey>) -> Result<Vec<Song>> {
        let db = self.reader()?;
        let f = song_in_folder(folder, "songs");
        let ns = numbers(
            &db,
            &format!("SELECT n FROM songs WHERE {}{f} ORDER BY order_title, n LIMIT ?2 OFFSET ?3", any_genre(1)),
            &[&genre, &(size as i64), &(offset as i64)],
        )?;
        let mut songs = by_numbers(&db, "songs", SONG_COLS, "s", &ns, song_of)?;
        self.song_artists(&db, &mut songs)?;
        Ok(songs)
    }

    /// `search3`: artists, albums and songs matching what was typed, best first; an empty query lists everything in
    /// name order (clients sync whole libraries that way).
    #[allow(clippy::too_many_arguments)]
    pub fn search(&self, query: &str, artists: (usize, usize), albums: (usize, usize), songs: (usize, usize), folder: Option<FolderKey>) -> Result<(Vec<Artist>, Vec<Album>, Vec<Song>)> {
        let db = self.reader()?;
        let q = query.trim().trim_matches('"');
        let (album_f, song_f) = (album_in_folder(folder, "a"), song_in_folder(folder, "s"));
        let (artist_ns, album_ns, song_ns) = if q.is_empty() {
            (
                numbers(&db, "SELECT n FROM artists WHERE album_count > 0 ORDER BY order_name, n LIMIT ?1 OFFSET ?2", &[&(artists.0 as i64), &(artists.1 as i64)])?,
                numbers(&db, &format!("SELECT n FROM albums a WHERE 1=1{album_f} ORDER BY order_name, n LIMIT ?1 OFFSET ?2"), &[&(albums.0 as i64), &(albums.1 as i64)])?,
                numbers(&db, &format!("SELECT n FROM songs s WHERE 1=1{song_f} ORDER BY order_title, n LIMIT ?1 OFFSET ?2"), &[&(songs.0 as i64), &(songs.1 as i64)])?,
            )
        } else if let Some(fq) = fts_query(q) {
            // bm25 column weights as Navidrome's: the name counts most.
            (
                numbers(&db, "SELECT rowid FROM artists_fts WHERE artists_fts MATCH ?1 ORDER BY bm25(artists_fts) LIMIT ?2 OFFSET ?3", &[&fq, &(artists.0 as i64), &(artists.1 as i64)])?,
                numbers(
                    &db,
                    &format!("SELECT f.rowid FROM albums_fts f JOIN albums a ON a.n = f.rowid WHERE albums_fts MATCH ?1{album_f} ORDER BY bm25(albums_fts, 10.0, 2.0) LIMIT ?2 OFFSET ?3"),
                    &[&fq, &(albums.0 as i64), &(albums.1 as i64)],
                )?,
                numbers(
                    &db,
                    &format!("SELECT f.rowid FROM songs_fts f JOIN songs s ON s.n = f.rowid WHERE songs_fts MATCH ?1{song_f} ORDER BY bm25(songs_fts, 10.0, 2.0, 1.0) LIMIT ?2 OFFSET ?3"),
                    &[&fq, &(songs.0 as i64), &(songs.1 as i64)],
                )?,
            )
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };
        let found_artists = {
            let mut out = Vec::new();
            let mut st = db.prepare_cached("SELECT id, name, mbid, album_count, order_name FROM artists WHERE n = ?1")?;
            for n in artist_ns {
                if let Some(a) = st.query_map([n], artist_of)?.next() {
                    out.push(a?);
                }
            }
            out
        };
        let mut found_albums = by_numbers(&db, "albums", ALBUM_COLS, "a", &album_ns, album_of)?;
        self.album_artists(&db, &mut found_albums)?;
        let mut found_songs = by_numbers(&db, "songs", SONG_COLS, "s", &song_ns, song_of)?;
        self.song_artists(&db, &mut found_songs)?;
        Ok((found_artists, found_albums, found_songs))
    }

    /// A structured search of the library (decision 0072): albums by their own name or artist and by their tracks,
    /// artists by their name and by their albums, tracks, and genres; `limit` of each, the best first. `words` as
    /// `crate::search::words` reads a query.
    pub fn find(&self, words: &[String], limit: usize) -> Result<Found> {
        self.find_on(words, limit, &[])
    }

    /// `find` of what the libraries switched on hold (`off`: the catalogue folders switched off; SCENARIOS-DC1b LC7): every hit opens
    /// to something, and each kind's count is of those (the owner, 2026-11-02: "a number never promises more than you get").
    pub fn find_on(&self, words: &[String], limit: usize, off: &[i64]) -> Result<Found> {
        let on = On::of(off);
        let db = self.reader()?;
        let Some(fq) = typo_fts_query(&db, words)? else { return Ok(Found::default()) };
        let lim = limit as i64;
        // More asked of the index than are shown (0.9.7): ranked here (`search::rank`, a direct hit first) before the
        // cut, so one found by its artist or album cannot push one named by the words out of the first `limit`.
        let wide = (limit * WIDER).min(WIDEST).max(limit) as i64;
        let ranked = |names: Vec<&str>| -> Vec<usize> {
            let n = names.len();
            let mut order: Vec<(usize, f32)> = names.iter().enumerate().map(|(i, name)| (i, cratarr_rules::matcher::rank(name, words, i, n))).collect();
            order.sort_by(|a, b| b.1.total_cmp(&a.1));
            order.into_iter().take(limit).map(|(i, _)| i).collect()
        };
        fn pick<T: Clone>(list: &[T], order: &[usize]) -> Vec<T> {
            order.iter().map(|&i| list[i].clone()).collect()
        }
        // Albums by themselves, the name counting most, with those only the trigram table finds by their name (0.12);
        // then those found only by a track's title.
        let mut own = numbers(
            &db,
            &format!("SELECT f.rowid FROM albums_fts f JOIN albums a ON a.n = f.rowid WHERE albums_fts MATCH ?1{} ORDER BY bm25(albums_fts, 10.0, 2.0) LIMIT ?2", on.album("a.id")),
            &[&fq, &wide],
        )?;
        let album_extras = trigram_extras(&db, "albums_tri_fts", "albums", "name", "albums_fts", &fq, words, &own, &on.album("t.id"))?;
        own.extend(album_extras.iter().map(|(n, _)| *n));
        let listed = by_numbers(&db, "albums", ALBUM_COLS, "a", &own, album_of)?;
        let listed = pick(&listed, &ranked(listed.iter().map(|a| a.name.as_str()).collect()));
        let mut albums: Vec<(Album, Hit)> = listed
            .into_iter()
            .map(|a| {
                let on = if cratarr_core::search::matches(&a.name, words) { "name" } else { "artist" };
                let text = if on == "name" { a.name.clone() } else { a.artist.clone() };
                (a, Hit { on, text, count: None })
            })
            .collect();
        let title_q = format!("title : ({fq})");
        let count = |sql: &str, params: &[&dyn rusqlite::ToSql]| -> Result<usize> { Ok(db.prepare_cached(sql)?.query_row(params, |r| r.get::<_, i64>(0))?.max(0) as usize) };
        let mut totals = Totals {
            albums: count(
                &format!(
                    "SELECT count(*) FROM (SELECT a.id FROM albums_fts f JOIN albums a ON a.n = f.rowid WHERE albums_fts MATCH ?1{}
                     UNION SELECT s.album_id FROM songs_fts f JOIN songs s ON s.n = f.rowid WHERE songs_fts MATCH ?2{})",
                    on.album("a.id"),
                    on.album("s.album_id")
                ),
                &[&fq, &title_q],
            )?,
            ..Totals::default()
        };
        // The trigram table's, none of the albums' FTS hits: those not found by a track's title either (0.12).
        totals.albums += beyond(&db, "SELECT DISTINCT s.album_id FROM songs_fts f JOIN songs s ON s.n = f.rowid WHERE songs_fts MATCH ?1", &title_q, &album_extras)?;
        let mut st = db.prepare_cached(&format!(
            "SELECT s.album_id, count(*), min(s.title) FROM songs_fts f JOIN songs s ON s.n = f.rowid WHERE songs_fts MATCH ?1{}
             GROUP BY s.album_id ORDER BY count(*) DESC LIMIT ?2",
            on.album("s.album_id")
        ))?;
        let by_tracks: Vec<(String, u32, String)> =
            st.query_map(rusqlite::params![title_q, lim], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u32, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        for (id, count, title) in by_tracks {
            if albums.len() >= limit || albums.iter().any(|(a, _)| a.id == id) {
                continue;
            }
            let ns = numbers(&db, "SELECT n FROM albums WHERE id = ?1", &[&id])?;
            if let Some(a) = by_numbers(&db, "albums", ALBUM_COLS, "a", &ns, album_of)?.pop() {
                albums.push((a, Hit { on: "track", text: title, count: Some(count) }));
            }
        }
        // Their artists, as every album the API gives has them.
        let (mut list, hits): (Vec<Album>, Vec<Hit>) = albums.into_iter().unzip();
        self.album_artists(&db, &mut list)?;
        let albums: Vec<(Album, Hit)> = list.into_iter().zip(hits).collect();
        // Artists by their name, with those only the trigram table finds (0.12); then those found only by an album's name.
        let mut own = numbers(
            &db,
            &format!("SELECT f.rowid FROM artists_fts f JOIN artists a ON a.n = f.rowid WHERE artists_fts MATCH ?1{} ORDER BY bm25(artists_fts) LIMIT ?2", on.artist("a.id")),
            &[&fq, &wide],
        )?;
        let artist_extras = trigram_extras(&db, "artists_tri_fts", "artists", "name", "artists_fts", &fq, words, &own, &on.artist("t.id"))?;
        own.extend(artist_extras.iter().map(|(n, _)| *n));
        let mut artists: Vec<(Artist, Hit)> = Vec::new();
        {
            let mut st = db.prepare_cached("SELECT id, name, mbid, album_count, order_name FROM artists WHERE n = ?1")?;
            let mut listed: Vec<Artist> = Vec::new();
            for n in own {
                if let Some(a) = st.query_map([n], artist_of)?.next() {
                    listed.push(a?);
                }
            }
            for a in pick(&listed, &ranked(listed.iter().map(|a| a.name.as_str()).collect())) {
                let text = a.name.clone();
                artists.push((a, Hit { on: "name", text, count: None }));
            }
        }
        let name_q = format!("name : ({fq})");
        totals.artists = count(
            &format!(
                "SELECT count(*) FROM (SELECT a.id FROM artists_fts f JOIN artists a ON a.n = f.rowid WHERE artists_fts MATCH ?1{}
                 UNION SELECT aa.artist_id FROM albums_fts f JOIN albums a ON a.n = f.rowid JOIN album_artists aa ON aa.album_id = a.id WHERE albums_fts MATCH ?2{})",
                on.artist("a.id"),
                on.album("a.id")
            ),
            &[&fq, &name_q],
        )?;
        // The trigram table's, none of the artists' FTS hits: those not found by an album's name either (0.12).
        totals.artists += beyond(
            &db,
            "SELECT DISTINCT aa.artist_id FROM albums_fts f JOIN albums a ON a.n = f.rowid JOIN album_artists aa ON aa.album_id = a.id WHERE albums_fts MATCH ?1",
            &name_q,
            &artist_extras,
        )?;
        let mut st = db.prepare_cached(&format!(
            "SELECT aa.artist_id, count(*), min(a.name) FROM albums_fts f JOIN albums a ON a.n = f.rowid JOIN album_artists aa ON aa.album_id = a.id
             WHERE albums_fts MATCH ?1{} GROUP BY aa.artist_id ORDER BY count(*) DESC LIMIT ?2",
            on.album("a.id")
        ))?;
        let by_albums: Vec<(String, u32, String)> =
            st.query_map(rusqlite::params![name_q, lim], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u32, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        {
            let mut st = db.prepare_cached("SELECT id, name, mbid, album_count, order_name FROM artists WHERE id = ?1")?;
            for (id, count, name) in by_albums {
                if artists.len() >= limit || artists.iter().any(|(a, _)| a.id == id) {
                    continue;
                }
                if let Some(a) = st.query_map([&id], artist_of)?.next() {
                    artists.push((a?, Hit { on: "album", text: name, count: Some(count) }));
                }
            }
        }
        // Tracks, the title counting most, with those only the trigram table finds by their title (0.12: none of the
        // FTS hits, so counted on top).
        let mut ns = numbers(
            &db,
            &format!("SELECT f.rowid FROM songs_fts f JOIN songs s ON s.n = f.rowid WHERE songs_fts MATCH ?1{} ORDER BY bm25(songs_fts, 10.0, 2.0, 1.0) LIMIT ?2", on.song("s.id")),
            &[&fq, &wide],
        )?;
        let track_extras = trigram_extras(&db, "songs_tri_fts", "songs", "title", "songs_fts", &fq, words, &ns, &on.song("t.id"))?;
        ns.extend(track_extras.iter().map(|(n, _)| *n));
        totals.tracks = count(&format!("SELECT count(*) FROM songs_fts f JOIN songs s ON s.n = f.rowid WHERE songs_fts MATCH ?1{}", on.song("s.id")), &[&fq])? + track_extras.len();
        let listed = by_numbers(&db, "songs", SONG_COLS, "s", &ns, song_of)?;
        let mut tracks = pick(&listed, &ranked(listed.iter().map(|t| t.title.as_str()).collect()));
        self.song_artists(&db, &mut tracks)?;
        // Genres, by their name or one of its aliases (0.12: one matcher, genre aliases: "dnb" finds
        // Drum and Bass; `search::genre_name`).
        let mut st = db.prepare_cached("SELECT name, song_count FROM genres")?;
        let mut genres: Vec<(f32, String, u32)> = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?.max(0) as u32)))?
            .filter_map(Result::ok)
            .filter_map(|(g, n)| {
                let name = cratarr_core::search::genre_name(&g);
                cratarr_core::search::matches_name(&name, words).then(|| (cratarr_core::search::rank_name(&name, words, 0, 1), g, n))
            })
            .collect();
        // Ranked as the rest (a direct hit, closeness, then how much of the name; an alias below the name itself), the
        // most played among equals.
        genres.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.2.cmp(&a.2)));
        totals.genres = genres.len();
        let genres: Vec<(String, u32)> = genres.into_iter().take(limit).map(|(_, g, n)| (g, n)).collect();
        Ok(Found { albums, artists, tracks, genres, totals })
    }

    /// The songs whose title, artist and album hold the words, at most `cap`, by id with those three: what search
    /// finds playlists and crates by (decision 0072, deep).
    pub fn songs_naming(&self, words: &[String], cap: usize) -> Result<Vec<(String, String, String, String)>> {
        let db = self.reader()?;
        let Some(fq) = typo_fts_query(&db, words)? else { return Ok(Vec::new()) };
        let mut st = db.prepare_cached(
            "SELECT s.id, s.title, coalesce(s.artist, ''), s.album FROM songs_fts f JOIN songs s ON s.n = f.rowid WHERE songs_fts MATCH ?1 LIMIT ?2",
        )?;
        let rows = st.query_map(rusqlite::params![fq, cap as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The album in a catalogue folder's folder (`dir`), by its id (0.9.5: Replace shows its cover).
    pub fn album_in(&self, folder: FolderKey, dir: &str) -> Result<Option<String>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT a.id FROM copies c JOIN albums a ON a.id = c.album WHERE c.folder = ?1 AND c.dir = ?2 ORDER BY a.n LIMIT 1")?;
        Ok(st.query_map(rusqlite::params![folder.number(), dir], |r| r.get::<_, String>(0))?.next().transpose()?)
    }

    /// An album's tracks for Renumber (0.9.6): (song id, its catalogue folder, path in it, title, length in ms, disc,
    /// track), in the album's order. Each with its own folder: a path means nothing beside another row's.
    #[allow(clippy::type_complexity)]
    pub fn album_tracks(&self, album: &str) -> Result<Vec<(String, i64, String, String, u64, Option<u32>, Option<u32>)>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached(
            "SELECT id, folder, rel, title, coalesce(duration_ms, 0), disc_no, track_no FROM songs WHERE album_id = ?1 ORDER BY coalesce(disc_no, 1), track_no IS NULL, track_no, rel",
        )?;
        let rows = st.query_map([album], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, i64>(4)?.max(0) as u64, r.get::<_, Option<i64>>(5)?.map(|d| d.max(0) as u32), r.get::<_, Option<i64>>(6)?.map(|t| t.max(0) as u32)))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every album's numbering for Health (0.9.6): (album id, name, artist, each track's (disc, track)).
    #[allow(clippy::type_complexity)]
    pub fn numbering(&self) -> Result<Vec<(String, String, String, Vec<(Option<u32>, Option<u32>)>)>> {
        let db = self.reader()?;
        let mut albums: Vec<(String, String, String, Vec<(Option<u32>, Option<u32>)>)> = Vec::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        let mut st = db.prepare("SELECT id, name, artist FROM albums")?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))? {
            let (id, name, artist) = row?;
            at.insert(id.clone(), albums.len());
            albums.push((id, name, artist, Vec::new()));
        }
        let mut st = db.prepare("SELECT album_id, disc_no, track_no FROM songs")?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, Option<i64>>(2)?)))? {
            let (album, disc, track) = row?;
            if let Some(i) = at.get(&album) {
                albums[*i].3.push((disc.map(|d| d.max(0) as u32), track.map(|t| t.max(0) as u32)));
            }
        }
        Ok(albums)
    }

    /// Every album's tagged totals (0.14, Health's missing tracks without a reference): by album id, the track count each
    /// of its songs' tags says, where one says one.
    pub fn track_totals(&self) -> Result<HashMap<String, Vec<u32>>> {
        let db = self.reader()?;
        let mut out: HashMap<String, Vec<u32>> = HashMap::new();
        let mut st = db.prepare("SELECT album_id, track_total FROM songs WHERE track_total > 0")?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
            let (album, total) = row?;
            out.entry(album).or_default().push(total as u32);
        }
        Ok(out)
    }

    /// These albums' kept types (GOTO.S4: the build's own, never worked out again): `release_type` and `secondary`, by id; an album
    /// not in the library left out.
    /// What a built album's secondary types were heard from (VR49): its MusicBrainz release and that release's secondaries as kept
    /// (`mb:<release>`), Discogs' for it (`dc:<album>`), and the rule's (`rule_secondaries`: its album artist Various Artists over
    /// five or more track artists). None: no such album built. The record's view reads its secondaries from these with the hand's,
    /// by the domain's one rule, as the build serves them.
    pub fn secondaries_heard(&self, id: &str) -> Result<Option<Heard>> {
        let db = self.reader()?;
        let Some(mbid): Option<Option<String>> = db.prepare_cached("SELECT mbid FROM albums WHERE id = ?1")?.query_row([id], |r| r.get(0)).optional()? else { return Ok(None) };
        // Credited to Various Artists alone (T-NAMES-9: `various()`, the one test), as the build reads its record's credit.
        let credited: Vec<String> = db.prepare_cached("SELECT name FROM album_artists WHERE album_id = ?1 ORDER BY position")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let various = credited.len() == 1 && cratarr_rules::crates::various(&credited[0]);
        // Its main track artists by name key, as the build counts them (`rule_secondaries`; a featured artist never counts).
        let names: Vec<String> = db
            .prepare_cached("SELECT sa.name FROM song_artists sa JOIN songs s ON s.id = sa.song_id WHERE s.album_id = ?1 AND sa.featuring = 0")?
            .query_map([id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let artists = names.iter().map(|n| cratarr_domain::identity::artist_key(n)).collect::<HashSet<String>>().len();
        let musicbrainz = mbid.as_ref().and_then(|m| self.release_types_of(&format!("mb:{m}"))).map(|k| k.1);
        let discogs = self.release_types_of(&format!("dc:{id}")).map(|k| k.1);
        Ok(Some(Heard { mbid, musicbrainz, discogs, rule: cratarr_domain::facts::rule_secondaries(various, artists) }))
    }

    pub fn kept_types(&self, ids: &[String]) -> Result<HashMap<String, (Option<String>, Vec<String>)>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT release_type, secondary FROM albums WHERE id = ?1")?;
        let mut out = HashMap::new();
        for id in ids {
            let row = st.query_map([id], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?)))?.next().transpose()?;
            if let Some((kind, secondary)) = row {
                out.insert(id.clone(), (kind, secondary.split('\u{1f}').filter(|s| !s.is_empty()).map(str::to_string).collect()));
            }
        }
        Ok(out)
    }

    /// Every album's tracks in the library now, by album id (A3.4: whether a row of its missing tracks still fits it).
    pub fn song_counts(&self) -> Result<HashMap<String, usize>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT album_id, count(*) FROM songs GROUP BY album_id")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?.max(0) as usize)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A song's file and album (0.9.14, Health's fixes): its folder, its path in it, its album's id and its title.
    pub fn song_file(&self, id: &str) -> Result<Option<(i64, String, String, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT folder, rel, album_id, title FROM songs WHERE id = ?1")?;
        Ok(st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.next().transpose()?)
    }

    /// The song a file is (0.9.14, Health's items): its id, its album's, and its title.
    pub fn song_at(&self, folder: FolderKey, rel: &str) -> Result<Option<(String, String, String)>> {
        let db = self.reader()?;
        // A copy with tracks of its own has no rows in `songs`: its file is still a file, named by its name.
        let mut st = db.prepare_cached("SELECT c.song, c.album, s.title FROM copy_files c LEFT JOIN songs s ON s.id = c.song WHERE c.folder = ?1 AND c.rel = ?2")?;
        let named = |title: Option<String>| title.unwrap_or_else(|| rel.rsplit('/').next().unwrap_or(rel).to_string());
        Ok(st.query_map(rusqlite::params![folder.number(), rel], |r| Ok((r.get(0)?, r.get(1)?, named(r.get(2)?))))?.next().transpose()?)
    }

    /// A file's track's shown title (decision 0110: the title every view reads), by its place; `None` for a file no track
    /// of the served library is (a copy with tracks of its own).
    pub fn shown_title_at(&self, folder: FolderKey, rel: &str) -> Result<Option<String>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT s.title FROM copy_files c JOIN songs s ON s.id = c.song WHERE c.folder = ?1 AND c.rel = ?2")?;
        Ok(st.query_map(rusqlite::params![folder.number(), rel], |r| r.get(0))?.next().transpose()?)
    }

    /// Every file of a record, of every copy: (song id, its catalogue folder, its path there, its length in ms), the lowest
    /// folder first. What a writer reaches, as `songs` holds one file a track.
    pub fn files_of_record(&self, album: &str) -> Result<Vec<(String, i64, String, u64)>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT song, folder, rel, coalesce(duration_ms, 0) FROM copy_files WHERE album = ?1 ORDER BY folder, rel")?;
        let rows = st.query_map([album], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)?.max(0) as u64)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every file of a track, of every copy: its catalogue folder and path there, the lowest folder first.
    pub fn files_of_track(&self, song: &str) -> Result<Vec<(i64, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT folder, rel FROM copy_files WHERE song = ?1 ORDER BY folder, rel")?;
        Ok(st.query_map([song], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
    }

    /// An album's MusicBrainz release, artist and name (0.9.5: its cover changed by hand).
    pub fn album_names(&self, id: &str) -> Result<Option<(Option<String>, String, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT mbid, artist, name FROM albums WHERE id = ?1")?;
        Ok(st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.next().transpose()?)
    }

    /// An album's copies, with what `copies::copy_for` chooses by, lowest catalogue folder first: an order for lists. None
    /// for an album not in the library.
    pub fn copies_of(&self, id: &str) -> Result<Vec<Copy>> {
        let mut copies: Vec<Copy> = {
            let db = self.reader()?;
            let mut st = db.prepare_cached("SELECT folder, dir, format, min_kbps, bits, rate, short, added FROM copies WHERE album = ?1 ORDER BY folder, dir")?;
            st.query_map([id], |r| {
                Ok(Copy { folder: FolderKey::of_row(r.get(0)?), dir: r.get(1)?, kind: Kind::Main, order: 0, format: r.get(2)?, min_kbps: r.get(3)?, bits: r.get(4)?, rate: r.get(5)?, short: r.get(6)?, added: r.get(7)? })
            })?
            .collect::<rusqlite::Result<_>>()?
        };
        for c in &mut copies {
            (c.kind, c.order) = self.kind_of(c.folder);
        }
        Ok(copies)
    }

    /// Each record's album as the last build typed it (RF1): its record and its release type, set by hand or an incomplete album's
    /// whole release among what typed it (`release_type_of`), for the had rule to class it by (`Catalogue::keep_types`). Blocking.
    pub fn record_types(&self) -> Result<Vec<(i64, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT record, release_type FROM albums WHERE release_type IS NOT NULL ORDER BY record")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The copy that plays for most people: `copy_for` with no viewer. What acts on a record as a whole and has no one's
    /// view of it goes by this, not by the lowest folder.
    pub fn row_copy(&self, id: &str) -> Result<Option<Copy>> {
        Ok(copy_for(&self.copies_of(id)?, None, &[]).cloned())
    }

    /// Which of a song's present `files` plays for `who`: of the copies that hold it, as `copy_for` chooses; where it
    /// finds none (a library off and Home's crates cannot be told apart at a stream), the row copy. None only where the
    /// song has no file at all. `files` empty: the library's word alone.
    pub fn file_for(&self, song: &str, files: &[(i64, String)], who: &Listener) -> Result<Option<(i64, String)>> {
        if let Some(chosen) = self.chosen_file(song, files, who)? {
            return Ok(Some(chosen));
        }
        Ok(match self.file_of(song)? {
            Some(row) if files.is_empty() || files.contains(&row) => Some(row),
            _ => files.first().cloned(),
        })
    }

    /// The file of the copy `copy_for` chose among those holding this song. A copy missing it for now is passed over.
    fn chosen_file(&self, song: &str, files: &[(i64, String)], who: &Listener) -> Result<Option<(i64, String)>> {
        let mut held: Vec<(String, i64, String, String)> = {
            let db = self.reader()?;
            let mut st = db.prepare_cached("SELECT album, folder, rel, dir FROM copy_files WHERE song = ?1 ORDER BY folder, rel")?;
            st.query_map([song], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?
        };
        held.retain(|(_, folder, rel, _)| files.is_empty() || files.iter().any(|(f, r)| f == folder && r == rel));
        // A file of it moved into another album holds it there too. Its copies are its own record's, the one it is written in.
        let written = self.albums_of(&[song.to_string()])?.remove(song);
        let Some(album) = written.filter(|a| held.iter().any(|h| h.0 == *a)).or_else(|| held.first().map(|h| h.0.clone())) else { return Ok(None) };
        held.retain(|h| h.0 == album);
        // A copy over CD1 and CD2 has its files in folders under its own.
        let holds = |c: &Copy, (_, folder, _, dir): &(String, i64, String, String)| {
            c.folder == FolderKey::of_row(*folder) && (c.dir.is_empty() || dir.strip_prefix(c.dir.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
        };
        let mut copies = self.copies_of(&album)?;
        copies.retain(|c| held.iter().any(|h| holds(c, h)));
        let Some(copy) = copy_for(&copies, who.viewer().as_ref(), &who.off) else { return Ok(None) };
        Ok(held.iter().find(|h| holds(copy, h)).map(|(_, folder, rel, _)| (*folder, rel.clone())))
    }

    /// `song` with this file's own numbers, for a file of it that is not the row copy's: a viewer's MP3 is levelled by its
    /// own gain, never the FLAC's. As it was for a file the library has not built yet.
    pub fn as_played(&self, song: &mut Song, folder: FolderKey, rel: &str) -> Result<()> {
        let db = self.reader()?;
        let mut st = db.prepare_cached(
            "SELECT size, suffix, kbps, duration_ms, bpm, rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak FROM copy_files WHERE folder = ?1 AND rel = ?2",
        )?;
        let mut rows = st.query(rusqlite::params![folder.number(), rel])?;
        if let Some(r) = rows.next()? {
            song.size = r.get::<_, i64>(0)?.max(0) as u64;
            song.suffix = r.get::<_, Option<String>>(1)?.unwrap_or_default();
            song.content_type = content_type(&song.suffix).to_string();
            song.bit_rate = r.get(2)?;
            song.duration = r.get::<_, Option<i64>>(3)?.map_or(0, |d| (d.max(0) as u64 + 500) / 1000);
            song.bpm = r.get(4)?;
            song.replay_gain = ReplayGain::of(r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?);
        }
        Ok(())
    }

    /// Each record with a copy in Incoming: the catalogue folder of its first, what a review of it is of.
    pub fn waiting_copies(&self) -> Result<HashMap<String, i64>> {
        let places: Vec<(String, i64)> = {
            let db = self.reader()?;
            let mut st = db.prepare("SELECT album, folder FROM copies ORDER BY folder, dir")?;
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
        };
        let mut waiting = HashMap::new();
        for (album, folder) in places {
            if self.kind_of(FolderKey::of_row(folder)).0 == Kind::Incoming {
                waiting.entry(album).or_insert(folder);
            }
        }
        Ok(waiting)
    }

    /// Whether a copy at (`folder`, `dir`) holds all of `audio`, the audio files lying under `dir`, and no other copy lies
    /// inside it: what a Delete or a Move of that folder would take with it. A file the library has not built yet is no
    /// file of this copy, and it is told so until it has.
    pub fn copy_holds_all(&self, album: &str, folder: FolderKey, dir: &str, audio: &[String]) -> Result<bool> {
        let db = self.reader()?;
        let prefix = format!("{dir}/");
        let length = prefix.chars().count() as i64;
        let inside: i64 = db.query_row("SELECT count(*) FROM copies WHERE folder = ?1 AND substr(dir, 1, ?2) = ?3", rusqlite::params![folder.number(), length, prefix], |r| r.get(0))?;
        if inside > 0 {
            return Ok(false);
        }
        let mut st = db.prepare_cached("SELECT rel FROM copy_files WHERE folder = ?1 AND album = ?2 AND substr(rel, 1, ?3) = ?4")?;
        let held: HashSet<String> = st.query_map(rusqlite::params![folder.number(), album, length, prefix], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(audio.iter().all(|f| held.contains(f)))
    }

    /// A copy's files: (song id, its path in the catalogue folder, its length in ms). `songs` holds one file a track, of whichever
    /// copy, so it is no way to them.
    pub fn copy_songs(&self, album: &str, folder: FolderKey, dir: &str) -> Result<Vec<(String, String, u64)>> {
        let db = self.reader()?;
        let prefix = format!("{dir}/");
        let mut st = db.prepare_cached("SELECT song, rel, coalesce(duration_ms, 0) FROM copy_files WHERE folder = ?1 AND album = ?2 AND substr(rel, 1, ?3) = ?4 ORDER BY rel")?;
        let rows = st.query_map(rusqlite::params![folder.number(), album, prefix.chars().count() as i64, prefix], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)?.max(0) as u64)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The first file of a copy, by its path in the catalogue folder: where its picture lies when no cover file does.
    pub fn first_file_of(&self, album: &str, folder: FolderKey, dir: &str) -> Result<Option<String>> {
        let db = self.reader()?;
        let prefix = format!("{dir}/");
        let mut st = db.prepare_cached("SELECT rel FROM copy_files WHERE folder = ?1 AND album = ?2 AND substr(rel, 1, ?3) = ?4 ORDER BY rel LIMIT 1")?;
        Ok(st.query_map(rusqlite::params![folder.number(), album, prefix.chars().count() as i64, prefix], |r| r.get(0))?.next().transpose()?)
    }

    /// Whether this record waits in Incoming: nothing else holds it. A kept record with a copy there is kept, so its review
    /// is not "unreviewed".
    pub fn in_incoming(&self, id: &str) -> Result<bool> {
        let copies = self.copies_of(id)?;
        Ok(!copies.is_empty() && copies.iter().all(|c| c.kind == Kind::Incoming))
    }

    /// Every album's id, artist id and the files' genres (0.9.7: the library's words, `app::words`).
    pub fn album_word_inputs(&self) -> Result<Vec<(String, String, Vec<String>)>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT id, artist_id, genres FROM albums ORDER BY n")?;
        let rows = st.query_map([], |r| {
            let genres: String = r.get(2)?;
            Ok((r.get(0)?, r.get(1)?, genres.split('\u{1f}').filter(|g| !g.is_empty()).map(str::to_string).collect()))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The harvest's albums (0.9.7, `app::harvest`): each record's id, with its MusicBrainz release (or empty), artist and name.
    pub fn album_subjects(&self) -> Result<Vec<(String, String, String, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT id, coalesce(mbid, ''), artist, name FROM albums ORDER BY n")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The harvest's artists: those with albums, by id, with their MusicBrainz id (or empty) and name.
    pub fn artist_subjects(&self) -> Result<Vec<(String, String, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT id, coalesce(mbid, ''), name FROM artists WHERE album_count > 0 ORDER BY n")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The albums these files (catalogue folder, path) are in, each once (0.9.7: the rules' fixes).
    pub fn albums_of_files(&self, files: &[(i64, String)]) -> Result<Vec<String>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT album FROM copy_files WHERE folder = ?1 AND rel = ?2")?;
        let mut out: Vec<String> = Vec::new();
        for (folder, rel) in files {
            if let Some(a) = st.query_map(rusqlite::params![folder, rel], |r| r.get::<_, String>(0))?.next() {
                let a = a?;
                if !out.contains(&a) {
                    out.push(a);
                }
            }
        }
        Ok(out)
    }

    /// Each album's catalogue folders, by its id, one for each of its copies (the libraries switched on, the owner
    /// 2026-11-02).
    pub fn album_folders(&self) -> Result<HashMap<String, Vec<i64>>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT album, folder FROM copies")?;
        let mut out: HashMap<String, Vec<i64>> = HashMap::new();
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
            let (album, folder) = row?;
            out.entry(album).or_default().push(folder);
        }
        Ok(out)
    }

    /// Each song's album (0.9.7: a file's words are its album's).
    pub fn song_album_map(&self) -> Result<HashMap<String, String>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT id, album_id FROM songs")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The albums whose files carry no genre (0.9.5: asked of Discogs): their ids, MusicBrainz releases (or empty),
    /// artists and names.
    pub fn albums_without_genres(&self) -> Result<Vec<(String, String, String, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT id, coalesce(mbid, ''), artist, name FROM albums WHERE genres = '' ORDER BY n")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every album as Classical and Other versions read it (0.10, `app::classical`): its ids, name, artist, year,
    /// MusicBrainz release, its files' genres and its album artists, in the library's order.
    pub fn work_albums(&self) -> Result<Vec<WorkAlbum>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT id, name, artist, year, mbid, genres, song_count, secondary, compilation FROM albums ORDER BY n")?;
        let mut out: Vec<WorkAlbum> = st
            .query_map([], |r| {
                let genres: String = r.get(5)?;
                let secondary: String = r.get(7)?;
                let mixed = r.get::<_, bool>(8)? || secondary.split('\u{1f}').any(|s| s == "compilation" || s == "soundtrack");
                Ok(WorkAlbum {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    artist: r.get(2)?,
                    year: r.get::<_, Option<i64>>(3)?.and_then(|y| u32::try_from(y).ok()),
                    release: r.get::<_, Option<String>>(4)?.filter(|m| !m.is_empty()),
                    genres: genres.split('\u{1f}').filter(|g| !g.is_empty()).map(str::to_string).collect(),
                    artists: Vec::new(),
                    tracks: r.get::<_, i64>(6)?.clamp(0, i64::from(u32::MAX)) as u32,
                    mixed,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let at: HashMap<String, usize> = out.iter().enumerate().map(|(i, a)| (a.id.clone(), i)).collect();
        let mut st = db.prepare("SELECT album_id, artist_id, name, mbid FROM album_artists ORDER BY album_id, position")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?)))?;
        for row in rows {
            let (album, id, name, mbid) = row?;
            if let Some(i) = at.get(&album) {
                out[*i].artists.push(WorkArtist { id, name, mbid: mbid.filter(|m| !m.is_empty()) });
            }
        }
        Ok(out)
    }

    /// Every song as Other versions reads it (0.10): its id, album, MusicBrainz recording, disc and track, title,
    /// artist and year.
    pub fn work_songs(&self) -> Result<Vec<WorkSong>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT id, album_id, mbid, disc_no, track_no, title, coalesce(artist, ''), year, duration_ms FROM songs ORDER BY n")?;
        let number = |v: Option<i64>| v.and_then(|n| u32::try_from(n).ok());
        let rows = st.query_map([], |r| {
            Ok(WorkSong {
                id: r.get(0)?,
                album: r.get(1)?,
                recording: r.get::<_, Option<String>>(2)?.filter(|m| !m.is_empty()),
                disc: number(r.get(3)?),
                track: number(r.get(4)?),
                title: r.get(5)?,
                artist: r.get(6)?,
                year: number(r.get(7)?),
                duration_secs: r.get::<_, Option<i64>>(8)?.filter(|ms| *ms > 0).map(|ms| ms as f64 / 1000.0),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every album's MusicBrainz release (0.9.6: its release group's types asked of MusicBrainz), in the library's order.
    pub fn album_releases(&self) -> Result<Vec<String>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT DISTINCT mbid FROM albums WHERE mbid IS NOT NULL AND mbid <> '' ORDER BY n")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).filter(|m| crate::userdata::is_mbid(m)).collect())
    }

    /// The albums MusicBrainz said no type of: none said, or Discogs' (0.9.6: asked of Discogs; 0.10: Discogs' own asked
    /// again where an older rule found them), and none typed by hand: (id, MusicBrainz release, artist, name, tracks, length in
    /// ms). By the facts kept (`release_types`), since the files alone type a record you have (the owner, 2026-11-21, "Files
    /// only") and `type_from` names no service any more: the same albums as before, so Discogs is asked no more than it was.
    pub fn albums_to_type(&self) -> Result<Vec<(String, String, String, String, usize, u64)>> {
        let db = self.reader()?;
        let mut st = db.prepare(
            "SELECT id, coalesce(mbid, ''), artist, name, song_count, duration_ms FROM albums
             WHERE type_from IS NULL OR type_from <> 'set' ORDER BY n",
        )?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, i64>(4)?.max(0) as usize, r.get::<_, i64>(5)?.max(0) as u64)))?;
        Ok(rows.collect::<rusqlite::Result<Vec<(String, String, String, String, usize, u64)>>>()?.into_iter().filter(|a| !self.musicbrainz_typed(&a.1)).collect())
    }

    /// Each song's album's release types as the axes show them ("EP", "Live"), primary first (0.9.6); songs of albums of
    /// no known type left out.
    pub fn song_release_types(&self) -> Result<HashMap<String, Vec<String>>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT s.id, a.release_type, a.secondary FROM songs s JOIN albums a ON a.id = s.album_id WHERE a.release_type IS NOT NULL OR a.secondary <> ''")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, String>(2)?)))?;
        let mut out = HashMap::new();
        for row in rows {
            let (song, primary, secondary) = row?;
            let words: Vec<String> = primary.iter().map(String::as_str).chain(secondary.split('\u{1f}').filter(|s| !s.is_empty())).map(super::library::type_label).collect();
            out.insert(song, words);
        }
        Ok(out)
    }

    /// Each song's record's year as the library resolves it (its original year where earlier than its release's, MusicBrainz's
    /// where its files say none, one set by hand above all): the one year every reader of a song's year takes (SIM.21, T-SIM-17).
    /// Songs of records of no year left out.
    /// Every song's credited artists, main and featured, in their order: each artist's id and one name (the artist row's, the name
    /// fact's; else as the credit spelled it). What the crates' Artist filter and Out read (NAMES.11, NAMES.17, CRED.26). Blocking.
    pub fn song_credits(&self) -> Result<HashMap<String, Vec<(String, String)>>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT sa.song_id, sa.artist_id, COALESCE(a.name, sa.name) FROM song_artists sa LEFT JOIN artists a ON a.id = sa.artist_id ORDER BY sa.song_id, sa.position")?;
        let mut out: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))? {
            let (song, id, name) = row?;
            out.entry(song).or_default().push((id, name));
        }
        Ok(out)
    }

    /// An album's years as its build read them through the one rule (`domain::year::original_year`): the one shown, the
    /// edition's as detail. None for an album not in the library. What a had record's year is read by (FINDINGS-SF: never stored).
    pub fn album_years(&self, id: &str) -> Result<Option<cratarr_domain::year::Years>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT year, edition_year FROM albums WHERE id = ?1")?;
        Ok(st.query_row([id], |r| Ok(cratarr_domain::year::Years { shown: r.get(0)?, edition: r.get(1)? })).optional()?)
    }

    /// These albums' years (`album_years`), by id, one read for them all (a playlist's rows, GOTO.S6); an album not in the library
    /// is left out.
    pub fn album_years_of(&self, ids: &[String]) -> Result<HashMap<String, cratarr_domain::year::Years>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT year, edition_year FROM albums WHERE id = ?1")?;
        let mut out = HashMap::new();
        for id in ids {
            if let Some(years) = st.query_row([id], |r| Ok(cratarr_domain::year::Years { shown: r.get(0)?, edition: r.get(1)? })).optional()? {
                out.insert(id.clone(), years);
            }
        }
        Ok(out)
    }

    /// Every album's years (`album_years`), by its id.
    pub fn every_album_years(&self) -> Result<HashMap<String, cratarr_domain::year::Years>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT id, year, edition_year FROM albums")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, cratarr_domain::year::Years { shown: r.get(1)?, edition: r.get(2)? })))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Each song's own title and its record's, as served (issue #5: the crates' title axes).
    pub fn song_titles(&self) -> Result<HashMap<String, (String, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT s.id, s.title, a.name FROM songs s JOIN albums a ON a.id = s.album_id")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, String>(1)?, r.get::<_, String>(2)?))))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn song_years(&self) -> Result<HashMap<String, u32>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT s.id, a.year FROM songs s JOIN albums a ON a.id = s.album_id WHERE a.year IS NOT NULL")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// One release as MusicBrainz' rounds hold it in the library (SCENARIOS-RN2 RN2.3, asked for one subject): whether an album's
    /// files name it (`album_releases` holds it: its types round reads its group, its works round its facts), and whether such an
    /// album has no original year (`releases_without_original` holds it: its years round reads its group's first year).
    pub fn release_held(&self, release: &str) -> Result<(bool, bool)> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT count(*), coalesce(sum(original_year IS NULL), 0) FROM albums WHERE mbid = ?1")?;
        let (held, without): (i64, i64) = st.query_row([release], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok((held > 0 && crate::userdata::is_mbid(release), without > 0))
    }

    /// The MusicBrainz releases of the albums without an original year (0.9.5: asked of MusicBrainz), in the library's
    /// order.
    pub fn releases_without_original(&self) -> Result<Vec<String>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT DISTINCT mbid FROM albums WHERE original_year IS NULL AND mbid IS NOT NULL AND mbid <> '' ORDER BY n")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The songs of these albums, the albums in the order given, each one's in its own order (disc, track, file), as
    /// `album` has them; read 500 albums at a time (0.9.4: several albums' tracks in one call).
    pub fn songs_of_albums(&self, albums: &[String]) -> Result<Vec<Song>> {
        let db = self.reader()?;
        let mut of: HashMap<String, Vec<Song>> = HashMap::new();
        for chunk in albums.chunks(500) {
            let marks = vec!["?"; chunk.len()].join(", ");
            let mut st = db.prepare(&format!("SELECT {SONG_COLS} FROM songs s WHERE s.album_id IN ({marks}) ORDER BY coalesce(s.disc_no, 1), s.track_no IS NULL, s.track_no, s.rel"))?;
            let mut songs = st.query_map(params_from_iter(chunk.iter()), song_of)?.collect::<rusqlite::Result<Vec<_>>>()?;
            self.song_artists(&db, &mut songs)?;
            for s in songs {
                of.entry(s.album_id.clone()).or_default().push(s);
            }
        }
        Ok(albums.iter().filter_map(|a| of.remove(a)).flatten().collect())
    }

    /// These tracks' rows, as the Tracks list has them (0.9.8: what a device keeps for offline play); unknown ids left
    /// out.
    pub fn track_rows_by_id(&self, ids: &[String]) -> Result<Vec<TrackRow>> {
        let db = self.reader()?;
        let mut out = Vec::new();
        for chunk in ids.chunks(500) {
            let marks = vec!["?"; chunk.len()].join(",");
            let mut st = db.prepare(&format!("SELECT {TRACK_ROW_COLS} FROM songs s WHERE s.id IN ({marks})"))?;
            out.extend(st.query_map(params_from_iter(chunk.iter()), track_row)?.collect::<rusqlite::Result<Vec<_>>>()?);
        }
        Ok(out)
    }

    /// Whether the library holds this album.
    pub fn has_album(&self, album: &str) -> Result<bool> {
        Ok(self.reader()?.prepare_cached("SELECT 1 FROM albums WHERE id = ?1")?.exists([album])?)
    }

    /// The albums of one catalogue folder, the copy that came last first, at most `limit`, with what a source's album
    /// listing needs: an entry for each of its copies there. By the copy's own date: a new copy of an old record has just
    /// come here, and it must not fall off the end of a list.
    pub fn albums_in(&self, folder: FolderKey, limit: usize) -> Result<Vec<ListedCopy>> {
        let db = self.reader()?;
        let ns = numbers(
            &db,
            "SELECT n FROM albums a WHERE EXISTS (SELECT 1 FROM copies c WHERE c.album = a.id AND c.folder = ?1)
             ORDER BY coalesce((SELECT max(c.added) FROM copies c WHERE c.album = a.id AND c.folder = ?1), created) DESC, n LIMIT ?2",
            &[&folder.number(), &(limit as i64)],
        )?;
        let mut albums = by_numbers(&db, "albums", ALBUM_COLS, "a", &ns, album_of)?;
        self.album_artists(&db, &mut albums)?;
        let mut st = db.prepare_cached(&format!(
            "SELECT c.dir, c.format, c.min_kbps, {ALBUM_LENGTH}, c.bits, c.rate, c.added, c.size, c.tracks FROM copies c JOIN albums a ON a.id = c.album WHERE c.album = ?1 AND c.folder = ?2 ORDER BY c.dir"
        ))?;
        let mut out = Vec::with_capacity(albums.len());
        for a in albums {
            let copies = st.query_map(rusqlite::params![a.id, folder.number()], |r| {
                Ok(ListedCopy {
                    album: a.clone(),
                    dir: r.get(0)?,
                    format: r.get(1)?,
                    kbps: r.get(2)?,
                    secs: r.get::<_, Option<i64>>(3)?.map(|ms| ms as f64 / 1000.0),
                    bits: r.get(4)?,
                    rate: r.get(5)?,
                    added: r.get(6)?,
                    size: r.get::<_, i64>(7)? as u64,
                    tracks: r.get::<_, i64>(8)?.max(0) as u32,
                })
            })?;
            out.extend(copies.collect::<rusqlite::Result<Vec<_>>>()?);
        }
        Ok(out)
    }

    /// One album's format, lowest bitrate and length: (songs, format, lowest bitrate, length in seconds).
    pub fn album_facts(&self, album: &str) -> Result<Option<(u32, Option<String>, Option<u32>, Option<f64>)>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached(&format!("SELECT song_count, format, min_kbps, {ALBUM_LENGTH} FROM albums a WHERE a.id = ?1"))?;
        let mut facts = st.query_map([album], |r| {
            Ok((r.get::<_, i64>(0)?.max(0) as u32, r.get(1)?, r.get(2)?, r.get::<_, Option<i64>>(3)?.map(|ms| ms as f64 / 1000.0)))
        })?;
        Ok(facts.next().transpose()?)
    }

    /// A page of one catalogue folder's songs: (song id, path), in a stable order.
    pub fn song_paths(&self, folder: FolderKey, start: usize, limit: usize) -> Result<Vec<(String, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT id, path FROM songs WHERE folder = ?1 ORDER BY n LIMIT ?2 OFFSET ?3")?;
        let rows = st.query_map(params_from_iter([folder.number(), limit as i64, start as i64]), |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The albums with a copy waiting in Incoming, newest first.
    pub fn incoming_albums(&self) -> Result<Vec<Album>> {
        let db = self.reader()?;
        let folders = numbers(&db, "SELECT DISTINCT folder FROM copies", &[])?;
        let waiting: Vec<String> = folders.into_iter().filter(|f| self.kind_of(FolderKey::of_row(*f)).0 == Kind::Incoming).map(|f| f.to_string()).collect();
        let sql = format!("SELECT n FROM albums a WHERE EXISTS (SELECT 1 FROM copies c WHERE c.album = a.id AND c.folder IN ({})) ORDER BY created DESC, n", waiting.join(","));
        let ns = numbers(&db, &sql, &[])?;
        let mut albums = by_numbers(&db, "albums", ALBUM_COLS, "a", &ns, album_of)?;
        self.album_artists(&db, &mut albums)?;
        Ok(albums)
    }

    /// Answers when both its tables can be read: (songs, albums). For the health check.
    pub fn health(&self) -> Result<(u64, u64)> {
        let db = self.reader()?;
        let songs: i64 = db.query_row("SELECT count(*) FROM songs", [], |r| r.get(0))?;
        let albums: i64 = db.query_row("SELECT count(*) FROM albums", [], |r| r.get(0))?;
        Ok((songs as u64, albums as u64))
    }

    /// The album of each of these songs, by song id; a song not in the library is left out.
    /// Every song's album, in one go: (song, album).
    pub fn song_albums(&self) -> Result<Vec<(String, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT id, album_id FROM songs")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Each of these songs' album, where served: read a few hundred at a time, not one read a song (S4.12: Home's moment asked all
    /// 37,489 one by one).
    pub fn albums_of(&self, songs: &[String]) -> Result<HashMap<String, String>> {
        let db = self.reader()?;
        let mut out = HashMap::new();
        for some in songs.chunks(ALBUMS_OF_AT_ONCE) {
            let mut st = db.prepare_cached(&format!("SELECT id, album_id FROM songs WHERE id IN ({})", vec!["?"; some.len()].join(",")))?;
            for row in st.query_map(rusqlite::params_from_iter(some), |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
                let (song, album) = row?;
                out.insert(song, album);
            }
        }
        Ok(out)
    }

    /// Where a song's file is: (catalogue folder, path in it).
    pub fn file_of(&self, song: &str) -> Result<Option<(i64, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT folder, rel FROM songs WHERE id = ?1")?;
        Ok(st.query_map([song], |r| Ok((r.get(0)?, r.get(1)?)))?.next().transpose()?)
    }

    /// Every album's cover stamp (0.9.7): its art's fingerprint, from its cover id (`<album>_<print>`); an album
    /// without a cover has none.
    pub fn cover_stamps(&self) -> Result<std::collections::HashMap<String, String>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT id, cover FROM albums WHERE cover IS NOT NULL")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out = std::collections::HashMap::new();
        for row in rows {
            let (id, cover) = row?;
            if let Some(print) = cover.strip_prefix(&format!("{id}_")).filter(|p| !p.is_empty()) {
                out.insert(id, print.to_string());
            }
        }
        Ok(out)
    }

    /// What an album's art is found from: (catalogue folder, its folder in it, its cover id, its first track's path in
    /// the catalogue folder).
    pub fn album_art(&self, album: &str) -> Result<Option<(FolderKey, String, Option<String>, Option<String>)>> {
        // The copy that plays, as the cover's print was made from it. `songs` lists a track it lacks from another copy, and two
        // copies can share a folder, so the folder and the first file come from that one copy's files, never from beside it.
        let Some(copy) = self.row_copy(album)? else { return Ok(None) };
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT cover FROM albums WHERE id = ?1")?;
        let Some(cover) = st.query_map([album], |r| r.get::<_, Option<String>>(0))?.next().transpose()? else { return Ok(None) };
        let prefix = if copy.dir.is_empty() { String::new() } else { format!("{}/", copy.dir) };
        let mut first = db.prepare_cached("SELECT rel FROM copy_files WHERE album = ?1 AND folder = ?2 AND substr(rel, 1, ?3) = ?4 ORDER BY rel LIMIT 1")?;
        let Some(rel) = first.query_map(rusqlite::params![album, copy.folder.number(), prefix.chars().count() as i64, prefix], |r| r.get::<_, String>(0))?.next().transpose()? else { return Ok(None) };
        Ok(Some((copy.folder, copy.dir, cover, Some(rel))))
    }

    /// The files of the copy that plays (`album_art`'s), in the one order (T-COU-4): where the picture inside its files is looked
    /// for, the first that speaks first (T-COU-22). Blocking.
    pub fn art_files(&self, album: &str, folder: FolderKey, dir: &str) -> Result<Vec<String>> {
        let db = self.reader()?;
        let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
        let mut st = db.prepare_cached(
            "SELECT c.rel FROM copy_files c LEFT JOIN songs s ON s.id = c.song WHERE c.album = ?1 AND c.folder = ?2 AND substr(c.rel, 1, ?3) = ?4
             ORDER BY coalesce(s.disc_no, 1), s.track_no IS NULL, s.track_no, c.rel",
        )?;
        let rows = st.query_map(rusqlite::params![album, folder.number(), prefix.chars().count() as i64, prefix], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What a player reports about a song in Cratarr's ids (the pushed player state, decision 0031): the song id, its
    /// album's id, the album's name and album artist. `None` when the track is not in the library.
    #[allow(dead_code)] // see `SongIds`
    pub fn song_ids(&self, track: cratarr_domain::ids::TrackId) -> Result<Option<SongIds>> {
        let track = track.number();
        let db = self.reader()?;
        let mut st = db.prepare_cached(
            "SELECT s.id, s.album_id, a.name, a.artist FROM songs s JOIN albums a ON a.id = s.album_id WHERE s.id = ?1",
        )?;
        let id = cratarr_rules::ids::song(track);
        Ok(st
            .query_map([&id], |r| Ok(SongIds { song_id: r.get(0)?, album_id: r.get(1)?, album: r.get(2)?, album_artist: r.get(3)? }))?
            .next()
            .transpose()?)
    }

    /// A song's album and artists, for counting a play.
    pub fn play_targets(&self, song: &str) -> Result<Option<(String, String, Vec<String>)>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT pid, album_id FROM songs WHERE id = ?1")?;
        let Some((pid, album)) = st.query_map([song], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.next().transpose()? else {
            return Ok(None);
        };
        let mut a = db.prepare_cached("SELECT artist_id FROM song_artists WHERE song_id = ?1 ORDER BY position")?;
        let artists = a.query_map([song], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(Some((pid, album, artists)))
    }

    /// Every copy's folder: (album id, catalogue folder, path in it), to find an album by the folder a media server names.
    pub fn album_places(&self) -> Result<Vec<(String, i64, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT album, folder, dir FROM copies")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every album's id, in the library's order.
    pub fn album_ids(&self) -> Result<Vec<String>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT id FROM albums ORDER BY n")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Whether the library has this artist.
    pub fn has_artist(&self, id: &str) -> Result<bool> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT 1 FROM artists WHERE id = ?1")?;
        Ok(st.exists([id])?)
    }

    /// Every song's persistent key with the song (COU.9, T-COU-18): what the rows on a song carry, and what they follow to a rebuilt
    /// catalogue. Copies share their tracks, so a key on two songs is two tracks alike (two records of one release): the rows on it
    /// follow neither, and are counted (`UserData::follow_pids`); each song's rows still carry its key.
    pub fn pids(&self) -> Result<Vec<(String, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT pid, id FROM songs ORDER BY pid, id")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn artist_of(r: &rusqlite::Row) -> rusqlite::Result<Artist> {
    let id: String = r.get(0)?;
    Ok(Artist {
        cover_art: id.clone(),
        id,
        name: r.get(1)?,
        music_brainz_id: r.get(2)?,
        album_count: r.get::<_, i64>(3)?.max(0) as u32,
        sort_name: r.get(4)?,
        ..Artist::default()
    })
}
