//! The served library's build, its parts on its own tables (SE2): what it counts and prints again from the rows it wrote.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::Result;
use rusqlite::{CachedStatement, Connection, Params, params};

use crate::ids;

/// Each album's artist line, the served `albums.artist` OpenSubsonic and every list read (NAMES.24's DC1a half, NAMES.10): its
/// album artists' served names, each its id's one name (`artists_again`), joined by the one formatter (`credit_text`), never the
/// files' ALBUMARTIST text. Written where it changed, its search row with it.
pub fn albums_credited_again(tx: &Connection) -> Result<()> {
    // SE2: the library's tables are the served's.
    let _served = cratarr_core::db::owned::acting::<crate::Mark>();
    type Mains = Vec<(String, Option<String>)>;
    let mut lines: Vec<(String, i64, String, Mains)> = Vec::new();
    {
        let mut st = tx.prepare(
            "SELECT al.id, al.n, al.name, ar.name, aa.phrase FROM albums al JOIN album_artists aa ON aa.album_id = al.id JOIN artists ar ON ar.id = aa.artist_id
             ORDER BY al.id, aa.position",
        )?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?)))? {
            let (album, n, title, name, phrase) = row?;
            match lines.last_mut() {
                Some((a, _, _, names)) if *a == album => names.push((name, phrase)),
                _ => lines.push((album, n, title, vec![(name, phrase)])),
            }
        }
    }
    // What each album's credit prints beside its artists, its featured artists here by their served names.
    let mut extras: HashMap<String, Vec<(i64, String, String, Option<String>)>> = HashMap::new();
    {
        let mut st = tx.prepare("SELECT x.album_id, x.after, x.role, COALESCE(ar.name, x.name), x.phrase FROM album_extras x LEFT JOIN artists ar ON ar.id = x.artist_id ORDER BY x.album_id, x.n")?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?)))? {
            let (album, after, role, name, phrase) = row?;
            extras.entry(album).or_default().push((after, role, name, phrase));
        }
    }
    let mut set = tx.prepare_cached("UPDATE albums SET artist = ?2 WHERE id = ?1 AND artist IS NOT ?2")?;
    // A contentless table's row is written whole.
    let mut fts = tx.prepare_cached("UPDATE albums_fts SET name = ?2, artist = ?3 WHERE rowid = ?1")?;
    for (album, n, title, names) in lines {
        let line = printed(&names, extras.get(&album).map_or(&[], Vec::as_slice));
        if set.execute(params![album, line])? > 0 {
            fts.execute(params![n, title, line])?;
        }
    }
    Ok(())
}

/// A record's printed credit (NAMES.24, CRED.27): its artists' names, each with the phrase printed after it, its own featuring after
/// the artist each follows (`after`), by the one formatter; where a placeholder keeps the files' line whole (`printed`), that line.
pub fn printed(mains: &[(String, Option<String>)], extras: &[(i64, String, String, Option<String>)]) -> String {
    if let Some((_, _, text, _)) = extras.iter().find(|x| x.1 == "printed") {
        return text.clone();
    }
    let featuring = |at: usize| extras.iter().filter(move |x| x.1 == "featuring" && x.0.max(0) as usize == at);
    let mut entries: Vec<(&str, Option<&str>)> = Vec::new();
    for (i, (name, phrase)) in mains.iter().enumerate() {
        entries.push((name.as_str(), phrase.as_deref()));
        entries.extend(featuring(i).map(|x| (x.2.as_str(), x.3.as_deref())));
    }
    entries.extend(extras.iter().filter(|x| x.1 == "featuring" && x.0.max(0) as usize >= mains.len()).map(|x| (x.2.as_str(), x.3.as_deref())));
    cratarr_rules::names::credit_text(&entries)
}

