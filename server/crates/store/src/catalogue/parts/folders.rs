use cratarr_domain::ids::FolderKey;
use cratarr_core::run::Blocking;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use super::super::FolderRules;
use crate::source::Source;
use super::super::{Catalogue, FAILED, PENDING, PRESENT, PRESENT_F, Place, READ, now};
use cratarr_catalogue::{tags, walk};
use super::served::{AlbumCopy, FREE_OF_ROOM, FileNow, HELD_BY_ORIGINAL, SHARED_WITH, served};
use super::identify::{REMEMBER, Say, files_alike, taken_by, taken_for_good, vote_of};

/// Tags read per batch; the lock is released between batches.
pub(crate) const TAG_BATCH: usize = 100;
/// Tracks asked of a server per page (measured on Jellyfin 10.11: 500 in about 5 s; on 2026-10-14, busy, 500 took
/// more than the 20 s a request may take, so 250).
const PAGE: usize = 250;
/// Between passes when nothing asks for one sooner: a change made by hand in a library's folder is read within this (the owner,
/// 2026-12-07: five minutes is fine). Ten seconds under test (test speed, the owner's), as soulseek's `PACE` is short there.
pub const PASS_EVERY: Duration = Duration::from_secs(if cfg!(any(test, feature = "test-utils")) { 10 } else { RELEASE_PASS_SECS });
/// A release build's [`PASS_EVERY`], in seconds: five minutes.
const RELEASE_PASS_SECS: u64 = 300;
/// A full listing of each server library at least this often, to forget tracks the server dropped.
const FULL_EVERY_SECS: i64 = 24 * 3600;

/// Every table holding a row per file, by folder and path: what a move, a parked folder or a retirement takes along. A table with
/// both goes here or says why not (`every_table_by_folder_and_path_goes_with_its_file`), or it stays at a place its file left.
pub(crate) const FILE_TABLES: [&str; 10] = ["files", "cover_files", "tags", "tags_due", "source_ids", "analysis", "analysis_shape", "analysis_band_wave", "beat_this", "analysis_failed"];

/// A table's rows of one file made again as another file's (C39, `copy_rows`): every column as it is but its place (`folder`,
/// `rel`) and those `set` gives. The columns are the table's own (`PRAGMA table_info`), so a column added later is copied too. How
/// many rows. Blocking.
fn copy_row(tx: &Connection, table: &str, from: (i64, &str), to: (i64, &str), set: &[(&str, rusqlite::types::Value)]) -> Result<usize> {
    // SE2 (Q1): each table's rows written as its owner's.
    let _owner = cratarr_core::db::owned::acting_for(table);
    let columns: Vec<String> = tx.prepare(&format!("PRAGMA table_info({table})"))?.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<_>>()?;
    let picked: Vec<String> = columns
        .iter()
        .map(|c| match c.as_str() {
            "folder" => "?1".to_string(),
            "rel" => "?2".to_string(),
            c => set.iter().position(|(name, _)| *name == c).map_or_else(|| format!("\"{c}\""), |i| format!("?{}", i + 5)),
        })
        .collect();
    let named: Vec<String> = columns.iter().map(|c| format!("\"{c}\"")).collect();
    let sql = format!("INSERT INTO {table} ({}) SELECT {} FROM {table} WHERE folder = ?3 AND rel = ?4", named.join(", "), picked.join(", "));
    let mut values: Vec<rusqlite::types::Value> = vec![to.0.into(), to.1.to_string().into(), from.0.into(), from.1.to_string().into()];
    values.extend(set.iter().map(|(_, v)| v.clone()));
    Ok(tx.execute(&sql, rusqlite::params_from_iter(values))?)
}

pub(crate) fn holds_nothing(path: &str) -> bool {
    std::fs::read_dir(path).map_or(true, |mut d| !d.any(|e| e.is_ok_and(|e| !e.file_name().to_string_lossy().starts_with('.'))))
}

// SE2: the meta keys a folder's moves and walks keep are the catalogue's.
use cratarr_catalogue::folders::{FOLDER_WAS, HELD, THROUGH};

/// What the tracks hold, as an album's are counted ([`Held::vote`]).
#[derive(Default)]
pub(crate) struct Held {
    /// Each track's record.
    pub(crate) record: HashMap<i64, i64>,
    /// How many tracks a record has, retired ones too.
    pub(crate) size: HashMap<i64, usize>,
    /// How many files of each record are here now: what says whether anything but one album holds it.
    pub(crate) files: HashMap<i64, usize>,
    /// How many of them lie in albums of each rank (`ranked`).
    pub(crate) in_rank: HashMap<(i64, u8), usize>,
    /// Tracks with more than one file: they stay with their record, whichever album one of them sits in.
    pub(crate) shared: std::collections::HashSet<i64>,
    /// Tracks back from retirement, not yet held against their albums.
    pub(crate) back: std::collections::HashSet<i64>,
    /// Where each track has a file gone a while, or there and not read, by track so a let-go goes the same way every time.
    pub(crate) gone: BTreeMap<i64, Vec<Place>>,
}

impl Held {
    pub(crate) fn read(db: &Connection) -> Result<Self> {
        let mut held = Held::default();
        let mut st = db.prepare("SELECT id, record, back IS NOT NULL FROM tracks WHERE record IS NOT NULL OR back IS NOT NULL")?;
        for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, bool>(2)?)))? {
            let (track, record, back) = row?;
            if let Some(record) = record {
                held.record.insert(track, record);
                *held.size.entry(record).or_default() += 1;
            }
            if back {
                held.back.insert(track);
            }
        }
        let mut st = db.prepare("SELECT track FROM files WHERE track IS NOT NULL GROUP BY track HAVING count(*) > 1")?;
        held.shared = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let mut st = db.prepare(&format!("SELECT t.record, count(*) FROM files f JOIN tracks t ON t.id = f.track WHERE t.record IS NOT NULL AND {PRESENT_F} AND {} GROUP BY t.record", served("f.")))?;
        held.files = st.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize)))?.collect::<rusqlite::Result<_>>()?;
        let mut st = db.prepare(&format!("SELECT track, folder, rel FROM files WHERE track IS NOT NULL AND (gone_at IS NOT NULL OR ({PRESENT} AND NOT {}))", served("")))?;
        for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))? {
            let (track, folder, rel) = row?;
            held.gone.entry(track).or_default().push((folder, rel));
        }
        Ok(held)
    }

    /// Whether `album` lacks these tracks only for now: each has a file gone a while from where the album lies, or there and
    /// not read. A mount that blinks must not split a record: a gone file comes back, or goes for good within the day, and one
    /// that could not be read is read again when it changes, however long that takes. By the library, not the folder: a disc
    /// gone whole leaves no file of the album in its folder.
    pub(crate) fn lacks_for_now(&self, album: &AlbumCopy, tracks: &[i64]) -> bool {
        let lies = |place: &Place| album.files.iter().any(|(folder, _)| *folder == place.0);
        tracks.iter().all(|t| self.gone.get(t).is_some_and(|places| places.iter().any(lies)))
    }

    /// The record nothing but these tracks' album holds: every file of it here now is one of them, and one beside them
    /// stayed, as a track back from retirement says nothing of where it landed. Seven files added outside Cratarr to three of
    /// a record's are no majority for it, and without this it would go, and what names it with it. Of two such, the one it
    /// holds most of, the lowest on a tie. A file each, as `AlbumCopy::tracks` lists them. Files in albums of a lower rank do
    /// not count: a copy that gives way to this one does not stop it being alone (CR18).
    pub(crate) fn alone(&self, tracks: &[i64], rank: u8) -> Option<i64> {
        let mut held: BTreeMap<i64, (usize, bool)> = BTreeMap::new();
        for track in tracks {
            if let Some(record) = self.record.get(track) {
                let vote = held.entry(*record).or_default();
                vote.0 += 1;
                vote.1 |= !self.back.contains(track);
            }
        }
        let here = |record: i64| {
            let below: usize = (0..rank).filter_map(|r| self.in_rank.get(&(record, r))).sum();
            self.files.get(&record).map(|n| n.saturating_sub(below))
        };
        held.into_iter().filter(|(record, (n, stayed))| *stayed && here(*record) == Some(*n)).max_by_key(|(r, (n, _))| (*n, std::cmp::Reverse(*r))).map(|(r, _)| r)
    }

    /// Where these albums' files lie, by each one's rank.
    pub(crate) fn ranked(&mut self, albums: &[AlbumCopy]) {
        for a in albums {
            for record in a.tracks.iter().filter_map(|t| self.record.get(&t.0)) {
                *self.in_rank.entry((*record, a.rank)).or_default() += 1;
            }
        }
    }

    /// The record an album's tracks say it is, if they do ([`vote_of`]). Failing that, the record that has no other album to
    /// be in, as what was added beside it can be more than it had: all but that is the library's vote too, as once this has
    /// settled such an album its tracks are unanimous.
    pub(crate) fn vote(&self, album: &AlbumCopy) -> Option<i64> {
        let tracks: Vec<i64> = album.tracks.iter().map(|t| t.0).collect();
        let said: Vec<Say> = tracks.iter().map(|t| Say { record: self.record.get(t).copied(), free: !self.shared.contains(t), back: self.back.contains(t) }).collect();
        vote_of(&said, &|record| self.size.get(&record).copied().unwrap_or(0)).or_else(|| self.alone(&tracks, album.rank))
    }
}

/// What the catalogue knows of and holds no file for, for Health's Missing list: nothing here is forgotten by itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Missing {
    pub parked: Vec<ParkedLibrary>,
    /// Tracks whose every file is gone a while, each by one of them.
    pub gone: Vec<MissingTrack>,
    /// Tracks retired, nothing having taken them, the latest first.
    pub retired: Vec<MissingTrack>,
}

/// A library out of use, its rows kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParkedLibrary {
    pub path: String,
    /// Epoch seconds; none for a library parked before that was kept.
    pub since: Option<i64>,
    pub files: u64,
}

/// A track with no file to play.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MissingTrack {
    pub track: i64,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// Where it last lay, in its library.
    pub rel: Option<String>,
    /// Epoch seconds.
    pub since: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "CatalogueProgress"))]
