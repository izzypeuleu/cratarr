//! Kept on this device (decision 0038): what an item the app keeps holds now, so the app follows it. The app asks for
//! its kept items with the versions it last saw; each answers with its version (a hash of its tracks' ids, in order)
//! and, when that changed, its tracks with what the budget needs: their size as the file is, and as Cratarr's smaller
//! copy would be.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use serde::{Deserialize, Serialize};

use super::App;
use cratarr_served::serve::playlists_row::PlaylistRow;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Album,
    Playlist,
    Crate,
    Artist,
}

/// A kept item: an album (by its id), a playlist (by its name), a crate (by its id) or an artist (by name), of a source.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Item {
    pub kind: Kind,
    pub source: String,
    pub id: String,
}

impl Item {
    /// How the app and the answer name it: `kind:source/id`.
    pub fn key(&self) -> String {
        let kind = serde_json::to_value(self.kind).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
        format!("{kind}:{}/{}", self.source, self.id)
    }
}

#[derive(Debug, Deserialize)]
pub struct Ask {
    pub items: Vec<Item>,
    /// The libraries switched off on the device (`source/library` keys): a crate's and an artist's tracks are those of
    /// the libraries switched on, as they show (the owner, 2026-11-02); Home's crates every library's.
    #[serde(default)]
    pub without: Vec<String>,
    /// The version the app last saw, by key: an item still at it answers without its tracks.
    #[serde(default)]
    pub versions: HashMap<String, String>,
}

/// One track as the app keeps it (its download describes it as the page does), with its sizes.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "OfflineTrack"))]
#[cfg_attr(test, ts(export))]
pub struct Track {
    pub source: String,
    pub id: String,
    pub name: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_id: Option<String>,
    /// Its record's type and secondary types as the Library list serves them (GOTO.S1): a track's Go to names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<String>>", optional))]
    pub album_secondary: Vec<String>,
    pub duration_secs: Option<f64>,
    /// Held but hidden (LC11): a playlist's track whose every copy lies in a library the device has switched off. It plays not, and
    /// the device keeps its file (no deletion was named, T-DC1b-38).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<bool>", optional))]
    pub hidden: bool,
    /// Bytes as the file is; none when the library does not know it.
    pub size: Option<u64>,
    /// Bytes as Cratarr's smaller copy (Opus at 160 kb/s from a lossless file; a lossy file comes as it is).
    pub copy_size: Option<u64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "KeptAnswer"))]
pub struct Answer {
    pub key: String,
    /// The item's key by id where it was kept by a name that now names an artist here (UPG.6, T-NAMES-6): the device rewrites its
    /// item to it. None for one kept by id, or by a name no artist here has (kept, syncing nothing, until one does).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub resolved: Option<String>,
    /// Absent when the item could not be read (gone, or its server down): `error` says why.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub version: Option<String>,
    /// Only when the version changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub tracks: Option<Vec<Track>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub error: Option<String>,
}

impl Answer {
    /// An item not answered, and why: no version, no tracks.
    pub fn refused(key: String, error: impl Into<String>) -> Answer {
        Answer { key, resolved: None, version: None, tracks: None, error: Some(error.into()) }
    }
}

/// The Opus copies' rate (decision 0033): bytes per second.
const COPY_BYTES_PER_SEC: f64 = 160_000.0 / 8.0;

