use cratarr_domain::ids::FolderKey;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use super::super::{Catalogue, PENDING, PRESENT, Place, identity, now, provenance, records};
use cratarr_catalogue::dir_of;
use super::served::{AlbumCopy, item_at};
use super::folders::{FILE_TABLES, Held, TRASH_DIR};

/// How many of a folder's files `set_folders` looks for at a path, to tell whether those rows are that folder's.
const SAMPLE: i64 = 20;

/// How long a gone file waits to be recognised as moved before its track id is retired (decision 0011 §4).
pub(crate) const GONE_KEEP_SECS: i64 = 24 * 3600;

/// What a retiring track was, from its file and tags while they are still there (`tracks`' kept columns).
pub(crate) const REMEMBER: &str = "was_rel = (SELECT rel FROM files WHERE track = tracks.id LIMIT 1),
  was_ms = (SELECT duration_ms FROM files WHERE track = tracks.id LIMIT 1),
  was_title = (SELECT t.value FROM tags t JOIN files f ON f.folder = t.folder AND f.rel = t.rel WHERE f.track = tracks.id AND t.name = 'title' ORDER BY t.n LIMIT 1),
  was_artist = (SELECT t.value FROM tags t JOIN files f ON f.folder = t.folder AND f.rel = t.rel WHERE f.track = tracks.id AND t.name = 'artist' ORDER BY t.n LIMIT 1),
  was_album = (SELECT t.value FROM tags t JOIN files f ON f.folder = t.folder AND f.rel = t.rel WHERE f.track = tracks.id AND t.name = 'album' ORDER BY t.n LIMIT 1),
  was_recording = (SELECT t.value FROM tags t JOIN files f ON f.folder = t.folder AND f.rel = t.rel WHERE f.track = tracks.id AND t.name = 'musicbrainz_trackid' ORDER BY t.n LIMIT 1),
  was_folder = (SELECT folder FROM files WHERE track = tracks.id LIMIT 1),
  was_gone = (SELECT COALESCE(gone_at, CAST(substr(trashed, 1, instr(trashed, '/') - 1) AS INTEGER)) FROM files WHERE track = tracks.id LIMIT 1)";

/// "The same files" (`set_folders`' rule): more than half of a sample spread over folder `id`'s present rows are files at `at`.
pub(super) fn files_alike(db: &Connection, id: i64, at: &str) -> Result<bool> {
    let mut st = db.prepare(
        "SELECT rel FROM (SELECT rel, row_number() OVER (ORDER BY rel) - 1 AS n, count(*) OVER () AS total
                          FROM files WHERE folder = ?1 AND gone_at IS NULL AND trashed IS NULL)
         WHERE n % ((total + ?2 - 1) / ?2) = 0",
    )?;
    let rels: Vec<String> = st.query_map(params![id, SAMPLE], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let there = rels.iter().filter(|rel| Path::new(at).join(rel).is_file()).count();
    Ok(there * 2 > rels.len())
}

/// What one file of an album says of its record ([`vote_of`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Say {
    pub record: Option<i64>,
    /// Its track has no other file, so it goes where its album goes.
    pub free: bool,
    /// Its track is back from retirement, and not yet held against the album it landed in.
    pub back: bool,
}

/// The record more than half of these hold: one held track says nothing of the other seventeen. A track back from
/// retirement was matched by its recording or its name, which says nothing of the album its file landed in. So where none
/// beside it stayed, it takes more than half of the record's own tracks (`size`) to bring the record back.
fn most_of(said: &[Say], size: &dyn Fn(i64) -> usize) -> Option<i64> {
    let mut votes: BTreeMap<i64, (usize, bool)> = BTreeMap::new();
    for s in said {
        if let Some(record) = s.record {
            let vote = votes.entry(record).or_default();
            vote.0 += 1;
            vote.1 |= !s.back;
        }
    }
    let (record, (n, stayed)) = votes.into_iter().max_by_key(|(r, (n, _))| (*n, std::cmp::Reverse(*r)))?;
    (n * 2 > said.len() && (stayed || n * 2 > size(record))).then_some(record)
}

/// The record an album's files say it is, if they do: the one vote, read by `assign_records` and by the library as it
/// builds, so what a list serves an album as is what the catalogue gave it. Failing all of them, the ones free to move: a
/// track shared with a copy elsewhere stays with its record, so without this an album holding such tracks would never
/// settle, a new record born for it at every pass.
pub fn vote_of(said: &[Say], size: &dyn Fn(i64) -> usize) -> Option<i64> {
    let free: Vec<Say> = said.iter().copied().filter(|s| s.free).collect();
    most_of(said, size).or_else(|| most_of(&free, size))
}

/// A pass's take (docs/explanation/records-and-copies.md: a copy takes the record's track ids, track by track): the tracks found to be
/// one, each to the one that stays. Read through `now`, as what took a track can itself be taken by a third copy.
#[derive(Clone, Default)]
pub(crate) struct Take {
    pub(crate) to: HashMap<i64, i64>,
}

impl Take {
    pub(crate) fn now(&self, mut track: i64) -> i64 {
        while let Some(to) = self.to.get(&track) {
            track = *to;
        }
        track
    }

    pub(crate) fn all(&self, tracks: &[i64]) -> std::collections::BTreeSet<i64> {
        tracks.iter().map(|t| self.now(*t)).collect()
    }

    /// `ours` and `theirs` are one track of `record`. The one holding the record stays, the older of two that do, as what is
    /// known by an id should stay known by it. Of two that do not, `theirs`: the album it is held against came first. A track
    /// of another record with a file elsewhere stays out of it: its name says nothing of that file, and a take cannot be undone.
    pub(crate) fn pair(&mut self, held: &Held, record: i64, ours: i64, theirs: i64) {
        let (ours, theirs) = (self.now(ours), self.now(theirs));
        let kept_elsewhere = |t: i64| held.shared.contains(&t) && held.record.get(&t).is_some_and(|r| *r != record);
        if ours == theirs || kept_elsewhere(ours) || kept_elsewhere(theirs) {
            return;
        }
        let holds = |t: i64| held.record.get(&t) == Some(&record);
        let (stays, goes) = match (holds(ours), holds(theirs)) {
            (true, true) => (ours.min(theirs), ours.max(theirs)),
            (true, false) => (ours, theirs),
            _ => (theirs, ours),
        };
        self.to.insert(goes, stays);
    }

    /// Two albums that are the same tracks, place by place, `same_tracks`' order. A track either side holds at another place
    /// stays out of it: pairing it would make two tracks of the record one.
    pub(crate) fn place_by_place(&mut self, held: &Held, record: i64, ours: &[i64], theirs: &[i64]) {
        let (mine, other) = (self.all(ours), self.all(theirs));
        for (ours, theirs) in ours.iter().zip(theirs) {
            let (ours, theirs) = (self.now(*ours), self.now(*theirs));
            if !other.contains(&ours) && !mine.contains(&theirs) {
                self.pair(held, record, ours, theirs);
            }
        }
    }