#[cfg_attr(test, ts(export))]
pub struct Progress {
    /// What the background pass is doing now, if anything: "walking", "reading tags", "linking <server>".
    pub doing: Option<String>,
    /// Epoch seconds of the last completed pass.
    pub last_pass: Option<i64>,
    /// Problems of the last pass (unreadable folders, a server that failed), one line each.
    pub problems: Vec<String>,
}

/// What is wrong with a file, as the catalogue keeps it: broken (it could not be read), else an issue a read found
/// (`cratarr_catalogue::tags::Issue`, by its code).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "FileProblemKind"))]
#[serde(rename_all = "snake_case")]
pub enum ProblemKind {
    Broken,
    DamagedTag,
    NoTags,
    NoLength,
    BadSeektable,
}

impl ProblemKind {
    /// Every kind, worst first.
    pub const ALL: &[Self] =
        &[ProblemKind::Broken, ProblemKind::DamagedTag, ProblemKind::NoTags, ProblemKind::NoLength, ProblemKind::BadSeektable];

    /// The kind a file's stored issue names; none for a name no kind has.
    pub fn of(stored: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|k| k.as_str() == stored)
    }

    /// Its name, as the catalogue stores it: broken, else the issue's code.
    pub fn as_str(self) -> &'static str {
        use cratarr_catalogue::tags::Issue;
        match self {
            ProblemKind::Broken => "broken",
            ProblemKind::DamagedTag => Issue::DamagedTag.code(),
            ProblemKind::NoTags => Issue::NoTags.code(),
            ProblemKind::NoLength => Issue::NoLength.code(),
            ProblemKind::BadSeektable => Issue::BadSeektable.code(),
        }
    }
}

/// A file's stored problem as its kind; a stored name no kind has goes to the log, and the file is not listed.
fn problem(folder: String, rel: String, stored: &str, detail: Option<String>) -> Option<Problem> {
    let Some(kind) = ProblemKind::of(stored) else {
        tracing::warn!(target: "catalogue", "{folder}/{rel}: a problem no kind names, {stored:?}: not listed");
        return None;
    };
    Some(Problem { folder, rel, kind, detail })
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "FileProblem"))]
#[cfg_attr(test, ts(export))]
pub struct Problem {
    /// The folder as Cratarr sees it, and the file in it.
    pub folder: String,
    pub rel: String,
    pub kind: ProblemKind,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "CatalogueFolder"))]
#[cfg_attr(test, ts(export))]
pub struct FolderStatus {
    pub path: String,
    pub files: u64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "CatalogueStatus"))]
#[cfg_attr(test, ts(export))]
pub struct Status {
    pub folders: Vec<FolderStatus>,
    pub files: u64,
    pub tags_pending: u64,
    pub tags_failed: u64,
    /// Files with a known id, per server.
    pub linked: BTreeMap<String, u64>,
    /// Files with a problem, per kind: "broken" (cannot be read), "damaged_tag", "no_tags", "no_length".
    pub issues: BTreeMap<String, u64>,
    pub progress: Progress,
}

/// The folders in use, by their ids for life (0101 point 1, the owner 2026-11-04): a folder keeps its id while it is
/// used and takes it again when it comes back; a new one takes an id never given before. So nothing that names a folder
/// by its id (served album ids, Subsonic's music folders, the journal, queued conversions) changes when libraries come
/// and go. The lowest id in use is the folder playlist lines are made from (Music's, 0, since the first start).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InUse(pub(crate) std::collections::BTreeMap<FolderKey, PathBuf>);

impl InUse {
    /// A folder by its id.
    pub fn get(&self, id: FolderKey) -> Option<&PathBuf> {
        self.0.get(&id)
    }

    /// Each folder with its id, by id.
    pub fn iter(&self) -> impl Iterator<Item = (FolderKey, &PathBuf)> {
        self.0.iter().map(|(id, p)| (*id, p))
    }

    /// The folders' ids, in order.
    pub fn ids(&self) -> impl Iterator<Item = FolderKey> + '_ {
        self.0.keys().copied()
    }

    /// The folders' paths, by id.
    pub fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.0.values()
    }

    /// The id of the folder at `path`.
    pub fn id_of(&self, path: &Path) -> Option<FolderKey> {
        self.0.iter().find(|(_, p)| p.as_path() == path).map(|(id, _)| *id)
    }

    /// The folder playlist lines are made from, and its id: the lowest in use.
    pub fn first(&self) -> Option<(FolderKey, &PathBuf)> {
        self.0.iter().next().map(|(id, p)| (*id, p))
    }
}

impl FromIterator<(FolderKey, PathBuf)> for InUse {
    fn from_iter<T: IntoIterator<Item = (FolderKey, PathBuf)>>(iter: T) -> Self {
        Self(iter.into_iter().collect())
    }
}

/// What room reads of the catalogue (`Catalogue::room_rows`, AL01): each own-music folder's bytes not free of room, and each copy in
/// Incoming of a record asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoomRows {
    /// (catalogue folder, bytes): a folder all of whose files are free is not here.
    pub own: Vec<(i64, u64)>,
    pub copies: Vec<RoomCopy>,
}

/// A copy in Incoming of a record asked for, as room reads it: its record, when its first file came (none: not known), its bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomCopy {
    pub record: i64,
    pub came: Option<i64>,
    pub bytes: u64,
}

// SE2: the meta key of the highest folder id ever given is the catalogue's.
pub(super) use cratarr_catalogue::folders::FOLDER_TOP;

/// An album action moving a copy's files, for as long as one of these lives ([`Catalogue::copies_moving`]). A clone goes
/// with the blocking move: a request dropped half way ends the action's future, not its move.
pub struct CopiesMoving(pub(crate) Arc<AtomicU64>);

impl Clone for CopiesMoving {
    fn clone(&self) -> Self {
        self.0.fetch_add(1, Ordering::SeqCst);
        Self(self.0.clone())
    }
}

impl Drop for CopiesMoving {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The artists a build's record pass made apart (A2.1, R1), each in the log: an artist of their own, by a MusicBrainz id the one of
/// their name could not hold.
pub(super) fn said_apart(apart: &[String]) {
    for a in apart {
        tracing::info!(target: "library", artist = %a, "an artist made apart: their files' MusicBrainz id is no other artist's of the name");
    }
}

/// A file's playlist line among these folders (see `Catalogue::line_of`).
pub(super) fn line_in(folders: &InUse, folder: FolderKey, rel: &str) -> Option<String> {
    let (first, root) = folders.first()?;
    if folder == first {
        return Some(rel.to_string());
    }
    crate::playlists::relative_to(root, &folders.get(folder)?.join(rel))
}

/// Where a server's paths lie in each folder: the prefix to strip, per folder id. Found from the catalogue's own
/// files (the same idea as `placement::find_root`, without touching the disk).
#[derive(Default)]
pub(crate) struct Roots(pub(crate) Vec<(i64, String)>);

impl Roots {
    pub(crate) fn locate(&mut self, cat: &Catalogue, path: &str) -> Option<(i64, String)> {
        let norm = path.replace('\\', "/");
        for (folder, root) in &self.0 {
            if let Some(rel) = norm.strip_prefix(root.as_str()) {
                if crate::placement::safe_relative(rel) {
                    return Some((*folder, rel.to_string()));
                }
            }
        }
        // Unknown so far: strip leading folders until the rest is a catalogued file.
        let absolute = norm.starts_with('/');
        let segs: Vec<&str> = norm.split('/').filter(|s| !s.is_empty()).collect();
        for folder in cat.folders().ids() {
            for i in 0..segs.len().saturating_sub(1) {
                let rel = segs[i..].join("/");
                if crate::placement::safe_relative(&rel) && cat.has_file(folder, &rel) {
                    let root = format!("{}{}/", if absolute { "/" } else { "" }, segs[..i].join("/"));
                    self.0.push((folder.number(), root));
                    return Some((folder.number(), rel));
                }
            }
        }
        None
    }
}

/// One server: link its tracks to files, a page at a time. A full listing when due, else only what changed.
pub async fn link_source(cat: &Arc<Catalogue>, id: &str, source: &Arc<dyn Source>) -> Result<()> {
    if !source.lists_tracks() {
        return Ok(());
    }
    let libraries = source.libraries().await?;
    let started = now();
    // What the last passes left, read at once off the async workers (SCENARIOS-ST1.6); each mark below is written the same way.
    let (last_full, last_pass, full_folders, from) = cat
        .blocking({
            let id = id.to_string();
            move |cat| Ok((cat.meta(&format!("full:{id}")), cat.meta(&format!("pass:{id}")), cat.meta(&format!("full-folders:{id}")), cat.meta(&format!("full-from:{id}"))))
        })
        .await?;
    let last_full: i64 = last_full.and_then(|v| v.parse().ok()).unwrap_or(0);
    let last_pass: i64 = last_pass.and_then(|v| v.parse().ok()).unwrap_or(0);
    // Also when the folders changed since the last full listing: a folder added later (Lidarr's, 2026-10-14) got
    // only the tracks the server changed since, and its older ones stayed unplayable until the next day's listing.
    let folders = cat.folders().paths().map(|f| f.display().to_string()).collect::<Vec<_>>().join("
");
    let full = started - last_full >= FULL_EVERY_SECS || full_folders.as_deref() != Some(&folders);
    let since = (!full).then_some(last_pass);
    // A full listing that failed goes on from its last page the next pass, instead of asking for everything again:
    // (library, next page's start, when that listing began). What it began with stays the mark for what was not seen.
    let progress = format!("full-from:{id}");
    let resume = full
        .then_some(from)
        .flatten()
        .and_then(|v| {
            let mut p = v.split(' ');
            Some((p.next()?.to_string(), p.next()?.parse::<usize>().ok()?, p.next()?.parse::<i64>().ok()?))
        })
        .and_then(|(lib, from, began)| libraries.iter().position(|l| l.id == lib).map(|i| (i, from, began)));
    let began = resume.map_or(started, |r| r.2);
    let mut roots = Roots::default();
    for (i, lib) in libraries.iter().enumerate() {
        let mut start = match resume {
            Some((at, _, _)) if i < at => continue,
            Some((at, from, _)) if i == at => from,
            _ => 0,
        };
        loop {
            let page = source.track_paths(&lib.id, since, start, PAGE).await?;
            let n = page.items.len();
            let cat2 = cat.clone();
            let library = lib.id.clone();
            let source_id = id.to_string();
            let items = page.items;
            // Resolving touches the database; keep it off the async threads.
            let mut moved_roots = std::mem::take(&mut roots);
            moved_roots = cratarr_core::run::spawn_blocking(move || -> Result<Roots> {
                let links: Vec<(String, i64, String)> =
                    items.into_iter().filter_map(|(tid, path)| moved_roots.locate(&cat2, &path).map(|(f, r)| (tid, f, r))).collect();
                cat2.record_links(&source_id, &library, &links, started)?;
                Ok(moved_roots)
            })
            .await??;
            roots = moved_roots;
            start += n;
            if n < PAGE || start >= page.total {
                break;
            }
            if full {
                cat.blocking({ let (key, value) = (progress.to_string(), format!("{} {start} {began}", lib.id)); move |cat| Ok(cat.set_meta(&key, &value)) }).await?;
            }
        }
        if full {
            let (cat2, sid, lid) = (cat.clone(), id.to_string(), lib.id.clone());
            cratarr_core::run::spawn_blocking(move || cat2.forget_unseen(&sid, &lid, began)).await??;
            if let Some(next) = libraries.get(i + 1) {
                cat.blocking({ let (key, value) = (progress.to_string(), format!("{} 0 {began}", next.id)); move |cat| Ok(cat.set_meta(&key, &value)) }).await?;
            }
        }
    }
    if full {
        cat.blocking({ let (key, value) = (format!("full:{id}"), began.to_string()); move |cat| Ok(cat.set_meta(&key, &value)) }).await?;
        cat.blocking({ let (key, value) = (format!("full-folders:{id}"), folders.to_string()); move |cat| Ok(cat.set_meta(&key, &value)) }).await?;
        cat.blocking({ let (key, value) = (progress.to_string(), String::new()); move |cat| Ok(cat.set_meta(&key, &value)) }).await?;
    }
    cat.blocking({ let (key, value) = (format!("pass:{id}"), started.to_string()); move |cat| Ok(cat.set_meta(&key, &value)) }).await?;
    Ok(())
}

/// The library's tag reads (SCENARIOS-AN1 AN1.8): the files due their tags read `batch` at a time, each batch an item at `gate`'s pace
/// (the one pace of background reads of the music volume), its bytes counted at the reader, shown in Activity as "Reading tags" while
/// it reads or waits. How many files were read.
pub async fn read_tags_paced(cat: &Arc<Catalogue>, gate: &'static cratarr_core::run::pace::Gate, batch: usize) -> Result<usize> {
    let mut read = 0;
    loop {
        let c = cat.clone();
        let todo = cratarr_core::run::spawn_blocking(move || c.tags_todo(batch)).await??;
        if todo.is_empty() {
            return Ok(read);
        }
        // A tag read decodes nothing: it needs no room, only its turn at the pace.
        let Ok(mut item) = gate.turn_seen("library", "Reading tags", None).await else { return Ok(read) };
        let c = cat.clone();
        let (done, bytes) = cratarr_core::run::spawn_blocking(move || cratarr_media::analysis::reads::counted(|| c.read_tags(todo))).await?;
        item.read(bytes);
        drop(item);
        read += done?.0;
    }
}

/// The background loop: a pass now, then every few minutes or when poked.
/// The pass's problems `now` that the pass before did not have (`before`), in their order.
pub(crate) fn problems_anew<'a>(before: &[String], now: &'a [String]) -> Vec<&'a str> {
    now.iter().filter(|line| !before.contains(line)).map(String::as_str).collect()
}