/// What each kept item holds now.
pub async fn ask(app: &App, ask: Ask, acting: &cratarr_core::serve::who::Acting) -> Vec<Answer> {
    let mut out = Vec::with_capacity(ask.items.len());
    for mut item in ask.items {
        let key = item.key();
        // A Bandcamp album is played, never kept on a device (decision 0071).
        if item.source == cratarr_store::bandcamp_ids::SOURCE {
            out.push(Answer::refused(key, cratarr_store::bandcamp_ids::NOT_KEPT));
            continue;
        }
        // Cratarr's own artist kept by a name (0.17's, UPG.6): by the artist the name is (T-NAMES-6), told so the device keeps it by
        // id; a name no artist here has stays kept, syncing nothing, until one does (T-NAMES-8's way).
        let mut resolved = None;
        if item.kind == Kind::Artist && item.source == cratarr_base::source::cratarr::KIND.id && cratarr_library::ids::artist_number(&item.id).is_none() {
            let (cat, name) = (app.library.catalogue().clone(), item.id.clone());
            match cratarr_core::run::spawn_blocking(move || cat.artist_of(&name)).await {
                Ok(Ok(Some(artist))) => {
                    item.id = cratarr_library::ids::artist(artist);
                    resolved = Some(item.key());
                }
                Ok(Ok(None)) => {
                    let tracks = (!ask.versions.contains_key(&key)).then(Vec::new);
                    out.push(Answer { key, resolved: None, version: Some(version_of(&item.source, &[], &[])), tracks, error: None });
                    continue;
                }
                Ok(Err(e)) => tracing::warn!(target: "library", item = %key, reason = %format!("{e:#}"), "a kept artist's name was not read: answered by its name"),
                Err(e) => tracing::warn!(target: "library", item = %key, reason = %e, "a kept artist's name was not read: answered by its name"),
            }
        }
        // A label's crate kept by its word (0.17's `label:<word>`, UPG.10): by the one label of its bare key (`label::one_label`, X8),
        // told so the device keeps it by id; a word no label, or two, have stays as it is (never one of two guessed).
        if item.kind == Kind::Crate && item.source == cratarr_base::source::cratarr::KIND.id
            && let Some(word) = item.id.strip_prefix("label:").filter(|w| cratarr_library::ids::label_number(w).is_none())
        {
            let (cat, word) = (app.library.catalogue().clone(), word.to_string());
            if let Ok(Ok(of_key)) = cratarr_core::run::spawn_blocking(move || cat.labels_of_key(&word)).await
                && let Some(label) = cratarr_domain::label::one_label(&of_key)
            {
                item.id = format!("label:{}", cratarr_library::ids::label(label));
                resolved = Some(item.key());
            }
        }
        match rows_of(app, &item, &ask.without, acting).await {
            Ok((source, rows, shown)) => {
                let ids: Vec<(&str, Option<&str>)> = rows.iter().filter(|r| !r.missing).filter_map(|r| Some((r.id.as_deref()?, r.album_id.as_deref()))).collect();
                let hidden: Vec<&str> = rows.iter().zip(&shown).filter(|(r, shows)| !r.missing && !**shows).filter_map(|(r, _)| r.id.as_deref()).collect();
                let version = version_of(&source, &ids, &hidden);
                let tracks = (resolved.is_some() || ask.versions.get(&key) != Some(&version)).then(|| tracks_of(app.served.as_deref(), &source, &rows, &shown));
                out.push(Answer { key, resolved, version: Some(version), tracks, error: None });
            }
            Err(e) => out.push(Answer { key, resolved, version: None, tracks: None, error: Some(e) }),
        }
    }
    out
}