    /// N3: of two albums not the same tracks as they stand, a file replaced outside Cratarr in one has a fresh id, while its
    /// track has no file there. By name and length, whatever the order, and only where each fits the other alone.
    pub(crate) fn by_name(&mut self, held: &Held, record: i64, ours: (&[i64], &[identity::Listed]), theirs: (&[i64], &[identity::Listed])) {
        let (mine, other) = (self.all(ours.0), self.all(theirs.0));
        let fresh: Vec<(i64, &identity::Listed)> = ours.0.iter().zip(ours.1).map(|(t, l)| (self.now(*t), l)).filter(|(t, _)| !other.contains(t) && !held.shared.contains(t)).collect();
        let lacking: Vec<(i64, &identity::Listed)> = theirs.0.iter().zip(theirs.1).map(|(t, l)| (self.now(*t), l)).filter(|(t, _)| !mine.contains(t)).collect();
        for (ours, name) in &fresh {
            let fits: Vec<i64> = lacking.iter().filter(|(_, l)| name.same_track(l)).map(|(t, _)| *t).collect();
            if let [theirs] = fits[..]
                && fresh.iter().filter(|(_, l)| lacking.iter().any(|(t, other)| *t == theirs && l.same_track(other))).count() == 1
            {
                self.pair(held, record, *ours, theirs);
            }
        }
    }
}

/// What a track is or was ([`Catalogue::remembered`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Remembered {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// MusicBrainz recording id.
    pub recording: Option<String>,
    pub duration_ms: Option<i64>,
    /// Retired: what it was when its file was last seen.
    pub retired: bool,
}

// SE2: what a track id is now is the catalogue's to say.
pub(crate) use cratarr_catalogue::files::taken_by;

/// A file taking the place of `from` (moved outside Cratarr, or a better copy handed its track) came when that one did:
/// to the copy it is the same file. It keeps its own date where `from` has none.
fn carry_came(db: &Connection, to: (i64, &str), from: (i64, &str)) -> rusqlite::Result<usize> {
    // SE2: the catalogue's tables written here, made as the catalogue.
    let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
    db.execute(
        "UPDATE files SET came = COALESCE((SELECT came FROM files WHERE folder = ?3 AND rel = ?4), came) WHERE folder = ?1 AND rel = ?2",
        params![to.0, to.1, from.0, from.1],
    )
}

/// The retired tracks that share a MusicBrainz recording, a file name, or a title and artist with any of `new`, with
/// what they were as identity's facts (folded).
fn retired_like(db: &Connection, new: &[identity::FileFacts]) -> Result<Vec<(i64, identity::FileFacts)>> {
    let recordings: std::collections::HashSet<&str> = new.iter().filter_map(|f| f.recording.as_deref()).collect();
    let names: std::collections::HashSet<&str> = new.iter().map(|f| f.name.as_str()).filter(|n| !n.is_empty()).collect();
    let titled: std::collections::HashSet<(&str, &str)> =
        new.iter().filter_map(|f| Some((f.title.as_deref()?, f.artist.as_deref()?))).collect();
    // A track taken is the record's track now: back, it would split what the take made one (N2).
    let mut st = db.prepare("SELECT id, was_rel, was_ms, was_recording, was_title, was_artist FROM tracks WHERE retired_at IS NOT NULL AND id NOT IN (SELECT old FROM track_moved)")?;
    let rows = st.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, Option<i64>>(2)?,
            r.get::<_, Option<String>>(3)?,
            r.get::<_, Option<String>>(4)?,
            r.get::<_, Option<String>>(5)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, rel, duration_ms, recording, title, artist) = row?;
        let fold = |v: Option<String>| v.map(|v| identity::fold(&v)).filter(|v| !v.is_empty());
        let f = identity::FileFacts {
            name: rel.as_deref().map(identity::name_of).unwrap_or_default(),
            duration_ms,
            recording: fold(recording),
            title: fold(title),
            artist: fold(artist),
            ..Default::default()
        };
        let shares = f.recording.as_deref().is_some_and(|r| recordings.contains(r))
            || (!f.name.is_empty() && names.contains(f.name.as_str()))
            || matches!((f.title.as_deref(), f.artist.as_deref()), (Some(t), Some(a)) if titled.contains(&(t, a)));
        if shares {
            out.push((id, f));
        }
    }
    Ok(out)
}

/// `goes` is `stays` for good, every file of it and all that follows it (`track_moved`). In the caller's transaction, which has
/// retired `goes`.
pub(crate) fn taken_for_good(tx: &Connection, goes: i64, stays: i64) -> Result<()> {
    // SE2: the catalogue's tables written here, made as the catalogue.
    let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
    tx.execute("UPDATE files SET track = ?2 WHERE track = ?1", params![goes, stays])?;
    tx.execute("UPDATE track_moved SET id = ?2 WHERE id = ?1", params![goes, stays])?;
    tx.execute("INSERT OR REPLACE INTO track_moved (old, id, followed) VALUES (?1, ?2, 0)", params![goes, stays])?;
    // A link names one file a track: the next pass makes the one that stays its own.
    tx.execute("DELETE FROM source_ids WHERE source = ?1 AND track_id = ?2", params![crate::source::CRATARR, cratarr_rules::ids::song(goes)])?;
    {
        // SE2 (Q1): AudioMuse's rows are the media's.
        let _media = cratarr_core::db::owned::acting::<cratarr_media::Mark>();
        tx.execute("UPDATE OR IGNORE audiomuse SET track = ?2 WHERE track = ?1", params![goes, stays])?;
        tx.execute("DELETE FROM audiomuse WHERE track = ?1", [goes])?;
    }
    Ok(())
}

/// A file as `identify` reads it, new or gone.
struct Identified {
    folder: FolderKey,
    rel: String,
    duration_ms: Option<i64>,
    track: Option<i64>,
    size: i64,
    mtime: i64,
}

/// The tracks with more than one file present: a record's copies. Few, so reading them first costs next to nothing.
pub(super) fn tracks_of_several(db: &Connection) -> Result<Vec<i64>> {
    let mut st = db.prepare(&format!("SELECT track FROM files WHERE track IS NOT NULL AND {PRESENT} GROUP BY track HAVING count(*) > 1"))?;
    let tracks = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(tracks)
}

impl Catalogue {

    /// The server's track id for each file of a folder, `None` where not known (yet). Blocking.
    pub fn track_ids(&self, source: &str, folder: FolderKey, rels: &[String]) -> Result<Vec<Option<String>>> {
        let db = self.reader()?;
        rels.iter().map(|rel| item_at(&db, source, folder, rel)).collect()
    }

    /// The server's id of the file each playlist line names (`place_of_line`), in order. Blocking.
    pub fn line_track_ids(&self, source: &str, lines: &[String]) -> Result<Vec<Option<String>>> {
        let db = self.reader()?;
        lines
            .iter()
            .map(|l| match self.place_of_line(l) {
                Some((folder, rel)) => item_at(&db, source, FolderKey::of_row(folder), &rel),
                None => Ok(None),
            })
            .collect()
    }