pub async fn run(cat: Arc<Catalogue>, sources: impl Fn() -> Vec<(String, Arc<dyn Source>)> + Send + 'static) {
    // Each round said at info (the owner, 2026-12-07: a placing's 11 minutes could not be split): why it began, then its length,
    // the libraries walked and the files whose tags it read.
    let mut why = "start";
    loop {
        let began = std::time::Instant::now();
        let libraries = cat.folders().iter().count();
        tracing::info!(target: "catalogue", why, libraries, "the folder pass begins");
        let mut problems = Vec::new();
        let mut tags = 0;
        cat.set_doing(Some("walking the folders".into()));
        let c = cat.clone();
        match cratarr_core::run::spawn_blocking(move || c.walk_all()).await {
            Ok(p) => problems.extend(p),
            Err(e) => problems.push(format!("walk: {e}")),
        }
        cat.set_doing(Some("reading tags".into()));
        // At the one pace of background reads of the music volume (SCENARIOS-AN1 AN1.8): 37,204 songs built again never read faster.
        match read_tags_paced(&cat, &cratarr_core::run::pace::BACKGROUND, TAG_BATCH).await {
            Ok(n) => tags = n,
            Err(e) => problems.push(format!("tags: {e:#}")),
        }
        let c = cat.clone();
        match cratarr_core::run::spawn_blocking(move || c.identify()).await {
            Ok(Ok((moved, _))) if moved > 0 => tracing::info!("catalogue: recognised {moved} moved file(s)"),
            Ok(Ok(_)) => {}
            Ok(Err(e)) => problems.push(format!("track ids: {e:#}")),
            Err(e) => problems.push(format!("track ids: {e}")),
        }
        for (id, source) in sources() {
            cat.set_doing(Some(format!("linking {id}")));
            if let Err(e) = link_source(&cat, &id, &source).await {
                tracing::warn!("catalogue: linking {id}: {e:#}");
                problems.push(format!("{id}: {e:#}"));
            }
        }
        {
            let mut p = cat.progress.lock().unwrap_or_else(|p| p.into_inner());
            // Each problem said in the log as it begins (every error a user sees is in the log): an unreadable folder, a server
            // that failed; one that stands is not said again each pass, one that came back is.
            for line in problems_anew(&p.problems, &problems) {
                tracing::warn!(target: "catalogue", "{line}");
            }
            p.doing = None;
            p.last_pass = Some(now());
            p.problems = problems;
        }
        cat.passed.store(true, Ordering::SeqCst);
        cat.told.fetch_add(1, Ordering::SeqCst);
        // The library told at once (the owner, 2026-12-08): what the pass read is listed now, not at the build's next check.
        cat.reread.notify_one();
        tracing::info!(target: "catalogue", why, secs = format!("{:.1}", began.elapsed().as_secs_f64()), libraries, files_read = tags, "the folder pass ends");
        why = tokio::select! {
            _ = tokio::time::sleep(PASS_EVERY) => "timer",
            _ = cat.poke.notified() => "woken",
        };
    }
}

/// Under each library's folder; hidden, so media servers, Lidarr and Cratarr's own scan leave it alone.
pub const TRASH_DIR: &str = ".cratarr-trash";

impl Catalogue {