/// An item's rows in its own order, the source they are of, and which show (empty: every one). A playlist's rows are every line's,
/// those of the libraries switched off marked (LC11: its lines never change, and the device keeps what it holds); a crate's and an
/// artist's are those that show.
async fn rows_of(app: &App, item: &Item, without: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<(String, Vec<PlaylistRow>, Vec<bool>), String> {
    let source = Some(item.source.as_str());
    match item.kind {
        Kind::Album => app.playing.album_view(&item.source, &item.id, acting).await.map(|v| (v.source, of_album(v.rows, &item.id), Vec::new())).map_err(|e| e.to_string()),
        Kind::Playlist => app.playlists.rows_shown(&item.id, source, without, acting).await.map_err(|e| e.to_string()),
        Kind::Crate => {
            let look = cratarr_crates::app::crates::CrateLook { without: without.to_vec(), ..Default::default() };
            app.crates.crate_rows(&cratarr_domain::ids::CrateId::from_raw(item.id.as_str()), source, 0, usize::MAX, &look, acting).await.map(|p| (p.source, p.rows, Vec::new())).map_err(|e| e.to_string())
        }
        // Cratarr's own by its id (UPG.6); another server's by its name.
        Kind::Artist if item.source == cratarr_base::source::cratarr::KIND.id && cratarr_library::ids::artist_number(&item.id).is_some() => {
            app.playing.artist_view(&item.source, "", Some(&item.id), without, acting).await.map(|v| (v.source, v.rows, Vec::new())).map_err(|e| e.to_string())
        }
        Kind::Artist => app.playing.artist_view(&item.source, &item.id, None, without, acting).await.map(|v| (v.source, v.rows, Vec::new())).map_err(|e| e.to_string()),
    }
}

/// A crate's tracks as a device keeps them (SCENARIOS-DC1b CT2, T-DC1b-24): its own rows, then the switch (`without`), every row,
/// each track once, the missing left out. Sync (`/api/kept`) and Download… (offline listening, Export as files) take this one list, so
/// neither stops where the other goes on. The server they are on, and the tracks.
pub async fn crate_tracks(app: &App, id: &str, source: &str, without: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<(String, Vec<Track>), String> {
    let item = Item { kind: Kind::Crate, source: source.to_string(), id: id.to_string() };
    let (source, rows, shown) = rows_of(app, &item, without, acting).await?;
    let tracks = tracks_of(app.served.as_deref(), &source, &rows, &shown);
    Ok((source, tracks))
}

/// An album's rows, each of it: a record's view leaves a row's album out, and the device then knew no album of a track kept
/// with it (0.16.0 on the tablet, 2026-11-08: Available offline left out a synced album, its tracks' `album_id` null).
fn of_album(mut rows: Vec<PlaylistRow>, album: &str) -> Vec<PlaylistRow> {
    for r in &mut rows {
        r.album_id.get_or_insert_with(|| album.to_string());
    }
    rows
}

/// An item's version: its tracks and their albums (a track whose album becomes known is told to the app again), and those held but
/// hidden (LC11: a switch is told to the device; with none hidden, the version is as before).
fn version_of(source: &str, ids: &[(&str, Option<&str>)], hidden: &[&str]) -> String {
    let mut h = DefaultHasher::new();
    source.hash(&mut h);
    ids.hash(&mut h);
    if !hidden.is_empty() {
        hidden.hash(&mut h);
    }
    format!("{:016x}", h.finish())
}

/// The rows the app can download (in the library, not missing), each once, with their sizes from Cratarr's own library; those
/// `shown` says don't show marked hidden (empty: every one shows).
/// `served`: Cratarr's own server, as App holds it (its tracks' sizes and formats).
fn tracks_of(served: Option<&cratarr_served::serve::Serve>, source: &str, rows: &[PlaylistRow], shown: &[bool]) -> Vec<Track> {
    let sizes = sizes_of(served, rows.iter().filter_map(|r| r.id.as_deref()));
    let mut seen = std::collections::HashSet::new();
    rows.iter()
        .zip(shown.iter().copied().chain(std::iter::repeat(true)))
        .filter(|(r, _)| !r.missing)
        .filter_map(|(r, shows)| {
            let id = r.id.clone()?;
            if !seen.insert(id.clone()) {
                return None;
            }
            let (size, lossless) = sizes.get(&id).copied().map_or((None, false), |(s, l)| (Some(s), l));
            let copy_size = if lossless { r.duration_secs.map(|d| (d * COPY_BYTES_PER_SEC) as u64) } else { size };
            Some(Track {
                source: source.to_string(),
                id,
                name: r.name.clone(),
                artist: r.artist.clone(),
                album: r.album.clone(),
                album_id: r.album_id.clone(),
                album_type: r.album_type.clone(),
                album_secondary: r.album_secondary.clone(),
                duration_secs: r.duration_secs,
                hidden: !shows,
                size,
                copy_size,
            })
        })
        .collect()
}

/// Each song's size and whether it is lossless (its copy is then Opus), from Cratarr's own library; songs of another
/// source are not there and get none.
fn sizes_of<'a>(served: Option<&cratarr_served::serve::Serve>, ids: impl Iterator<Item = &'a str>) -> HashMap<String, (u64, bool)> {
    let mut out = HashMap::new();
    let Some(served) = served else { return out };
    // SE1: a read, on the library's reader (its bare writer is the store's own).
    let Ok(db) = served.library.reader() else { return out };
    let Ok(mut st) = db.prepare_cached("SELECT size, suffix, kbps FROM songs WHERE id = ?1") else { return out };
    for id in ids {
        let row: rusqlite::Result<(i64, Option<String>, Option<i64>)> = st.query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)));
        if let Ok((size, suffix, kbps)) = row {
            out.insert(id.to_string(), (size.max(0) as u64, lossless(suffix.as_deref(), kbps)));
        }
    }
    out
}