    /// Tests elsewhere: when a folder's files came.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn came_for_tests(&self, folder: FolderKey, at: i64) {
        self.db().execute("UPDATE files SET came = ?2 WHERE folder = ?1", [folder.number(), at]).unwrap();
    }

    /// Tests elsewhere: every gone file gone longer than a gone file waits, for `identify` to retire it.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn gone_long_ago_for_tests(&self) {
        self.db().execute("UPDATE files SET gone_at = gone_at - ?1 WHERE gone_at IS NOT NULL", [GONE_KEEP_SECS + 1]).unwrap();
    }

    /// Tests elsewhere: as a stop between the user data's move and its mark leaves it.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn not_followed_for_tests(&self) {
        self.db().execute("UPDATE track_moved SET followed = 0", []).unwrap();
    }

    /// Tests elsewhere: a file on a track, as the take leaves a record's copies.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn give_track_for_tests(&self, folder: FolderKey, rel: &str, track: i64) {
        self.db().execute("UPDATE files SET track = ?3 WHERE folder = ?1 AND rel = ?2", params![folder.number(), rel, track]).unwrap();
    }

    // ----- Track identity (decision 0011 §4) -----

    /// Give every identified file a track id: a new file that is a gone one moved (by the rules of
    /// `identity::match_moves`) takes its id, else one that is a retired track takes that id back (0101); any other gets a
    /// new one. Files whose tags are not read yet wait. Gone
    /// files nobody claimed within `GONE_KEEP_SECS`, and trashed files whose trash was emptied, retire their ids.
    /// Returns (moves recognised, new ids). Blocking.
    pub fn identify(&self) -> Result<(usize, usize)> {
        // Its ids lost: nothing given out, nothing retired, until it is restored or started afresh (0101).
        if self.ids_lost() {
            return Ok((0, 0));
        }
        let now = now();
        let folders = self.folders();
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let (moved, fresh) = self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| {
            let facts = |sql: &str| -> Result<Vec<Identified>> {
                let mut st = tx.prepare(sql)?;
                let rows = st.query_map([], |r| Ok(Identified { folder: FolderKey::of_row(r.get(0)?), rel: r.get(1)?, duration_ms: r.get(2)?, track: r.get(3)?, size: r.get(4)?, mtime: r.get(5)? }))?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            };
            let mut new = facts(&format!(
                "SELECT folder, rel, duration_ms, track, size, mtime FROM files WHERE track IS NULL AND state != {PENDING} AND {PRESENT}"
            ))?;
            let mut moved = 0;
            let mut claimed: std::collections::HashSet<(i64, String)> = std::collections::HashSet::new();
            // Files Cratarr handed a track to (a better copy in its old one's place, or its Undo): theirs before any rule, the
            // gone file it replaces letting go. That file only: any other gone row of the track is another copy, in this
            // folder or elsewhere, away for a moment, that comes back to the same track. Unclaimed for a day: forgotten.
            {
                let mut st = tx.prepare("SELECT folder, rel, track, replaces FROM handovers")?;
                let handed: Vec<(i64, String, i64, Option<String>)> =
                    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
                drop(st);
                for (folder, rel, track, replaces) in handed {
                    if !new.iter().any(|f| f.folder == FolderKey::of_row(folder) && f.rel == rel) {
                        continue;
                    }
                    // Handed on before a take, it is the record's track now (CR4).
                    let track = taken_by(tx, track)?;
                    let mut st = tx.prepare("SELECT rel FROM files WHERE track = ?1 AND folder = ?2 AND rel = ?3 AND gone_at IS NOT NULL")?;
                    let old: Vec<String> = st.query_map(params![track, folder, replaces], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
                    drop(st);
                    for r in old {
                        carry_came(tx, (folder, &rel), (folder, &r))?;
                        for table in ["files", "tags"] {
                            // SE2 (Q1): each table's rows written as its owner's.
                            let _owner = cratarr_core::db::owned::acting_for(table);
                            tx.execute(&format!("DELETE FROM {table} WHERE folder = ?1 AND rel = ?2"), params![folder, r])?;
                        }
                    }
                    tx.execute("UPDATE files SET track = ?3 WHERE folder = ?1 AND rel = ?2", params![folder, rel, track])?;
                    tx.execute("UPDATE tracks SET retired_at = NULL WHERE id = ?1", [track])?;
                    tx.execute("DELETE FROM handovers WHERE folder = ?1 AND rel = ?2", params![folder, rel])?;
                    claimed.insert((folder, rel));
                    moved += 1;
                }
                tx.execute("DELETE FROM handovers WHERE at < ?1", [now - GONE_KEEP_SECS])?;
                new.retain(|f| !claimed.contains(&(f.folder.number(), f.rel.clone())));
                // A placed file as placed (T-COU-17): its size and time as first read.
                tx.execute(
                    &format!(
                        "UPDATE placements SET size = (SELECT f.size FROM files f WHERE f.folder = placements.folder AND f.rel = placements.path),
                           mtime = (SELECT f.mtime FROM files f WHERE f.folder = placements.folder AND f.rel = placements.path), heard = {}
                         WHERE size IS NULL AND number IS NOT NULL AND EXISTS (SELECT 1 FROM files f WHERE f.folder = placements.folder AND f.rel = placements.path)",
                        provenance::HEARD
                    ),
                    [],
                )?;
            }
            let gone = facts("SELECT folder, rel, duration_ms, track, size, mtime FROM files WHERE gone_at IS NOT NULL AND track IS NOT NULL")?;
            let mut taken: std::collections::HashSet<usize> = std::collections::HashSet::new();
            if !new.is_empty() {
                let mut tag = tx.prepare_cached(
                    "SELECT name, value FROM tags WHERE folder = ?1 AND rel = ?2 AND name IN ('musicbrainz_trackid', 'title', 'artist') ORDER BY n",
                )?;
                let mut file_facts = |file: &Identified| -> Result<identity::FileFacts> {
                    let mut f = identity::FileFacts {
                        folder: file.folder,
                        track: file.track,
                        name: identity::name_of(&file.rel),
                        duration_ms: file.duration_ms,
                        size: Some(file.size),
                        mtime: Some(file.mtime),
                        ..Default::default()
                    };
                    for row in tag.query_map(params![file.folder.number(), file.rel], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
                        let (name, value) = row?;
                        let slot = match name.as_str() {
                            "musicbrainz_trackid" => &mut f.recording,
                            "title" => &mut f.title,
                            _ => &mut f.artist,
                        };
                        if slot.is_none() && !value.trim().is_empty() {
                            *slot = Some(identity::fold(&value));
                        }
                    }
                    Ok(f)
                };
                let new_facts = new.iter().map(&mut file_facts).collect::<Result<Vec<_>>>()?;
                let gone_facts = gone.iter().map(&mut file_facts).collect::<Result<Vec<_>>>()?;
                drop(tag);
                for (n, g) in identity::match_moves_by_folder(&new_facts, &gone_facts) {
                    let (Identified { folder: nf, rel: nr, .. }, Identified { folder: gf, rel: gr, track, .. }) = (&new[n], &gone[g]);
                    tx.execute("UPDATE files SET track = ?3 WHERE folder = ?1 AND rel = ?2", params![nf.number(), nr, track])?;
                    carry_came(tx, (nf.number(), nr), (gf.number(), gr))?;
                    // The same sound under another name: what was worked out of it goes along, and is read while the file is as it was then.
                    for table in ["analysis", "analysis_shape", "analysis_band_wave", "beat_this"] {
                        // SE2 (Q1): each table's rows written as its owner's.
                        let _owner = cratarr_core::db::owned::acting_for(table);
                        tx.execute(&format!("UPDATE OR IGNORE {table} SET folder = ?3, rel = ?4 WHERE folder = ?1 AND rel = ?2"), params![gf.number(), gr, nf.number(), nr])?;
                    }
                    for table in FILE_TABLES {
                        // SE2 (Q1): each table's rows written as its owner's.
                        let _owner = cratarr_core::db::owned::acting_for(table);
                        tx.execute(&format!("DELETE FROM {table} WHERE folder = ?1 AND rel = ?2"), params![gf.number(), gr])?;
                    }
                    claimed.insert((nf.number(), nr.clone()));
                    taken.insert(g);
                    moved += 1;
                }
                // A retired track comes back as itself (0101 point 11: a missing entry relinks by itself): a file moved
                // outside Cratarr after the gone files' day, or fetched again, by the same rules, among the retired tracks
                // that share something with a new file (there may be thousands).
                let free: Vec<usize> = (0..new.len()).filter(|&n| !claimed.contains(&(new[n].folder.number(), new[n].rel.clone()))).collect();
                if !free.is_empty() {
                    let free_facts: Vec<identity::FileFacts> = free.iter().map(|&n| new_facts[n].clone()).collect();
                    let retired = retired_like(tx, &free_facts)?;
                    let retired_facts: Vec<identity::FileFacts> = retired.iter().map(|(_, f)| f.clone()).collect();
                    for (i, r) in identity::match_moves(&free_facts, &retired_facts) {
                        let Identified { folder, rel, .. } = &new[free[i]];
                        // Its old row went as it retired: when the track was born is what is left of when it came.
                        tx.execute(
                            "UPDATE files SET track = ?3, came = (SELECT born FROM tracks WHERE id = ?3) WHERE folder = ?1 AND rel = ?2",
                            params![folder.number(), rel, retired[r].0],
                        )?;
                        tx.execute("UPDATE tracks SET retired_at = NULL, back = 1 WHERE id = ?1", [retired[r].0])?;
                        claimed.insert((folder.number(), rel.clone()));
                        moved += 1;
                    }
                }
            }
            let mut fresh = 0;
            {
                let mut born = tx.prepare_cached("INSERT INTO tracks (born) VALUES (?1)")?;
                let mut give = tx.prepare_cached("UPDATE files SET track = ?3 WHERE folder = ?1 AND rel = ?2")?;
                for file in new.iter().filter(|f| !claimed.contains(&(f.folder.number(), f.rel.clone()))) {
                    born.execute([now])?;
                    give.execute(params![file.folder.number(), file.rel, tx.last_insert_rowid()])?;
                    fresh += 1;
                }
            }
            // Retire: gone too long, or trashed and the trash emptied.
            let mut retire: Vec<(i64, String)> = gone
                .iter()
                .enumerate()
                .filter(|(i, _)| !taken.contains(i))
                .map(|(_, f)| (f.folder.number(), f.rel.clone()))
                .collect();
            {
                let mut st = tx.prepare("SELECT folder, rel FROM files WHERE gone_at IS NOT NULL AND gone_at >= ?1")?;
                let recent: std::collections::HashSet<(i64, String)> =
                    st.query_map([now - GONE_KEEP_SECS], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
                retire.retain(|k| !recent.contains(k));
                let mut st = tx.prepare("SELECT DISTINCT folder, trashed FROM files WHERE trashed IS NOT NULL")?;
                let trashed: Vec<(i64, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
                for (folder, token) in trashed {
                    let still = folders.get(FolderKey::of_row(folder)).is_some_and(|f| f.join(TRASH_DIR).join(&token).exists());
                    if !still {
                        let mut st = tx.prepare("SELECT rel FROM files WHERE folder = ?1 AND trashed = ?2")?;
                        let rels: Vec<String> = st.query_map(params![folder, token], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
                        retire.extend(rels.into_iter().map(|r| (folder, r)));
                    }
                }
            }
            // A track lives while any copy holds a file of it, gone a while or in a trash included: the last one retires it.
            for (folder, rel) in &retire {
                tx.execute(
                    &format!(
                        "UPDATE tracks SET retired_at = ?3, {REMEMBER} WHERE id = (SELECT track FROM files WHERE folder = ?1 AND rel = ?2)
                         AND NOT EXISTS (SELECT 1 FROM files o WHERE o.track = tracks.id AND (o.folder != ?1 OR o.rel != ?2))"
                    ),
                    params![folder, rel, now],
                )?;
                for table in FILE_TABLES {
                    // SE2 (Q1): each table's rows written as its owner's.
                    let _owner = cratarr_core::db::owned::acting_for(table);
                    tx.execute(&format!("DELETE FROM {table} WHERE folder = ?1 AND rel = ?2"), params![folder, rel])?;
                }
            }
            // A track no file row holds retires too (SCENARIOS-S4 S4.14's orphans): its last row went without retiring it (a folder
            // forgotten before 2026-10-15's parking), and no row's going ever will. A row gone a while or parked still holds it.
            tx.execute("UPDATE tracks SET retired_at = ?1 WHERE retired_at IS NULL AND NOT EXISTS (SELECT 1 FROM files f WHERE f.track = tracks.id)", [now])?;
            // Its records follow the tracks this pass retired (the same-answers run of 0.19: not only where `assign_records` runs).
            records_follow_tracks(tx, now)?;
            Ok((moved, fresh))
        })?;
        // The visuals' signals of files gone with this pass go with them (AN2.5).
        self.sweep_signals();
        Ok((moved, fresh))
    }

    /// Every track not retired, its files listed or parked with their library. Blocking.
    pub fn tracks_alive(&self) -> Result<Vec<i64>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT id FROM tracks WHERE retired_at IS NULL")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The artist tags of each file a live track keeps out of sight (RF16, the review of run 13, SA1): in a trash, in a parked
    /// library, or gone a while, each file's `artist`, `artists`, `albumartist` and `albumartists` values in their order. What retention
    /// keeps an artist by beside the library's credits, which leave those files out, so an Undo or a library brought back finds its
    /// guests as themselves. Each with its folder, whose library's tag rules read it (OQ-GEN-22). On a reader where there is
    /// one. Blocking.
    pub fn artist_tags_set_aside(&self) -> Result<Vec<(i64, Vec<(String, String)>)>> {
        let read = |db: &Connection| -> Result<Vec<(i64, Vec<(String, String)>)>> {
            let mut st = db.prepare(
                "SELECT t.folder, t.rel, t.name, t.value FROM files f JOIN tracks k ON k.id = f.track AND k.retired_at IS NULL
                 JOIN tags t ON t.folder = f.folder AND t.rel = f.rel
                 WHERE NOT (f.folder >= 0 AND f.gone_at IS NULL AND f.trashed IS NULL) AND t.name IN ('artist', 'artists', 'albumartist', 'albumartists')
                 ORDER BY t.folder, t.rel, t.n",
            )?;
            let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?;
            let mut out: Vec<(i64, Vec<(String, String)>)> = Vec::new();
            let mut at: Option<(i64, String)> = None;
            for row in rows {
                let (folder, rel, name, value) = row?;
                if at.as_ref() != Some(&(folder, rel.clone())) {
                    out.push((folder, Vec::new()));
                    at = Some((folder, rel));
                }
                if let Some((_, file)) = out.last_mut() {
                    file.push((name, value));
                }
            }
            Ok(out)
        };
        read(&*self.reader()?)
    }

    /// Whether any track is not retired (W2): a library that credits nobody while there is one read no rows. Blocking.
    pub fn holds_live_tracks(&self) -> Result<bool> {
        Ok(self.reader()?.prepare_cached("SELECT 1 FROM tracks WHERE retired_at IS NULL LIMIT 1")?.exists([])?)
    }

    /// `assign_records` in the caller's transaction, as the first start's merge commits with its map (`first_records`): the
    /// tracks given a record, taken or let go of, and each album's record, none where nothing there can take one.
    pub(crate) fn assign_in(tx: &Connection, albums: &[AlbumCopy], now: i64) -> Result<(usize, Vec<Option<i64>>)> {
        Self::assign(tx, albums, now, false)
    }

    /// `assign_in`, `moving` saying these albums may be half way through an action, so none of them leaves.
    pub(crate) fn assign(tx: &Connection, albums: &[AlbumCopy], now: i64, moving: bool) -> Result<(usize, Vec<Option<i64>>)> {
        // SE2: the catalogue's tables written here, made as the catalogue.
        let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
        let mut held = Held::read(tx)?;
        held.ranked(albums);
        // Who to hold a new album against: the albums that have a record, by name and by release, then the new ones as
        // they get theirs.
        let (mut by_name, mut by_release) = (HashMap::new(), HashMap::new());
        type ByName = HashMap<(String, String), Vec<(usize, i64)>>;
        type ByRelease = HashMap<String, Vec<(usize, i64)>>;
        fn note(i: usize, a: &AlbumCopy, record: i64, by_name: &mut ByName, by_release: &mut ByRelease) {
            by_name.entry((a.facts.artist.clone(), a.facts.title.clone())).or_default().push((i, record));
            if let Some(r) = &a.facts.release {
                by_release.entry(r.clone()).or_default().push((i, record));
            }
        }
        let mut records: Vec<Option<i64>> = albums.iter().map(|a| held.vote(a)).collect();
        // Each album's tracks as this pass leaves them.
        let mut tracks: Vec<Vec<i64>> = albums.iter().map(|a| a.tracks.iter().map(|t| t.0).collect()).collect();
        let mut take = Take::default();
        // Those told here to leave: what they join below is a record they are the same as, never one they are short of.
        let mut leaving: HashSet<usize> = HashSet::new();
        // The tracklists must match, always, so albums voting one record hold one set of tracks. Where the ids alone differ, a
        // file replaced outside Cratarr, the track is taken. Where the tracks do, a track added to one or one disc of a double
        // album retagged, the first by kind keeps the record, then the largest, then the first met (CR18: nobody has checked an
        // Incoming copy, and one account's own is no one else's), and the others are held against the rest as a new album is:
        // two albums, as a deluxe edition is its own record. What the ids hold together stays together whatever the tags say,
        // or a length fix in one copy would split it. A file gone for now splits nothing, nor a copy an album action is moving.
        let mut voting: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
        for (i, r) in records.iter().enumerate() {
            if let Some(r) = r {
                voting.entry(*r).or_default().push(i);
            }
        }
        for (record, list) in voting.iter().filter(|(_, l)| l.len() > 1) {
            let Some(keeps) = list.iter().copied().max_by_key(|i| (albums[*i].rank, albums[*i].tracks.len(), std::cmp::Reverse(*i))) else { continue };
            for i in list.iter().copied().filter(|i| *i != keeps) {
                if identity::same_record(&albums[i].facts, &albums[keeps].facts) {
                    take.place_by_place(&held, *record, &tracks[i], &tracks[keeps]);
                    continue;
                }
                // A take cannot be undone, so one by name stands only where it leaves the two one set of tracks, but for what
                // either lacks for now: a title two discs share is two tracks, and those discs go their own ways.
                let mut named = take.clone();
                named.by_name(&held, *record, (&tracks[i], &albums[i].facts.tracks), (&tracks[keeps], &albums[keeps].facts.tracks));
                let (mine, theirs) = (named.all(&tracks[i]), named.all(&tracks[keeps]));
                let (lacking, more): (Vec<i64>, Vec<i64>) = (theirs.difference(&mine).copied().collect(), mine.difference(&theirs).copied().collect());
                // Of the very same release a copy can be short of what the record has (the owner, 2026-11-07), arriving or for good,
                // and its ids hold it there whatever the tags say since. A track new to the record is no such thing: there the
                // other copy grew, and the one that holds all the record ever had leaves as any other, by Q8.
                let of_the_record = |list: &[i64]| list.iter().any(|t| held.record.get(t) == Some(record));
                let short = identity::same_release(&albums[i].facts, &albums[keeps].facts) && ((more.is_empty() && of_the_record(&lacking)) || (lacking.is_empty() && of_the_record(&more)));
                if short || (held.lacks_for_now(&albums[i], &lacking) && held.lacks_for_now(&albums[keeps], &more)) {
                    take = named;
                } else if !moving {
                    records[i] = None;
                    leaving.insert(i);
                }
            }
        }
        // CR19, the owner: a folder arriving file by file is short of a record you hold at every pass, so it is a record of its own
        // until its last file. A record less than a day old, alone in one folder, with no track shared with anything, is held
        // against the others as a new album is. Older ones never merge, so nothing played or favourited moves by this.
        let young: HashSet<i64> = {
            // SE2: the records' table read here, made as the records.
            let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
            tx.prepare("SELECT id FROM records WHERE born >= ?1")?.query_map([now - GONE_KEEP_SECS], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        let alone_in_a_folder = |a: &AlbumCopy, record: i64| {
            let held_here = a.tracks.iter().filter(|t| held.record.contains_key(&t.0)).count();
            held.files.get(&record) == Some(&held_here) && a.tracks.iter().all(|t| !held.shared.contains(&t.0))
        };
        let mut arriving: Vec<usize> = Vec::new();
        for (i, a) in albums.iter().enumerate() {
            match records[i] {
                Some(r) if young.contains(&r) && alone_in_a_folder(a, r) => arriving.push(i),
                Some(r) => note(i, a, r, &mut by_name, &mut by_release),
                None => {}
            }
        }
        // Of two that are one, the first by kind stands for them.
        arriving.sort_by_key(|i| std::cmp::Reverse(albums[*i].rank));
        for i in arriving {
            let (a, Some(r)) = (&albums[i], records[i]) else { continue };
            let named = by_name.get(&(a.facts.artist.clone(), a.facts.title.clone())).into_iter().flatten();
            let released = a.facts.release.iter().flat_map(|r| by_release.get(r)).flatten();
            if named.chain(released).any(|(j, _)| identity::same_record(&a.facts, &albums[*j].facts)) {
                records[i] = None;
            } else {
                note(i, a, r, &mut by_name, &mut by_release);
            }
        }
        // Each track a copy of its record lists: an album going elsewhere cannot take it along, and a file of it there lets go.
        let mut home: HashMap<i64, i64> = HashMap::new();
        for (list, record) in tracks.iter().zip(&records) {
            let Some(record) = record else { continue };
            home.extend(list.iter().map(|t| take.now(*t)).filter(|t| held.record.get(t) == Some(record)).map(|t| (t, *record)));
        }
        // Folders a fetcher placed for a record not had (C50): their albums are those records.
        let expected = records::expected_in(tx, now)?;
        // Copies Cratarr placed (COU.18): an arrival under one is judged against its record first (WM.8, T-WM-3).
        let placed = records::placed_in(tx)?;
        let mut not_had = None;
        let mut given = 0;
        // The records a track moved out of.
        let mut left = std::collections::HashSet::new();
        {
            // SE2: a record made here is the records' (the check asks as a statement is prepared).
            let mut born = {
                let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
                tx.prepare_cached("INSERT INTO records (born, title, artist, year) VALUES (?1, ?2, ?3, ?4)")?
            };
            let mut give = tx.prepare_cached("UPDATE tracks SET record = ?2, disc = ?3, number = ?4 WHERE id = ?1 AND (record IS NULL OR (?5 AND record != ?2))")?;
            let mut of_its_own = tx.prepare_cached("INSERT INTO tracks (born, disc, number) SELECT born, disc, number FROM tracks WHERE id = ?1")?;
            let mut let_go = tx.prepare_cached("UPDATE files SET track = ?3 WHERE folder = ?1 AND rel = ?2")?;
            for (i, a) in albums.iter().enumerate() {
                let record = match records[i] {
                    Some(r) => r,
                    None => {
                        // WM.8 (T-WM-3): the placement's record, the strongest evidence, read before any name or release. Only an
                        // album no record holds yet: a hand's split or join, and every album already settled, go by their tracks.
                        let provenance = match provenance::placed_for(&placed, &a.files) {
                            Some(record) => provenance::judged_in(tx, &a.files, a.facts.release.as_deref(), &a.facts.artist, record)?,
                            None => None,
                        };
                        let named = by_name.get(&(a.facts.artist.clone(), a.facts.title.clone())).into_iter().flatten();
                        let released = a.facts.release.iter().flat_map(|r| by_release.get(r)).flatten();
                        let same: Option<(usize, i64)> = named.chain(released).find(|(j, _)| identity::same_record(&a.facts, &albums[*j].facts)).copied();
                        // A folder of the very same release joins at once, short of the record or not yet held by it and more than
                        // it has (the owner, 2026-11-07). Held by it already and longer, it is a copy that grew, which is Q8's. Held against
                        // the longest there is, as a copy short of it says less of what its tracks are.
                        let arrives = |(j, r): &&(usize, i64)| {
                            let other = &albums[*j];
                            !leaving.contains(&i) && identity::short_of(&a.facts, &other.facts) && (a.tracks.len() < other.tracks.len() || !a.tracks.iter().any(|t| held.record.get(&t.0) == Some(r)))
                        };
                        let same = same.or_else(|| a.facts.release.iter().flat_map(|r| by_release.get(r)).flatten().filter(arrives).max_by_key(|(j, _)| albums[*j].tracks.len()).copied());
                        // Nothing here can take a record: every track stays with a file elsewhere, gone a while or in a trash.
                        // One with no record has nowhere to stay, and a row with no record is not served.
                        let stays = |t: &i64| {
                            let t = take.now(*t);
                            held.shared.contains(&t) && held.record.contains_key(&t) && !home.contains_key(&t)
                        };
                        if same.is_none() && tracks[i].iter().all(stays) {
                            continue;
                        }
                        // What another record keeps, its files here let go of, or they would be files of a track of that record in
                        // an album of this one, and never listed. A track of its own for each, as old as the file.
                        let elsewhere = |kept: &i64| home.get(kept).is_some_and(|r| Some(*r) != same.map(|s| s.1));
                        let mut own: HashMap<i64, i64> = HashMap::new();
                        let mut own_of = |kept: i64| -> rusqlite::Result<i64> {
                            if let Some(fresh) = own.get(&kept) {
                                return Ok(*fresh);
                            }
                            of_its_own.execute([kept])?;
                            own.insert(kept, tx.last_insert_rowid());
                            Ok(tx.last_insert_rowid())
                        };
                        for (at, track) in tracks[i].iter_mut().enumerate() {
                            let kept = take.now(*track);
                            if !elsewhere(&kept) {
                                continue;
                            }
                            let Some((folder, rel)) = a.files.get(at) else { continue };
                            let fresh = own_of(kept)?;
                            let_go.execute(params![folder, rel, fresh])?;
                            *track = fresh;
                            given += 1;
                        }
                        // A take goes by every row of a track, and so does this: a file beside these gone a while or not read is in
                        // no list, and left on the track it would come back a file of that record, in an album going by its own
                        // vote, and never be listed.
                        let beside = |(at, rel): &Place| a.files.iter().any(|(folder, file)| folder == at && dir_of(file) == dir_of(rel));
                        for (track, places) in held.gone.iter().filter(|(track, _)| elsewhere(&take.now(**track))) {
                            for (folder, rel) in places.iter().filter(|place| beside(place)) {
                                let_go.execute(params![folder, rel, own_of(take.now(*track))?])?;
                                given += 1;
                            }
                        }
                        let r = match (provenance, same) {
                            // Its record's copy (WM.10, WM.11): each file takes the record's track it pairs with.
                            (Some(provenance::Placed::Copy { record, takes }), _) => {
                                for (f, theirs) in takes {
                                    if let Some(ours) = tracks[i].get(f).copied() {
                                        take.pair(&held, record, ours, theirs);
                                    }
                                }
                                if let Some(((folder, dir), _)) = records::expected_of(&expected, &a.files) {
                                    // SE2: the records' table written here, made as the records.
                                    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
                                    tx.execute("DELETE FROM expected WHERE folder = ?1 AND dir = ?2", params![folder, dir])?;
                                }
                                record
                            }
                            // Another record, its edition, named by the rule from the record it was fetched for (WM.12, OQ-WM-3 (a)), the
                            // link and the names stored at the join so they outlive the item and the week.
                            (Some(provenance::Placed::Edition { of, title, artist }), _) => {
                                born.execute(params![now, title, artist, a.year])?;
                                let r = tx.last_insert_rowid();
                                {
                                    // SE2: the records' table written here, made as the records.
                                    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
                                    tx.execute("INSERT OR REPLACE INTO edition_links (record, of, how, at) VALUES (?1, ?2, 'placement', ?3)", params![r, of, now])?;
                                }
                                r
                            }
                            (None, Some((j, r))) if identity::same_record(&a.facts, &albums[j].facts) => {
                                take.place_by_place(&held, r, &tracks[i], &tracks[j]);
                                r
                            }
                            // By name and length, as place by place a file would take a track it is not.
                            (None, Some((j, r))) => {
                                take.by_name(&held, r, (&tracks[i], &a.facts.tracks), (&tracks[j], &albums[j].facts.tracks));
                                r
                            }
                            // A record not had that this album is (C50: expected here, else by its references, else by its
                            // list), else a new record.
                            (None, None) => {
                                let at = records::expected_of(&expected, &a.files);
                                match records::wanted_record(tx, a, at.as_ref().map(|(_, record)| *record), &mut not_had)? {
                                    Some(r) => {
                                        if let Some(((folder, dir), _)) = &at {
                                            // SE2: the records' table written here, made as the records.
                                            let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
                                            tx.execute("DELETE FROM expected WHERE folder = ?1 AND dir = ?2", params![folder, dir])?;
                                        }
                                        // Its count against the files that came (R25, N6): a list that counted before them keeps
                                        // counting only where it agrees.
                                        records::recount_in(tx, r, &a.facts.tracks)?;
                                        r
                                    }
                                    None => {
                                        born.execute(params![now, a.title, a.artist, a.year])?;
                                        tx.last_insert_rowid()
                                    }
                                }
                            }
                        };
                        // Those it lists are given it below, with their places.
                        for fresh in own.values().filter(|fresh| !tracks[i].contains(fresh)) {
                            tx.execute("UPDATE tracks SET record = ?2 WHERE id = ?1", params![fresh, r])?;
                        }
                        records[i] = Some(r);
                        note(i, a, r, &mut by_name, &mut by_release);
                        r
                    }
                };
                for (track, (_, disc, number)) in tracks[i].iter().zip(&a.tracks) {
                    let track = take.now(*track);
                    let changed = give.execute(params![track, record, disc, number, !held.shared.contains(&track)])?;
                    given += changed;
                    if changed > 0 {
                        left.extend(held.record.get(&track).copied());
                    }
                }
            }
            // Held against their albums now, they count as any other track from here.
            let mut settled = tx.prepare_cached("UPDATE tracks SET back = NULL WHERE id = ?1")?;
            for (track, _, _) in albums.iter().flat_map(|a| &a.tracks).filter(|(track, _, _)| held.back.contains(track)) {
                settled.execute([track])?;
            }
        }
        // What was taken goes for good, all its files to the track that stays, gone ones and those in a trash too. Remembered
        // first: what it was is read from those files. The user data follows at the next `Serve::built_now`. By id: of two
        // taken by one track the first keeps its AudioMuse row, the same one every run.
        let mut taken: Vec<i64> = take.to.keys().copied().collect();
        taken.sort_unstable();
        for goes in taken {
            let stays = take.now(goes);
            tx.execute(&format!("UPDATE tracks SET retired_at = ?2, record = NULL, back = NULL, {REMEMBER} WHERE id = ?1"), params![goes, now])?;
            taken_for_good(tx, goes, stays)?;
            left.extend(held.record.get(&goes).copied());
            given += 1;
        }
        records_follow_tracks(tx, now)?;
        // Every track moved on, none retired: nothing in the rows now tells this record from one not had, so it goes here,
        // while the pass still knows it had them. Where their files lay goes with it (RF4): those rows are another record's now, and
        // a request of it reads where its copy went from this (`went_of`).
        let mut lay_in: HashMap<i64, std::collections::BTreeSet<i64>> = HashMap::new();
        for ((track, ..), (folder, _)) in albums.iter().flat_map(|a| a.tracks.iter().zip(&a.files)) {
            if let Some(record) = held.record.get(track).filter(|r| left.contains(*r)) {
                lay_in.entry(*record).or_default().insert(*folder);
            }
        }
        // SE2: the records' table written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        for record in &left {
            let lay = lay_in.get(record).map(serde_json::to_string).transpose()?;
            tx.execute(
                "UPDATE records SET retired_at = ?2, was_folders = ?3, was_gone = ?2 WHERE id = ?1 AND retired_at IS NULL AND NOT EXISTS (SELECT 1 FROM tracks t WHERE t.record = records.id)",
                params![record, now, lay],
            )?;
        }
        Ok((given, records))
    }

    /// The rows under `from` (a file, or a folder and everything in it) now live under `to`. `trashed` is set on them.
    /// A walk can have seen the files at `to` first (they moved before this was called) and made rows of its own
    /// there, with new track ids: those go, and the moved rows, with their track ids, take their place.
    pub(super) fn rekey(&self, from_folder: i64, from: &str, to_folder: i64, to: &str, trashed: Option<&str>) -> Result<usize> {
        let (from, to) = (from.trim_end_matches('/'), to.trim_end_matches('/'));
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let (rels, followed) = self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| {
            let rels: Vec<String> = {
                let mut st = tx.prepare("SELECT rel FROM files WHERE folder = ?1 AND (rel = ?2 OR substr(rel, 1, ?3) = ?4)")?;
                let prefix = format!("{from}/");
                st.query_map(params![from_folder, from, prefix.chars().count() as i64, prefix], |r| r.get(0))?
                    .collect::<rusqlite::Result<_>>()?
            };
            let mut followed: Vec<((i64, String), (i64, String))> = Vec::with_capacity(rels.len());
            for rel in &rels {
                let new_rel = format!("{to}{}", &rel[from.len()..]);
                followed.push(((from_folder, rel.clone()), (to_folder, new_rel.clone())));
                if (to_folder, new_rel.as_str()) != (from_folder, rel.as_str()) {
                    for table in FILE_TABLES {
                        // SE2 (Q1): each table's rows written as its owner's.
                        let _owner = cratarr_core::db::owned::acting_for(table);
                        tx.execute(&format!("DELETE FROM {table} WHERE folder = ?1 AND rel = ?2"), params![to_folder, new_rel])?;
                    }
                }
                tx.execute("DELETE FROM source_ids WHERE folder = ?1 AND rel = ?2", params![from_folder, rel])?;
                tx.execute(
                    "UPDATE files SET folder = ?3, rel = ?4, trashed = ?5, gone_at = NULL WHERE folder = ?1 AND rel = ?2",
                    params![from_folder, rel, to_folder, new_rel, trashed],
                )?;
                for table in ["tags", "analysis", "analysis_shape", "analysis_band_wave", "beat_this"] {
                    // SE2 (Q1): each table's rows written as its owner's.
                    let _owner = cratarr_core::db::owned::acting_for(table);
                    tx.execute(&format!("UPDATE {table} SET folder = ?3, rel = ?4 WHERE folder = ?1 AND rel = ?2"), params![from_folder, rel, to_folder, new_rel])?;
                }
            }
            Ok((rels, followed))
        })?;
        // Their signals by the new keys, in their own file, after the catalogue's commit (Q-AN2-2: a miss costs one recompute).
        self.signals.rekey(&followed);
        Ok(rels.len())
    }

    /// Give files these track ids, all or none (Replace: a new file takes over an old one's id and the old file lets go
    /// of it; Undo gives them back). `None` lets go. Absolute values, so safe to repeat. An Undo from before a take names
    /// what the take retired: it lands on the record's track, or it would split the record again (CR4). Blocking.
    pub fn set_tracks(&self, files: &[((i64, String), Option<i64>)]) -> Result<()> {
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| cratarr_catalogue::files::tracks_set(tx, files))?;
        if !files.is_empty() {
            self.changed_outside_pass();
        }
        Ok(())
    }

    /// The tracks taken whose user data has not followed yet: (what went, what took it). Blocking.
    pub fn tracks_to_follow(&self) -> Result<Vec<(i64, i64)>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT old, id FROM track_moved WHERE followed = 0")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What `tracks_to_follow` gave has been followed. One taken again meanwhile has another row now, and waits. Blocking.
    pub fn tracks_followed(&self, moved: &[(i64, i64)]) -> Result<()> {
        self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| cratarr_catalogue::files::tracks_followed(tx, moved))
    }

    /// Every track taken, and what took it: what other stores' ids go by. Blocking.
    pub fn moved_tracks(&self) -> Result<HashMap<i64, i64>> {
        let db = self.reader()?;
        let mut st = db.prepare_cached("SELECT old, id FROM track_moved")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn remembered(&self, track: i64) -> Option<Remembered> {
        self.store.read_or_default("remembered", |db| {
            let file: Option<(i64, String, Option<i64>)> = db
                .query_row(
                    "SELECT folder, rel, duration_ms FROM files WHERE track = ?1 ORDER BY gone_at IS NOT NULL LIMIT 1",
                    [track],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .ok()
                .flatten();
            if let Some((folder, rel, duration_ms)) = file {
                let tag = |name: &str| {
                    db.query_row(
                        "SELECT value FROM tags WHERE folder = ?1 AND rel = ?2 AND name = ?3 ORDER BY n LIMIT 1",
                        params![folder, rel, name],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()
                    .ok()
                    .flatten()
                };
                return Some(Remembered {
                    title: tag("title"),
                    artist: tag("artist"),
                    album: tag("album"),
                    recording: tag("musicbrainz_trackid"),
                    duration_ms,
                    retired: false,
                });
            }
            db.query_row(
                "SELECT was_title, was_artist, was_album, was_recording, was_ms, retired_at IS NOT NULL FROM tracks WHERE id = ?1",
                [track],
                |r| Ok(Remembered { title: r.get(0)?, artist: r.get(1)?, album: r.get(2)?, recording: r.get(3)?, duration_ms: r.get(4)?, retired: r.get(5)? }),
            )
            .optional()
            .ok()
            .flatten()
        })
    }

    /// The file arriving at `path` (not walked yet: a better copy Cratarr is putting in its old one's place, or its Undo)
    /// takes `track` when it is identified, rather than a rule's match or a new id (0101 point 11: a better copy hands
    /// its id over as Replace does); `replaced`, the file that held it there, lets go once gone. Both callers place within
    /// one folder. Forgotten after a day unclaimed. Blocking.
    pub fn hand_over(&self, path: &Path, replaced: &Path, track: i64) -> Result<()> {
        let Some((folder, rel)) = self.place_of_path(path) else {
            anyhow::bail!("{} is in no library", path.display());
        };
        let replaces = self.place_of_path(replaced).filter(|(f, _)| *f == folder).map(|(_, r)| r);
        self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| cratarr_catalogue::files::handed_over(tx, cratarr_domain::ids::FolderId::from_raw(folder), &rel, track, replaces.as_deref()))?;
        Ok(())
    }

    // --- A file's analysis (decision 0035) ---
    //
    // Kept per file as it was when analysed (its size and mtime): a file changed since, or analysed by an older
    // `analysis::VERSION`, waits to be analysed again (`unanalysed`). It follows its file through moves, a parked
    // folder and the trash, as the tags do.

    /// A file's analysis and beats carried over to its new size and time (its audio as it was), and the file noted as
    /// changed, its tags to read again; a copy that shared its original's blocks shares them no more (C39: a tag write makes a
    /// file of its own). Blocking.
    pub(crate) fn carry_over(&self, folder: FolderKey, rel: &str, before: (u64, i64), after: (u64, i64)) -> Result<()> {
        // SE1: the file's analyses and its row carried over together, in one transaction.
        self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| {
            for table in ["analysis", "beat_this"] {
                // SE2 (Q1): each table's rows written as its owner's.
                let _owner = cratarr_core::db::owned::acting_for(table);
                tx.execute(
                    &format!("UPDATE {table} SET size = ?3, mtime = ?4 WHERE folder = ?1 AND rel = ?2 AND size = ?5 AND mtime = ?6"),
                    params![folder.number(), rel, after.0 as i64, after.1, before.0 as i64, before.1],
                )?;
            }
            tx.execute("UPDATE files SET size = ?3, mtime = ?4, state = 0, shared = 0 WHERE folder = ?1 AND rel = ?2", params![folder.number(), rel, after.0 as i64, after.1])?;
            Ok(())
        })
    }
}

/// A record lives while a track of it does (one that never had tracks is a record not had): wherever tracks retire or come back
/// (a pass's files gone, a folder forgotten, `assign_records`), their records follow in the same transaction, retired with their
/// last track and back with their first.
pub(crate) fn records_follow_tracks(tx: &rusqlite::Connection, now: i64) -> rusqlite::Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    tx.execute_batch(
        "UPDATE records SET retired_at = NULL WHERE retired_at IS NOT NULL
           AND EXISTS (SELECT 1 FROM tracks t WHERE t.record = records.id AND t.retired_at IS NULL);",
    )?;
    tx.execute(
        "UPDATE records SET retired_at = ?1 WHERE retired_at IS NULL AND EXISTS (SELECT 1 FROM tracks t WHERE t.record = records.id)
           AND NOT EXISTS (SELECT 1 FROM tracks t WHERE t.record = records.id AND t.retired_at IS NULL)",
        [now],
    )?;
    Ok(())
}
