//! Artists' descriptions and photos (the owner, 2026-10-23: Home's Artists to explore, and "slowly build our database
//! with this data"): from TheAudioDB with its public key, as Jellyfin reads it with its own. A builder works through the
//! library's artists at ten a minute while nobody asks for one; one asked for (Home's open artist, not read yet) is read
//! at once. Kept in `artist-info.sqlite`, the photos on disk beside it; read again after a few months, one not found
//! sooner. Personal use: the server reads it for its own listeners and publishes nothing.
//!
//! Where TheAudioDB has no photo, Wikimedia Commons' (0.9.3; the owner, 2026-10-25: "a secondary artist photo source
//! without license hassle"): the artist's Wikidata item as MusicBrainz links it, its image (P18), a 600 px copy of it;
//! freely licensed, so shown with its author and licence (`Credit`). And Discogs' (0.9.5).
//!
//! **On the artist's id (SCENARIOS-DC3 PIC):** an artist here is kept by its id for life (`ar-<n>`), a Listed one (Discover's new
//! artists, no artist here) by its name (`name:<name in lower case>`). Each source's picture is a candidate, kept as it answered
//! (`artist_photos`), and the one picture shown is `cratarr_domain::artist::picture_of`'s: the first to answer that still answers,
//! never replaced by a re-read (`landed`, PIC.4); a source is asked by what the artist holds, never by a name another artist here
//! holds (`photo_asks`, X8, PIC.3); a picture's file is named by its bytes, so another picture is another file and no file a
//! candidate names is ever written over or deleted. 0.17's store, keyed `mbid:` or `name:` by two builders, is moved once by 0.18's
//! step (`step_018`, UPG.9).

use cratarr_domain::ids::ArtistId;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use cratarr_domain::artist::{By, Candidate, Credit, Picture, PhotoAsks, PhotoOf, landed_from, photo_asks_all, picture_of};
use cratarr_domain::upgrade::Place;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value as Json, json};

use cratarr_base::app::library::epoch_now;
use cratarr_outside::app::outside::{Source, ask};

/// TheAudioDB's public key (its documented free one; Jellyfin's plugin carries a key of its own).
const KEY: &str = "123";
const BASE: &str = "https://www.theaudiodb.com/api/v1/json";
/// The most of an artist's photo read (O1).
const PHOTO_MOST: usize = 5 << 20;
/// The builder's pace while nobody asks: ten a minute (the owner, 2026-10-23); TheAudioDB allows thirty.
pub const EVERY: Duration = Duration::from_secs(6);
/// The builder's schedule on the runner (SCENARIOS-RN2 RN2.1; LK.S1: one job per artist it reads).
pub const KIND: &str = "artists";
/// Read again after this long; one nothing was found of sooner.
pub const FOUND_KEEP: i64 = 90 * 86_400;
pub const MISSING_KEEP: i64 = 30 * 86_400;