/// The genres counted again: each genre's songs and albums, named as the first song (by album, then as built) has it.
pub fn genres_again(tx: &Connection) -> Result<()> {
    // SE2: the library's tables are the served's.
    let _served = cratarr_core::db::owned::acting::<crate::Mark>();
    let mut genre_songs: BTreeMap<String, (String, u32, BTreeSet<String>)> = BTreeMap::new();
    {
        let mut st = tx.prepare("SELECT album_id, genres FROM songs ORDER BY album_id, n")?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (album, genres) = row?;
            for g in genres.split('\u{1f}').filter(|g| !g.is_empty()) {
                let e = genre_songs.entry(g.to_lowercase()).or_insert_with(|| (g.to_string(), 0, BTreeSet::new()));
                e.1 += 1;
                e.2.insert(album.clone());
            }
        }
    }
    tx.execute("DELETE FROM genres", [])?;
    let mut ins = tx.prepare_cached("INSERT OR IGNORE INTO genres (name, song_count, album_count) VALUES (?1, ?2, ?3)")?;
    for (_, (name, songs, albums)) in genre_songs {
        ins.execute(params![name, songs, albums.len() as i64])?;
    }
    Ok(())
}

/// How names sort: lower case, typographic quotes plain, a leading article ("The", "A", "An") moved off, as
/// Navidrome's `OrderName` and nghe's index do.
pub fn order_name(name: &str) -> String {
    let lower = cratarr_domain::identity::clear(&name.trim().to_lowercase());
    for article in ["the ", "a ", "an "] {
        if let Some(rest) = lower.strip_prefix(article) {
            return rest.trim_start().to_string();
        }
    }
    lower
}