    /// Every folder the catalogue knows, in use or parked, by its path: its id for life (CU17: what a library of Cratarr's own is named
    /// by). A folder parked before ids for life, with none, is left out.
    pub fn ids_by_path(&self) -> Result<std::collections::BTreeMap<String, i64>> {
        let db = self.reader()?;
        let mut st = db.prepare("SELECT path, coalesce(home, CASE WHEN id >= 0 THEN id END) FROM folders")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?)))?;
        let mut out = std::collections::BTreeMap::new();
        for row in rows {
            if let (path, Some(id)) = row? {
                out.insert(path.trim_end_matches('/').to_string(), id);
            }
        }
        Ok(out)
    }

    /// Each of `moves` (a folder's id for life, its new path) at its new path, with its rows and track ids (CU17: Change folder,
    /// LI5; two exchanged, LI15 (b)): Settings names a library by its id, and its folder follows it there, whatever is there (a
    /// folder of other files is the walk's guard's, LI7). One transaction, the moves as one set; a folder at its path already is
    /// left as it is, so a start replays the settings' paths, and a start cut between the settings' save and the move finishes it.
    /// The path it leaves is kept with the moment (`FOLDER_WAS`), so an Undo of a run written before finds its files. A path another
    /// folder in use holds, one not moving, is refused. Blocking.
    pub fn move_folders(&self, moves: &[(i64, String)]) -> Result<()> {
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let moves: Vec<(cratarr_domain::ids::FolderId, String)> = moves.iter().map(|(id, to)| (cratarr_domain::ids::FolderId::from_raw(*id), to.clone())).collect();
        let in_use = match self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| cratarr_catalogue::folders::moved(tx, &moves))? {
            std::ops::ControlFlow::Continue(kept) => InUse(kept.into_iter().map(|(id, path)| (FolderKey::in_use(id), path)).collect()),
            std::ops::ControlFlow::Break(early) => return Ok(early),
        };
        *self.folders.write().unwrap_or_else(|p| p.into_inner()) = in_use;
        self.poke.notify_one();
        Ok(())
    }

    /// The id for life of a folder whose own place shows nothing and whose files are at `path` (a mount moved outside Cratarr,
    /// LI15 (a)): a library added at `path` is that folder again. `taken`: the ids libraries hold already. Blocking.
    pub fn moved_here(&self, path: &str, taken: &[i64]) -> Result<Option<i64>> {
        let db = self.reader()?;
        let rows: Vec<(i64, String, Option<i64>)> =
            db.prepare("SELECT id, path, home FROM folders")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        let path = path.trim_end_matches('/');
        for (id, at, home) in &rows {
            let Some(h) = home.or((*id >= 0).then_some(*id)) else { continue };
            let in_use_elsewhere = *id < 0 && rows.iter().any(|(i, _, _)| *i == h);
            if taken.contains(&h) || in_use_elsewhere || at.trim_end_matches('/') == path || !holds_nothing(at) {
                continue;
            }
            if files_alike(&db, *id, path)? {
                return Ok(Some(h));
            }
        }
        Ok(None)
    }

    /// Where a file a run wrote at `path`, `at` (epoch seconds), lies now (CU17, LI5's Undo across a Change folder; AMENDMENTS
    /// 2026-11-21 23:32 and 23:50): under the folder whose path held it then (its path at that moment, from `FOLDER_WAS`: the first it
    /// left after `at`, else the one it has), at that folder's path now; an exchange of two paths names each its own. Blocking.
    pub fn path_now(&self, path: &Path, at: i64) -> Result<FileNow> {
        // SE2: the catalogue's folders and meta here, made as the catalogue.
        let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
        let db = self.reader()?;
        let rows: Vec<(i64, String, Option<i64>)> =
            db.prepare("SELECT id, path, home FROM folders")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        // (how deep its path then, in use, where it is now): the deepest folder holding it, one in use before one parked.
        let mut best: Option<(usize, bool, PathBuf)> = None;
        for (id, now_at, home) in &rows {
            let was: Vec<(String, i64)> = db
                .query_row("SELECT value FROM meta WHERE key = ?1", [format!("{FOLDER_WAS}{}", home.unwrap_or(*id))], |r| r.get::<_, String>(0))
                .optional()?
                .and_then(|v| serde_json::from_str(&v).ok())
                .unwrap_or_default();
            let then = was.iter().find(|(_, until)| *until > at).map_or(now_at.as_str(), |(p, _)| p.as_str());
            let Ok(rel) = path.strip_prefix(then.trim_end_matches('/')) else { continue };
            let depth = Path::new(then).components().count();
            if best.as_ref().is_none_or(|(d, used, _)| depth > *d || (depth == *d && *id >= 0 && !used)) {
                best = Some((depth, *id >= 0, Path::new(now_at).join(rel)));
            }
        }
        Ok(match best {
            Some((_, true, now)) => FileNow::At(now),
            Some((_, false, _)) => FileNow::Away,
            None => FileNow::Unheld,
        })
    }

    pub fn folders(&self) -> InUse {
        self.folders.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Each folder's tag rules (OQ-GEN-22), as last set: the crates' facts split each file's words fields by its own.
    pub fn folder_rules(&self) -> FolderRules {
        self.folder_rules.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Each folder's tag rules from now on (the library sets them at a start and the served library at each check, so a
    /// library's rules saved in Settings reach the crates' facts at their next read).
    pub fn set_folder_rules(&self, rules: FolderRules) {
        *self.folder_rules.write().unwrap_or_else(|p| p.into_inner()) = rules;
    }

    /// Each folder's library kind from now on (CU17, R19a: the walk's guard holds main libraries' and own music's walks, not
    /// Incoming's). A folder of no word is guarded. Set where the tag rules are: a start, a save, the served library's check.
    pub fn set_folder_kinds(&self, kinds: Vec<(i64, crate::settings::LibraryKind)>) {
        *self.kinds.write().unwrap_or_else(|p| p.into_inner()) = kinds.into_iter().collect();
    }

    /// The walks the guard holds (CU17, LS6), each by its folder's id for life (R16). Blocking.
    pub fn holds(&self) -> Result<BTreeMap<i64, cratarr_domain::issues::Hold>> {
        // SE2: the catalogue's folders and meta here, made as the catalogue.
        let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT key, value FROM meta WHERE key LIKE 'held:%'")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.into_iter().filter_map(|(k, v)| Some((k.strip_prefix(HELD)?.parse().ok()?, serde_json::from_str(&v).ok()?))).collect())
    }

    /// How many tracks each folder in use holds (decision 0044: a folder's row), with its path.
    pub fn tracks_per_folder(&self) -> Result<Vec<(PathBuf, u64)>> {
        let counts: std::collections::HashMap<i64, u64> = {
            let db = self.reader()?;
            let mut q = db.prepare(&format!("SELECT folder, count(*) FROM files WHERE {PRESENT} GROUP BY folder"))?;
            q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)? as u64)))?.collect::<rusqlite::Result<_>>()?
        };
        Ok(self.folders().iter().map(|(id, p)| (p.clone(), counts.get(&id.number()).copied().unwrap_or(0))).collect())
    }

    /// Use these folders, each by its id for life (0101 point 1, the owner 2026-11-04): a folder in use keeps its id, one
    /// that comes back takes its own id again, and a new one takes an id never given before (`InUse`). A folder whose
    /// path changed keeps its id and rows when the same files are there under the new path (a mount moved, say `/music`
    /// to `/media/Music`), and nothing is read again: named in the same breath, or after a start found it not there and parked
    /// it.
    ///
    /// A folder that is no longer in use is parked, not forgotten: its rows (files, tags, links to the servers' ids)
    /// move to a negative id and keep their track ids, and nothing counts them while parked. Back in use, with its files
    /// where they were, it picks them up again under its own id: the same track ids, only changed files read again. A
    /// source switched off and on (2026-10-15) cost Incoming its links and its track ids before this. A parked folder is
    /// forgotten only when other files are found at its path, never for its age: what it holds is listeners', and how long a
    /// drive stays in a drawer says nothing of whether it comes back. "The same files" is more than half
    /// of a sample spread over the folder: one album gone while it was away forgets nothing (rows go one by one, once the
    /// walk misses them), and nothing at all there is no other files, but a mount not up (`holds_nothing`).
    pub fn set_folders(&self, folders: Vec<PathBuf>) -> Result<()> {
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let in_use = self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| {
            let mut wanted: Vec<String> = Vec::new();
            for p in &folders {
                let p = p.to_string_lossy().into_owned();
                if !wanted.contains(&p) {
                    wanted.push(p);
                }
            }
            // Spread, as a folder's first rows are its first album: that album gone must not forget a folder, and that album
            // alike at another path must not hand a folder over. The moved mount's case asks no more than half: a mount moved
            // with a few files lost must keep its ids, and two folders alike in more than half of an even sample are one.
            let same_files = |id: i64, at: &str| files_alike(tx, id, at);
            let rekey = |from: i64, to: i64| -> Result<()> {
                for table in FILE_TABLES {
                    // SE2 (Q1): each table's rows written as its owner's.
                    let _owner = cratarr_core::db::owned::acting_for(table);
                    tx.execute(&format!("UPDATE {table} SET folder = ?2 WHERE folder = ?1"), params![from, to])?;
                }
                tx.execute("UPDATE folders SET id = ?2 WHERE id = ?1", params![from, to])?;
                Ok(())
            };
            // Each folder known: its id now (negative: parked), its path, its id for life.
            let known = |tx: &rusqlite::Transaction| -> Result<Vec<(i64, String, Option<i64>)>> {
                let mut st = tx.prepare("SELECT id, path, home FROM folders")?;
                Ok(st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?)
            };
            let now_s = now();
            // The highest id ever given: a new folder's is above it, so no id names two folders over time.
            let given: Option<i64> = tx.query_row("SELECT value FROM meta WHERE key = ?1", [FOLDER_TOP], |r| r.get::<_, String>(0)).optional()?.and_then(|v| v.parse().ok());
            let mut top = known(tx)?.iter().flat_map(|(id, _, home)| [Some(*id), *home]).flatten().chain(given).max().unwrap_or(-1);
            // 1. Every folder in use that is no longer wanted steps aside (parked), its id for life kept.
            let mut lowest = known(tx)?.iter().map(|(id, _, _)| *id).min().unwrap_or(0).min(0);
            let mut stepped: Vec<i64> = Vec::new();
            for (id, path, _) in known(tx)? {
                if id < 0 || wanted.contains(&path) {
                    continue;
                }
                lowest -= 1;
                rekey(id, lowest)?;
                stepped.push(lowest);
            }
            // 2. Each wanted folder not in use takes the rows kept under its path (parked a while, or only just stepped
            //    aside), when its files are still there; else the rows of a folder that stepped aside, or was parked with nothing
            //    left at its path, and whose files are here now (a mount that moved). Either comes back under its own id; anything
            //    else is new, with a new id.
            let mut forget: Vec<i64> = Vec::new();
            for path in &wanted {
                let rows = known(tx)?;
                if rows.iter().any(|(id, p, _)| *id >= 0 && p == path) {
                    continue;
                }
                let own = rows.iter().find(|(id, p, _)| *id < 0 && p == path).map(|(id, _, _)| *id);
                // A parked row with nothing kept under it is an id given ahead (CU17, R3: a library chosen before its folder placed): it
                // is the folder's at its path.
                let empty = |p: i64| -> Result<bool> { Ok(!tx.prepare("SELECT 1 FROM files WHERE folder = ?1 LIMIT 1")?.exists([p])?) };
                let taken = match own {
                    Some(p) if same_files(p, path)? || holds_nothing(path) || empty(p)? => Some(p),
                    Some(p) => {
                        forget.push(p);
                        None
                    }
                    None => None,
                };
                let taken = match taken {
                    Some(p) => Some(p),
                    None => {
                        // A mount is changed first: a start finds its library not there and parks it, and Settings names the new
                        // place after. Where the parked folder still holds its files, what is here is a copy of it, a folder of its own.
                        let left = rows.iter().filter(|(id, q, _)| *id < 0 && !stepped.contains(id) && holds_nothing(q)).map(|(id, _, _)| *id);
                        let mut moved = None;
                        for p in stepped.iter().copied().chain(left) {
                            let unclaimed = rows.iter().any(|(id, q, _)| *id == p && !wanted.contains(q));
                            if unclaimed && same_files(p, path)? {
                                moved = Some(p);
                                break;
                            }
                        }
                        moved
                    }
                };
                // Its own id again where it has one that no folder in use holds (a folder parked before ids for life has
                // none); else a new one.
                let home = taken
                    .and_then(|p| rows.iter().find(|(id, _, _)| *id == p).and_then(|(_, _, home)| *home))
                    .filter(|h| *h >= 0 && !rows.iter().any(|(id, _, _)| id == h));
                let id = home.unwrap_or_else(|| {
                    top += 1;
                    top
                });
                match taken {
                    Some(p) => {
                        rekey(p, id)?;
                        tx.execute("UPDATE folders SET path = ?2, home = ?1 WHERE id = ?1", params![id, path])?;
                        tx.execute("DELETE FROM meta WHERE key = ?1", [format!("parked:{p}")])?;
                        stepped.retain(|s| *s != p);
                        tracing::info!("catalogue: {path} is in use again, with its rows");
                        // Links may have gone stale while it was away: every server lists its tracks again.
                        tx.execute("DELETE FROM meta WHERE key LIKE 'full-folders:%'", [])?;
                    }
                    None => {
                        tx.execute("INSERT INTO folders (id, path, home) VALUES (?1, ?2, ?1)", params![id, path])?;
                    }
                }
            }
            // 3. What stepped aside and was not taken is parked, from now on, and stays so: the mark says since when.
            for (p, path, _) in known(tx)?.into_iter().filter(|(id, _, _)| stepped.contains(id)) {
                tx.execute("INSERT OR IGNORE INTO meta (key, value) VALUES (?1, ?2)", params![format!("parked:{p}"), now_s.to_string()])?;
                tracing::info!("catalogue: {path} is out of use; its rows are kept");
            }
            for p in forget {
                tx.execute(
                    &format!(
                        "UPDATE tracks SET retired_at = ?2, {REMEMBER} WHERE id IN (SELECT track FROM files WHERE folder = ?1 AND track IS NOT NULL)
                         AND NOT EXISTS (SELECT 1 FROM files o WHERE o.track = tracks.id AND o.folder != ?1)"
                    ),
                    params![p, now_s],
                )?;
                for table in FILE_TABLES {
                    // SE2 (Q1): each table's rows written as its owner's.
                    let _owner = cratarr_core::db::owned::acting_for(table);
                    tx.execute(&format!("DELETE FROM {table} WHERE folder = ?1"), [p])?;
                }
                tx.execute("DELETE FROM folders WHERE id = ?1", [p])?;
                tx.execute("DELETE FROM meta WHERE key = ?1", [format!("parked:{p}")])?;
                // Its records follow the tracks it retired.
                super::identify::records_follow_tracks(tx, now_s)?;
                // Its links to the servers' tracks went with it: every server lists all its tracks again on the next pass.
                tx.execute("DELETE FROM meta WHERE key LIKE 'full-folders:%'", [])?;
            }
            tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![FOLDER_TOP, top.to_string()])?;
            let in_use: InUse = known(tx)?.into_iter().filter(|(id, _, _)| *id >= 0).map(|(id, path, _)| (FolderKey::of_row(id), PathBuf::from(path))).collect();
            Ok(in_use)
        })?;
        *self.folders.write().unwrap_or_else(|p| p.into_inner()) = in_use;
        self.poke.notify_one();
        Ok(())
    }

    /// Ask for a pass now.
    /// When the last background pass finished, epoch seconds.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn last_pass(&self) -> Option<i64> {
        self.progress.lock().unwrap_or_else(|p| p.into_inner()).last_pass
    }

    /// Whether a whole background pass has ended since the start: every library's files read once (PL1).
    pub fn passed(&self) -> bool {
        self.passed.load(Ordering::SeqCst)
    }

    /// Tests: a whole pass taken as ended (or not).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn set_passed_for_tests(&self, passed: bool) {
        self.passed.store(passed, Ordering::SeqCst);
    }

    pub fn told(&self) -> u64 {
        self.told.load(Ordering::SeqCst)
    }

    /// What the background pass is doing now, if anything (see `Progress::doing`).
    pub fn doing(&self) -> Option<String> {
        self.progress.lock().unwrap_or_else(|p| p.into_inner()).doing.clone()
    }

    /// How much the passes have done since the server started (`worked`): it moves while a pass does.
    pub fn worked(&self) -> u64 {
        self.worked.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn work(&self, n: u64) {
        self.worked.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn poke(&self) {
        #[cfg(any(test, feature = "test-utils"))]
        self.pokes.fetch_add(1, Ordering::SeqCst);
        self.poke.notify_one();
    }

    fn set_doing(&self, doing: Option<String>) {
        self.work(1);
        self.progress.lock().unwrap_or_else(|p| p.into_inner()).doing = doing;
    }

    /// Walk every folder and record what is new, changed or gone. Returns problems (unreadable folders, and those that read
    /// as empty where they had files). Blocking.
    pub fn walk_all(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for (id, folder) in self.folders().iter() {
            match walk::walk_with_covers(folder) {
                Ok((found, covers, unread)) => {
                    self.work(1);
                    match self.record_walk(id, &found, &unread) {
                        // Held (LS6): nothing of it recorded, its covers neither. A bind mount whose source is not up, an NFS share
                        // gone, reads as an empty folder; so does a library someone really emptied: its files stay listed.
                        Ok(Some(_)) if found.is_empty() => problems.push(format!("{} reads empty: is it mounted? Its files stay listed", folder.display())),
                        Ok(Some(missing)) => problems.push(format!("{}: {missing} files not found at once; nothing was changed", folder.display())),
                        Ok(None) => {
                            if let Err(e) = self.record_covers(id, &covers) {
                                problems.push(format!("{}: {e:#}", folder.display()));
                            }
                        }
                        Err(e) => problems.push(format!("{}: {e:#}", folder.display())),
                    }
                    if !unread.is_empty() {
                        let named: Vec<&str> = unread.iter().take(3).map(|u| if u.is_empty() { "." } else { u.as_str() }).collect();
                        problems.push(format!(
                            "{}: {} places could not be read ({}{}); what lies there is kept as it was",
                            folder.display(),
                            unread.len(),
                            named.join(", "),
                            if unread.len() > 3 { ", ..." } else { "" }
                        ));
                    }
                }
                // Not readable: keep what we knew, say so.
                Err(e) => problems.push(format!("{} cannot be read: {e}", folder.display())),
            }
        }
        problems
    }

    /// A walk's files recorded (new, changed, back, gone), unless the walk's guard holds it (CU17, LS6; R19a): a walk that misses
    /// more than a tenth of the folder's files at once and at least 10 (`cratarr_catalogue::folders::held_back`), of a main library's or own music's
    /// folder, or of any folder at its first walk after a person's Change folder (`GUARD`); and an empty walk of any folder that had
    /// files, as a mount that is down reads as nothing. Held, nothing of it is recorded (no row gone, none new, no link let go) and
    /// `held:<id>` says how many it missed, since its first; a walk that goes through clears both. What it missed, if held. What
    /// Keep and Delete leave behind them (gone and trashed rows) counts for nothing. Blocking.
    pub(crate) fn record_walk(&self, folder: FolderKey, found: &[walk::Found], unread: &[String]) -> Result<Option<u64>> {
        // A folder of no word is guarded: a kind not handed in yet holds rather than loses.
        let guarded = self.kinds.read().unwrap_or_else(|p| p.into_inner()).get(&folder.number()) != Some(&crate::settings::LibraryKind::Incoming);
        // SE1 by type: its transaction a `write_blocking`; what each branch says follows its commit, as before.
        let (held, had, was_held) = self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| cratarr_catalogue::folders::walk_recorded(tx, cratarr_domain::ids::FolderId::from_raw(folder.number()), found, unread, guarded))?;
        match held {
            Some(missing) if !was_held => {
                tracing::warn!("catalogue: folder {}'s walk held: {missing} of its {had} files not found at once; nothing recorded", folder.number())
            }
            None if was_held => tracing::info!("catalogue: folder {}'s walk goes through again: its hold is cleared", folder.number()),
            _ => {}
        }
        Ok(held)
    }

    /// The folder's cover files as the walk found them, written only where they differ from what was kept (a pass that
    /// finds them as they were changes nothing). Blocking.
    fn record_covers(&self, folder: FolderKey, found: &[walk::Found]) -> Result<()> {
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        if let std::ops::ControlFlow::Break(early) = self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| cratarr_catalogue::files::covers_found(tx, cratarr_domain::ids::FolderId::from_raw(folder.number()), found))? {
            return Ok(early);
        }
        Ok(())
    }

    /// Every present file's values of these named tags: (folder, path, name, value). Blocking.
    pub fn tag_values(&self, names: &[&str]) -> Result<Vec<(i64, String, String, String)>> {
        let db = self.reader()?;
        let list = names.iter().map(|n| format!("'{}'", n.replace('\'', ""))).collect::<Vec<_>>().join(", ");
        let mut st = db.prepare(&format!(
            "SELECT t.folder, t.rel, t.name, t.value FROM tags t JOIN files f ON f.folder = t.folder AND f.rel = t.rel WHERE {PRESENT_F} AND t.name IN ({list})"
        ))?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Read the tags of up to `n` files waiting for it, then of those due a better reader's read (T-CRED-26). Returns how many
    /// were handled. Blocking.
    pub fn read_tags_batch(&self, n: usize) -> Result<usize> {
        let todo = self.tags_todo(n)?;
        Ok(self.read_tags(todo)?.0)
    }

    /// Up to `n` files waiting for their tags to be read, then those due a better reader's read. Blocking.
    fn tags_todo(&self, n: usize) -> Result<Vec<(i64, String)>> {
        Ok({
            let db = self.reader()?;
            let mut st = db.prepare(&format!("SELECT folder, rel FROM files WHERE state = ?1 AND {PRESENT} LIMIT ?2"))?;
            let mut todo: Vec<(i64, String)> = st.query_map(params![PENDING, n as i64], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            if todo.len() < n {
                let mut due = db.prepare(&format!(
                    "SELECT d.folder, d.rel FROM tags_due d JOIN files f ON f.folder = d.folder AND f.rel = d.rel WHERE f.state = {READ} AND {PRESENT_F} LIMIT ?1"
                ))?;
                todo.extend(due.query_map([(n - todo.len()) as i64], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?);
            }
            todo
        })
    }

    /// Files Cratarr wrote itself (0.9.7: Renumber, a cover set or uploaded or undone, a tempo; the owner, 2026-10-26),
    /// read again now rather than at the next pass: each one's new size and time noted, its analysis and beats carried
    /// over (their audio is as it was), its tags read; then the library is told to build at once. Files the catalogue
    /// does not know are left to the pass. How many were read. Blocking.
    pub fn reread(&self, paths: &[PathBuf]) -> Result<usize> {
        let folders = self.folders();
        let mut todo = Vec::new();
        for path in paths {
            let Some((folder, rel)) = folders.iter().find_map(|(id, root)| {
                let rel = path.strip_prefix(root).ok()?;
                let rel: Vec<&str> = rel.components().filter_map(|c| c.as_os_str().to_str()).collect();
                (!rel.is_empty()).then(|| (id, rel.join("/")))
            }) else {
                continue;
            };
            let Ok(meta) = std::fs::metadata(path) else { continue };
            let after = (meta.len(), meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64));
            let before: Option<(i64, i64)> = self.store.read_blocking("reread", |c| Ok(c
                .query_row("SELECT size, mtime FROM files WHERE folder = ?1 AND rel = ?2", params![folder.number(), rel], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?))?;
            let Some(before) = before else { continue };
            if (before.0 as u64, before.1) != after {
                self.carry_over(folder, &rel, (before.0 as u64, before.1), after)?;
                // COU.3 (c) (T-COU-17): Cratarr's own write (a Health repair) never ends a placed file's silence: as placed it was,
                // as placed it stays, its new size and time noted; its tags as first read still decide (a changed tag speaks).
                self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| cratarr_catalogue::placements::rewritten(tx, cratarr_domain::ids::FolderId::from_raw(folder.number()), &rel, before, after))?;
            }
            todo.push((folder.number(), rel));
        }
        let (read, _) = self.read_tags(todo)?;
        if read > 0 {
            self.changed_outside_pass();
        }
        Ok(read)
    }

    /// Rows Cratarr changed itself, outside a pass (files read again, a record's files moved, other track ids given):
    /// the library is told to build at once, not at its next check (a record moved and moved back by Undo was listed
    /// where it no longer was for up to a minute, 2026-11-01). Told once a whole change is done (a record's files moved
    /// one by one: after the last), so the library never shows half of one.
    pub fn changed_outside_pass(&self) {
        self.progress.lock().unwrap_or_else(|p| p.into_inner()).last_pass = Some(now());
        self.told.fetch_add(1, Ordering::SeqCst);
        self.reread.notify_one();
    }

    /// The catalogue's rows changed: outside a pass (`changed_outside_pass`), or by a pass that ended.
    pub async fn reread_done(&self) {
        self.reread.notified().await;
    }

    /// The tags of these files read, and kept: how many were handled, and of them how many read otherwise than kept. A file whose
    /// named tags read as they are kept keeps its rows (T-CRED-26: it owes no change-log row), and is due no re-read now. Blocking.
    pub(crate) fn read_tags(&self, todo: Vec<(i64, String)>) -> Result<(usize, usize)> {
        let folders = self.folders();
        // Read outside the lock: this is the slow part.
        let results: Vec<(i64, String, Result<(tags::FileTags, Option<(tags::Issue, String)>)>)> = todo
            .into_iter()
            .map(|(folder, rel)| {
                let r = match folders.get(FolderKey::of_row(folder)) {
                    Some(root) => tags::read(&root.join(&rel)),
                    None => Err(anyhow::anyhow!("unknown folder")),
                };
                (folder, rel, r)
            })
            .collect();
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let changed = self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| cratarr_catalogue::files::tags_read(tx, &results))?;
        self.work(results.len() as u64);
        Ok((results.len(), changed))
    }

    /// Link a server's tracks to files. `stamp` marks them as seen in this pass. Blocking.
    pub fn record_links(&self, source: &str, library: &str, links: &[(String, i64, String)], stamp: i64) -> Result<()> {
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| cratarr_catalogue::files::links_seen(tx, source, library, links, stamp))?;
        self.work(links.len() as u64);
        Ok(())
    }

    /// After a full listing: forget this library's links not seen in it. Blocking.
    pub fn forget_unseen(&self, source: &str, library: &str, stamp: i64) -> Result<usize> {
        self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| cratarr_catalogue::files::links_unseen(tx, source, library, stamp))
    }

    /// A present file's size and mtime (what an analysis is checked against). Blocking.
    pub fn file_stamp(&self, folder: FolderKey, rel: &str) -> Option<(u64, i64)> {
        self.store.read_or_default("file_stamp", |db| db
            .prepare_cached(&format!("SELECT size, mtime FROM files WHERE folder = ?1 AND rel = ?2 AND {PRESENT}"))
            .ok()?
            .query_row(params![folder.number(), rel], |r| Ok((r.get::<_, i64>(0)?.max(0) as u64, r.get::<_, i64>(1)?)))
            .optional()
            .ok()
            .flatten())
    }

    /// Whether a file is in the catalogue (used to find where a server's paths lie). Blocking.
    pub fn has_file(&self, folder: FolderKey, rel: &str) -> bool {
        self.store.read_or_default("has_file", |db| db
            .query_row(&format!("SELECT 1 FROM files WHERE folder = ?1 AND rel = ?2 AND {PRESENT}"), params![folder.number(), rel], |_| Ok(()))
            .optional()
            .ok()
            .flatten()
            .is_some())
    }

    /// Files with a problem, worst first ("broken", then damaged tags, …), at most `each` of every kind: a kind past
    /// the others' files still has its own (2026-11-02: one cap over all kinds left the last kind on Home with none,
    /// and its Health panel said it was no longer a problem). Blocking.
    /// The files with one kind of problem, by folder and line. Blocking.
    pub fn with_issue(&self, kind: &str) -> Result<Vec<(i64, String)>> {
        let db = self.reader()?;
        let mut st = db.prepare(&format!("SELECT folder, rel FROM files WHERE issue = ?1 AND {PRESENT} ORDER BY rel"))?;
        let rows = st.query_map([kind], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn problems(&self, each: usize) -> Result<Vec<Problem>> {
        let folders = self.folders();
        let db = self.reader()?;
        let mut st = db.prepare(&format!(
            "SELECT folder, rel, issue, issue_detail FROM (
                 SELECT folder, rel, issue, issue_detail, ROW_NUMBER() OVER (PARTITION BY issue ORDER BY rel) AS n
                 FROM files WHERE issue IS NOT NULL AND {PRESENT})
             WHERE n <= ?1
             ORDER BY CASE issue WHEN 'broken' THEN 0 WHEN 'damaged_tag' THEN 1 WHEN 'no_length' THEN 2 ELSE 3 END, rel"
        ))?;
        let rows = st.query_map([each as i64], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?))
        })?;
        let mut out = Vec::new();
        for r in rows {
            let (folder, rel, kind, detail) = r?;
            out.extend(problem(folders.get(FolderKey::of_row(folder)).map(|p| p.display().to_string()).unwrap_or_default(), rel, &kind, detail));
        }
        Ok(out)
    }

    /// The problems of these files of a folder (0.14, a record's own Health): those that have one, in their order.
    pub fn problems_in(&self, folder: FolderKey, rels: &[String]) -> Result<Vec<Problem>> {
        let path = self.folders().get(folder).map(|p| p.display().to_string()).unwrap_or_default();
        let db = self.reader()?;
        let mut st = db.prepare_cached(&format!("SELECT issue, issue_detail FROM files WHERE folder = ?1 AND rel = ?2 AND issue IS NOT NULL AND {PRESENT}"))?;
        let mut out = Vec::new();
        for rel in rels {
            if let Some((kind, detail)) = st.query_row(params![folder.number(), rel], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))).optional()? {
                out.extend(problem(path.clone(), rel.clone(), &kind, detail));
            }
        }
        Ok(out)
    }

    /// Tests elsewhere: treat every file waiting for its tags as read (test files are not audio).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn pretend_read_for_tests(&self) {
        self.db().execute("UPDATE files SET state = 1, duration_ms = 200000 WHERE state = 0", []).unwrap();
    }

    /// Tests elsewhere: a file rewritten in place, as a tag write's row update leaves it (`carry_over`, C39): its new size and time,
    /// and a copy that shared its original's blocks shares them no more.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn rewrite_for_tests(&self, folder: FolderKey, rel: &str, size: u64, mtime: i64) {
        let (was, at): (i64, i64) = self.db().query_row("SELECT size, mtime FROM files WHERE folder = ?1 AND rel = ?2", params![folder.number(), rel], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        self.carry_over(folder, rel, (was as u64, at), (size, mtime)).unwrap();
    }

    /// Tests elsewhere: a file found wrong, as a read would leave it.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn issue_for_tests(&self, folder: FolderKey, rel: &str, issue: &str, detail: &str) {
        self.db().execute("UPDATE files SET issue = ?3, issue_detail = ?4 WHERE folder = ?1 AND rel = ?2", params![folder.number(), rel, issue, detail]).unwrap();
    }

    /// Tests elsewhere: a file's tags as a read would leave them.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn tag_for_tests(&self, folder: FolderKey, rel: &str, tags: &[(&str, &str)]) {
        let db = self.db();
        db.execute("DELETE FROM tags WHERE folder = ?1 AND rel = ?2", params![folder.number(), rel]).unwrap();
        for (n, (name, value)) in tags.iter().enumerate() {
            db.execute("INSERT INTO tags (folder, rel, n, raw, name, value) VALUES (?1, ?2, ?3, ?4, ?4, ?5)", params![folder.number(), rel, n as i64, name, value]).unwrap();
        }
    }

    /// An album action is moving a copy's files, until this goes. Passes do not stop for one, and `identify` pairs what has
    /// arrived with its gone row, so a pass sees a copy half way with nothing saying it lacks anything for now: no copy leaves
    /// its record meanwhile. What really differs goes at the first build after.
    pub fn copies_moving(&self) -> CopiesMoving {
        self.moving.fetch_add(1, Ordering::SeqCst);
        CopiesMoving(self.moving.clone())
    }

    /// Whether an album action is moving a copy's files now.
    pub fn copies_are_moving(&self) -> bool {
        self.moving.load(Ordering::SeqCst) > 0
    }

    /// An album folder (or file) Cratarr moved into the trash of its folder: its rows follow it there, keep their
    /// track ids, and are marked trashed with the trash token. Their server links go. Blocking.
    pub fn mark_trashed(&self, folder: FolderKey, rel: &str, token: &str) -> Result<usize> {
        self.rekey(folder.number(), rel, folder.number(), &format!("{}/{token}", TRASH_DIR), Some(token))
    }

    /// Undo `mark_trashed`: the rows go back to where the files are again. Blocking.
    pub fn unmark_trashed(&self, folder: FolderKey, rel: &str, token: &str) -> Result<usize> {
        self.rekey(folder.number(), &format!("{}/{token}", TRASH_DIR), folder.number(), rel, None)
    }

    /// Files Cratarr moved itself (adopting an album, say): their rows follow, track ids and tags kept, so nothing is
    /// read again and no playlist entry is lost. The caller tells the library once all of a record's moved
    /// (`changed_outside_pass`). Blocking.
    #[allow(dead_code)] // used by Keep (adopt) in Incoming, decision 0011
    pub fn move_files(&self, from_folder: i64, from: &str, to_folder: i64, to: &str) -> Result<usize> {
        self.rekey(from_folder, from, to_folder, to, None)
    }

    /// The catalogue's copy of files Cratarr copied (C39, Copy to): each copy's rows made from its original's (`files`, `tags`,
    /// `analysis`, `analysis_shape`, `analysis_band_wave`, `beat_this`; no `source_ids`, which name the original's place at another server), so the walk
    /// finds it known, read and analysed, on the same tracks: one album, two copies. A copy shares its original's blocks
    /// (`files.shared`) as `moves::copy` said; it came now. Rows a walk made there first give way, as `rekey`'s do. Each copy as
    /// (its original, the copy, shared); all in one transaction. How many were copied. Blocking.
    pub fn copy_rows(&self, copies: &[((i64, String), (i64, String), bool)]) -> Result<usize> {
        use rusqlite::types::Value;
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let done = self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| {
            let now = now();
            let mut done = 0;
            for ((from_folder, from), (to_folder, to), shared) in copies {
                if (from_folder, from) == (to_folder, to) {
                    continue;
                }
                for table in FILE_TABLES {
                    // SE2 (Q1): each table's rows written as its owner's.
                    let _owner = cratarr_core::db::owned::acting_for(table);
                    tx.execute(&format!("DELETE FROM {table} WHERE folder = ?1 AND rel = ?2"), params![to_folder, to])?;
                }
                let set = [("trashed", Value::Null), ("gone_at", Value::Null), ("shared", Value::Integer(i64::from(*shared))), ("came", Value::Integer(now))];
                if copy_row(tx, "files", (*from_folder, from), (*to_folder, to), &set)? == 0 {
                    continue;
                }
                for table in ["tags", "analysis", "analysis_shape", "analysis_band_wave", "beat_this"] {
                    copy_row(tx, table, (*from_folder, from), (*to_folder, to), &[])?;
                }
                done += 1;
            }
            Ok(done)
        })?;
        let pairs: Vec<((i64, String), (i64, String))> = copies.iter().map(|(f, t, _)| (f.clone(), t.clone())).collect();
        self.signals.copy(&pairs);
        if done > 0 {
            self.changed_outside_pass();
        }
        Ok(done)
    }

    /// The copies outside catalogue folder `main` sharing their blocks with an original kept in one of the folders `kept` (C41,
    /// the backup's list; T2b): present, and `SHARED_WITH` it. A copy whose original left, or was replaced or rewritten since
    /// (T2), is its own, and is not listed. `main` none of the folders (-1): every copy the backup's rule covers, Music's too. In
    /// folder and path order. Blocking.
    pub fn shared_copies(&self, main: i64, kept: &[i64]) -> Result<Vec<(i64, String)>> {
        let kept = serde_json::to_string(kept)?;
        let db = self.reader()?;
        let mut st = db.prepare_cached(&format!("SELECT f.folder, f.rel FROM files f WHERE {PRESENT_F} AND f.folder <> :main AND {SHARED_WITH} ORDER BY f.folder, f.rel"))?;
        let rows = st.query_map(rusqlite::named_params! { ":main": main, ":kept": kept }, |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Of the files `rels` in catalogue folder `folder` (copies), those that are their album's only copy of their bytes (RF5): a
    /// track's file whose bytes no original in one of the folders `kept` holds any more (`HELD_BY_ORIGINAL`: deleted, emptied from
    /// its trash, rewritten, replaced, moved out of the kept libraries, or its library out of use). A file with no row or no track
    /// (a cover) is none. In `rels`' order. Blocking.
    pub fn only_copies(&self, folder: FolderKey, rels: &[String], kept: &[i64]) -> Result<Vec<String>> {
        let kept = serde_json::to_string(kept)?;
        let db = self.reader()?;
        let mut st = db.prepare_cached(&format!("SELECT 1 FROM files f WHERE f.folder = :folder AND f.rel = :rel AND f.track IS NOT NULL AND NOT {HELD_BY_ORIGINAL}"))?;
        let mut only = Vec::new();
        for rel in rels {
            if st.exists(rusqlite::named_params! { ":folder": folder.number(), ":rel": rel, ":kept": kept })? {
                only.push(rel.clone());
            }
        }
        Ok(only)
    }

    /// Room's rows (AL01, R.0), every account's at once (AL01.11): one statement, on a reader of its own where there is one (never
    /// the writer's lock), naming no `analysis_shape`. The bytes of the present files in each own-music folder of `own` that are
    /// not free of room (`FREE_OF_ROOM`, with the main libraries `main`), by folder; and each copy of the records `asked` in the
    /// Incoming folders `incoming` (a record's present files in one folder of one library), with when its first file came and its
    /// bytes. Blocking.
    pub fn room_rows(&self, own: &[i64], main: &[i64], incoming: &[i64], asked: &[i64]) -> Result<RoomRows> {
        let sql = format!(
            "SELECT f.folder, NULL, NULL, sum(f.size) FROM files f
               WHERE f.folder IN (SELECT value FROM json_each(:own)) AND {PRESENT_F} AND NOT ({FREE_OF_ROOM}) GROUP BY f.folder
             UNION ALL
             SELECT f.folder, t.record, min(f.came), sum(f.size) FROM files f JOIN tracks t ON t.id = f.track
               WHERE f.folder IN (SELECT value FROM json_each(:incoming)) AND {PRESENT_F} AND t.record IN (SELECT value FROM json_each(:asked))
               GROUP BY f.folder, t.record, rtrim(f.rel, replace(f.rel, '/', ''))"
        );
        let json = |ids: &[i64]| serde_json::to_string(ids);
        let (own, main, incoming, asked) = (json(own)?, json(main)?, json(incoming)?, json(asked)?);
        let read = |db: &Connection| -> Result<RoomRows> {
            let mut st = db.prepare(&sql)?;
            let params = rusqlite::named_params! { ":own": own, ":main": main, ":incoming": incoming, ":asked": asked };
            let rows = st.query_map(params, |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, Option<i64>>(2)?, r.get::<_, i64>(3)?)))?;
            let mut out = RoomRows::default();
            for row in rows {
                let (folder, record, came, bytes) = row?;
                let bytes = bytes.max(0) as u64;
                match record {
                    None => out.own.push((folder, bytes)),
                    Some(record) => out.copies.push(RoomCopy { record, came, bytes }),
                }
            }
            Ok(out)
        };
        read(&*self.reader()?)
    }

    /// The bytes in the trashes of these catalogue folders (AL03.3): every file Cratarr moved into one, not emptied yet. One statement,
    /// on a reader where there is one. Blocking.
    pub fn trash_bytes(&self, folders: &[FolderKey]) -> Result<u64> {
        let ids = serde_json::to_string(folders)?;
        let read = |db: &Connection| -> Result<u64> {
            let sql = "SELECT ifnull(sum(size), 0) FROM files WHERE trashed IS NOT NULL AND folder IN (SELECT value FROM json_each(?1))";
            let bytes: i64 = db.query_row(sql, [&ids], |r| r.get(0))?;
            Ok(bytes.max(0) as u64)
        };
        read(&*self.reader()?)
    }

    /// Rows Cratarr moved into a trash (Replace: the old files into Music's trash; before 2026-10-16, Incoming's):
    /// they follow, marked trashed with the trash token, so they retire when the trash is emptied. Blocking.
    pub fn move_into_trash(&self, from: (i64, &str), to: (i64, &str), token: &str) -> Result<usize> {
        self.rekey(from.0, from.1, to.0, to.1, Some(token))
    }

    /// What the catalogue knows of and has no file for: libraries out of use, tracks with nothing but files gone a while, and
    /// tracks retired that nothing took. Blocking.
    pub fn missing(&self) -> Result<Missing> {
        // SE2: the catalogue's folders and meta here, made as the catalogue.
        let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
        let db = self.reader()?;
        let mut st = db.prepare("SELECT id, path, (SELECT count(*) FROM files f WHERE f.folder = folders.id) FROM folders WHERE id < 0 ORDER BY path")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut since = db.prepare_cached("SELECT value FROM meta WHERE key = ?1")?;
        let mut parked = Vec::with_capacity(rows.len());
        for (id, path, files) in rows {
            let at: Option<String> = since.query_row([format!("parked:{id}")], |r| r.get(0)).optional()?;
            parked.push(ParkedLibrary { path, since: at.and_then(|v| v.parse().ok()), files: files as u64 });
        }
        let tag = |name: &str| format!("(SELECT value FROM tags t WHERE t.folder = f.folder AND t.rel = f.rel AND t.name = '{name}' ORDER BY t.n LIMIT 1)");
        let mut st = db.prepare(&format!(
            "SELECT f.track, {}, {}, {}, f.rel, max(f.gone_at) FROM files f WHERE f.gone_at IS NOT NULL AND f.track IS NOT NULL AND f.folder >= 0
               AND NOT EXISTS (SELECT 1 FROM files o WHERE o.track = f.track AND o.gone_at IS NULL)
             GROUP BY f.track ORDER BY max(f.gone_at) DESC, f.track",
            tag("title"),
            tag("artist"),
            tag("album")
        ))?;
        let row = |r: &rusqlite::Row| -> rusqlite::Result<MissingTrack> { Ok(MissingTrack { track: r.get(0)?, title: r.get(1)?, artist: r.get(2)?, album: r.get(3)?, rel: r.get(4)?, since: r.get(5)? }) };
        let gone = st.query_map([], row)?.collect::<rusqlite::Result<_>>()?;
        let mut st = db.prepare("SELECT id, was_title, was_artist, was_album, was_rel, retired_at FROM tracks WHERE retired_at IS NOT NULL AND id NOT IN (SELECT old FROM track_moved) ORDER BY retired_at DESC, id")?;
        let retired = st.query_map([], row)?.collect::<rusqlite::Result<_>>()?;
        Ok(Missing { parked, gone, retired })
    }

    /// A person says a track on Health's Missing list is `stays` (A5): what no rule could pair, a retag and a rename at once, say. It
    /// goes as a take goes, for good, so what names it follows it at the next check. Refused for what still has a file to play, what
    /// went already, and a track that is itself missing: a person's word is for the track in front of them. Blocking.
    pub fn reconnect(&self, goes: i64, stays: i64) -> Result<()> {
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| {
            anyhow::ensure!(goes != stays, "A track can't be itself");
            let (retired, record): (bool, Option<i64>) = tx.query_row("SELECT retired_at IS NOT NULL, record FROM tracks WHERE id = ?1", [goes], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.context("That track is not known")?;
            anyhow::ensure!(taken_by(tx, goes)? == goes, "That track was taken already");
            let here = |track: i64| -> Result<bool> { Ok(tx.prepare_cached(&format!("SELECT 1 FROM files WHERE track = ?1 AND {PRESENT}"))?.exists([track])?) };
            anyhow::ensure!(!here(goes)?, "That track has a file");
            anyhow::ensure!(here(stays)?, "That track has no file to take it");
            // What it was stays as it retired: its files went then, and it would be read from nothing.
            if retired {
                tx.execute("UPDATE tracks SET record = NULL, back = NULL WHERE id = ?1", [goes])?;
            } else {
                tx.execute(&format!("UPDATE tracks SET retired_at = ?2, record = NULL, back = NULL, {REMEMBER} WHERE id = ?1"), params![goes, now()])?;
            }
            taken_for_good(tx, goes, stays)?;
            {
                // SE2: the records' table written here, made as the records.
                let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
                tx.execute("UPDATE records SET retired_at = ?2 WHERE id = ?1 AND retired_at IS NULL AND NOT EXISTS (SELECT 1 FROM tracks t WHERE t.record = records.id)", params![record, now()])?;
            }
            // A record whose other tracks are retired rows follows them too (the zero-track line above is for none at all).
            super::identify::records_follow_tracks(tx, now())?;
            Ok(())
        })?;
        self.changed_outside_pass();
        Ok(())
    }

    /// Gone, or All gone, on Health's Missing music (SCENARIOS-LS LS02; the owner: retire now): each of `tracks` whose files are
    /// all gone retires at once, as its day passing would retire it, what it was kept and its gone rows let go; its plays, hearts
    /// and ratings stay on its id, and a file of it found again takes the id back (0101). Skipped: one with a file, one retired or
    /// taken already, one with a row in a parked library. Answers how many retired. Blocking.
    pub fn retire_gone(&self, tracks: &[i64]) -> Result<usize> {
        if tracks.is_empty() {
            return Ok(0);
        }
        let now = now();
        // SE1 by type: one `write_blocking`, as identify's retire step, which this does now for a person rather than a day.
        let retired = self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| {
            let mut retired = 0;
            for &track in tracks {
                let live: bool = tx.query_row("SELECT retired_at IS NULL FROM tracks WHERE id = ?1", [track], |r| r.get(0)).optional()?.unwrap_or(false);
                let rows: Vec<(i64, String, bool)> = {
                    let mut st = tx.prepare_cached("SELECT folder, rel, gone_at IS NOT NULL FROM files WHERE track = ?1")?;
                    st.query_map([track], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?
                };
                // Only what the gone list holds: every row gone, none parked, not taken by another.
                let gone_here = !rows.is_empty() && rows.iter().all(|(folder, _, gone)| *gone && *folder >= 0);
                if !live || !gone_here || taken_by(tx, track)? != track {
                    continue;
                }
                // What it was, read while its rows are there (`REMEMBER`), then its rows let go: identify's retire step.
                tx.execute(&format!("UPDATE tracks SET retired_at = ?2, {REMEMBER} WHERE id = ?1"), params![track, now])?;
                for (folder, rel, _) in &rows {
                    for table in FILE_TABLES {
                        // SE2 (Q1): each table's rows written as its owner's.
                        let _owner = cratarr_core::db::owned::acting_for(table);
                        tx.execute(&format!("DELETE FROM {table} WHERE folder = ?1 AND rel = ?2"), params![folder, rel])?;
                    }
                }
                retired += 1;
            }
            super::identify::records_follow_tracks(tx, now)?;
            Ok(retired)
        })?;
        if retired > 0 {
            self.changed_outside_pass();
        }
        Ok(retired)
    }

    /// They are gone, on a held library (SCENARIOS-LS LS03; the owner: the next scan goes through once): `folder`'s next walk is
    /// recorded whatever it misses, once. False for a folder the guard doesn't hold. Blocking.
    pub fn let_walk_through(&self, folder: FolderKey) -> Result<bool> {
        // SE2: the catalogue's folders and meta here, made as the catalogue.
        let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
        self.store.write_blocking(|tx| {
            if !tx.prepare_cached("SELECT 1 FROM meta WHERE key = ?1")?.exists([format!("{HELD}{}", folder.number())])? {
                return Ok(false);
            }
            tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, '1')", [format!("{THROUGH}{}", folder.number())])?;
            Ok(true)
        })
    }

    pub fn status(&self) -> Result<Status> {
        let db = self.reader()?;
        let count = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> Result<u64> { Ok(db.query_row(sql, p, |r| r.get::<_, i64>(0))? as u64) };
        let folders = self
            .folders()
            .iter()
            .map(|(i, p)| {
                Ok(FolderStatus {
                    path: p.display().to_string(),
                    files: count(&format!("SELECT COUNT(*) FROM files WHERE folder = ?1 AND {PRESENT}"), &[&i.number()])?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let mut linked = BTreeMap::new();
        {
            let mut st = db.prepare("SELECT source, COUNT(*) FROM source_ids GROUP BY source")?;
            for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
                let (s, n) = row?;
                linked.insert(s, n as u64);
            }
        }
        let mut issues = BTreeMap::new();
        {
            let mut st = db.prepare(&format!("SELECT issue, COUNT(*) FROM files WHERE issue IS NOT NULL AND {PRESENT} GROUP BY issue"))?;
            for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
                let (k, n) = row?;
                issues.insert(k, n as u64);
            }
        }
        Ok(Status {
            issues,
            folders,
            files: count(&format!("SELECT COUNT(*) FROM files WHERE {PRESENT}"), &[])?,
            // The files waiting and those due a better reader's read (T-CRED-26): "Reading tags: n of N".
            tags_pending: count(&format!("SELECT COUNT(*) FROM files WHERE state = ?1 AND {PRESENT}"), &[&PENDING])?
                + count(&format!("SELECT COUNT(*) FROM tags_due d JOIN files f ON f.folder = d.folder AND f.rel = d.rel WHERE {PRESENT_F}"), &[])?,
            tags_failed: count(&format!("SELECT COUNT(*) FROM files WHERE state = ?1 AND {PRESENT}"), &[&FAILED])?,
            linked,
            progress: self.progress.lock().unwrap_or_else(|p| p.into_inner()).clone(),
        })
    }
}

#[cfg(test)]
mod problem_kind_tests {
    use super::ProblemKind;
    use cratarr_catalogue::tags::Issue;

    /// A file's problem is one set, worst first, named as the page names it; every issue a read writes is one of them, a
    /// file that could not be read too, and a stored name no kind has is none.
    #[test]
    fn a_files_problem_is_one_set_and_every_issue_a_read_writes_is_in_it() {
        assert_eq!(
            serde_json::to_value(ProblemKind::ALL).unwrap(),
            serde_json::json!(["broken", "damaged_tag", "no_tags", "no_length", "bad_seektable"])
        );
        for issue in Issue::ALL {
            assert!(ProblemKind::of(issue.code()).is_some(), "{issue:?} is a kind");
        }
        assert_eq!(ProblemKind::of("broken"), Some(ProblemKind::Broken));
        assert_eq!(ProblemKind::of("scratched"), None);
    }
}

#[cfg(test)]
mod pass_every_tests {
    /// Test speed (the owner's, decided): under test a change made by hand is read within seconds, as soulseek's `PACE` and
    /// `FOLLOW_EVERY` are short there; a release passes every five minutes, as before.
    #[test]
    fn a_test_build_passes_within_seconds_and_a_release_every_five_minutes() {
        assert!(super::PASS_EVERY <= std::time::Duration::from_secs(10), "under test: {:?}", super::PASS_EVERY);
        assert_eq!(super::RELEASE_PASS_SECS, 300, "a release's pass: five minutes");
    }
}

#[cfg(test)]
mod pass_end_tests {
    use std::sync::Arc;
    use std::time::Duration;

    /// A pass's end tells the library at once (the owner, 2026-12-08: in a release too), as a change outside a pass does: what the
    /// pass read is in the list now, not at the build's next check a minute on. Each told once; a build that built nothing wakes
    /// no pass (`a_build_that_built_no_folder_wakes_no_pass`), so no chain.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pass_that_ends_tells_the_library_at_once() {
        let cat = Arc::new(crate::catalogue::Catalogue::open(None, Vec::new()).unwrap());
        while tokio::time::timeout(Duration::from_millis(20), cat.reread_done()).await.is_ok() {}
        let pass = tokio::spawn(super::run(cat.clone(), Vec::new));
        let told = tokio::time::timeout(Duration::from_secs(10), cat.reread_done()).await.is_ok();
        pass.abort();
        assert!(told, "the first pass ended and told no one");
    }
}
