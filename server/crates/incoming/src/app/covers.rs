//! Change cover (0.9.5, the owner: not happy with an album's cover, look up others and choose one): an album's cover
//! candidates (its Discogs master's and some of its releases', the Cover Art Archive's), and the one chosen kept as the record's
//! chosen cover in Cratarr's own store (0.18, the owner, 2026-11-20 21:42: "Cover in the database"; COU.11): a command on the one
//! path (`PickCover`), its Undo the cover shown before; no file written (writing into and beside files is 0.19's). "Before
//! adding"'s cover is kept the same way, as an entry of the sheet's own run (`fetched`, `keep_picked`, `undo_picked`; the owner,
//! 2026-12-16: "Keep it in the store", "One run, one Undo"). What remains of the 0.17 writer (`write_kept`, `undo_kept`) serves
//! the Undo of the cover runs written before 0.19.6. Cratarr's own library only: the albums whose files it holds.

use cratarr_domain::ids::FolderKey;
use cratarr_domain::ids::AccountId;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

/// The most of an image's bytes taken: a FLAC's picture holds at most 16 MiB, and every track carries it.
const MOST_BYTES: usize = 12 * 1024 * 1024;
/// Discogs releases of the master looked at for their own images.
const RELEASES: usize = 6;
/// A look's candidates kept this long, so the page asking again right after gets them at once.
const LOOKED: Duration = Duration::from_secs(10 * 60);
/// The look's steps, as the page shows them ("Discogs · 3 of 7").
const MUSICBRAINZ: &str = "MusicBrainz";
const ARCHIVE: &str = "Cover Art Archive";
const DISCOGS: &str = "Discogs";

/// One cover to choose from.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export, rename = "CoverCandidate"))]
pub struct Candidate {
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// `discogs` or `coverartarchive`.
    pub from: &'static str,
    /// What it is: "Master", "CD · Germany · 2012", "Front".
    pub what: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export, rename = "CoverCurrent"))]
pub struct Current {
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export, rename = "AlbumCovers"))]
pub struct Covers {
    pub current: Option<Current>,
    pub candidates: Vec<Candidate>,
}

/// A library album's place and names: its folder, its MusicBrainz release, artist and name.
struct Place {
    dir: PathBuf,
    release: Option<String>,
    artist: String,
    name: String,
}

fn place(served: &cratarr_served::serve::Serve, album: &str) -> Result<Place> {
    let (release, artist, name) = served.library.album_names(album)?.context("No such album in Cratarr's own library")?;
    let copy = served.library.row_copy(album)?.context("No such album in Cratarr's own library")?;
    let root = served.library.roots().into_iter().find(|(f, _)| *f == copy.folder).map(|(_, r)| r).context("Its library is not there")?;
    Ok(Place { dir: Path::new(&root).join(copy.dir), release: release.filter(|r| cratarr_store::userdata::is_mbid(r)), artist, name })
}

/// One copy of a record, as a cover goes to it: its folder, and its files.
pub(super) struct CopyAt {
    pub dir: PathBuf,
    tracks: Vec<PathBuf>,
}

/// What a cover goes to: every copy of a record, the copy that plays first, or the copy at (catalogue folder, folder in it)
/// alone. Its files are the library's, not what lies in its folder: `dir` is only what they share, and can be a parent of
/// other records.
pub(super) fn copies(served: &cratarr_served::serve::Serve, album: &str, at: Option<&(i64, String)>) -> Result<Vec<CopyAt>> {
    let roots = served.library.roots();
    let row = served.library.row_copy(album)?;
    let files = served.library.files_of_record(album)?;
    let mut all = served.library.copies_of(album)?;
    all.retain(|c| at.is_none_or(|(folder, dir)| c.folder == FolderKey::of_row(*folder) && c.dir == *dir));
    all.sort_by_key(|c| row.as_ref() != Some(c));
    all.into_iter()
        .map(|c| {
            let root = Path::new(&roots.iter().find(|(f, _)| *f == c.folder).context("Its library is not there")?.1).to_path_buf();
            let prefix = format!("{}/", c.dir);
            let tracks = files.iter().filter(|f| f.1 == c.folder.number() && (c.dir.is_empty() || f.2.starts_with(&prefix))).map(|f| root.join(&f.2)).collect();
            Ok(CopyAt { dir: root.join(&c.dir), tracks })
        })
        .collect()
}

/// What a look tells as it goes, and asks: where it is (its step's name, how many done, of how many where known), the
/// covers found so far (0.9.6, the owner: they show as they come), and whether to stop (a cover picked).
struct Watch<'a> {
    progress: &'a (dyn Fn(&str, u64, Option<u64>) + Send + Sync),
    found: &'a (dyn Fn(&Covers) + Send + Sync),
    stop: &'a (dyn Fn() -> bool + Send + Sync),
}

fn looked() -> &'static Mutex<HashMap<String, (Instant, Vec<Candidate>)>> {
    static LOOKED_LIST: OnceLock<Mutex<HashMap<String, (Instant, Vec<Candidate>)>>> = OnceLock::new();
    LOOKED_LIST.get_or_init(Default::default)
}

/// An album's covers to choose from, and its own (Cratarr's own library: `cratarr` albums): a look's just made, else
/// looked for now.
pub async fn candidates(served: &std::sync::Arc<cratarr_served::serve::Serve>, album: &str, by: cratarr_outside::app::outside::By) -> Result<Covers> {
    look(served, album, &Watch { progress: &|_, _, _| {}, found: &|_| {}, stop: &|| false }, by).await
}

/// Looks for an album's covers as a task (0.9.6, the owner: Change cover's wait as Discover's, with its progress);
/// the task's result is `Covers`, as `GET …/covers` gives them, and while it runs the covers found so far. Stopped
/// (`DELETE /api/tasks/{id}`), it ends before its next outside call with what it found. A look running for the album is
/// that one.
pub fn start(served: std::sync::Arc<cratarr_served::serve::Serve>, account: &str, album: &str) -> Result<cratarr_runner::Task, String> {
    let kind = format!("covers:{album}");
    if let Some(t) = cratarr_runner::runner().of(account).into_iter().find(|t| t.kind == kind && t.finished.is_none()) {
        return Ok(t);
    }
    let (a, outside) = (album.to_string(), served.outside());
    cratarr_runner::spawn(&kind, account, false, move |h| async move {
        // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
        let by = cratarr_outside::app::outside::By::job(&outside, h.job());
        let (h1, h2, h3) = (h.clone(), h.clone(), h);
        let progress = move |name: &str, done: u64, total: Option<u64>| h1.step(name, done, total);
        let found = move |c: &Covers| h2.found(c);
        let stop = move || h3.stopped();
        look(&served, &a, &Watch { progress: &progress, found: &found, stop: &stop }, by).await
    })
}