/// A lossless file, whose copy is Opus: by the one rule (`cratarr_domain::words::lossless`), its format read from its
/// extension.
fn lossless(suffix: Option<&str>, kbps: Option<i64>) -> bool {
    suffix.and_then(cratarr_domain::words::format_of_suffix).is_some_and(|f| cratarr_domain::words::lossless(f, kbps))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_versions_and_what_counts_as_lossless() {
        let item: Item = serde_json::from_str(r#"{"kind":"crate","source":"cratarr","id":"c1"}"#).unwrap();
        assert_eq!(item.key(), "crate:cratarr/c1");
        let (a, b) = (("a", None), ("b", Some("al-1")));
        assert_eq!(version_of("cratarr", &[a, b], &[]), version_of("cratarr", &[a, b], &[]));
        assert_ne!(version_of("cratarr", &[a, b], &[]), version_of("cratarr", &[b, a], &[]), "the order counts (a cap keeps the first)");
        assert_ne!(version_of("cratarr", &[a, b], &[]), version_of("cratarr", &[a, ("b", None)], &[]), "an album found is told again");
        assert_ne!(version_of("cratarr", &[a, b], &[]), version_of("cratarr", &[a, b], &["b"]), "a track held but hidden is told (LC11)");
        assert!(lossless(Some("FLAC"), None) && lossless(Some("m4a"), Some(900)) && !lossless(Some("m4a"), Some(256)) && !lossless(Some("mp3"), Some(320)));
    }

    #[test]
    fn an_albums_tracks_are_each_of_that_album() {
        let row = |id: &str, album: Option<&str>| PlaylistRow { id: Some(id.into()), album_id: album.map(String::from), ..Default::default() };
        let rows = of_album(vec![row("tr-1", None), row("tr-2", Some("al-9"))], "al-7");
        let albums: Vec<Option<&str>> = rows.iter().map(|r| r.album_id.as_deref()).collect();
        assert_eq!(albums, [Some("al-7"), Some("al-9")], "named where the view left it out, never over what it said");
        let t = tracks_of(None, "cratarr", &rows, &[]);
        assert_eq!(t[0].album_id.as_deref(), Some("al-7"), "told to the device so");
    }

    #[test]
    fn tracks_once_each_without_the_missing_and_their_copy_size() {
        let row = |id: &str, missing: bool| PlaylistRow { id: Some(id.into()), missing, duration_secs: Some(100.0), ..Default::default() };
        let t = tracks_of(None, "other", &[row("a", false), row("b", true), row("a", false), row("c", false)], &[]);
        assert_eq!(t.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a", "c"]);
        // Not in Cratarr's own library (no instance in tests): no sizes known.
        assert_eq!((t[0].size, t[0].copy_size), (None, None));
    }
}