/// The store (PIC): each artist's facts by its key, each source's picture of it as a candidate, and 0.18's step's mark. 0.17's
/// `artist_info` (keyed `mbid:`/`name:`) is left as it was, read once by the step.
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS artist_facts (
  key TEXT PRIMARY KEY, name TEXT NOT NULL, mbid TEXT, adb TEXT, bio TEXT, read_at INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS artist_photos (
  key TEXT NOT NULL, source TEXT NOT NULL, file TEXT NOT NULL, at INTEGER NOT NULL, answering INTEGER NOT NULL,
  unshown INTEGER NOT NULL DEFAULT 0, credit TEXT,
  PRIMARY KEY (key, source, file)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS artist_marks (part TEXT PRIMARY KEY, report TEXT NOT NULL) WITHOUT ROWID;";
/// Wikimedia Commons' photo, a 600 px copy (MusicBrainz, asked on the way, keeps its own turn: `musicbrainz::get`).
const COMMONS_WIDTH: u32 = 600;

/// 0.18's step's part over this store (UPG.9): its mark.
pub const PHOTOS: &str = "018:photos";

/// What is known of an artist: its description, and its one picture (PIC.1).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Info {
    pub bio: Option<String>,
    pub picture: Picture,
}

pub struct ArtistInfo {
    /// Its writer and its one kept WAL reader (SE0, SCENARIOS-S3: every store a `db::Store`).
    db: cratarr_core::db::Store,
    photos: PathBuf,
    /// The reads in flight, by artist (the owner 2026-12-01, H5: "per artist, joined"): one read of an artist at a time, a second
    /// ask of it joining the one in flight and answered what it answers; different artists read side by side, each source paced by
    /// its own turn (clients::turn). (Before: one turn for every artist, the builder's and an asked one's alike.)
    reading: cratarr_core::run::join::Joining<bool, anyhow::Error>,
    /// Discogs as Cratarr's own server asks it (its photos), handed when opened (G2.3).
    discogs: super::discogs::Discogs,
}

/// A Listed artist's key (Discover's new artists, no artist here): its name, in lower case.
pub fn listed_key(name: &str) -> String {
    format!("name:{}", name.trim().to_lowercase())
}

/// A photo's file: `stem` and its bytes' FNV-1a, so another picture is another file and the same picture the same one.
fn file_of(stem: &str, bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let stem: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    format!("{stem}-{h:016x}.jpg")
}

/// A source's answer as a read has it: the picture's bytes, its file's stem and its credit; none: asked, none.
type Answer = Option<(Vec<u8>, String, Option<Credit>)>;

impl ArtistInfo {
    /// Opens (or makes) the store in `data_dir`; none without a data folder.
    pub fn open(data_dir: Option<&str>, discogs: super::discogs::Discogs) -> Option<Arc<Self>> {
        let dir = PathBuf::from(data_dir?);
        let open = || -> Result<Self> {
            // SE0: opened as every store is (`db::open`); M1: in WAL, so its reader reads beside the writer.
            let file = dir.join("artist-info.sqlite");
            let db = cratarr_core::db::open(Some(&file))?;
            db.execute_batch("PRAGMA journal_mode = WAL;")?;
            db.execute_batch(SCHEMA)?;
            let db = cratarr_core::db::Store::new(cratarr_domain::store::StoreName::ArtistInfo, Some(&file), db)?;
            // SE0: its reader opened with it, as its one connection was before.
            db.open_readers_now()?;
            let photos = dir.join("artist-photos");
            std::fs::create_dir_all(&photos)?;
            Ok(Self { db, photos, reading: Default::default(), discogs: discogs.clone() })
        };
        match open() {
            Ok(s) => Some(Arc::new(s)),
            Err(e) => {
                tracing::warn!(target: "artists", reason = %e, "the artist store could not be opened");
                None
            }
        }
    }

    /// Its writer held bare: the tests' (SE0's job holding it, `exec_for_tests`). Every write goes through `write_blocking`
    /// (SE1: by type).
    #[cfg(test)]
    #[track_caller]
    fn db(&self) -> cratarr_core::db::Writing<'_> {
        self.db.writer_for_tests()
    }

    /// Its kept reader (SE0): a read beside the writer, never waiting on a write.
    #[track_caller]
    fn reader(&self) -> Result<cratarr_core::db::Reading<'_>> {
        self.db.reader_blocking("artist-info")
    }

    /// What is known of `key`, if it was read: its description and its picture.
    pub fn info(&self, key: &str) -> Option<Info> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        // SE0: on its reader; a reader it can't have reads as today's failed read did (none).
        let bio: Option<String> = self.reader().ok()?.query_row("SELECT bio FROM artist_facts WHERE key = ?1", [key], |r| r.get(0)).optional().ok().flatten()?;
        Some(Info { bio, picture: self.picture(key) })
    }

    /// The picture candidates kept for `key`, in the order they first answered.
    pub fn candidates(&self, key: &str) -> Vec<Candidate> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let read = || -> Result<Vec<Candidate>> {
            // SE0: on its reader; a reader it can't have is said as a failed read is (below).
            let db = self.reader()?;
            let mut st = db.prepare_cached("SELECT source, file, at, answering, unshown, credit FROM artist_photos WHERE key = ?1 ORDER BY at, source, file")?;
            let rows = st.query_map([key], |r| {
                let credit: Option<String> = r.get(5)?;
                Ok(Candidate { source: r.get(0)?, file: r.get(1)?, at: r.get(2)?, answering: r.get(3)?, unshown: r.get(4)?, credit: credit.and_then(|c| serde_json::from_str(&c).ok()) })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        };
        read().unwrap_or_else(|e| {
            tracing::warn!(target: "artists", key, reason = %format!("{e:#}"), "an artist's pictures were not read");
            Vec::new()
        })
    }

    /// The one picture `key` shows (PIC.1): `picture_of` over its candidates; the stand-in where none shows. (AP01's pick is its own run.)
    pub fn picture(&self, key: &str) -> Picture {
        picture_of(key, None, &self.candidates(key))
    }

    /// The pictures of these keys, each as `picture` gives it.
    pub fn pictures(&self, keys: &[String]) -> HashMap<String, Picture> {
        keys.iter().map(|k| (k.clone(), self.picture(k))).collect()
    }

    /// Where what the store keeps stands: every write it ever made moves it (its writer's `total_changes()`, kept by the store and
    /// read without the writer: H1). What a device's index reads of the pictures is made again when it moves (PIC.2, PIC.5: a
    /// picture changed is a new address).
    pub fn stamp(&self) -> u64 {
        self.db.changes_made()
    }

    /// The picture `key` shows and its file on disk; none for the stand-in.
    pub fn shown(&self, key: &str) -> Option<(Picture, PathBuf)> {
        let candidates = self.candidates(key);
        let picture = picture_of(key, None, &candidates);
        let v = picture.version()?.to_string();
        let file = candidates.iter().find(|c| picture_of(key, None, std::slice::from_ref(c)).version() == Some(v.as_str()))?.file.clone();
        Some((picture, self.photos.join(file)))
    }

    /// A photo's path on disk.
    pub fn photo_path(&self, file: &str) -> PathBuf {
        self.photos.join(file)
    }

    /// When `key`'s facts were last read (epoch s), and whether anything was found (a description or a picture): none, never read.
    pub fn facts_asked(&self, key: &str) -> Option<(i64, bool)> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        // SE0: on its reader; a reader it can't have reads as today's failed read did (none).
        let read: Option<(i64, bool)> = self
            .reader()
            .ok()
            .and_then(|db| db.query_row("SELECT read_at, bio IS NOT NULL FROM artist_facts WHERE key = ?1", [key], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok().flatten());
        read.map(|(at, bio)| (at, bio || !self.picture(key).stand_in))
    }

    /// Whether `key` wants reading: never read, or read too long ago (sooner when nothing was found).
    pub fn due(&self, key: &str, now: i64) -> bool {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        // SE0: on its reader; a reader it can't have reads as today's failed read did (none: due).
        let read: Option<(i64, bool)> = self
            .reader()
            .ok()
            .and_then(|db| db.query_row("SELECT read_at, bio IS NOT NULL FROM artist_facts WHERE key = ?1", [key], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok().flatten());
        match read {
            None => true,
            Some((at, bio)) => now - at > if bio || !self.picture(key).stand_in { FOUND_KEEP } else { MISSING_KEEP },
        }
    }

    /// Whether `key` wants reading when it is asked by `mbid` now: `due`, or its facts were read by another MusicBrainz id (the
    /// owner, 2026-12-08: an artist whose id changes has its facts read again; Bach kept Fischer-Dieskau's).
    pub fn due_by(&self, key: &str, mbid: Option<&str>, now: i64) -> bool {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        // SE0: on its reader; a reader it can't have reads as `due` does.
        let read_by: Option<Option<String>> =
            self.reader().ok().and_then(|db| db.query_row("SELECT mbid FROM artist_facts WHERE key = ?1", [key], |r| r.get(0)).optional().ok().flatten());
        self.due(key, now) || read_by.is_some_and(|by| by.as_deref().filter(|m| !m.is_empty()) != mbid.filter(|m| !m.is_empty()))
    }

    /// Reads `key`'s picture and description now (`now`, epoch s), each source asked by every id the artist holds (`of`'s own, then
    /// `more`: `photo_asks_all`, MATCH.8 (f)), each source's answers landed together as candidates beside the others (`landed_from`),
    /// in the order they answered, its own ids' first. A source that cannot be asked (busy, unreachable, switched off) keeps nothing
    /// of its answer. The description is the first id's that has one. Whether what `key` shows changed (its picture or description).
    /// An ask of an artist being read already joins that read (`reading`).
    pub async fn read(&self, key: &str, of: &PhotoOf, more: &[By], now: i64, by: cratarr_outside::app::outside::By) -> Result<bool> {
        let (read, _joined) = self.reading.join(key, self.read_now(key, of, more, now, by)).await;
        read.map(|changed| *changed).map_err(|e| anyhow::anyhow!("{e:#}"))
    }

    /// `read`'s own read, run once for every ask of `key` in flight.
    async fn read_now(&self, key: &str, of: &PhotoOf, more: &[By], now: i64, by: cratarr_outside::app::outside::By) -> Result<bool> {
        let mut facts: Option<(Option<String>, Option<String>)> = None;
        let mut answers: Vec<(&'static str, Vec<(Vec<u8>, String, Option<Credit>)>)> = Vec::new();
        for asks in photo_asks_all(of, more) {
            let (said, got) = self.read_asks(key, &asks, by.clone()).await;
            if facts.as_ref().is_none_or(|(_, bio)| bio.is_none()) && said.is_some() {
                facts = said;
            }
            for (source, answer) in got {
                match answers.iter_mut().find(|(s, _)| *s == source) {
                    Some((_, given)) => given.extend(answer),
                    None => answers.push((source, answer.into_iter().collect())),
                }
            }
        }
        self.land(key, of, facts, answers, now)
    }

    /// One id's asks (`asks`): TheAudioDB's facts where asked, and each source's answer, in the order asked; a source not answering is
    /// not among them.
    async fn read_asks(&self, key: &str, asks: &PhotoAsks, by: cratarr_outside::app::outside::By) -> (Option<(Option<String>, Option<String>)>, Vec<(&'static str, Answer)>) {
        let mut answers: Vec<(&'static str, Answer)> = Vec::new();
        let mut facts: Option<(Option<String>, Option<String>)> = None;
        if let Some(of) = &asks.theaudiodb {
            match self.audiodb(of, by.clone()).await {
                Ok((adb, bio, photo)) => {
                    answers.push(("theaudiodb", photo.map(|bytes| (bytes, format!("adb-{}", adb.as_deref().unwrap_or("x")), None))));
                    facts = Some((adb, bio));
                }
                Err(e) => tracing::debug!(target: "artists", key, reason = %e, "TheAudioDB did not answer"),
            }
        }
        // MusicBrainz asked once, for its links (Commons' Wikidata item, Discogs' artist): by the id held, else its sure match for the name.
        let mbid = match (&asks.commons, &asks.discogs) {
            (Some(By::Mbid(m)), _) | (_, Some(By::Mbid(m))) => Ok(Some(m.clone())),
            (Some(By::Name(n)), _) => self.mbid_by_name(n, by.clone()).await,
            _ => Ok(None),
        };
        let links = match &mbid {
            Ok(Some(m)) if asks.commons.is_some() || matches!(asks.discogs, Some(By::Mbid(_))) => self.links(m, by.clone()).await,
            Ok(_) => Ok(Vec::new()),
            Err(e) => Err(anyhow::anyhow!("{e:#}")),
        };
        if asks.commons.is_some() {
            match &links {
                Ok(links) => match self.commons_photo(links, by.clone()).await {
                    Ok(p) => answers.push(("commons", p)),
                    Err(e) => tracing::debug!(target: "artists", key, reason = %e, "Wikimedia Commons did not answer"),
                },
                Err(e) => tracing::debug!(target: "artists", key, reason = %e, "MusicBrainz did not answer"),
            }
        }
        let discogs = match (&asks.discogs, &links) {
            (Some(By::Discogs(id)), _) => Ok(id.trim_start_matches("dc:").parse::<u64>().ok()),
            (Some(_), Ok(links)) => Ok(super::discogs::id_in(links, "artist")),
            (Some(_), Err(e)) => Err(anyhow::anyhow!("{e:#}")),
            (None, _) => Ok(None),
        };
        if asks.discogs.is_some() {
            match discogs {
                Ok(Some(id)) => match self.discogs_photo(id, by).await {
                    Ok(p) => answers.push(("discogs", p)),
                    Err(e) => tracing::debug!(target: "artists", key, reason = %e, "Discogs did not answer"),
                },
                Ok(None) => answers.push(("discogs", None)),
                Err(e) => tracing::debug!(target: "artists", key, reason = %e, "MusicBrainz did not answer"),
            }
        }
        (facts, answers)
    }

    /// A read's answers kept (`read`): each picture's file written where no candidate of its source names the same bytes, each answer
    /// landed in the order it came (`now` in ms, one apart), the facts and the candidates in one transaction. Whether what shows
    /// changed.
    fn land(&self, key: &str, of: &PhotoOf, facts: Option<(Option<String>, Option<String>)>, answers: Vec<(&'static str, Vec<(Vec<u8>, String, Option<Credit>)>)>, now: i64) -> Result<bool> {
        // SE2: the records' tables written here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        let before = (self.info(key).and_then(|i| i.bio), self.picture(key));
        let mut candidates = self.candidates(key);
        // Each picture its own time, a millisecond apart, in the order answered (the artist's own ids' first).
        let mut at = now * 1000;
        for (source, given) in answers {
            let mut kept: Vec<(String, Option<Credit>)> = Vec::new();
            for (bytes, stem, credit) in given {
                // The same bytes a candidate of its source already names (0.17's files among them): that file.
                let same = candidates.iter().filter(|c| c.source == source).find(|c| std::fs::read(self.photos.join(&c.file)).is_ok_and(|b| b == bytes)).map(|c| c.file.clone());
                let file = match same {
                    Some(f) => f,
                    None => {
                        let f = file_of(&stem, &bytes);
                        if !self.photos.join(&f).exists() {
                            std::fs::write(self.photos.join(&f), &bytes)?;
                        }
                        f
                    }
                };
                if !kept.iter().any(|(f, _)| *f == file) {
                    kept.push((file, credit));
                }
            }
            let was = candidates.len();
            let given: Vec<(&str, Option<&Credit>)> = kept.iter().map(|(f, c)| (f.as_str(), c.as_ref())).collect();
            candidates = landed_from(&candidates, source, &given, at);
            for (k, c) in candidates.iter_mut().skip(was).enumerate() {
                c.at = at + k as i64;
            }
            at += given.len().max(1) as i64;
        }
        // SE1: the facts and the candidates, in one transaction (by type: `write_blocking`).
        self.db.write_blocking(|tx| {
            match facts {
                Some((adb, bio)) => tx.execute(
                    "INSERT INTO artist_facts (key, name, mbid, adb, bio, read_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT (key) DO UPDATE SET name = excluded.name, mbid = excluded.mbid, adb = excluded.adb, bio = excluded.bio, read_at = excluded.read_at",
                    params![key, of.name, of.mbid, adb, bio, now],
                )?,
                // TheAudioDB not asked, or not answering: its description as it was.
                None => tx.execute(
                    "INSERT INTO artist_facts (key, name, mbid, read_at) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT (key) DO UPDATE SET name = excluded.name, mbid = excluded.mbid, read_at = excluded.read_at",
                    params![key, of.name, of.mbid, now],
                )?,
            };
            put(tx, key, &candidates)?;
            Ok(())
        })?;
        Ok((self.info(key).and_then(|i| i.bio), self.picture(key)) != before)
    }

    /// TheAudioDB's artist (by MusicBrainz id, else by name): its id, its description, its photo's bytes (a smaller copy where it has
    /// one, else the original).
    async fn audiodb(&self, of: &By, by: cratarr_outside::app::outside::By) -> Result<(Option<String>, Option<String>, Option<Vec<u8>>)> {
        let url = match of {
            By::Mbid(m) => format!("{BASE}/{KEY}/artist-mb.php?i={}", urlencode(m)),
            By::Name(n) => format!("{BASE}/{KEY}/search.php?s={}", urlencode(n)),
            By::Discogs(_) => return Ok((None, None, None)),
        };
        let answer: serde_json::Value = ask(Source::TheAudioDb, by.clone(), |c| c.get(&url)).await?.error_for_status()?.json().await?;
        let found = answer["artists"].as_array().and_then(|a| a.first()).cloned().unwrap_or_default();
        let text = |field: &str| found[field].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        // English is the plain field; the others carry their language.
        let bio = text("strBiography").or_else(|| text("strBiographyEN"));
        let adb = text("idArtist");
        let mut photo = None;
        if let (Some(_), Some(thumb)) = (&adb, text("strArtistThumb")) {
            for u in [format!("{thumb}/medium"), thumb.clone()] {
                if let Ok(Some(bytes)) = self.photo(&u, by.clone()).await {
                    photo = Some(bytes);
                    break;
                }
            }
        }
        Ok((adb, bio, photo))
    }

    /// The artist MusicBrainz is sure a name is (its search's score 100, the same name): their id.
    async fn mbid_by_name(&self, name: &str, by: cratarr_outside::app::outside::By) -> Result<Option<String>> {
        let url = format!("https://musicbrainz.org/ws/2/artist?query=artist:%22{}%22&fmt=json&limit=3", urlencode(name));
        let answer: serde_json::Value = cratarr_outside::app::musicbrainz::get(&url, by).await?.error_for_status()?.json().await?;
        Ok(answer["artists"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|a| a["score"].as_u64() == Some(100) && a["name"].as_str().is_some_and(|n| n.to_lowercase() == name.to_lowercase()))
            .and_then(|a| a["id"].as_str().map(str::to_string)))
    }

    /// An artist's links at MusicBrainz, by its id (its Wikidata item, its Discogs page).
    async fn links(&self, mbid: &str, by: cratarr_outside::app::outside::By) -> Result<Vec<String>> {
        let rels: serde_json::Value =
            cratarr_outside::app::musicbrainz::get(format!("https://musicbrainz.org/ws/2/artist/{}?inc=url-rels&fmt=json", urlencode(mbid)), by).await?.error_for_status()?.json().await?;
        Ok(rels["relations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| {
                let url = r["url"]["resource"].as_str()?;
                Some(if r["type"].as_str() == Some("wikidata") { format!("wikidata:{}", url.rsplit('/').next()?) } else { url.to_string() })
            })
            .collect())
    }

    /// The artist's photo on Wikimedia Commons and its credit: their Wikidata item as MusicBrainz links it (`links`), its image (P18),
    /// Commons' 600 px copy and what Commons says of it (author, licence, page). None where any step has nothing.
    async fn commons_photo(&self, links: &[String], by: cratarr_outside::app::outside::By) -> Result<Answer> {
        let Some(item) = links.iter().find_map(|l| l.strip_prefix("wikidata:")).map(str::to_string) else { return Ok(None) };
        let entity: serde_json::Value =
            ask(Source::Wikimedia, by.clone(), |c| c.get(format!("https://www.wikidata.org/wiki/Special:EntityData/{}.json", urlencode(&item)))).await?.error_for_status()?.json().await?;
        let Some(image) = entity["entities"][&item]["claims"]["P18"][0]["mainsnak"]["datavalue"]["value"].as_str().map(str::to_string) else {
            return Ok(None);
        };
        let (title, width) = (format!("File:{image}"), COMMONS_WIDTH.to_string());
        let query = [("action", "query"), ("titles", &title), ("prop", "imageinfo"), ("iiprop", "url|extmetadata"), ("iiurlwidth", &width), ("format", "json")];
        let info: serde_json::Value = ask(Source::Wikimedia, by.clone(), |c| c.get("https://commons.wikimedia.org/w/api.php").query(&query))
            .await?
            .error_for_status()?
            .json()
            .await?;
        let Some(page) = info["query"]["pages"].as_object().and_then(|p| p.values().next()) else { return Ok(None) };
        let ii = &page["imageinfo"][0];
        let meta = &ii["extmetadata"];
        let (Some(thumb), Some(licence)) = (ii["thumburl"].as_str(), meta["LicenseShortName"]["value"].as_str().map(plain).filter(|l| !l.is_empty())) else {
            return Ok(None);
        };
        let author = meta["Artist"]["value"].as_str().map(plain).filter(|a| !a.is_empty()).unwrap_or_else(|| "Unknown".to_string());
        let url = ii["descriptionurl"].as_str().unwrap_or("https://commons.wikimedia.org").to_string();
        let Some(bytes) = self.photo(thumb, by).await? else { return Ok(None) };
        Ok(Some((bytes, format!("wm-{item}"), Some(Credit { author, licence, url }))))
    }

    /// A photo's bytes (O1): from the photo hosts only (TheAudioDB's, Wikimedia's, Discogs'), an image, at most `PHOTO_MOST`; none
    /// otherwise. Their plain http made https first (Y11).
    async fn photo(&self, url: &str, by: cratarr_outside::app::outside::By) -> Result<Option<Vec<u8>>> {
        let photos = cratarr_store::app::reach::Purpose::ArtistPhotos;
        let Some(u) = reqwest::Url::parse(url).ok().map(|u| photos.upgraded(u)).filter(|u| photos.allows(u)) else { return Ok(None) };
        let r = cratarr_outside::app::outside::picture(cratarr_outside::app::outside::Image::Photo, by, |c| c.get(u)).await?.error_for_status()?;
        if !r.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|t| t.starts_with("image/")) {
            return Ok(None);
        }
        let bytes = cratarr_store::app::reach::read_capped(r, PHOTO_MOST).await?;
        Ok((!bytes.is_empty()).then_some(bytes))
    }

    /// The artist's primary image on Discogs, by their Discogs id, credited to Discogs with their page there (0.9.5).
    async fn discogs_photo(&self, id: u64, by: cratarr_outside::app::outside::By) -> Result<Answer> {
        let Some((image, page)) = super::discogs::artist_image_of(&self.discogs, id, by.clone()).await? else { return Ok(None) };
        let Some(bytes) = self.photo(&image.url, by).await? else { return Ok(None) };
        Ok(Some((bytes, format!("dc-{id}"), Some(Credit { author: "Discogs".into(), licence: String::new(), url: page }))))
    }

    /// What is known of `key`, read now when it is due (`of` what it may be asked by); what was known on a failure.
    pub async fn get_or_read(&self, key: &str, of: &PhotoOf, by: cratarr_outside::app::outside::By) -> Option<Info> {
        if self.due_by(key, of.mbid.as_deref(), epoch_now()) {
            if let Err(e) = self.read(key, of, &[], epoch_now(), by).await {
                tracing::debug!(target: "artists", key, reason = %format!("{e:#}"), "an artist's facts were not read");
            }
        }
        self.info(key)
    }

    /// The builder: a schedule on the runner (SCENARIOS-RN2 RN2.1; LK.S1: one job per artist it reads), one artist due every
    /// `EVERY`, the library's in turn, held while background reading is paused (O5). All read: none due for an hour, then looked at
    /// again (new artists).
    pub fn build_slowly(self: &Arc<Self>, served: &Arc<cratarr_served::serve::Serve>) {
        use std::sync::atomic::Ordering::SeqCst;
        /// When all were found read (epoch s): no look for an hour after it.
        static ALL_READ: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
        // Its server held, not looked up (G2.2); `Weak`, as the runner is the process's: a server gone is due nothing.
        let (me, held) = (self.clone(), Arc::downgrade(served));
        // PIC: an artist is read by its id (`ar-<n>`), its facts and pictures kept on it.
        let due = move || {
            let (me, held) = (me.clone(), held.clone());
            async move {
                let now = epoch_now();
                if now - ALL_READ.load(SeqCst) < 3600 {
                    return None;
                }
                let served = held.upgrade()?;
                let lib = served.library.clone();
                let artists = cratarr_core::run::spawn_blocking(move || lib.artist_ids()).await.ok()?.ok()?;
                let next = artists
                    .into_iter()
                    .find(|(id, name)| !cratarr_rules::crates::various(name) && me.due(id, now))
                    .and_then(|(id, name)| cratarr_library::ids::artist_number(&id).map(|artist| (id, artist, name)));
                if next.is_none() {
                    ALL_READ.store(now, SeqCst);
                }
                next.map(|(id, artist, name)| (id, (me, served, artist, name)))
            }
        };
        let work = |(me, served, artist, name): (Arc<Self>, Arc<cratarr_served::serve::Serve>, i64, String), job: Arc<cratarr_runner::Running>| async move {
            job.detail(Some(name), None);
            if let Err(e) = read_artist(&me, &served, ArtistId::from_raw(artist), epoch_now(), *job.job()).await {
                tracing::debug!(target: "artists", artist, reason = %format!("{e:#}"), "an artist's facts were not read");
                // Noted as read, found nothing: tried again in a month, not in a loop.
                let _ = me.db.write_blocking(|tx| {
                    // SE2: the records' artist facts written here, made as the records (on the job's thread, as it runs).
                    let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
                    tx.execute(
                        "INSERT INTO artist_facts (key, name, read_at) VALUES (?1, '', ?2) ON CONFLICT (key) DO UPDATE SET read_at = excluded.read_at",
                        params![cratarr_library::ids::artist(artist), epoch_now()],
                    )?;
                    Ok(())
                });
            }
            Ok(())
        };
        // RN2.3: what is due asked again as a round ends, so Activity shows its next round while something is left.
        let when = cratarr_runner::When::every(EVERY).spread().paused(cratarr_store::app::switches::background_paused).background().asks_again();
        if let Err(e) = cratarr_runner::runner().every_with(KIND, when, due, work) {
            tracing::warn!(target: "artists", "the builder not scheduled: {e}");
        }
    }

    /// Whether 0.18's step's part `photos` was done here (its mark).
    pub fn step_done(&self) -> Result<bool> {
        // SE2: the records' tables read here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        Ok(self.reader()?.prepare_cached("SELECT 1 FROM artist_marks WHERE part = ?1")?.exists([PHOTOS])?)
    }

    /// 0.18's step's part `photos` (UPG.9): 0.17's rows (`artist_info`, keyed `mbid:<id>` or `name:<name>`), each placed by `place`
    /// (given every row's key and when it was read, in that order: `cratarr_domain::upgrade::photo_places`), kept in one transaction
    /// with its mark: a row shown on an artist its facts and its photo as a candidate (first answering when `place` says), one kept
    /// unshown its photo on each artist as an unshown candidate, one left by a name kept by that name (a Listed artist's, as Discover
    /// read it), one left by an id no artist holds left in 0.17's table alone. 0.17's table is left as it was; no file is moved or
    /// deleted, and the files no row names are listed. `after`: heard after the writes, before the mark. Its report; none where done
    /// before.
    pub fn step_018(&self, place: &dyn Fn(&[(String, i64)]) -> Vec<(Place, i64)>, after: &dyn Fn() -> Result<()>) -> Result<Option<Json>> {
        // SE2: the records' tables written here, made as the records.
        let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        // SE1: 0.18's step and its mark, in one transaction (by type: `write_blocking`).
        self.db.write_blocking(|tx| {
            if tx.prepare("SELECT 1 FROM artist_marks WHERE part = ?1")?.exists([PHOTOS])? {
                return Ok(None);
            }
            type Row017 = (String, String, Option<String>, Option<String>, Option<String>, Option<String>, i64, Option<String>);
            let old = tx.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'artist_info'")?.exists([])?;
            let rows: Vec<Row017> = if old {
                let mut st = tx.prepare("SELECT key, name, mbid, adb, bio, photo, read_at, credit FROM artist_info ORDER BY key")?;
                st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))?.collect::<rusqlite::Result<_>>()?
            } else {
                Vec::new()
            };
            let placed = place(&rows.iter().map(|r| (r.0.clone(), r.6)).collect::<Vec<_>>());
            anyhow::ensure!(placed.len() == rows.len(), "0.18's step placed {} of {} photo rows", placed.len(), rows.len());
            let (mut shown, mut unshown, mut listed, mut left) = (0u64, 0u64, 0u64, Vec::new());
            // Each artist's facts from its first row to answer (its page's first, as placed).
            let mut order: Vec<usize> = (0..rows.len()).collect();
            order.sort_by_key(|i| placed[*i].1);
            for i in order {
                let (key, name, mbid, adb, bio, photo, read_at, credit) = &rows[i];
                let (to, at) = &placed[i];
                let source = cratarr_domain::upgrade::photo_source_017(credit.as_deref().and_then(|c| serde_json::from_str::<Credit>(c).ok()).map(|c| c.url).as_deref());
                let facts = |k: &str| tx.execute("INSERT OR IGNORE INTO artist_facts (key, name, mbid, adb, bio, read_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![k, name, mbid, adb, bio, read_at]);
                let candidate = |k: &str, hide: bool| -> rusqlite::Result<usize> {
                    let Some(file) = photo else { return Ok(0) };
                    tx.execute(
                        "INSERT INTO artist_photos (key, source, file, at, answering, unshown, credit) VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6)
                         ON CONFLICT (key, source, file) DO UPDATE SET at = min(at, excluded.at), unshown = min(unshown, excluded.unshown)",
                        params![k, source, file, at * 1000, hide, credit],
                    )
                };
                match to {
                    Place::Shown(a) => {
                        let k = cratarr_library::ids::artist(*a);
                        facts(&k)?;
                        candidate(&k, false)?;
                        shown += 1;
                    }
                    Place::Unshown(on) => {
                        for a in on {
                            candidate(&cratarr_library::ids::artist(*a), true)?;
                            unshown += 1;
                        }
                    }
                    Place::Left if key.starts_with("name:") => {
                        facts(key)?;
                        candidate(key, false)?;
                        listed += 1;
                    }
                    Place::Left => left.push(key.clone()),
                }
            }
            let named: std::collections::BTreeSet<&str> = rows.iter().filter_map(|r| r.5.as_deref()).collect();
            let mut unnamed: Vec<String> = std::fs::read_dir(&self.photos)?.flatten().filter_map(|e| e.file_name().to_str().map(str::to_string)).filter(|f| !named.contains(f.as_str())).collect();
            unnamed.sort();
            let report = json!({ "rows": rows.len(), "shown": shown, "unshown": unshown, "by name": listed, "left": left, "files": named.len(), "unnamed": unnamed });
            after()?;
            tx.execute("INSERT INTO artist_marks (part, report) VALUES (?1, ?2)", params![PHOTOS, report.to_string()])?;
            Ok(Some(report))
        })
    }

    /// Tests: SQL run on the store as it is (0.17's rows planted).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn exec_for_tests(&self, sql: &str) {
        // In a write, as every write is (SE1): so it moves the stamp too.
        self.db.write_blocking(|tx| Ok(tx.execute_batch(sql)?)).unwrap();
    }
}

/// `key`'s candidates written as `landed` left them: every one kept (none deleted), each with its first time.
fn put(tx: &rusqlite::Transaction<'_>, key: &str, candidates: &[Candidate]) -> Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _discography = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
    let mut st = tx.prepare_cached(
        "INSERT INTO artist_photos (key, source, file, at, answering, unshown, credit) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (key, source, file) DO UPDATE SET at = excluded.at, answering = excluded.answering, unshown = excluded.unshown,
           credit = COALESCE(credit, excluded.credit)",
    )?;
    for c in candidates {
        let credit = c.credit.as_ref().and_then(|c| serde_json::to_string(c).ok());
        st.execute(params![key, c.source, c.file, c.at, c.answering, c.unshown, credit])?;
    }
    Ok(())
}

/// What an artist here holds that its picture may be asked by (PIC.3): its name, its MusicBrainz id (its own references' first,
/// else the library's row of it: `related::asked`), its Discogs id, and whether a namesake is here. None: no such artist. Blocking.
pub fn photo_of(serve: &cratarr_served::serve::Serve, artist: ArtistId) -> Result<Option<PhotoOf>> {
    let Some(asked) = super::related::asked(serve, Some(&cratarr_library::ids::artist(artist.number())), "")? else { return Ok(None) };
    let discogs = serve.catalogue().artist_known(artist)?.and_then(|(_, refs)| refs.into_iter().find(|(r, _)| r.source == "discogs" && r.kind == "artist").map(|(r, _)| r.value));
    Ok(Some(PhotoOf { name: asked.name, mbid: asked.mbid, discogs, namesake: asked.namesakes }))
}

/// Every MusicBrainz and Discogs id an artist here holds (MATCH.8 (f): after a join, both artists' ids), in the order held: what a
/// read of its picture asks by beside `photo_of`'s own (`photo_asks_all`). Blocking.
pub fn photo_more(serve: &cratarr_served::serve::Serve, artist: ArtistId) -> Result<Vec<By>> {
    let refs = serve.catalogue().artist_known(artist)?.map(|(_, refs)| refs).unwrap_or_default();
    Ok(refs
        .into_iter()
        .filter(|(r, _)| r.kind == "artist")
        .filter_map(|(r, _)| match r.source.as_str() {
            "musicbrainz" => Some(By::Mbid(r.value)),
            "discogs" => Some(By::Discogs(r.value)),
            _ => None,
        })
        .collect())
}

/// An artist here read now (`now`, epoch s), by its id: every id it holds asked, what is kept by its id; a change of what it shows
/// owed to the change log (LVA.1: its `artist` row, for the page to draw the new field, PIC.5). What is known of it now.
pub async fn read_artist(store: &ArtistInfo, serve: &Arc<cratarr_served::serve::Serve>, artist: ArtistId, now: i64, job: cratarr_core::run::job::Job) -> Result<Option<Info>> {
    // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
    let by = cratarr_outside::app::outside::By::job(&serve.outside(), &job);
    let s = serve.clone();
    let Some((of, more)) = cratarr_core::run::spawn_blocking(move || -> Result<Option<(PhotoOf, Vec<By>)>> { Ok(photo_of(&s, artist)?.map(|of| (of, photo_more(&s, artist).unwrap_or_default()))) }).await?? else {
        return Ok(None);
    };
    let key = cratarr_library::ids::artist(artist.number());
    if store.read(&key, &of, &more, now, by).await? {
        let s = serve.clone();
        cratarr_core::run::spawn_blocking(move || -> Result<()> {
            s.catalogue().owe_artists(&[artist])?;
            s.refresh(cratarr_core::run::job::Builder::Job(job))?;
            Ok(())
        })
        .await??;
    }
    Ok(store.info(&key))
}

/// What is known of an artist here, read now when it is due (`read_artist`); what was known on a failure.
pub async fn get_or_read_artist(store: &ArtistInfo, serve: &Arc<cratarr_served::serve::Serve>, artist: ArtistId, job: cratarr_core::run::job::Job) -> Option<Info> {
    let key = cratarr_library::ids::artist(artist.number());
    // Asked by the id it holds now: read again where its facts were read by another (`due_by`).
    let s = serve.clone();
    let mbid = cratarr_core::run::spawn_blocking(move || photo_of(&s, artist)).await.ok().and_then(Result::ok).flatten().and_then(|of| of.mbid);
    if store.due_by(&key, mbid.as_deref(), epoch_now()) {
        if let Err(e) = read_artist(store, serve, artist, epoch_now(), job).await {
            tracing::debug!(target: "artists", artist = artist.number(), reason = %format!("{e:#}"), "an artist's facts were not read");
        }
    }
    store.info(&key)
}

/// The key a name is kept by: the artist here whose shown name it is (T-NAMES-6, among namesakes C55's first), else a Listed
/// artist's by the name. Blocking.
pub fn key_of_name(serve: &cratarr_served::serve::Serve, name: &str) -> Result<(String, Option<i64>)> {
    Ok(match serve.catalogue().artist_of(name.trim())? {
        Some(a) => (cratarr_library::ids::artist(a), Some(a)),
        None => (listed_key(name), None),
    })
}

/// What is known of an artist by a name (Discover's): the artist here it is (`get_or_read_artist`), else a Listed artist's, read by
/// the name when due (no artist here holds it).
pub async fn get_or_read_named(store: &ArtistInfo, serve: &Arc<cratarr_served::serve::Serve>, name: &str, job: cratarr_core::run::job::Job, by: cratarr_outside::app::outside::By) -> Option<Info> {
    let (s, n) = (serve.clone(), name.to_string());
    let (key, artist) = cratarr_core::run::spawn_blocking(move || key_of_name(&s, &n)).await.ok()?.ok()?;
    match artist {
        Some(a) => get_or_read_artist(store, serve, ArtistId::from_raw(a), job).await,
        None => store.get_or_read(&key, &PhotoOf { name: name.trim().to_string(), ..Default::default() }, by).await,
    }
}

/// Commons' metadata as plain text: its HTML's tags left out, its spaces made single.
fn plain(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&").replace("&quot;", "\"").replace("&#039;", "'").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The owner 2026-12-01 (H5, "per artist, joined"): reads of different artists go side by side, each source paced by its own
    /// turn (clients::turn); a second ask of an artist being read joins that read. RED before: one turn for every artist (the
    /// builder's and an asked one's alike), so another artist's read waited out the held one, and an artist asked twice was read
    /// twice.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn h5_artists_read_side_by_side_and_an_artist_once() {
        use cratarr_store::{app::reach::stand_ins::Asked, app::reach::stand_ins::StandIns};
        let dir = std::env::temp_dir().join(format!("cratarr-h5-artists-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = ArtistInfo::open(dir.to_str(), crate::app::discogs::Discogs::anonymous()).unwrap();
        let stand_ins = StandIns::set(Arc::new(|a: &Asked| (a.source == "theaudiodb").then(|| (200, r#"{"artists":null}"#.to_string())))).await;
        stand_ins.hold("theaudiodb");
        let held = PhotoOf { name: "Glass Harbour".into(), mbid: Some("mb-1".into()), discogs: None, namesake: false };
        // No id, a name another holds: asked of no source.
        let bare = PhotoOf { name: String::new(), mbid: None, discogs: None, namesake: true };
        let read = |of: PhotoOf| {
            let s = s.clone();
            tokio::spawn(async move { s.read("ar-1", &of, &[], 1, cratarr_outside::app::outside::By::for_tests()).await })
        };
        let (first, again) = (read(held.clone()), read(held));
        for _ in 0..500 {
            if stand_ins.count("theaudiodb") >= 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(stand_ins.count("theaudiodb"), 1, "the first read's ask, held");
        let other = tokio::time::timeout(Duration::from_secs(2), s.read("ar-2", &bare, &[], 1, cratarr_outside::app::outside::By::for_tests())).await;
        assert!(other.is_ok(), "another artist's read goes beside the held one");
        stand_ins.let_go();
        first.await.unwrap().unwrap();
        again.await.unwrap().unwrap();
        assert_eq!(stand_ins.count("theaudiodb"), 1, "an artist asked twice is read once: the second ask joined the first");
        drop(stand_ins);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// O9: the builder looks an artist up by the MusicBrainz id its files carry (their reference, `how` "files"), and searches
    /// MusicBrainz by name (`artist?query=`, its most loaded servers) only for an artist without one.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn an_artist_whose_files_carry_an_mbid_asks_no_search() {
        use cratarr_store::{app::reach::stand_ins::Asked, app::reach::stand_ins::StandIns};
        let _switches = cratarr_store::app::switches::TEST_STATE.read().await;
        let dir = std::env::temp_dir().join(format!("cratarr-o9-artists-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = ArtistInfo::open(dir.to_str(), crate::app::discogs::Discogs::anonymous()).unwrap();
        let serve = Arc::new(cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap());
        serve.attach_catalogue(Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap()));
        let cat = serve.catalogue();
        let (tagged, bare) = (cat.artist_apart("Glass Harbour").unwrap(), cat.artist_apart("Tide Tables").unwrap());
        let mbid = "00000000-0000-4000-8000-000000000901";
        assert!(cat.set_reference(&cratarr_library::ids::artist(tagged), &cratarr_store::catalogue::records::Ref::new("musicbrainz", "artist", mbid), "files").unwrap());
        let stand_ins = StandIns::set(Arc::new(|_: &Asked| Some((200, "{}".to_string())))).await;
        let searched = |s: &StandIns| s.asked().iter().filter(|a| a.source == "musicbrainz" && a.path.ends_with("/ws/2/artist") && a.query.contains("query=")).count();
        let job = cratarr_core::run::job::Job::for_tests();
        read_artist(&store, &serve, ArtistId::from_raw(tagged), 1, job).await.unwrap();
        let by_id = searched(&stand_ins);
        read_artist(&store, &serve, ArtistId::from_raw(bare), 1, job).await.unwrap();
        let by_name = searched(&stand_ins) - by_id;
        drop(stand_ins);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(by_id, 0, "an artist whose files carry an MBID: looked up by it, no search");
        assert_eq!(by_name, 1, "an artist without one: searched by name, once");
    }

    /// SE0 (SCENARIOS-S3: every store a `db::Store`, its reads on its WAL reader): a read answers while a job holds the
    /// artist store's writer. RED before SE0: its one connection is its writer, so `info` waits the job out.
    #[test]
    fn se0_a_read_answers_while_the_writer_is_held() {
        let dir = std::env::temp_dir().join(format!("cratarr-se0-artist-info-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = ArtistInfo::open(dir.to_str(), crate::app::discogs::Discogs::anonymous()).expect("the artist store opens");
        let holding = std::sync::Barrier::new(2);
        std::thread::scope(|s| {
            s.spawn(|| {
                let _job = store.db();
                holding.wait();
                std::thread::sleep(std::time::Duration::from_millis(1_500));
            });
            holding.wait();
            let t = std::time::Instant::now();
            assert!(store.info("mbid:nobody").is_none());
            assert!(t.elapsed() < std::time::Duration::from_millis(500), "the read waited {:?} for the writer", t.elapsed());
        });
        // M1: its file in WAL, so its reader reads beside the writer (RED before M1: a rollback journal).
        let mode: String = store.db().query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
        assert_eq!(mode, "wal", "the file is in WAL");
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// H1 (SRV-1): where the store stands moves with every write and is read without its writer. RED before H1: `stamp` read
    /// SQLite's `total_changes()` on the writer, so it waited a job out.
    #[test]
    fn h1_the_stamp_moves_with_a_write_and_answers_while_the_writer_is_held() {
        let dir = std::env::temp_dir().join(format!("cratarr-h1-artist-stamp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = ArtistInfo::open(dir.to_str(), crate::app::discogs::Discogs::anonymous()).expect("the artist store opens");
        let before = store.stamp();
        store.exec_for_tests("CREATE TABLE IF NOT EXISTS h1 (x INTEGER); INSERT INTO h1 VALUES (1);");
        let after = store.stamp();
        assert!(after > before, "a write moves it: {before} then {after}");
        let holding = std::sync::Barrier::new(2);
        std::thread::scope(|s| {
            s.spawn(|| {
                let _job = store.db();
                holding.wait();
                std::thread::sleep(std::time::Duration::from_millis(1_500));
            });
            holding.wait();
            let t = std::time::Instant::now();
            assert_eq!(store.stamp(), after, "as the last write left it");
            assert!(t.elapsed() < std::time::Duration::from_millis(500), "the stamp waited {:?} for the writer", t.elapsed());
        });
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_listed_artist_is_known_by_its_name_and_a_file_by_its_bytes() {
        assert_eq!(listed_key(" Amon Tobin "), "name:amon tobin");
        assert_eq!(urlencode("Bjørn Torske"), "Bj%C3%B8rn%20Torske");
        assert_eq!(file_of("adb-1", b"one"), file_of("adb-1", b"one"), "the same bytes, the same file");
        assert_ne!(file_of("adb-1", b"one"), file_of("adb-1", b"two"), "another picture, another file");
        assert!(file_of("wm-Q1/../x", b"one").starts_with("wm-Q1____x-"), "{}", file_of("wm-Q1/../x", b"one"));
    }

    #[test]
    fn what_was_read_is_due_again_after_months_and_sooner_when_nothing_was_found() {
        let dir = std::env::temp_dir().join(format!("cratarr-artists-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = ArtistInfo::open(dir.to_str(), crate::app::discogs::Discogs::anonymous()).unwrap();
        let now = epoch_now();
        assert!(s.due("ar-1", now), "never read");
        s.db().execute("INSERT INTO artist_facts (key, name, bio, read_at) VALUES ('ar-1', 'X', 'A bio.', ?1)", [now]).unwrap();
        s.db().execute("INSERT INTO artist_facts (key, name, read_at) VALUES ('ar-2', 'Y', ?1)", [now - 40 * 86_400]).unwrap();
        s.db().execute("INSERT INTO artist_facts (key, name, read_at) VALUES ('ar-3', 'Z', ?1)", [now - 40 * 86_400]).unwrap();
        s.db().execute("INSERT INTO artist_photos (key, source, file, at, answering) VALUES ('ar-3', 'theaudiodb', 'z.jpg', 1, 1)", []).unwrap();
        assert!(!s.due("ar-1", now));
        assert!(s.due("ar-2", now), "nothing found forty days ago: due");
        assert!(!s.due("ar-3", now), "a picture found forty days ago: not yet");
        assert_eq!(plain("<a href=\"x\">Eric de Redelijkheid</a> from  Utrecht &amp; co"), "Eric de Redelijkheid from Utrecht & co");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The owner, 2026-12-08: an artist whose MusicBrainz id changes has its facts (picture, About) read again, though read lately;
    /// Bach's were read by Fischer-Dieskau's id. Asked by the id it was read by, not due till its time.
    #[test]
    fn an_artist_asked_by_another_id_is_read_again() {
        let dir = std::env::temp_dir().join(format!("cratarr-artists-by-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = ArtistInfo::open(dir.to_str(), crate::app::discogs::Discogs::anonymous()).unwrap();
        let now = epoch_now();
        s.db().execute("INSERT INTO artist_facts (key, name, mbid, bio, read_at) VALUES ('ar-1672', 'Johann Sebastian Bach', 'fd', 'A baritone.', ?1)", [now]).unwrap();
        s.db().execute("INSERT INTO artist_facts (key, name, bio, read_at) VALUES ('ar-2', 'Y', 'A bio.', ?1)", [now]).unwrap();
        assert!(!s.due_by("ar-1672", Some("fd"), now), "read by this id lately: not due");
        assert!(s.due_by("ar-1672", Some("bach"), now), "asked by another id: read again");
        assert!(s.due_by("ar-1672", None, now), "its id gone: read again, by its name");
        assert!(s.due_by("ar-2", Some("y"), now), "read with no id, asked by one: read again");
        assert!(!s.due_by("ar-2", None, now), "no id then, none now: not due");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