/// The look: the album's release group from MusicBrainz, then the Cover Art Archive and Discogs side by side.
async fn look(served: &std::sync::Arc<cratarr_served::serve::Serve>, album: &str, w: &Watch<'_>, by: cratarr_outside::app::outside::By) -> Result<Covers> {
    let progress = w.progress;
    let (s, a) = (served.clone(), album.to_string());
    let p = cratarr_core::run::spawn_blocking(move || place(&s, &a)).await??;
    let current = cratarr_media::serve::art::cover_file(&p.dir).map(|file| {
        let (width, height) = image::image_dimensions(&file).map_or((None, None), |(w, h)| (Some(w), Some(h)));
        Current { url: format!("/api/albums/{}/{album}/cover", cratarr_base::source::cratarr::KIND.id), width, height }
    });
    let kept = looked().lock().unwrap_or_else(|e| e.into_inner()).get(album).filter(|(at, _)| at.elapsed() < LOOKED).map(|(_, c)| c.clone());
    if let Some(candidates) = kept {
        return Ok(Covers { current, candidates });
    }
    progress(MUSICBRAINZ, 0, Some(1));
    let rg = match &p.release {
        Some(r) => cratarr_records::app::discogs::release_group_of(served, r, by.clone()).await.unwrap_or_default(),
        None => None,
    };
    progress(MUSICBRAINZ, 1, Some(1));
    // What each source found so far, told as one list (the Archive's first, as in the end).
    let lists = Mutex::new([Vec::<Candidate>::new(), Vec::new()]);
    let got = |source: usize, more: Vec<Candidate>| {
        if more.is_empty() {
            return;
        }
        let mut l = lists.lock().unwrap_or_else(|e| e.into_inner());
        l[source].extend(more);
        (w.found)(&Covers { current: current.clone(), candidates: one_list(l[0].iter().chain(&l[1]).cloned()) });
    };
    // Each source's count; the step shown is Discogs' while it runs (the longer), else the Archive's.
    let counts = Mutex::new([(false, 0u64, None::<u64>); 2]);
    let tell = |source: usize, done: bool, n: u64, total: Option<u64>| {
        let mut c = counts.lock().unwrap_or_else(|e| e.into_inner());
        c[source] = (done, n, total);
        let (name, (_, n, total)) = if !c[1].0 { (DISCOGS, c[1]) } else { (ARCHIVE, c[0]) };
        progress(name, n, total);
    };
    let (archive_told, discogs_told) = (|n, t| tell(0, n == t, n, Some(t)), |n, t| tell(1, false, n, t));
    let (archive_got, discogs_got) = (|more| got(0, more), |more| got(1, more));
    tokio::join!(archive(p.release.as_deref(), rg.as_deref(), &archive_told, &archive_got, w.stop, by.clone()), async {
        discogs(&cratarr_records::app::discogs::Discogs::of(served), rg.as_deref(), &p.artist, &p.name, &discogs_told, &discogs_got, w.stop, by).await;
        tell(1, true, 0, None);
    });
    let out = {
        let l = lists.lock().unwrap_or_else(|e| e.into_inner());
        one_list(l[0].iter().chain(&l[1]).cloned())
    };
    // Stopped part-way: not kept as the album's whole list.
    if (w.stop)() {
        return Ok(Covers { current, candidates: out });
    }
    let mut kept = looked().lock().unwrap_or_else(|e| e.into_inner());
    kept.retain(|_, (at, _)| at.elapsed() < LOOKED);
    kept.insert(album.to_string(), (Instant::now(), out.clone()));
    Ok(Covers { current, candidates: out })
}

/// Candidates once each, in their order.
fn one_list(all: impl Iterator<Item = Candidate>) -> Vec<Candidate> {
    let mut seen = std::collections::HashSet::new();
    all.filter(|c| seen.insert(c.url.clone())).collect()
}

/// The Cover Art Archive's: the release's and its release group's (`tell`: read, of how many; `got`: each one's, as
/// read; `stop`: asked before each).
async fn archive(
    release: Option<&str>,
    rg: Option<&str>,
    tell: &(dyn Fn(u64, u64) + Sync),
    got: &(dyn Fn(Vec<Candidate>) + Sync),
    stop: &(dyn Fn() -> bool + Send + Sync),
    by: cratarr_outside::app::outside::By,
) {
    let asked: Vec<String> = [release.map(|r| format!("release/{r}")), rg.map(|g| format!("release-group/{g}"))].into_iter().flatten().collect();
    let total = asked.len() as u64;
    tell(0, total);
    for (n, what) in asked.iter().enumerate() {
        if stop() {
            break;
        }
        let mut out = Vec::new();
        // For someone (an album's cover sheet), through the outside sources' gate (OS1).
        if let Ok(r) = cratarr_outside::app::outside::ask(cratarr_outside::app::outside::Source::CoverArtArchive, by.clone(), |c| c.get(format!("https://coverartarchive.org/{what}"))).await
            && r.status().is_success()
            && let Ok(v) = r.json::<serde_json::Value>().await
        {
            for i in v["images"].as_array().into_iter().flatten() {
                // Its 1200 px JPEG where the Archive has one: the original upload can be a PNG of many MB, and every
                // track carries the cover (seen on the sim, 2026-10-26: 8 MB in each track).
                let picked = i["thumbnails"]["1200"].as_str().or(i["thumbnails"]["large"].as_str()).or(i["image"].as_str());
                let Some(url) = picked.map(|u| u.replace("http://", "https://")) else { continue };
                let types: Vec<&str> = i["types"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).collect();
                out.push(Candidate { url, width: None, height: None, from: "coverartarchive", what: if types.is_empty() { "Image".into() } else { types.join(" · ") } });
            }
        }
        got(out);
        tell(n as u64 + 1, total);
    }
}