/// The artists counted again from what the songs and albums credit now: all of them, or `only` these (those no longer
/// credited go). Each one's name is its one name (`named`, the catalogue's name fact, NAMES.1), else the one it is credited by most
/// (the shorter spelling first among equals), its MusicBrainz id the first album's (by id) that names it first, its counts its albums
/// and its songs. `named`, `aliases` and `first_mbid` are the catalogue's, by the artist's number (its `Credits`).
pub fn artists_again(
    tx: &Connection,
    only: Option<&BTreeSet<String>>,
    named: &HashMap<i64, String>,
    aliases: &HashMap<i64, Vec<String>>,
    first_mbid: &HashMap<i64, String>,
) -> Result<()> {
    // SE2: the library's tables are the served's.
    let _served = cratarr_core::db::owned::acting::<crate::Mark>();
    let wanted = |aid: &str| only.is_none_or(|o| o.contains(aid));
    let mut names: HashMap<String, (String, i64)> = HashMap::new();
    {
        let mut st = tx.prepare(
            "SELECT artist_id, name, count(*) FROM (SELECT artist_id, name FROM song_artists UNION ALL SELECT artist_id, name FROM album_artists)
             GROUP BY artist_id, name",
        )?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))? {
            let (aid, name, n) = row?;
            if !wanted(&aid) {
                continue;
            }
            let e = names.entry(aid).or_insert_with(|| (name.clone(), n));
            if n > e.1 || (n == e.1 && name < e.0) {
                *e = (name, n);
            }
        }
    }
    let counts = |sql: &str| -> Result<HashMap<String, i64>> {
        let mut st = tx.prepare(sql)?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    };
    let songs = counts("SELECT artist_id, count(*) FROM song_artists GROUP BY artist_id")?;
    let albums = counts("SELECT artist_id, count(DISTINCT album_id) FROM album_artists GROUP BY artist_id")?;
    let mut mbids: HashMap<String, String> = HashMap::new();
    {
        let mut st = tx.prepare("SELECT artist_id, mbid FROM album_artists WHERE position = 0 AND mbid IS NOT NULL ORDER BY album_id")?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (aid, mbid) = row?;
            mbids.entry(aid).or_insert(mbid);
        }
    }
    let existing: HashMap<String, i64> = {
        let mut st = tx.prepare("SELECT id, n FROM artists")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        rows.collect::<rusqlite::Result<HashMap<_, _>>>()?.into_iter().filter(|(a, _)| wanted(a)).collect()
    };
    let mut ids: BTreeSet<&String> = names.keys().collect();
    ids.extend(existing.keys());
    let mut ins = tx.prepare_cached("INSERT INTO artists (id, name, mbid, album_count, song_count, order_name) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
    let mut upd = tx.prepare_cached("UPDATE artists SET name = ?2, mbid = ?3, album_count = ?4, song_count = ?5, order_name = ?6 WHERE id = ?1")?;
    let mut del = tx.prepare_cached("DELETE FROM artists WHERE id = ?1")?;
    let mut ins_fts = tx.prepare_cached("INSERT INTO artists_fts (rowid, name) VALUES (?1, ?2)")?;
    let mut del_fts = tx.prepare_cached("DELETE FROM artists_fts WHERE rowid = ?1")?;
    let mut ins_tri = tx.prepare_cached("INSERT INTO artists_tri_fts (rowid, letters) VALUES (?1, cratarr_letters(?2))")?;
    let mut del_tri = tx.prepare_cached("DELETE FROM artists_tri_fts WHERE rowid = ?1")?;
    for aid in ids {
        let had = existing.get(aid).copied();
        let Some((credited, _)) = names.get(aid) else {
            if let Some(n) = had {
                del_fts.execute([n])?;
                del_tri.execute([n])?;
                del.execute([aid])?;
            }
            tx.prepare_cached("DELETE FROM artist_aliases WHERE artist = ?1")?.execute([aid])?;
            continue;
        };
        let name = ids::artist_number(aid).and_then(|a| named.get(&a)).unwrap_or(credited);
        // Its own MusicBrainz id, the first it held (MATCH.8: after a join the remaining artist's own), else its first album's.
        let mbid = ids::artist_number(aid).and_then(|a| first_mbid.get(&a)).or_else(|| mbids.get(aid));
        let values = params![aid, name, mbid, albums.get(aid).copied().unwrap_or(0), songs.get(aid).copied().unwrap_or(0), order_name(name)];
        let n = match had {
            Some(n) => {
                upd.execute(values)?;
                del_fts.execute([n])?;
                del_tri.execute([n])?;
                n
            }
            None => {
                ins.execute(values)?;
                tx.last_insert_rowid()
            }
        };
        // Found by its one name and its aliases (MATCH.2: search only, never shown).
        let found_by = match ids::artist_number(aid).and_then(|a| aliases.get(&a)) {
            Some(more) => format!("{name} {}", more.join(" ")),
            None => name.to_string(),
        };
        ins_fts.execute(params![n, found_by])?;
        ins_tri.execute(params![n, found_by])?;
        match ids::artist_number(aid).and_then(|a| aliases.get(&a)) {
            Some(more) => tx.prepare_cached("INSERT OR REPLACE INTO artist_aliases (artist, aliases) VALUES (?1, ?2)")?.execute(params![aid, more.join("\u{1f}")])?,
            None => tx.prepare_cached("DELETE FROM artist_aliases WHERE artist = ?1")?.execute([aid])?,
        };
    }
    Ok(())
}

/// The writer of a build's rows (the store's `write_albums` works out what they say): the songs, the files of every copy, the
/// copies, the albums, their search rows and their credits, each statement as the library's tables have it, held while it lives
/// (out of the connection's cache, so nothing else evicts one mid-build). Made as the served while it lives.
pub struct Rows<'c> {
    conn: &'c Connection,
    file: CachedStatement<'c>,
    song: CachedStatement<'c>,
    song_fts: CachedStatement<'c>,
    song_tri: CachedStatement<'c>,
    song_artist: CachedStatement<'c>,
    copy: CachedStatement<'c>,
    album: CachedStatement<'c>,
    album_fts: CachedStatement<'c>,
    album_tri: CachedStatement<'c>,
    album_artist: CachedStatement<'c>,
    album_extra: CachedStatement<'c>,
    _served: cratarr_core::db::owned::Acting,
}