/// Discogs': the master's, then some of its releases' own (`tell`: read, of how many once known: the master and its
/// releases; `got`: each one's, as read; `stop`: asked before each call, so the calls not made leave Discogs' pace to
/// the next look).
async fn discogs(
    dc: &cratarr_records::app::discogs::Discogs,
    rg: Option<&str>,
    artist: &str,
    name: &str,
    tell: &(dyn Fn(u64, Option<u64>) + Sync),
    got: &(dyn Fn(Vec<Candidate>) + Sync),
    stop: &(dyn Fn() -> bool + Send + Sync),
    by: cratarr_outside::app::outside::By,
) {
    tell(0, None);
    if stop() {
        return;
    }
    let Ok(Some(id)) = cratarr_records::app::discogs::master_of(dc, rg, artist, name, by.clone()).await else { return };
    if stop() {
        return;
    }
    let mut main = None;
    if let Ok(Some(m)) = cratarr_records::app::discogs::master(dc, id, by.clone()).await {
        main = m.main_release;
        got(m.images.into_iter().map(|i| Candidate { url: i.url, width: i.width, height: i.height, from: "discogs", what: "Master".into() }).collect());
    }
    tell(1, None);
    if stop() {
        return;
    }
    let releases = cratarr_records::app::discogs::versions(dc, id, main, RELEASES, by.clone()).await.unwrap_or_default();
    let total = Some(1 + releases.len() as u64);
    tell(1, total);
    for (n, (release, what)) in releases.into_iter().enumerate() {
        if stop() {
            return;
        }
        let images = cratarr_records::app::discogs::release_images(dc, release, by.clone()).await.unwrap_or_default();
        got(images.into_iter().map(|i| Candidate { url: i.url, width: i.width, height: i.height, from: "discogs", what: what.clone() }).collect());
        tell(2 + n as u64, total);
    }
}

/// The candidates' own hosts: their pictures fetched on the candidates' reach (`fetch`). Change cover takes any other address as an
/// administrator's own (`choose`, `reach::address`).
fn allowed(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else { return false };
    let host = u.host_str().unwrap_or_default().to_ascii_lowercase();
    u.scheme() == "https" && ["coverartarchive.org", "archive.org", "i.discogs.com", "img.discogs.com"].iter().any(|h| host == *h || host.ends_with(&format!(".{h}")))
}

/// What Undo needs of one copy, kept before anything changes (written ahead).
#[derive(Debug, Serialize, Deserialize)]
struct Kept {
    dir: PathBuf,
    /// The copy's tracks: what the picture goes inside.
    tracks: Vec<PathBuf>,
    /// The old cover file's name (its bytes beside, as `old-file`), where there was one.
    old_file: Option<String>,
    /// The old picture inside the first track (its bytes beside, as `old-inside`), where there was one.
    old_inside: Option<String>,
    /// The new cover file's name.
    new_file: String,
    /// The new picture's type (its bytes beside, as `new`).
    #[serde(default)]
    new_mime: Option<String>,
}

fn kept_dir(served: &cratarr_served::serve::Serve, id: &str) -> Result<PathBuf> {
    let data = served.data_dir.clone().context("Cratarr's data folder is needed")?;
    Ok(Path::new(&data).join("cover-undo").join(id))
}

/// The image at `url` (one of its candidates' hosts), fetched.
async fn fetch(url: &str, by: cratarr_outside::app::outside::By) -> Result<Vec<u8>> {
    if !allowed(url) {
        bail!("That image is not one of the album's covers to choose from");
    }
    let r = cratarr_outside::app::outside::picture(cratarr_outside::app::outside::Image::Cover, by, |c| c.get(url).timeout(Duration::from_secs(60))).await?.error_for_status()?;
    if r.content_length().is_some_and(|n| n as usize > MOST_BYTES) {
        bail!("That image is too large");
    }
    // An image, read in pieces and cut at the cap (O1, Y11): a longer one is refused, never held whole.
    cratarr_store::app::reach::read_image(r, MOST_BYTES).await.context("That image could not be read")
}

/// An administrator's own picture (0.9.6, the owner: Upload cover, for everyone), kept as it was sent (JPEG, PNG or
/// WebP).
fn uploaded(data: &[u8]) -> Result<()> {
    if data.len() > MOST_BYTES {
        bail!("That picture is too large (at most {} MB)", MOST_BYTES / (1024 * 1024));
    }
    if !matches!(cratarr_media::serve::art::sniff(data), "image/png" | "image/webp") && !data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        bail!("Upload a JPEG, PNG or WebP picture");
    }
    Ok(())
}

/// A picture as a run, as 0.17's Change cover made one: one file of the run a copy, each said as it stands now. What a 0.17 run's
/// Undo reads back (COU.20) has this shape; no route makes one in 0.18 (COU.11: the chosen cover is kept in Cratarr's store). Blocking.
pub fn proposal(served: &cratarr_served::serve::Serve, album: &str, data: &[u8], from: &str) -> Result<cratarr_base::app::file_runs_base::Proposal> {
    let (_, artist, title) = served.library.album_names(album)?.context("No such album in Cratarr's own library")?;
    let (kept, said) = prepare(served, &copies(served, album, None)?, data)?;
    let files = kept
        .into_iter()
        .map(|(dir, keep)| cratarr_store::journal::FileWrite {
            album: album.to_string(),
            before: vec![("cover".into(), vec![cratarr_media::serve::art::cover_file(&dir).map_or("none".to_string(), |_| "its cover".to_string())])],
            after: vec![("cover".into(), vec![said.clone()])],
            from: vec![("cover".into(), from.into())],
            path: dir,
            track: None,
            undone: false,
            whole: Some(cratarr_store::journal::Whole { op: "cover".into(), ms: None, kept: Some(keep), planned: String::new(), wrote: None }),
        })
        .collect();
    Ok(cratarr_base::app::file_runs_base::Proposal { kind: "cover".into(), title: format!("Cover · {title}"), records: vec![cratarr_store::journal::RunRecord { album: album.to_string(), title, artist }], files, failed: Vec::new() })
}

/// A run's entry that keeps a record's chosen cover in Cratarr's store ("Before adding"'s cover): nothing written into or
/// beside a file.
pub const PICK: &str = "pick";

/// What a run's pick keeps beside its picture (`new`): its record, its source, and the chosen cover it set aside (by source and
/// when, its bytes kept as a candidate), what its Undo puts back.
#[derive(Debug, Serialize, Deserialize)]
struct Picked {
    record: i64,
    source: String,
    before: Option<(String, i64)>,
}

/// "Before adding"'s cover, ticked: the picture at `url` (one of its candidates' hosts) fetched once and kept beside the journal
/// for its run to keep in the store (`keep_picked`): where it is kept, and the picture as the sheet says it ("1200×1200 JPEG").
pub async fn fetched(served: &std::sync::Arc<cratarr_served::serve::Serve>, album: &str, url: &str, by: cratarr_outside::app::outside::By) -> Result<(PathBuf, String)> {
    let record = cratarr_library::ids::record_number(album).context("No such album in Cratarr's own library")?;
    let source = if url.contains("discogs.com") { "discogs" } else { "coverartarchive" };
    let data = fetch(url, by).await?;
    let served = served.clone();
    cratarr_core::run::spawn_blocking(move || -> Result<(PathBuf, String)> {
        let (_, ext) = kind_of(&data)?;
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_millis();
        let keep = kept_dir(&served, &format!("{at}-pick-{record}"))?;
        std::fs::create_dir_all(&keep)?;
        std::fs::write(keep.join("new"), &data)?;
        std::fs::write(keep.join("picked.json"), serde_json::to_vec(&Picked { record, source: source.to_string(), before: None })?)?;
        Ok((keep, said(&data, ext)))
    })
    .await?
}

/// A run's pick (`fetched`) kept as its record's chosen cover, as Change cover keeps one: the cover it sets aside noted beside it
/// first, then `noted` given the pick's print (the run's entry holds all its Undo needs before the store changes), then kept, the
/// run its own (`run`: its id, who wrote it). Blocking.
pub fn keep_picked(served: &cratarr_served::serve::Serve, keep: &Path, run: (Option<i64>, Option<&str>), noted: impl FnOnce(&str)) -> Result<()> {
    let mut picked: Picked = serde_json::from_slice(&std::fs::read(keep.join("picked.json")).context("The picture is no longer kept")?)?;
    let bytes = std::fs::read(keep.join("new")).context("The picture is no longer kept")?;
    picked.before = served.catalogue().kept_cover(picked.record)?.filter(cratarr_store::catalogue::covers::Cover::chosen).map(|b| (b.source, b.at));
    std::fs::write(keep.join("picked.json"), serde_json::to_vec(&picked)?)?;
    let cover = cratarr_store::catalogue::covers::Cover {
        mime: cratarr_media::serve::art::sniff(&bytes).to_string(),
        bytes,
        source: picked.source,
        who: run.1.filter(|a| !a.is_empty()).map(AccountId::from_raw),
        at: cratarr_store::app::moment::now_secs(),
        how: cratarr_store::catalogue::covers::HAND.to_string(),
        run: run.0,
        change: None,
    };
    noted(&cover.print());
    set_cover(served, picked.record, Some(cover))
}

/// A run's pick undone with its run: the cover shown before back (a candidate set aside, or none), where the store still holds
/// the pick as the run kept it (`wrote`, its print); else "changed since", nothing changed (0092's Undo). Blocking.
pub fn undo_picked(served: &cratarr_served::serve::Serve, keep: &Path, wrote: Option<&str>) -> Result<()> {
    let picked: Picked = serde_json::from_slice(&std::fs::read(keep.join("picked.json")).context("Its cover before is no longer kept")?)?;
    let cat = served.catalogue();
    let now = cat.kept_cover(picked.record)?.filter(cratarr_store::catalogue::covers::Cover::chosen);
    if wrote.is_none() || now.as_ref().map(cratarr_store::catalogue::covers::Cover::print).as_deref() != wrote {
        bail!("changed since it was written");
    }
    let back = match &picked.before {
        Some((source, at)) => Some(cat.candidate_cover(picked.record, source, *at)?.context("Its cover before is no longer kept")?),
        None => None,
    };
    set_cover(served, picked.record, back)
}

/// A picture as the sheet says it ("1200×1200 JPEG"), its file's extension given.
fn said(data: &[u8], ext: &str) -> String {
    let size = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok());
    let kind = ext.to_uppercase().replace("JPG", "JPEG");
    size.map_or(kind.clone(), |(w, h)| format!("{w}×{h} {kind}"))
}

/// A picture's type and its cover file's extension; refused where it is no image Cratarr can use (its header read
/// only: nothing is decoded).
fn kind_of(data: &[u8]) -> Result<(&'static str, &'static str)> {
    if image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format()?.into_dimensions().is_err() {
        bail!("That is not an image Cratarr can use");
    }
    let mime = cratarr_media::serve::art::sniff(data);
    let ext = match mime {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => bail!("That is not an image Cratarr can use"),
    };
    Ok((mime, ext))
}

/// The new picture kept for each copy, ready to be written (nothing changed yet): each one's folder with where it is kept,
/// and the picture as the sheet says it ("1200×1200 JPEG"). Each copy its own: a `Kept` holds that copy's old pictures, and
/// goes when its Undo is done. Blocking.
fn prepare(served: &cratarr_served::serve::Serve, copies: &[CopyAt], data: &[u8]) -> Result<(Vec<(PathBuf, PathBuf)>, String)> {
    let (mime, ext) = kind_of(data)?;
    if copies.is_empty() {
        bail!("No such album in Cratarr's own library");
    }
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_millis();
    let mut out = Vec::new();
    for (n, copy) in copies.iter().enumerate() {
        let keep = kept_dir(served, &format!("{at}-{n}"))?;
        std::fs::create_dir_all(&keep)?;
        std::fs::write(keep.join("new"), data)?;
        let kept = Kept { dir: copy.dir.clone(), tracks: copy.tracks.clone(), old_file: None, old_inside: None, new_file: format!("cover.{ext}"), new_mime: Some(mime.to_string()) };
        std::fs::write(keep.join("kept.json"), serde_json::to_vec(&kept)?)?;
        out.push((copy.dir.clone(), keep));
    }
    Ok((out, said(data, ext)))
}