impl<'c> Rows<'c> {
    pub fn new(conn: &'c Connection) -> Result<Self> {
        let served = cratarr_core::db::owned::acting::<crate::Mark>();
        Ok(Self {
            conn,
            file: conn.prepare_cached("INSERT INTO copy_files (folder, rel, dir, song, album, src, size, suffix, kbps, duration_ms, bpm,
               rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)")?,
            song: conn.prepare_cached("INSERT INTO songs (id, pid, folder, rel, album_id, title, artist, album, album_artist, track_no, disc_no, year,
               genre, bpm, duration_ms, size, suffix, kbps, created, mbid, order_title, path,
               rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak, genres, dir, src, track_total)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22,
               ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30)")?,
            song_fts: conn.prepare_cached("INSERT INTO songs_fts (rowid, title, artist, album) VALUES (?1, ?2, ?3, ?4)")?,
            song_tri: conn.prepare_cached("INSERT INTO songs_tri_fts (rowid, letters) VALUES (?1, cratarr_letters(?2))")?,
            song_artist: conn.prepare_cached("INSERT INTO song_artists (song_id, artist_id, name, position, featuring) VALUES (?1, ?2, ?3, ?4, ?5)")?,
            copy: conn.prepare_cached("INSERT INTO copies (album, folder, dir, format, min_kbps, size, added, tracks, bits, rate, short) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)")?,
            album: conn.prepare_cached("INSERT INTO albums (id, name, artist, artist_id, year, original_year, genre, genres, song_count, duration_ms,
           size, discs, created, mbid, compilation, order_name, format, min_kbps, cover,
           release_type, type_from, secondary, src, type_why, set_fields, whole_tracks, record, edition_year)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20,
           ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28)")?,
            album_fts: conn.prepare_cached("INSERT INTO albums_fts (rowid, name, artist) VALUES (?1, ?2, ?3)")?,
            album_tri: conn.prepare_cached("INSERT INTO albums_tri_fts (rowid, letters) VALUES (?1, cratarr_letters(?2))")?,
            album_artist: conn.prepare_cached("INSERT INTO album_artists (album_id, artist_id, name, position, mbid, phrase) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?,
            album_extra: conn.prepare_cached("INSERT INTO album_extras (album_id, n, after, role, name, artist_id, phrase) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?,
            _served: served,
        })
    }

    /// A file of a copy (`copy_files`).
    pub fn file(&mut self, row: impl Params) -> Result<()> {
        self.file.execute(row)?;
        Ok(())
    }

    /// A song: its row's number, which its search rows take.
    pub fn song(&mut self, row: impl Params) -> Result<i64> {
        self.song.execute(row)?;
        Ok(self.conn.last_insert_rowid())
    }

    /// A song's words (`songs_fts`).
    pub fn song_fts(&mut self, row: impl Params) -> Result<()> {
        self.song_fts.execute(row)?;
        Ok(())
    }

    /// A song's letters (`songs_tri_fts`).
    pub fn song_tri(&mut self, row: impl Params) -> Result<()> {
        self.song_tri.execute(row)?;
        Ok(())
    }

    /// One of a song's credited artists.
    pub fn song_artist(&mut self, row: impl Params) -> Result<()> {
        self.song_artist.execute(row)?;
        Ok(())
    }

    /// A copy of a record.
    pub fn copy(&mut self, row: impl Params) -> Result<()> {
        self.copy.execute(row)?;
        Ok(())
    }

    /// An album: its row's number, which its search rows take.
    pub fn album(&mut self, row: impl Params) -> Result<i64> {
        self.album.execute(row)?;
        Ok(self.conn.last_insert_rowid())
    }

    /// An album's words (`albums_fts`).
    pub fn album_fts(&mut self, row: impl Params) -> Result<()> {
        self.album_fts.execute(row)?;
        Ok(())
    }

    /// An album's letters (`albums_tri_fts`).
    pub fn album_tri(&mut self, row: impl Params) -> Result<()> {
        self.album_tri.execute(row)?;
        Ok(())
    }

    /// One of an album's artists.
    pub fn album_artist(&mut self, row: impl Params) -> Result<()> {
        self.album_artist.execute(row)?;
        Ok(())
    }

    /// What an album's credit prints beside its artists.
    pub fn album_extra(&mut self, row: impl Params) -> Result<()> {
        self.album_extra.execute(row)?;
        Ok(())
    }
}