/// The picture kept in `keep` (`prepare`) written into its copy: the old pictures kept first (written ahead), then the old cover file
/// out, the new one beside the tracks and inside each; the tracks read again. `ready` comes between the two: from there on
/// `undo_kept` puts it all back, however far this gets, and before there it would take the tracks' pictures out. Blocking.
pub fn write_kept(turn: &cratarr_gate::turn::Turn, served: Option<&cratarr_served::serve::Serve>, keep: &Path, ready: impl FnOnce()) -> Result<()> {
    let mut kept: Kept = serde_json::from_slice(&std::fs::read(keep.join("kept.json")).context("The picture is no longer kept")?)?;
    let data = std::fs::read(keep.join("new"))?;
    let mime = kept.new_mime.clone().unwrap_or_else(|| cratarr_media::serve::art::sniff(&data).to_string());
    let old_file = cratarr_media::serve::art::cover_file(&kept.dir);
    if let Some(f) = &old_file {
        std::fs::copy(f, keep.join("old-file"))?;
    }
    let tracks = kept.tracks.clone();
    let old_inside = tracks.iter().find_map(|t| cratarr_media::serve::art::embedded(t));
    if let Some((_, bytes)) = &old_inside {
        std::fs::write(keep.join("old-inside"), bytes)?;
    }
    kept.old_file = old_file.as_ref().and_then(|f| f.file_name()).map(|n| n.to_string_lossy().into_owned());
    kept.old_inside = old_inside.map(|(m, _)| m);
    std::fs::write(keep.join("kept.json"), serde_json::to_vec(&kept)?)?;
    ready();
    if let Some(f) = &old_file {
        std::fs::remove_file(f)?;
    }
    cratarr_gate::covers_inside::write_file(turn, &kept.dir.join(&kept.new_file), &data)?;
    for (t, why) in &cratarr_gate::covers_inside::replace(turn, &tracks, Some((&data, mime.as_str()))) {
        tracing::warn!("covers: {} kept its old picture: {why}", t.display());
    }
    if let Some(served) = served {
        served.reread(cratarr_core::run::job::ByHand::hand_edit().into(), &tracks);
    }
    Ok(())
}

/// A cover change put back from what `write_kept` kept, in its copy's folder where it is now (`dir`, as the Undo loop finds it:
/// CU17, a Change folder since). Only what still holds what the run wrote (decision 0092): its cover file out, the old one back,
/// its tracks given their old picture. A file changed since is left as it is and said ("changed since it was written"), what the
/// change kept kept for its Undo again. Blocking.
pub fn undo_kept(turn: &cratarr_gate::turn::Turn, served: Option<&cratarr_served::serve::Serve>, keep: &Path, dir: &Path) -> Result<()> {
    let kept: Kept = serde_json::from_slice(&std::fs::read(keep.join("kept.json")).context("That cover change can no longer be undone")?)?;
    let new = std::fs::read(keep.join("new")).context("That cover change can no longer be undone")?;
    let old = match &kept.old_inside {
        Some(mime) => Some((std::fs::read(keep.join("old-inside"))?, mime.clone())),
        None => None,
    };
    let file_back = cover_file_back(turn, served, &kept, keep, dir)?;
    let (tracks, since) = tracks_written(&kept, dir, &new, old.as_ref().map(|(b, _)| b.as_slice()));
    for (t, why) in cratarr_gate::covers_inside::replace(turn, &tracks, old.as_ref().map(|(b, m)| (b.as_slice(), m.as_str()))) {
        tracing::warn!("covers: {} not given its old picture back: {why}", t.display());
    }
    if let Some(served) = served {
        served.reread(cratarr_core::run::job::ByHand::hand_edit().into(), &tracks);
    }
    if !file_back || since {
        bail!("changed since it was written");
    }
    std::fs::remove_dir_all(keep).ok();
    Ok(())
}

/// The copy's cover file put back in `dir`, told by its print (`journal::print`): the run's out (`cover_out`) where it still holds
/// what the run wrote, and the old one back under its name where that is free. False where either changed since: left as it is.
/// The old one back already (an Undo cut short) is as before.
fn cover_file_back(turn: &cratarr_gate::turn::Turn, served: Option<&cratarr_served::serve::Serve>, kept: &Kept, keep: &Path, dir: &Path) -> Result<bool> {
    let written = dir.join(&kept.new_file);
    let old = match &kept.old_file {
        Some(name) => Some((dir.join(name), cratarr_store::journal::print(&keep.join("old-file"))?)),
        None => None,
    };
    let new = cratarr_store::journal::print(&keep.join("new"))?;
    match print_at(&written)? {
        Some(p) if p == new => cover_out(turn, served, &written)?,
        Some(p) => return Ok(old.is_some_and(|(at, before)| at == written && p == before)),
        None => {}
    }
    let Some((at, before)) = old else { return Ok(true) };
    match print_at(&at)? {
        Some(p) => Ok(p == before),
        None => {
            std::fs::copy(keep.join("old-file"), &at)?;
            Ok(true)
        }
    }
}

/// The run's own cover file out of its folder: into its library's trash (decision 0092: deletes into the trash), removed where no
/// library holds it.
fn cover_out(turn: &cratarr_gate::turn::Turn, served: Option<&cratarr_served::serve::Serve>, file: &Path) -> Result<()> {
    let held = served.and_then(|s| {
        let cat = s.catalogue();
        let (folder, rel) = cat.place_of_path(file)?;
        Some((cat.folders().get(cratarr_domain::ids::FolderKey::of_row(folder))?.clone(), rel))
    });
    match held {
        Some((root, rel)) => cratarr_gate::trash::trash_file(turn, &root, &rel, cratarr_store::app::moment::now_secs()).map(|_| ()),
        None => Ok(std::fs::remove_file(file)?),
    }
}

/// The copy's tracks that still hold the picture the run wrote, where they are now (under `dir`), and whether one changed since:
/// another picture in it, none where it had one, or gone. One holding its old picture is as before; one no picture goes inside
/// (`covers_inside::carries`) the run never wrote.
fn tracks_written(kept: &Kept, dir: &Path, new: &[u8], old: Option<&[u8]>) -> (Vec<PathBuf>, bool) {
    let mut written = Vec::new();
    let mut since = false;
    for t in kept.tracks.iter().map(|t| t.strip_prefix(&kept.dir).map_or_else(|_| t.clone(), |rel| dir.join(rel))) {
        if !cratarr_gate::covers_inside::carries(&t) {
            continue;
        }
        match t.is_file().then(|| cratarr_media::serve::art::embedded(&t).map(|(_, b)| b)) {
            Some(Some(b)) if b == new => written.push(t),
            Some(b) if b.as_deref() == old => {}
            _ => since = true,
        }
    }
    (written, since)
}

/// A file's print (`journal::print`); none where it is not there.
fn print_at(path: &Path) -> Result<Option<String>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    cratarr_store::journal::print(path).map(Some)
}

/// Change cover on the one path (SCENARIOS-COUPLING COU.11, FA14; the owner, 2026-11-20 21:42: "Cover in the database"; GF's kind
/// `cover`): the picture kept as the record's chosen cover in Cratarr's store, its bytes, source, who and when, a hand fact;
/// nothing written into or beside a file (GEN.58). Reset (`picture` none) lets the choice go, and the files' picture shows again.
/// Its Undo gives back the cover shown before. An administrators' command, `decide()`'s Change cover right.
pub struct PickCover {
    pub serve: std::sync::Arc<cratarr_served::serve::Serve>,
    pub record: i64,
    /// The picture (its bytes) and its source (`upload`, `address`, `coverartarchive`, `discogs`); none: Reset.
    pub picture: Option<(Vec<u8>, String)>,
}

impl PickCover {
    /// A candidate's picture (`url`, one of its hosts), fetched: what Change cover's choice keeps.
    pub async fn chosen(serve: std::sync::Arc<cratarr_served::serve::Serve>, record: i64, url: &str, by: cratarr_outside::app::outside::By) -> Result<Self> {
        let source = if url.contains("discogs.com") { "discogs" } else { "coverartarchive" };
        let bytes = fetch(url, by).await?;
        kind_of(&bytes)?;
        Ok(Self { serve, record, picture: Some((bytes, source.to_string())) })
    }

    /// An administrator's own address (COU.21): any https image by name, public only (`reach::address`), fetched; kept as from an
    /// address.
    pub async fn addressed(serve: std::sync::Arc<cratarr_served::serve::Serve>, record: i64, url: &str) -> Result<Self> {
        let bytes = cratarr_store::app::reach::address::fetched(url, MOST_BYTES).await?;
        kind_of(&bytes)?;
        Ok(Self { serve, record, picture: Some((bytes, "address".to_string())) })
    }

    /// An administrator's own picture (Upload cover).
    pub fn uploaded(serve: std::sync::Arc<cratarr_served::serve::Serve>, record: i64, data: Vec<u8>) -> Result<Self> {
        uploaded(&data)?;
        kind_of(&data)?;
        Ok(Self { serve, record, picture: Some((data, "upload".to_string())) })
    }
}

/// Change cover's choice as its run (SCENARIOS-COUPLING COU.21; lookups are jobs): the picture at `url` fetched inside the run, never
/// in the handler, then kept on the one path as `PickCover` (COU.11); the path's answer (its stamp, its Undo) the run's result, a
/// refusal its error, in its own words. A candidate's picture comes from the candidates' hosts as before (`allowed`, `fetch`); any
/// other address is an administrator's own (`reach::address`): any https host by name, public only, judged at each connection.
/// Refused at once, no run begun and nothing asked: anyone but an administrator, an address not https or by number.
pub fn choose(
    path: std::sync::Arc<cratarr_base::app::commands::Commands>,
    serve: std::sync::Arc<cratarr_served::serve::Serve>,
    v: cratarr_domain::can::Viewer,
    key: Option<String>,
    record: i64,
    url: &str,
) -> Result<cratarr_runner::Task, String> {
    if let cratarr_domain::can::Decision::Deny(why) = administers(&v) {
        return Err(why.words().to_string());
    }
    let url = url.trim().to_string();
    let candidate = allowed(&url);
    if !candidate {
        cratarr_store::app::reach::address::checked(&url).map_err(|e| e.to_string())?;
    }
    let (kind, account) = (format!("cover:{}", cratarr_library::ids::record(record)), v.account.clone());
    cratarr_runner::spawn(&kind, &account, false, move |h| async move {
        h.step("Fetching the picture", 0, Some(1));
        let by = cratarr_outside::app::outside::By::job(&serve.outside(), h.job());
        let pick = if candidate { PickCover::chosen(serve, record, &url, by).await? } else { PickCover::addressed(serve, record, &url).await? };
        h.step("Fetching the picture", 1, Some(1));
        path.run(&v, key.as_deref(), &pick).await.map_err(|e| anyhow::anyhow!("{e}"))
    })
}

/// What a cover's Change keeps: the record, the chosen cover before it by its source and when (its bytes stay in the store, set
/// aside as a candidate), and whether it picked one or reset the choice.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PickData {
    record: i64,
    before: Option<(String, i64)>,
    picked: bool,
}

/// Changing a record's cover: an administrator's, with a sign-in or a full key (`Action::ChangeCover`'s right).
fn administers(v: &cratarr_domain::can::Viewer) -> cratarr_domain::can::Decision {
    use cratarr_domain::can::{Decision, Scope, Why, said};
    if v.scope != Scope::Full {
        Decision::Deny(Why::Right(said::KEY))
    } else if v.role.administers() {
        Decision::Allow
    } else {
        Decision::Deny(Why::Right(said::ADMINISTRATORS))
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T, cratarr_store::app::error::ToggleError> {
    Ok(cratarr_core::run::spawn_blocking(f).await.map_err(|e| anyhow::anyhow!("{e}"))??)
}

/// The record's kept cover now set to `to` (none: let go), the one set aside kept as a candidate; the library built so every
/// surface and the device's covers feed take the new stamp at once.
fn set_cover(serve: &cratarr_served::serve::Serve, record: i64, to: Option<cratarr_store::catalogue::covers::Cover>) -> Result<()> {
    let cat = serve.catalogue();
    let before = match to {
        Some(c) => cat.keep_cover(record, &c)?,
        None => cat.drop_cover(record)?,
    };
    if let Some(b) = before {
        cat.set_aside_cover(record, &b)?;
    }
    serve.refresh(cratarr_core::run::job::ByHand::hand_edit().into())?;
    Ok(())
}

impl cratarr_base::app::commands::Command for PickCover {
    type Result = Option<String>;

    fn kind(&self) -> cratarr_domain::change::ChangeKind {
        cratarr_domain::change::ChangeKind::Cover
    }

    fn decide(&self, v: &cratarr_domain::can::Viewer) -> cratarr_domain::can::Decision {
        administers(v)
    }

    fn plan<'a>(&'a self, _v: &'a cratarr_domain::can::Viewer) -> cratarr_base::app::commands::Boxed<'a, Result<cratarr_base::app::commands::Plan<Option<String>>, cratarr_store::app::error::ToggleError>> {
        Box::pin(async move {
            let (cat, record) = (self.serve.catalogue().clone(), self.record);
            let before = blocking(move || cat.kept_cover(record)).await?.filter(cratarr_store::catalogue::covers::Cover::chosen);
            if self.picture.is_none() && before.is_none() {
                return Ok(cratarr_base::app::commands::Plan::Nothing(None));
            }
            let data = PickData { record, before: before.map(|b| (b.source, b.at)), picked: self.picture.is_some() };
            Ok(cratarr_base::app::commands::Plan::Change(cratarr_base::app::commands::Planned {
                object: cratarr_library::ids::record(record),
                name: if self.picture.is_some() { "Cover changed".into() } else { "Cover reset".into() },
                data: serde_json::to_value(data).map_err(|e| anyhow::anyhow!("{e}"))?,
            }))
        })
    }

    fn apply<'a>(
        &'a self,
        v: &'a cratarr_domain::can::Viewer,
        id: cratarr_domain::change::ChangeId,
        _planned: &'a cratarr_base::app::commands::Planned,
    ) -> cratarr_base::app::commands::Boxed<'a, Result<cratarr_base::app::commands::Applied<Option<String>>, cratarr_store::app::error::ToggleError>> {
        Box::pin(async move {
            let at = cratarr_store::app::moment::now_secs();
            let cover = self.picture.as_ref().map(|(bytes, source)| cratarr_store::catalogue::covers::Cover {
                mime: cratarr_media::serve::art::sniff(bytes).to_string(),
                bytes: bytes.clone(),
                source: source.clone(),
                who: Some(v.account.clone()).filter(|a| !a.is_empty()).map(AccountId::from_raw) /* I2: incoming next */,
                at,
                how: cratarr_store::catalogue::covers::HAND.to_string(),
                run: None,
                change: Some(id.0),
            });
            let (serve, record) = (self.serve.clone(), self.record);
            blocking(move || set_cover(&serve, record, cover)).await?;
            let print = self.serve.cover_stamps().get(&cratarr_library::ids::record(record)).cloned();
            Ok(cratarr_base::app::commands::Applied { result: print, rev: None, records: vec![record] })
        })
    }
}

/// Whether the chosen cover now is what a cover's Change `id` left: its own pick, or no choice after its Reset.
fn left_by(d: &PickData, id: i64, now: Option<&cratarr_store::catalogue::covers::Cover>) -> bool {
    match now {
        Some(n) => d.picked && n.change == Some(id),
        None => !d.picked,
    }
}

/// A cover's Undo: the cover shown before back (a candidate set aside, or none), where the store still holds what the Change left.
pub struct CoverKind {
    pub serve: std::sync::Arc<cratarr_served::serve::Serve>,
}

impl cratarr_base::app::commands::Undoable for CoverKind {
    fn kind(&self) -> cratarr_domain::change::ChangeKind {
        cratarr_domain::change::ChangeKind::Cover
    }

    fn may(&self, v: &cratarr_domain::can::Viewer, _c: &cratarr_domain::change::Change) -> cratarr_domain::can::Decision {
        administers(v)
    }

    fn shows<'a>(&'a self, c: &'a cratarr_domain::change::Change) -> cratarr_base::app::commands::Boxed<'a, Result<cratarr_base::app::commands::Shows, cratarr_store::app::error::ToggleError>> {
        Box::pin(async move {
            let d: PickData = serde_json::from_str(&c.data).map_err(|e| anyhow::anyhow!("{e}"))?;
            let cat = self.serve.catalogue().clone();
            let record = d.record;
            let now = blocking(move || cat.kept_cover(record)).await?.filter(cratarr_store::catalogue::covers::Cover::chosen);
            Ok(if left_by(&d, c.id.0, now.as_ref()) { cratarr_base::app::commands::Shows::Applied } else { cratarr_base::app::commands::Shows::NotApplied })
        })
    }

    fn undo<'a>(
        &'a self,
        _path: &'a cratarr_base::app::commands::Commands,
        c: &'a cratarr_domain::change::Change,
        _by: &'a cratarr_domain::can::Viewer,
        _parts: Option<&'a [String]>,
    ) -> cratarr_base::app::commands::Boxed<'a, Result<cratarr_base::app::commands::Undone, cratarr_base::app::commands::Failed>> {
        use cratarr_domain::change::Refusal;
        use cratarr_base::app::commands::Failed;
        Box::pin(async move {
            let d: PickData = serde_json::from_str(&c.data).map_err(|e| Failed::Error(anyhow::anyhow!("{e}").into()))?;
            let (serve, record, before) = (self.serve.clone(), d.record, d.before.clone());
            let (data, id) = (d.clone(), c.id.0);
            let changed = cratarr_core::run::spawn_blocking(move || -> Result<bool> {
                let cat = serve.catalogue();
                // A change on top (another pick, a Reset, a Replace's kept cover since) changes nothing (CP5).
                let now = cat.kept_cover(record)?.filter(cratarr_store::catalogue::covers::Cover::chosen);
                if !left_by(&data, id, now.as_ref()) {
                    return Ok(false);
                }
                let back = match &before {
                    Some((source, at)) => Some(cat.candidate_cover(record, source, *at)?.ok_or_else(|| anyhow::anyhow!("its cover before is no longer kept"))?),
                    None => None,
                };
                set_cover(&serve, record, back)?;
                Ok(true)
            })
            .await
            .map_err(|e| Failed::Error(anyhow::anyhow!("{e}").into()))?
            .map_err(|e| Failed::Error(e.into()))?;
            if !changed {
                return Err(Failed::Refused(Refusal::ChangedSince(None)));
            }
            Ok(cratarr_base::app::commands::Undone { rev: None, redo: None, records: vec![record] })
        })
    }
}

#[cfg(test)]
#[path = "covers_tests.rs"]
mod store_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_candidates_hosts_are_fetched() {
        assert!(allowed("https://i.discogs.com/abc/rs:fit/x.jpg"));
        assert!(allowed("https://coverartarchive.org/release/1/front"));
        assert!(allowed("https://ia800.us.archive.org/x.jpg"));
        assert!(!allowed("http://i.discogs.com/x.jpg"), "https only");
        assert!(!allowed("https://evil.example/x.jpg"));
        assert!(!allowed("https://i.discogs.com.evil.example/x.jpg"));
        assert!(!allowed("https://localhost/x.jpg"));
    }

    #[test]
    fn an_upload_is_a_picture_of_a_size_a_flac_can_carry() {
        assert!(uploaded(b"not a picture").unwrap_err().to_string().contains("JPEG, PNG or WebP"));
        assert!(uploaded(&vec![0xFF; MOST_BYTES + 1]).unwrap_err().to_string().contains("too large"));
        assert!(kind_of(&[0xFF, 0xD8, 0xFF, 0x00, 0x01]).unwrap_err().to_string().contains("not an image"), "a JPEG's mark, no picture");
    }

    /// A folder with its cover file and two tracks with the old picture inside, and what `prepare` keeps of a new one.
    fn album_with_a_new_cover_kept(d: &Path) -> (PathBuf, Vec<PathBuf>) {
        std::fs::write(d.join("cover.jpg"), b"old file").unwrap();
        let tracks = vec![cratarr_catalogue::tags::fixtures::flac(d, "one"), cratarr_catalogue::tags::fixtures::flac(d, "two")];
        assert!(cratarr_gate::covers_inside::replace(&cratarr_gate::turn::Turn::for_tests(), &tracks, Some((b"old inside", "image/jpeg"))).is_empty());
        let keep = d.join("keep");
        std::fs::create_dir_all(&keep).unwrap();
        std::fs::write(keep.join("new"), b"new picture").unwrap();
        let kept = Kept { dir: d.to_path_buf(), tracks: tracks.clone(), old_file: None, old_inside: None, new_file: "cover.jpg".into(), new_mime: Some("image/jpeg".into()) };
        std::fs::write(keep.join("kept.json"), serde_json::to_vec(&kept).unwrap()).unwrap();
        (keep, tracks)
    }

    fn inside(track: &Path) -> Vec<u8> {
        cratarr_media::serve::art::embedded(track).unwrap().1
    }

    #[test]
    fn a_cover_is_ready_for_its_undo_once_its_old_pictures_are_kept_and_before_anything_changes() {
        let d = cratarr_catalogue::tags::fixtures::dir("cover-ready");
        let (keep, tracks) = album_with_a_new_cover_kept(&d);
        let mut heard = false;
        write_kept(&cratarr_gate::turn::Turn::for_tests(), None, &keep, || {
            heard = true;
            let kept: Kept = serde_json::from_slice(&std::fs::read(keep.join("kept.json")).unwrap()).unwrap();
            assert_eq!((kept.old_file.as_deref(), kept.old_inside.as_deref()), (Some("cover.jpg"), Some("image/jpeg")));
            assert_eq!(std::fs::read(keep.join("old-inside")).unwrap(), b"old inside");
            assert_eq!(std::fs::read(d.join("cover.jpg")).unwrap(), b"old file", "nothing changed yet");
            assert_eq!(inside(&tracks[0]), b"old inside");
        })
        .unwrap();
        assert!(heard);
        assert_eq!(std::fs::read(d.join("cover.jpg")).unwrap(), b"new picture");
        std::fs::remove_dir_all(&d).ok();
    }

    /// What a stop leaves part way through the tracks: the new cover file, the first track done, the second not.
    #[test]
    fn a_cover_stopped_part_way_through_its_tracks_is_put_back_whole_by_its_undo() {
        let d = cratarr_catalogue::tags::fixtures::dir("cover-cut");
        let (keep, tracks) = album_with_a_new_cover_kept(&d);
        write_kept(&cratarr_gate::turn::Turn::for_tests(), None, &keep, || ()).unwrap();
        assert!(cratarr_gate::covers_inside::replace(&cratarr_gate::turn::Turn::for_tests(), &tracks[1..], Some((b"old inside", "image/jpeg"))).is_empty());
        assert_eq!((inside(&tracks[0]), inside(&tracks[1])), (b"new picture".to_vec(), b"old inside".to_vec()));

        undo_kept(&cratarr_gate::turn::Turn::for_tests(), None, &keep, &d).unwrap();
        assert_eq!(std::fs::read(d.join("cover.jpg")).unwrap(), b"old file");
        assert_eq!((inside(&tracks[0]), inside(&tracks[1])), (b"old inside".to_vec(), b"old inside".to_vec()));
        std::fs::remove_dir_all(&d).ok();
    }

    /// 0092's Undo for a cover run: a file is put back only where it still holds what the run wrote;
    /// one changed since is left as it is, and said. Here a person's own cover file since, and a track holding its own picture:
    /// neither taken nor written over, the other track put back. Red first: the person's cover file went for good, and both tracks
    /// were given the old picture.
    #[test]
    fn a_cover_runs_undo_leaves_what_changed_since_as_it_is() {
        let d = cratarr_catalogue::tags::fixtures::dir("cover-since");
        let (keep, tracks) = album_with_a_new_cover_kept(&d);
        write_kept(&cratarr_gate::turn::Turn::for_tests(), None, &keep, || ()).unwrap();
        std::fs::write(d.join("cover.jpg"), b"their own").unwrap();
        let left = cratarr_gate::covers_inside::replace(&cratarr_gate::turn::Turn::for_tests(), &tracks[1..], Some((b"its own picture", "image/jpeg")));
        assert!(left.is_empty(), "{left:?}");

        let undone = undo_kept(&cratarr_gate::turn::Turn::for_tests(), None, &keep, &d);
        assert_eq!(std::fs::read(d.join("cover.jpg")).ok().as_deref(), Some(&b"their own"[..]), "never taken");
        assert_eq!((inside(&tracks[0]), inside(&tracks[1])), (b"old inside".to_vec(), b"its own picture".to_vec()), "the run's put back, the other left");
        assert!(undone.is_err_and(|e| e.to_string().contains("changed since it was written")), "and said");
        std::fs::remove_dir_all(&d).ok();
    }

    /// A cover run's Undo where its copy's folder is now (CU17: a Change folder since, the path the Undo loop finds): put back
    /// there, nothing written where it was. Red first: it acted at the folder's old path.
    #[test]
    fn a_cover_runs_undo_puts_it_back_where_its_folder_is_now() {
        let d = cratarr_catalogue::tags::fixtures::dir("cover-moved");
        let (keep, tracks) = album_with_a_new_cover_kept(&d);
        write_kept(&cratarr_gate::turn::Turn::for_tests(), None, &keep, || ()).unwrap();
        let now = cratarr_catalogue::tags::fixtures::dir("cover-moved-now");
        let cover = d.join("cover.jpg");
        for f in tracks.iter().chain([&cover]) {
            std::fs::rename(f, now.join(f.file_name().unwrap())).unwrap();
        }

        let undone = undo_kept(&cratarr_gate::turn::Turn::for_tests(), None, &keep, &now);
        assert_eq!(std::fs::read(now.join("cover.jpg")).ok().as_deref(), Some(&b"old file"[..]), "{undone:?}");
        assert_eq!(tracks.iter().map(|t| inside(&now.join(t.file_name().unwrap()))).collect::<Vec<_>>(), [b"old inside".to_vec(), b"old inside".to_vec()]);
        assert!(!cover.exists(), "nothing written where it was");
        std::fs::remove_dir_all(&d).ok();
        std::fs::remove_dir_all(&now).ok();
    }
}
