//! The library on a device (0101's points 16 to 18): the rules crate's `Index`, made here from what the server holds, sent whole,
//! and then as it changes. Nothing of it is kept between requests: 34,000 tracks pack in about a second, a device fetches them
//! once, and the server is held to 768 MB, so each asking builds its bytes and lets them go. One build at a time
//! (`Serve::device_turn`), as two would hold twice what one holds.
//!
//! - **Rows are the served library's, facts the crates'.** A track's own fields, its record and its artists come from the
//!   library (`Library::index_rows`), its `Facts` as `Catalogue::crate_facts` reads them, by reference: the reading the pages
//!   share, not a copy of it.
//! - **What an account can see** ([`can_see`]) is every library, off ones too: 0084's "every user can switch every library",
//!   0101's point 6, no private own music. Off is a switch of theirs, which the device reads from their preferences, so that
//!   switching one on works offline. A library that is not seen leaves every row that names it ([`within`]).
//! - **An own library goes by its owner**, not as "Your music": one index for everyone who sees the same libraries, and the
//!   device knows who is signed in.
//! - **The feed is a whole build, compared.** What a row says comes from a dozen places, some of them no write to anything here
//!   (`Catalogue::index_settle`), and what it says is worked out in only one way. So a device's rows come from the index a fresh
//!   fetch would be sent, and what it lacks is what the log says moved: applied, it is that index, to the byte. Asked with nothing
//!   moved, nothing is built.
//! - **Rows, not base64:** the changes have a route of their own, `/api/index/changes`, in the bytes `Changes::save` writes, gzip
//!   over them. As text in `/api/changes` they would be a third larger, and a retag of a library would pass through the
//!   page's heap as one string. `/api/changes` says where the log stands, and whether there is anything to fetch.
//! - **The sounds go apart** (0101's point 16): eight bits each, from what the crates hold, and only for what a device asks for
//!   them, as they weigh more than all the rest and change rarely. Their rev is the log's, and their feed its `sound` rows.
//! - **What is an account's own goes apart too** (0101's point 18), as `index::Marks`: its fits and its last counts, and all else a
//!   crate and a pick read of it (`index::own`), worked out on asking, with no feed. They move with every play and are a small part
//!   of what the index weighs.
//! - **Small covers** have a file of their own (`device_covers`): they are no rows, and they are made in the background.
//! - **"Start again":** a rev from before what is kept or ahead of it, or more changed than rows are worth (a library in front of
//!   the others moves every line): 410 with `{rev, reset: true}`, as `/api/changes` says it, and the device fetches whole.

use cratarr_domain::ids::FolderKey;
use cratarr_domain::ids::AccountId;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use anyhow::{Result, anyhow};
use axum::Json;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use cratarr_rules::index::{self, Artist, Builder, Gone, Index, Refused, Rows, Sounds, TrackHead};

use super::playing_host::PlayingHost;
use cratarr_store::app::error::ToggleError;
use cratarr_rules::crates::Facts;
use cratarr_served::serve::Serve;
use cratarr_library::ids;

/// A refusal of the rules crate's, as the server reports it: rows that do not add up are a fault here, not a device's.
fn refused(what: Refused) -> anyhow::Error {
    anyhow!("the index could not be made: {what:?}")
}

/// Whether `account` can see `library`. Every account every library, today: see the module's notes. What this says no to, the
/// rest of this file leaves out.
fn can_see(_library: &index::Library, _account: Option<&str>) -> bool {
    true
}

/// A track's facts as an account sees them: what lies in a library it cannot see goes from `folders` and `lines`, or the device
/// would refuse the row as naming what it does not hold, and would show where it lies. Its line is another's where its own lies
/// out of sight, that folder first, as `Facts::folders` has it. None where nothing is left. The usual track, wholly in sight,
/// costs no copy.
fn within<'f>(f: &'f Facts, seen: &HashSet<i64>, folder_of: &dyn Fn(&str) -> Option<i64>) -> Option<Cow<'f, Facts>> {
    if f.folders.iter().all(|x| seen.contains(x)) {
        return Some(Cow::Borrowed(f));
    }
    // The rules' Facts name folders as numbers (the rules stay i64): this keeps their type.
    let mut folders = f.folders.iter().copied().filter(|x| seen.contains(x)).collect::<Vec<_>>();
    let mut lines: Vec<String> = f.lines.iter().filter(|l| folder_of(l.as_str()).is_some_and(|x| seen.contains(&x))).cloned().collect();
    let rel = if f.folders.first().is_some_and(|x| seen.contains(x)) {
        f.rel.clone()
    } else {
        if lines.is_empty() {
            return None;
        }
        let rel = lines.remove(0);
        let first = folder_of(rel.as_str());
        folders.sort_by_key(|x| Some(*x) != first);
        rel
    };
    (!folders.is_empty()).then(|| Cow::Owned(Facts { rel, lines, folders, ..f.clone() }))
}

/// Every other name an artist is found by: its aliases (MATCH.2: the files' other spellings beside its own id, a join's), the
/// catalogue's (`Catalogue::aliases_by_artist`, 3a-3), and every way the songs and albums credit it by its id as built
/// (`Library::credited_spellings`: an apostrophe or a case apart, one key): their names by id, each once.
fn spellings(serve: &Serve, _facts: &[Facts]) -> Result<HashMap<i64, Vec<String>>> {
    let mut out = serve.catalogue().aliases_by_artist()?;
    for (artist, names) in serve.library.credited_spellings()? {
        out.entry(artist).or_default().extend(names);
    }
    out.values_mut().for_each(|names| {
        names.sort_unstable();
        names.dedup();
    });
    Ok(out)
}

/// The index of these `libraries`, as of `rev`: every track of them the catalogue's `facts` and the served library both hold,
/// each packed in its turn, so all that is held of a track is what the index keeps of it. A song not read yet, or read and not
/// built yet, waits for both. Blocking.
pub fn build(serve: &Serve, facts: &[Facts], libraries: &[index::Library], rev: i64) -> Result<Index> {
    let mut listed = serve.library.index_rows()?;
    let spelled = spellings(serve, facts)?;
    let seen: HashSet<i64> = libraries.iter().map(|l| l.id).collect();
    let mut to = Builder::new();
    libraries.iter().for_each(|l| to.library(l));
    listed.artists.sort_unstable_by_key(|a| a.id);
    // Each artist's picture as the server's one field gives it (PIC.2, PIC.5): its versioned address, so a changed picture moves the
    // row's print and comes by the feed; none for the stand-in. Read from what is kept: nothing is asked.
    let mut pictures = serve.artist_pictures(&listed.artists.iter().map(|a| ids::artist(a.id)).collect::<Vec<_>>());
    for a in listed.artists {
        let spelled: Vec<String> = spelled.get(&a.id).map(|names| names.iter().filter(|n| **n != a.name).cloned().collect()).unwrap_or_default();
        let picture = pictures.remove(&ids::artist(a.id));
        to.artist(&Artist { id: a.id, name: a.name, sort: a.sort, spelled, picture });
    }
    listed.records.sort_unstable_by_key(|r| r.id);
    // HD12 (H5): a record's whole is the holding's, `holding()` over the one reader's copies, so the device's "whole" is the
    // server's: where it is partly there, the shortest list kept; else none.
    let wholes = whole_tracks(serve, &listed.records.iter().map(|r| r.id).collect::<Vec<_>>())?;
    // Each record's labels by id (LBL.7, UPG.10): a device leaves out and matches a label by them, as the server does.
    let tied = serve.catalogue().labels_by_record()?;
    for r in &mut listed.records {
        r.whole_tracks = wholes.get(&r.id).copied();
        r.label_ids = tied.get(&r.id).cloned().unwrap_or_default();
        r.copies.retain(|c| seen.contains(&c.library));
        to.record(r);
    }
    let of_track: HashMap<i64, &Facts> = facts.iter().filter_map(|f| Some((f.track?, f))).collect();
    let cat = serve.catalogue();
    let folder_of = |line: &str| cat.place_of_line(line).map(|p| p.0);
    listed.songs.sort_unstable_by_key(|s| s.track);
    for s in &listed.songs {
        if let Some(f) = of_track.get(&s.track).and_then(|f| within(f, &seen, &folder_of)) {
            // The rules' track head names its artists by number (the rules stay i64): this keeps its type.
            let artist_ids = s.artists.iter().map(|a| a.number()).collect::<Vec<_>>();
            to.track(TrackHead { id: s.track, record: s.record, disc: s.disc, number: s.number, title: &s.title, artist: s.artist.as_deref(), artist_ids: &artist_ids }, &f);
        }
    }
    to.build(rev).map_err(refused)
}

/// The picked list's length of each of these records that is partly there (HD12, VR01's C14; the owner's
/// OQ-VR-3 (b)): none without an administrator's pick, so the page and the device never print "7 of 10" before one. By the holding
/// (`holding_of()`, rules) over the copies the one reader gives (`Catalogue::copies_of`), every library counted: what the index's
/// `whole_tracks` carries. The holding reads no fetcher and no owner here: whether a record is partly there is no account's.
/// Blocking.
fn whole_tracks(serve: &Serve, records: &[i64]) -> Result<HashMap<i64, u32>> {
    use cratarr_rules::holding::{Fetcher, Holding, Library, On, holding_of};
    let kinds = serve.library.kinds();
    let library = |folder: i64| match cratarr_store::serve::library::kind_in(&kinds, FolderKey::of_row(folder)).0 {
        cratarr_store::settings::LibraryKind::Main => Library::Main,
        cratarr_store::settings::LibraryKind::Incoming => Library::Incoming { fetcher: Fetcher::Lidarr, uploader: None },
        cratarr_store::settings::LibraryKind::Own => Library::Own(String::new()),
    };
    // Only a record with an administrator's pick can count "of N" (`c.picked` below), so only those are read (S4.12): one read of
    // the picks, not 3-4 reads a record for every record (~14k an index, a catalogue reader held up to 26 s in the gate).
    let picked = serve.catalogue().records_picked()?;
    let records: Vec<i64> = records.iter().copied().filter(|r| picked.contains(r)).collect();
    if records.is_empty() {
        return Ok(HashMap::new());
    }
    let held = serve.catalogue().copies_of(&records, &library)?;
    Ok(held
        .into_iter()
        .filter_map(|(record, c)| match holding_of(&c.copies, c.kept(), "", &On::all()) {
            Holding::Partly { of, .. } if c.picked => Some((record, u32::from(of))),
            _ => None,
        })
        .collect())
}

use cratarr_served::{serve::device_index_settled::Kept, serve::device_index_settled::Settled};

/// The sounds of `index`'s tracks, as of its rev: a track's taken from the reading in its turn, and held in eight bits.
pub(super) fn sounds_of(facts: &[Facts], index: &Index) -> Sounds {
    let mut heard: Vec<(i64, &[f32])> = facts.iter().filter_map(|f| Some((f.track?, f.sound.as_deref()?))).filter(|(track, _)| index.holds(*track)).collect();
    heard.sort_unstable_by_key(|h| h.0);
    Sounds::from_sorted(index.rev(), heard)
}

/// The index of every library, and the log brought up to it (`Catalogue::index_settle`): as of where the log was read (`read_at`),
/// before any row was, as what is written while this reads is logged past that and comes again by the feed, where the other way
/// round it would be lost. Blocking.
fn settle(serve: &Serve, turn: &mut Settled, facts: &Arc<Vec<Facts>>, read_at: i64, libraries: &[index::Library]) -> Result<Arc<Kept>> {
    // The index kept before let go first (S4.9): a request that holds it still has it, but the turn does not hold two at once.
    turn.kept = None;
    // Read before the build, so a picture landing while it builds comes again.
    let (built, pictures) = (serve.built_at(), serve.artist_pictures_stamp());
    let index = build(serve, facts, libraries, read_at)?;
    let (prints, sounds) = (index.prints(), sounds_of(facts, &index).prints());
    let rev = serve.catalogue().index_settle(read_at, &[("library", &prints.libraries[..]), ("artist", &prints.artists[..]), ("record", &prints.records[..]), ("track", &prints.tracks[..]), ("sound", &sounds[..])])?;
    // Kept with what it was settled at (SCENARIOS-S4 S4.1a): the next request at this state sends it.
    let kept = Arc::new(Kept::of(index.at(rev)));
    *turn = Settled { facts: Arc::downgrade(facts), built, rev, libraries: libraries.to_vec(), pictures, kept: Some(kept.clone()) };
    Ok(kept)
}

/// How long a settled index is sent as it is (SCENARIOS-S4 S4.1a): what a row says comes from a dozen places, some with no stamp
/// (a list picked moves a row and nothing else, HD12), so only a fresh build knows it is current; the six pages of a morning's
/// first minute, and a catch-up's stream of writes, share one build. A row shows at most this late, as Home's plays (S3's ruling 1).
pub const KEEP_FOR: std::time::Duration = std::time::Duration::from_secs(30);

// Tests keep nothing (each build fresh, as before S4.1a) unless one says how long (`keep_for_tests`); on its own thread.
#[cfg(test)]
thread_local! {
    static KEEP_FOR_TESTS: std::cell::Cell<std::time::Duration> = const { std::cell::Cell::new(std::time::Duration::ZERO) };
}

/// Tests: how long this thread's settled index is sent as it is.
#[cfg(test)]
fn keep_for_tests(d: std::time::Duration) {
    KEEP_FOR_TESTS.set(d);
}

/// Set by the whole server's tests (`keep_nothing`): they build this crate without `cfg(test)`, so would get `KEEP_FOR`.
static KEEP_NOTHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The whole server's tests: every build fresh, as this crate's own tests have it, so a change shows in the next index read.
#[doc(hidden)]
pub fn keep_nothing() {
    KEEP_NOTHING.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn keep_for() -> std::time::Duration {
    #[cfg(test)]
    return KEEP_FOR_TESTS.get();
    #[cfg(not(test))]
    if KEEP_NOTHING.load(std::sync::atomic::Ordering::Relaxed) { std::time::Duration::ZERO } else { KEEP_FOR }
}

/// The index of every library: the one settled last while it is younger than `KEEP_FOR` and still stands (SCENARIOS-S4 S4.1a):
/// of the same reading, build, pictures and libraries. A reading or build since makes it again, else a device that asks within
/// `KEEP_FOR` of a settle made before the library's first build would get rows with no credits, types or new tracks. Blocking.
fn kept_at(serve: &Serve, turn: &mut Settled, facts: &Arc<Vec<Facts>>, read_at: i64, libraries: &[index::Library]) -> Result<Arc<Kept>> {
    if let Some(kept) = &turn.kept
        && kept.at.elapsed() < keep_for()
        && turn.stands(facts, serve.built_at(), serve.artist_pictures_stamp(), libraries)
    {
        return Ok(kept.clone());
    }
    settle(serve, turn, facts, read_at, libraries)
}

/// What a cell holds, made by `make` on its first ask: shared, a clone is the same bytes (S4.9).
fn once(cell: &std::sync::OnceLock<axum::body::Bytes>, make: impl FnOnce() -> Result<Vec<u8>>) -> Result<axum::body::Bytes> {
    if let Some(made) = cell.get() {
        return Ok(made.clone());
    }
    let made = axum::body::Bytes::from(make()?);
    let _ = cell.set(made.clone());
    Ok(made)
}

/// `index`, of every library, as `account` sees it. The same one where it sees them all. Blocking.
fn seen_by<'i>(serve: &Serve, facts: &[Facts], index: &'i Index, libraries: &[index::Library], account: Option<&str>) -> Result<Cow<'i, Index>> {
    let seen: Vec<index::Library> = libraries.iter().filter(|l| can_see(l, account)).cloned().collect();
    if seen.len() == libraries.len() {
        return Ok(Cow::Borrowed(index));
    }
    Ok(Cow::Owned(build(serve, facts, &seen, index.rev())?))
}

/// The index `account` can see, as it stands, and the reading it was made of. Blocking.
pub fn whole_of(serve: &Serve, libraries: &[index::Library], account: Option<&str>) -> Result<(Index, Arc<Vec<Facts>>)> {
    let mut turn = serve.device_turn();
    let cat = serve.catalogue();
    let read_at = cat.index_rev()?;
    let facts = cat.crate_facts_for_request()?;
    let kept = kept_at(serve, &mut turn, &facts, read_at, libraries)?;
    let index = seen_by(serve, &facts, &kept.index, libraries, account)?.into_owned();
    Ok((index, facts))
}

/// `whole_of`, the index alone (the tests' fresh build). Blocking.
#[cfg(test)]
fn whole(serve: &Serve, libraries: Vec<index::Library>, account: Option<&str>) -> Result<Index> {
    Ok(whole_of(serve, &libraries, account)?.0)
}

/// A batch of what `logged` names, as `index` has it, whole: a row left out of it has left. Each row brings what it names, as a
/// device may not hold it. A record and an artist need no word when they leave: nothing names them on a device then either.
fn batch(index: &Index, logged: &BTreeMap<String, Vec<i64>>) -> (Rows, Gone) {
    let of = |kind: &str| logged.get(kind).map_or(&[][..], Vec::as_slice);
    let (mut rows, mut gone) = (Rows { libraries: index.libraries(), ..Rows::default() }, Gone::default());
    let (mut records, mut artists): (BTreeSet<i64>, BTreeSet<i64>) = (of("record").iter().copied().collect(), of("artist").iter().copied().collect());
    for id in of("track") {
        match index.track(*id) {
            Some(t) => {
                records.insert(t.record);
                artists.extend(&t.artist_ids);
                rows.tracks.push(t);
            }
            None => gone.tracks.push(*id),
        }
    }
    for r in records.iter().filter_map(|id| index.record(*id)) {
        artists.extend(&r.artist_ids);
        rows.records.push(r);
    }
    rows.artists.extend(artists.iter().filter_map(|id| index.artist(*id)));
    gone.libraries.extend(of("library").iter().filter(|id| !rows.libraries.iter().any(|l| l.id == **id)));
    (rows, gone)
}

/// What a device at a rev is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Feed {
    /// What it lacks, as `Changes::save` writes it.
    Changes(Bytes),
    /// It stands where the library does.
    Same,
    /// Start again: it fetches whole, and goes on from what that says.
    Whole { rev: i64 },
}

impl IntoResponse for Feed {
    fn into_response(self) -> Response {
        match self {
            Feed::Changes(bytes) => bytes.into_response(),
            Feed::Same => StatusCode::NO_CONTENT.into_response(),
            Feed::Whole { rev } => (StatusCode::GONE, Json(serde_json::json!({ "rev": rev, "reset": true }))).into_response(),
        }
    }
}

/// Who asks the feed from where, on which reading.
struct Asked<'a> {
    facts: &'a Arc<Vec<Facts>>,
    read_at: i64,
    libraries: &'a [index::Library],
    account: Option<&'a str>,
    since: i64,
    takes_gzip: bool,
}

/// Past this, rows cost as much as the whole and say less: a library in front of the others moves every line.
fn more_than_rows_are_worth(moved: usize, of: usize) -> bool {
    moved * 2 > of
}

/// The log brought up to now, and what it holds for a device at `since`: `made` makes that of the index it can see, and what the
/// log names, into an answer. Blocking.
fn from_log(serve: &Serve, turn: &mut Settled, asked: &Asked, made: impl FnOnce(&Index, &BTreeMap<String, Vec<i64>>) -> Result<Feed>) -> Result<Feed> {
    if asked.since == asked.read_at && turn.holds(asked.facts, serve.built_at(), serve.artist_pictures_stamp(), asked.read_at, asked.libraries) {
        return Ok(Feed::Same);
    }
    let kept = kept_at(serve, turn, asked.facts, asked.read_at, asked.libraries)?;
    let (rev, cat) = (kept.index.rev(), serve.catalogue());
    if asked.since < cat.index_floor()? || asked.since > rev {
        return Ok(Feed::Whole { rev });
    }
    if asked.since == rev {
        return Ok(Feed::Same);
    }
    let logged = cat.index_logged(asked.since, rev)?;
    let seen = seen_by(serve, asked.facts, &kept.index, asked.libraries, asked.account)?;
    made(&seen, &logged)
}

/// `feed`, on this reading of the facts. Blocking.
fn feed_on(serve: &Serve, turn: &mut Settled, asked: &Asked) -> Result<Feed> {
    from_log(serve, turn, asked, |index, logged| {
        let (rows, gone) = batch(index, logged);
        if more_than_rows_are_worth(rows.tracks.len() + gone.tracks.len(), index.tracks()) {
            return Ok(Feed::Whole { rev: index.rev() });
        }
        Ok(Feed::Changes(Bytes::of(index::Changes::new(asked.since, index.rev(), &rows, gone).save(), asked.takes_gzip)?))
    })
}

/// `sounds_feed`, on this reading of the facts. Blocking.
fn sounds_feed_on(serve: &Serve, turn: &mut Settled, asked: &Asked) -> Result<Feed> {
    from_log(serve, turn, asked, |index, logged| {
        let (sounds, moved) = (sounds_of(asked.facts, index), logged.get("sound").map_or(&[][..], Vec::as_slice));
        if more_than_rows_are_worth(moved.len(), sounds.len()) {
            return Ok(Feed::Whole { rev: index.rev() });
        }
        Ok(Feed::Changes(Bytes::of(sounds.changes(asked.since, moved).save(), asked.takes_gzip)?))
    })
}

/// `on`, as `account` asks it at `since` with the log and the facts as they stand. Blocking.
fn asking(serve: &Serve, libraries: &[index::Library], account: Option<&str>, since: i64, takes_gzip: bool, on: fn(&Serve, &mut Settled, &Asked) -> Result<Feed>) -> Result<Feed> {
    let mut turn = serve.device_turn();
    let cat = serve.catalogue();
    let read_at = cat.index_rev()?;
    let facts = cat.crate_facts_for_request()?;
    on(serve, &mut turn, &Asked { facts: &facts, read_at, libraries, account, since, takes_gzip })
}

/// What `account` lacks at `since`. Blocking.
fn feed(serve: &Serve, libraries: &[index::Library], account: Option<&str>, since: i64, takes_gzip: bool) -> Result<Feed> {
    asking(serve, libraries, account, since, takes_gzip, feed_on)
}

/// What of the sounds `account` lacks at `since`. Blocking.
fn sounds_feed(serve: &Serve, libraries: &[index::Library], account: Option<&str>, since: i64, takes_gzip: bool) -> Result<Feed> {
    asking(serve, libraries, account, since, takes_gzip, sounds_feed_on)
}

/// Bytes as gzip: a device fetches these over whatever connection it has.
fn gzipped(bytes: &[u8]) -> Result<Vec<u8>> {
    use std::io::Write;
    let mut out = flate2::write::GzEncoder::new(Vec::with_capacity(bytes.len() / 2), flate2::Compression::default());
    out.write_all(bytes)?;
    Ok(out.finish()?)
}

/// What a device is sent: bytes as the rules crate wrote them, and whether they are gzip's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bytes {
    pub bytes: axum::body::Bytes,
    pub gzip: bool,
}

impl Bytes {
    /// `bytes`, packed where the asker `takes_gzip`.
    fn of(bytes: Vec<u8>, takes_gzip: bool) -> Result<Self> {
        Ok(if takes_gzip { Self { bytes: gzipped(&bytes)?.into(), gzip: true } } else { Self { bytes: bytes.into(), gzip: false } })
    }
}

impl IntoResponse for Bytes {
    fn into_response(self) -> Response {
        let mut sent = ([(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "no-store"), (header::VARY, "accept-encoding")], self.bytes).into_response();
        if self.gzip {
            sent.headers_mut().insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        }
        sent
    }
}

/// Whether a request takes gzip: a browser's always does, and it hands the page plain bytes.
pub fn takes_gzip(headers: &HeaderMap) -> bool {
    let named = |item: &str| {
        let mut parts = item.split(';').map(str::trim);
        parts.next().is_some_and(|name| name.eq_ignore_ascii_case("gzip")) && !parts.any(|p| p.replace(' ', "").strip_prefix("q=").and_then(|q| q.parse::<f32>().ok()) == Some(0.0))
    };
    headers.get(header::ACCEPT_ENCODING).and_then(|v| v.to_str().ok()).is_some_and(|v| v.split(',').any(named))
}

/// The whole index `account` can see, as bytes (`GET /api/index`). Blocking.
fn whole_bytes(serve: &Serve, libraries: &[index::Library], account: Option<&str>, takes_gzip: bool) -> Result<Bytes> {
    let mut turn = serve.device_turn();
    let cat = serve.catalogue();
    let read_at = cat.index_rev()?;
    let facts = cat.crate_facts_for_request()?;
    let kept = kept_at(serve, &mut turn, &facts, read_at, libraries)?;
    match seen_by(serve, &facts, &kept.index, libraries, account)? {
        // The kept bytes (SCENARIOS-S4 S4.1a), made on their first ask.
        Cow::Borrowed(_) if takes_gzip => Ok(Bytes { bytes: once(&kept.gzip, || gzipped(&once(&kept.plain, || Ok(kept.index.save()))?))?, gzip: true }),
        Cow::Borrowed(_) => Ok(Bytes { bytes: once(&kept.plain, || Ok(kept.index.save()))?, gzip: false }),
        Cow::Owned(index) => Bytes::of(index.save(), takes_gzip),
    }
}

/// The sounds of every track `account` can see, as bytes (`GET /api/index/sounds`). Blocking.
/// Plain whoever takes gzip (S4.1a): eight bits a value pack to 99% of themselves, for 1.25 s of a CPU at 34,000 tracks.
fn sounds_bytes(serve: &Serve, libraries: &[index::Library], account: Option<&str>, _takes_gzip: bool) -> Result<Bytes> {
    let mut turn = serve.device_turn();
    let cat = serve.catalogue();
    let read_at = cat.index_rev()?;
    let facts = cat.crate_facts_for_request()?;
    let kept = kept_at(serve, &mut turn, &facts, read_at, libraries)?;
    let bytes = match seen_by(serve, &facts, &kept.index, libraries, account)? {
        Cow::Borrowed(index) => once(&kept.sounds, || Ok(sounds_of(&facts, index).save()))?,
        Cow::Owned(index) => sounds_of(&facts, &index).save().into(),
    };
    Ok(Bytes { bytes, gzip: false })
}

/// `GET /api/index`: the whole index `account` can see, every library it can see in it, as `Index::save` writes it.
pub async fn read<H: PlayingHost + ?Sized>(app: &Arc<H>, serve: Arc<Serve>, account: Option<String>, takes_gzip: bool) -> Result<Bytes, ToggleError> {
    let libraries = app.library().index_libraries(&serve);
    let bytes = cratarr_core::run::spawn_blocking(move || whole_bytes(&serve, &libraries, account.as_deref(), takes_gzip));
    Ok(bytes.await.map_err(|e| anyhow!("{e}"))??)
}

/// `GET /api/index/changes?since=<rev>`: what `account` lacks at `since`.
pub async fn changes<H: PlayingHost + ?Sized>(app: &Arc<H>, serve: Arc<Serve>, account: Option<String>, since: i64, takes_gzip: bool) -> Result<Feed, ToggleError> {
    let libraries = app.library().index_libraries(&serve);
    let found = cratarr_core::run::spawn_blocking(move || feed(&serve, &libraries, account.as_deref(), since, takes_gzip));
    Ok(found.await.map_err(|e| anyhow!("{e}"))??)
}

/// `GET /api/index/sounds`: the sounds of every track `account` can see, as `Sounds::save` writes them.
pub async fn sounds<H: PlayingHost + ?Sized>(app: &Arc<H>, serve: Arc<Serve>, account: Option<String>, takes_gzip: bool) -> Result<Bytes, ToggleError> {
    let libraries = app.library().index_libraries(&serve);
    let bytes = cratarr_core::run::spawn_blocking(move || sounds_bytes(&serve, &libraries, account.as_deref(), takes_gzip));
    Ok(bytes.await.map_err(|e| anyhow!("{e}"))??)
}

/// `GET /api/index/sounds/changes?since=<rev>`: what of the sounds `account` lacks at `since`.
pub async fn sound_changes<H: PlayingHost + ?Sized>(app: &Arc<H>, serve: Arc<Serve>, account: Option<String>, since: i64, takes_gzip: bool) -> Result<Feed, ToggleError> {
    let libraries = app.library().index_libraries(&serve);
    let found = cratarr_core::run::spawn_blocking(move || sounds_feed(&serve, &libraries, account.as_deref(), since, takes_gzip));
    Ok(found.await.map_err(|e| anyhow!("{e}"))??)
}

/// One account's fits and counts as a device holds them: a row for every track with anything to say.
fn marks_of(fits: &HashMap<String, f64>, skipped: &HashMap<String, f64>, uses: &HashMap<i64, cratarr_rules::crates::Use>) -> Vec<index::Mark> {
    fn row(rows: &mut HashMap<i64, index::Mark>, track: i64) -> &mut index::Mark {
        rows.entry(track).or_insert_with(|| index::Mark { track, ..index::Mark::default() })
    }
    let mut rows: HashMap<i64, index::Mark> = HashMap::new();
    for (song, fit) in fits {
        if let Some(track) = cratarr_rules::ids::track_of(song) {
            row(&mut rows, track).fit = Some(*fit);
        }
    }
    for (song, like) in skipped {
        if let Some(track) = cratarr_rules::ids::track_of(song) {
            row(&mut rows, track).skipped = Some(*like);
        }
    }
    for (track, u) in uses {
        let m = row(&mut rows, *track);
        (m.plays, m.last, m.rating, m.skips) = (u.plays, u.last, u.rating, u.skips);
    }
    rows.into_values().collect()
}

/// `GET /api/index/own`: what the server last worked out for the account asking, and no one else: its fits and its counts, as
/// `Marks::save` writes them.
pub async fn own<H: PlayingHost + ?Sized>(app: &Arc<H>, account: Option<String>, takes_gzip: bool, acting: &cratarr_core::serve::who::Acting) -> Result<Bytes, ToggleError> {
    let user = account.ok_or_else(|| ToggleError::Refused("No one is signed in.".into()))?;
    let (fits, skipped, uses) = (app.crates().taste_fits(&AccountId::from_raw(user.clone()) /* I2: playing next */, &[], acting).await?, app.crates().skipped_fits(&AccountId::from_raw(user.clone()) /* I2: playing next */, &[], acting).await?, app.crates().uses_by_track(&user).await?);
    let own = app.crates().device_own(&user, acting).await?;
    // Written, marked and packed off the async workers (SCENARIOS-S3 (d)).
    let bytes = cratarr_core::run::spawn_blocking(move || -> Result<Bytes, ToggleError> {
        cratarr_core::run::noted("own index json");
        let rest = serde_json::to_string(&own).map_err(|e| anyhow!("{e}"))?;
        Ok(Bytes::of(index::Marks::build(cratarr_store::app::moment::now_secs(), &marks_of(&fits, &skipped, &uses)).with_own(rest).save(), takes_gzip)?)
    });
    bytes.await.map_err(|e| anyhow!("{e}"))?
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::{Path, PathBuf};

    /// The rows a device's index answers, as the page reads them (lib/deviceReads): the rules crate's types, written here.
    #[test]
    fn the_device_index_answers_are_written_as_the_page_s_types() {
        use ts_rs::TS;
        let cfg = ts_rs::Config::from_env();
        cratarr_rules::index::answers::ListRows::export_all(&cfg).unwrap();
        cratarr_rules::index::answers::RecordRows::export_all(&cfg).unwrap();
        cratarr_rules::index::answers::ArtistRows::export_all(&cfg).unwrap();
        cratarr_rules::index::answers::FoundRows::export_all(&cfg).unwrap();
    }

    use super::*;
    use cratarr_base::app::changes::IndexStands;
    use cratarr_base::app::device_index_base::stands_for;
    use cratarr_store::{catalogue::Catalogue, catalogue::FolderRules};
    use cratarr_domain::list_values::Rules;
    use cratarr_store::serve::copies::Kind as CopyKind;
    use cratarr_rules::index::Kind;
            use cratarr_served::serve::device_index_settled::Settled;

    /// A server over folders on the disk, for a test named `name`: what `add` puts there is read, identified and built.
    pub(in crate::app) struct Served {
        pub roots: Vec<PathBuf>,
        pub cat: Arc<Catalogue>,
        pub serve: Arc<Serve>,
    }

    impl Drop for Served {
        fn drop(&mut self) {
            for root in &self.roots {
                std::fs::remove_dir_all(root).ok();
            }
        }
    }

    pub(in crate::app) fn served(name: &str, kinds: &[CopyKind]) -> Served {
        served_in(name, kinds, None)
    }

    /// `served`, its data folder `data`, as covers need one.
    pub(in crate::app) fn served_in(name: &str, kinds: &[CopyKind], data: Option<&Path>) -> Served {
        let roots: Vec<PathBuf> = (0..kinds.len()).map(|n| std::env::temp_dir().join(format!("cratarr-device-{name}-{n}-{}", std::process::id()))).collect();
        for root in &roots {
            std::fs::remove_dir_all(root).ok();
            std::fs::create_dir_all(root).unwrap();
        }
        let cat = Arc::new(Catalogue::open(None, roots.clone()).unwrap());
        let serve = Serve::open(data, Rules::default(), &|_| None).unwrap();
        serve.library.set_kinds(kinds.iter().enumerate().map(|(n, k)| (n as i64, *k)).collect());
        serve.attach_catalogue(cat.clone());
        Served { roots, cat, serve }
    }

    impl Served {
        /// These files in folder `folder`: (path, tags as a read would leave them).
        pub fn add(&self, folder: i64, files: &[(&str, &[(&str, &str)])]) {
            for (rel, _) in files {
                let at = self.roots[folder as usize].join(rel);
                std::fs::create_dir_all(at.parent().unwrap()).unwrap();
                std::fs::write(at, rel).unwrap();
            }
            self.cat.walk_all();
            self.cat.pretend_read_for_tests();
            for (rel, tags) in files {
                self.cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(folder), rel, tags);
            }
            self.cat.identify().unwrap();
        }

        /// The library built from what the catalogue holds now, the facts kept as read.
        pub fn built_and_not_read(&self) {
            let (_, print) = self.serve.library.change(&self.cat, &FolderRules::default()).unwrap();
            self.serve.library.build_from(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()), &self.cat, &FolderRules::default(), &print).unwrap();
            self.serve.build_passed_for_tests();
            // The facts follow their own library's builds (3a-3): kept as read, as a build whose songs' facts are not read yet.
            self.cat.facts_kept_past_builds_for_tests();
        }

        /// The library built from what the catalogue holds now, and the facts read again at the next asking.
        pub fn built(&self) {
            self.built_and_not_read();
            self.cat.facts_forgotten_for_tests();
        }

        /// The libraries, one to a folder, as `Library::index_libraries` would give them.
        pub fn libraries(&self) -> Vec<index::Library> {
            (0..self.roots.len() as i64).map(|id| index::Library { id, key: format!("library-{id}"), name: format!("Library {id}"), order: id as u32, ..index::Library::default() }).collect()
        }

        pub fn index(&self) -> Index {
            whole(&self.serve, self.libraries(), Some("ann")).unwrap()
        }
    }

    /// A number of /proc/self/status, in MB: what the system says this process holds.
    fn status_mb(field: &str) -> f64 {
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let line = status.lines().find(|l| l.starts_with(field)).unwrap_or("");
        line.split_whitespace().nth(1).and_then(|kb| kb.parse::<f64>().ok()).unwrap_or(0.0) / 1024.0
    }

    /// `rows` in the served library's tables, as a build leaves them, for what reads them.
    fn filled(s: &Served, rows: &index::Rows) {
        let db = s.serve.library.writer_for_tests();
        let tx = db.unchecked_transaction().unwrap();
        for a in &rows.artists {
            tx.execute("INSERT INTO artists (id, name, album_count, song_count, order_name) VALUES (?1, ?2, 1, 1, ?3)", rusqlite::params![ids::artist(a.id), a.name, a.sort]).unwrap();
        }
        for r in &rows.records {
            let id = ids::record(r.id);
            tx.execute(
                "INSERT INTO albums (id, name, artist, artist_id, year, original_year, genres, song_count, duration_ms, size, discs, created, compilation, order_name, record, release_type, secondary, whole_tracks)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, 1, 1, 1, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                rusqlite::params![id, r.title, r.artist, ids::artist(r.artist_ids[0]), r.year, r.original_year, r.genres.join("\u{1f}"), r.added, r.compilation, r.sort, r.id, r.kind, r.secondary.join("\u{1f}"), r.whole_tracks],
            )
            .unwrap();
            for (n, a) in r.artist_ids.iter().enumerate() {
                tx.execute("INSERT INTO album_artists (album_id, artist_id, name, position) VALUES (?1, ?2, '', ?3)", rusqlite::params![id, ids::artist(*a), n as i64]).unwrap();
            }
            for c in &r.copies {
                tx.execute(
                    "INSERT INTO copies (album, folder, dir, format, min_kbps, size, added, tracks, bits, rate, short) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0)",
                    rusqlite::params![id, c.library, c.dir, c.format, c.min_kbps, c.size.map_or(0, |x| x as i64), c.added, c.tracks, c.bits, c.rate],
                )
                .unwrap();
            }
        }
        for t in &rows.tracks {
            let id = cratarr_rules::ids::song(t.id);
            tx.execute(
                "INSERT INTO songs (id, pid, folder, rel, path, album_id, title, artist, album, track_no, disc_no, size, order_title) VALUES (?1, ?1, 0, ?2, ?2, ?3, ?4, ?5, '', ?6, ?7, 1, ?4)",
                rusqlite::params![id, t.facts.rel, ids::record(t.record), t.title, t.artist, t.number, t.disc],
            )
            .unwrap();
            // The album artist comes from the record, as the library has it: only the song's own here.
            for (n, a) in t.artist_ids.iter().take(1).enumerate() {
                tx.execute("INSERT INTO song_artists (song_id, artist_id, name, position) VALUES (?1, ?2, '', ?3)", rusqlite::params![id, ids::artist(*a), n as i64]).unwrap();
            }
        }
        tx.commit().unwrap();
    }

    /// What a whole build costs at the real library's size, in the server's own code, with the crates' facts held as they are on a
    /// server. The bytes and the memory are what they are; the times are an unoptimised test build's, and this test's allocator
    /// is not the image's musl, so read them for how much there is to do. The size on the wire is made-up names', which repeat
    /// less than real ones.
    #[test]
    #[ignore = "a measure: rt-side.sh test measured_a_build --ignored --nocapture --test-threads=1"]
    fn measured_a_build_at_34_000_tracks() {
        let s = served("measured", &[CopyKind::Main, CopyKind::Own, CopyKind::Incoming]);
        let (rows, heard) = index::made_up(34_000, 1);
        filled(&s, &rows);
        let libraries = rows.libraries.clone();
        let sounds: HashMap<i64, Arc<[f32]>> = heard.iter().filter_map(|(t, v)| Some((*t, Arc::from(cratarr_rules::similarity::mean_sound(&[v.as_slice()])?)))).collect();
        drop(heard);
        let facts: Vec<Facts> = rows.tracks.iter().map(|t| Facts { sound: sounds.get(&t.id).cloned(), ..t.facts.clone() }).collect();
        let tracks = rows.tracks.len();
        drop(rows);
        let (before, hwm_before) = (status_mb("VmRSS"), status_mb("VmHWM"));
        let started = std::time::Instant::now();
        let index = build(&s.serve, &facts, &libraries, 1).unwrap();
        let built = started.elapsed();
        let saved_at = std::time::Instant::now();
        let bytes = index.save();
        let saved = saved_at.elapsed();
        let zipped_at = std::time::Instant::now();
        let packed = Bytes::of(bytes.clone(), true).unwrap();
        let zipped = zipped_at.elapsed();
        let (held, top) = (status_mb("VmRSS"), status_mb("VmHWM"));
        let sounds_at = std::time::Instant::now();
        let sound_bytes = sounds_of(&facts, &index).save();
        let sounds_took = sounds_at.elapsed();
        let zipped_at = std::time::Instant::now();
        let sounds_packed = Bytes::of(sound_bytes.clone(), true).unwrap();
        let sounds_zipped = zipped_at.elapsed();
        println!("sounds: made and saved {sounds_took:?}, gzip {sounds_zipped:?}; bytes {}, gzip {} ({:.0}%); resident top now {:.1}", sound_bytes.len(), sounds_packed.bytes.len(), sounds_packed.bytes.len() as f64 * 100.0 / sound_bytes.len() as f64, status_mb("VmHWM"));
        // Every track with a fit and one heard skip's likeness, and every fifth played: an account that listens a lot.
        let marks: Vec<index::Mark> = facts.iter().enumerate().filter_map(|(n, f)| Some(index::Mark { track: f.track?, fit: Some(n as f64 / 34_567.0), skipped: Some(n as f64 / 76_543.0), plays: if n % 5 == 0 { n as u32 % 40 } else { 0 }, last: (n % 5 == 0).then_some(1_700_000_000 + n as i64 * 977), rating: None, skips: 0 })).collect();
        let own = index::Marks::build(1, &marks).save();
        println!("an account's marks: bytes {}, gzip {}", own.len(), Bytes::of(own.clone(), true).unwrap().bytes.len());
        println!("{tracks} tracks: build {built:?}, save {saved:?}, gzip {zipped:?}");
        println!("bytes {}, gzip {} ({:.0}%)", bytes.len(), packed.bytes.len(), packed.bytes.len() as f64 * 100.0 / bytes.len() as f64);
        println!("resident {before:.1} MB before, {held:.1} with the index and its bytes held, top {top:.1} (top before {hwm_before:.1}): a build costs {:.1} MB at its top", top - before);
    }

    fn album(title: &str, artist: &str, track: &str) -> Vec<(&'static str, String)> {
        vec![("album", title.to_string()), ("albumartist", artist.to_string()), ("artist", artist.to_string()), ("title", track.to_string())]
    }

    /// One album in a folder.
    fn with_album(s: &Served, folder: i64, dir: &str, title: &str, artist: &str, tracks: &[&str]) {
        let tags: Vec<(String, Vec<(&'static str, String)>)> = tracks.iter().enumerate().map(|(n, t)| (format!("{dir}/{n:02} {t}.flac"), album(title, artist, t))).collect();
        let tags: Vec<(&str, Vec<(&str, &str)>)> = tags.iter().map(|(rel, t)| (rel.as_str(), t.iter().map(|(k, v)| (*k, v.as_str())).collect())).collect();
        let files: Vec<(&str, &[(&str, &str)])> = tags.iter().map(|(rel, t)| (*rel, t.as_slice())).collect();
        s.add(folder, &files);
    }

    #[test]
    fn a_tracks_row_is_what_the_library_serves_and_the_crates_read() {
        let s = served("row", &[CopyKind::Main]);
        with_album(&s, 0, "A/B", "Record", "Someone", &["First", "Second"]);
        s.built();
        let index = s.index();
        let rows = index.rows();
        assert_eq!((rows.tracks.len(), rows.records.len(), rows.libraries.len()), (2, 1, 1));
        let first = rows.tracks.iter().find(|t| t.title == "First").unwrap();
        assert_eq!(first.artist.as_deref(), Some("Someone"));
        assert_eq!(first.facts.rel, "A/B/00 First.flac");
        assert_eq!(first.facts.folders, [0]);
        assert_eq!(first.facts.track, Some(first.id));
        let record = index.record(first.record).unwrap();
        assert_eq!((record.title.as_str(), record.artist.as_str()), ("Record", "Someone"));
        assert_eq!(record.copies.iter().map(|c| (c.library, c.dir.as_str(), c.tracks)).collect::<Vec<_>>(), [(0, "A/B", 2)]);
        assert_eq!(first.artist_ids.len(), 2, "the track's artist, then the album artist");
        let artist = index.artist(first.artist_ids[0]).unwrap();
        assert_eq!((artist.name.as_str(), record.artist_ids.as_slice()), ("Someone", &first.artist_ids[..1]));
    }

    /// The artist store's pictures as a test sets them: an address by artist id, none for the stand-in.
    #[derive(Default)]
    struct Pictures(std::sync::Mutex<HashMap<String, String>>);

    impl cratarr_served::serve::services::ArtistPictures for Pictures {
        fn addresses(&self, artists: &[String]) -> HashMap<String, String> {
            let kept = self.0.lock().unwrap();
            artists.iter().filter_map(|a| Some((a.clone(), kept.get(a)?.clone()))).collect()
        }

        /// What it holds, as a stamp: any change moves it.
        fn stamp(&self) -> u64 {
            use std::hash::{Hash, Hasher};
            let mut kept: Vec<(String, String)> = self.0.lock().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            kept.sort();
            let mut h = std::collections::hash_map::DefaultHasher::new();
            kept.hash(&mut h);
            h.finish()
        }
    }

    /// PIC.2 in device mode: every artist row of a device's index carries the server's one picture field, its versioned address
    /// (PIC.5) as the artist store shows it; an artist showing none carries none (the stand-in), never a record's cover; a changed
    /// picture is a new address, and it comes to a device by the feed. Red first: the index's artists carried no picture.
    #[test]
    fn every_artist_in_a_devices_index_carries_its_picture() {
        let s = served("pictures", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Ágætis byrjun", "Sigur Rós", &["Svefn-g-englar"]);
        with_album(&s, 0, "G", "Further", "Grouch", &["One"]);
        s.built();
        let pictures = Arc::new(Pictures::default());
        s.serve.set_artist_pictures(pictures.clone());
        let index = s.index();
        let id_of = |name: &str| index.rows().artists.iter().find(|a| a.name == name).map(|a| a.id).unwrap();
        let (sigur, grouch) = (id_of("Sigur Rós"), id_of("Grouch"));
        let first = format!("/api/artists/ar-{sigur}/photo?v=1111111111111111");
        pictures.0.lock().unwrap().insert(format!("ar-{sigur}"), first.clone());
        let mut device = device_of(&s);
        assert_eq!(device.artist(sigur).and_then(|a| a.picture), Some(first), "Sigur Rós: the photo's address, as the field carries it");
        assert_eq!(device.artist(grouch).map(|a| a.picture), Some(None), "Grouch: the stand-in, never Further's cover");
        // PIC.5: the photo changes, so its address does; the device follows by the feed.
        let changed = format!("/api/artists/ar-{sigur}/photo?v=2222222222222222");
        pictures.0.lock().unwrap().insert(format!("ar-{sigur}"), changed.clone());
        in_step(&s, &mut device);
        assert_eq!(device.artist(sigur).and_then(|a| a.picture), Some(changed), "the new address, by the feed");
    }

    /// The feed applied, to where it says nothing more. Refused, or told to start again: the test's failure.
    fn fed(s: &Served, device: &mut Index) {
        match feed(&s.serve, &s.libraries(), Some("ann"), device.rev(), false).unwrap() {
            Feed::Changes(sent) => device.apply(&index::Changes::load(&sent.bytes).unwrap()).unwrap(),
            Feed::Same => {}
            Feed::Whole { rev } => panic!("told to start again at {rev}, from {}", device.rev()),
        }
    }

    /// The owner's proof for D10: what a device comes to by the feed is what a fresh fetch says, to the byte.
    fn in_step(s: &Served, device: &mut Index) {
        fed(s, device);
        assert!(device.save() == s.index().save(), "{:?}\nfresh {:?}", device.rows(), s.index().rows());
    }

    /// A device that holds the library as `s` has it.
    fn device_of(s: &Served) -> Index {
        Index::load(&s.index().save()).unwrap()
    }

    fn title_of(index: &Index, track: i64) -> String {
        index.track(track).unwrap().title
    }

    #[test]
    fn a_retag_comes_by_the_feed() {
        let s = served("retag", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["First", "Second"]);
        s.built();
        let mut device = device_of(&s);
        s.cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(0), "A/00 First.flac", &album("Record", "Someone", "Renamed").iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>());
        s.built();
        in_step(&s, &mut device);
        let track = s.cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/00 First.flac").unwrap();
        assert_eq!(title_of(&device, track), "Renamed");
    }

    /// The write is logged before the library is built from it, and a device asking in between is sent the row as it stands then:
    /// the build moves it again with no write, and only the row's print can say so.
    #[test]
    fn a_device_asking_between_a_write_and_its_build_is_told_again_after_the_build() {
        let s = served("between", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["First", "Second"]);
        s.built();
        let mut device = device_of(&s);
        s.cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(0), "A/00 First.flac", &album("Record", "Someone", "Renamed").iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>());
        in_step(&s, &mut device);
        let track = s.cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/00 First.flac").unwrap();
        assert_eq!(title_of(&device, track), "First", "not built yet");
        s.built();
        in_step(&s, &mut device);
        assert_eq!(title_of(&device, track), "Renamed");
    }

    #[test]
    fn a_keep_comes_by_the_feed() {
        let s = served("keep", &[CopyKind::Main, CopyKind::Incoming]);
        with_album(&s, 0, "A", "Stays", "Someone", &["One"]);
        with_album(&s, 1, "B", "Comes", "Someone", &["Two"]);
        s.built();
        let mut device = device_of(&s);
        let track = s.cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "B/00 Two.flac").unwrap();
        assert_eq!(device.track(track).unwrap().facts.folders, [1]);
        std::fs::create_dir_all(s.roots[0].join("B")).unwrap();
        std::fs::rename(s.roots[1].join("B/00 Two.flac"), s.roots[0].join("B/00 Two.flac")).unwrap();
        s.cat.move_files(1, "B", 0, "B").unwrap();
        s.built();
        in_step(&s, &mut device);
        assert_eq!(device.track(track).unwrap().facts.folders, [0], "the same track, in the library it was added to");
        assert_eq!(device.record(device.track(track).unwrap().record).unwrap().copies[0].library, 0);
    }

    #[test]
    fn a_delete_takes_its_track_its_record_and_who_only_it_named() {
        let s = served("delete", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Stays", "Someone", &["One", "Three", "Four"]);
        with_album(&s, 0, "B", "Goes", "Another", &["Two"]);
        s.built();
        let mut device = device_of(&s);
        let track = s.cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "B/00 Two.flac").unwrap();
        let (record, artist) = (device.track(track).unwrap().record, device.track(track).unwrap().artist_ids[0]);
        s.cat.mark_trashed(cratarr_domain::ids::FolderKey::of_row(0), "B/00 Two.flac", "token").unwrap();
        s.built();
        in_step(&s, &mut device);
        assert!(device.track(track).is_none() && device.record(record).is_none() && device.artist(artist).is_none());
    }

    /// The other copy stays: its record is what changed, and no row of the track's own says so but its folders.
    #[test]
    fn one_of_two_copies_going_changes_its_track_and_its_record() {
        let s = served("copy", &[CopyKind::Main, CopyKind::Incoming]);
        with_album(&s, 0, "A", "Both", "Someone", &["One"]);
        with_album(&s, 1, "A", "Both", "Someone", &["One"]);
        with_album(&s, 0, "B", "Beside", "Someone", &["Two", "Three", "Four"]);
        s.built();
        let mut device = device_of(&s);
        let track = s.cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/00 One.flac").unwrap();
        let record = device.track(track).unwrap().record;
        assert_eq!(device.record(record).unwrap().copies.len(), 2);
        s.cat.mark_trashed(cratarr_domain::ids::FolderKey::of_row(1), "A/00 One.flac", "token").unwrap();
        s.built();
        in_step(&s, &mut device);
        let row = device.track(track).unwrap();
        assert_eq!((device.record(record).unwrap().copies.len(), row.facts.folders.as_slice(), row.facts.lines.len()), (1, &[0][..], 0));
    }

    /// HD12 (kind 6, H5): the index is built from `holding()`: Night Ferry's copy of 7 against its list of 10 reads Partly { 7, 10 },
    /// and Signal, whole, carries none. Changed by design (VR01's C14; the owner's OQ-VR-3 (b); VR16 (b), VR47):
    /// `whole_tracks` comes from a picked list alone, so Night Ferry carries none until root picks its list, then 10, and none again
    /// after Reset. Red first: 10 unpicked (device_index.rs's `whole_tracks` read the shortest list, picked or not).
    #[test]
    fn the_index_is_built_from_holding_and_resolve() {
        let s = served("hd12", &[CopyKind::Main]);
        let titles: Vec<String> = (1..=10).map(|n| format!("Night Ferry {n}")).collect();
        let seven: Vec<&str> = titles[..7].iter().map(String::as_str).collect();
        with_album(&s, 0, "Glass Harbour/Night Ferry", "Night Ferry", "Glass Harbour", &seven);
        with_album(&s, 0, "Glass Harbour/Signal", "Signal", "Glass Harbour", &["Pier", "Landing"]);
        s.built();
        let id = |title: &str| s.index().rows().records.iter().find(|r| r.title == title).map(|r| r.id).expect(title);
        let (night_ferry, signal) = (id("Night Ferry"), id("Signal"));
        let list = |names: &[&str]| -> Vec<cratarr_domain::facts::RefTrack> {
            names.iter().enumerate().map(|(n, t)| cratarr_domain::facts::RefTrack { side: None, disc: 1, position: n as u32 + 1, title: t.to_string(), length_ms: None, recording: None }).collect()
        };
        let ten: Vec<&str> = titles.iter().map(String::as_str).collect();
        s.cat.set_reference_tracks(night_ferry, "musicbrainz", &list(&ten)).unwrap();
        s.cat.set_reference_tracks(signal, "musicbrainz", &list(&["Pier", "Landing"])).unwrap();
        let rows = s.index().rows();
        let row = |id: i64| rows.records.iter().find(|r| r.id == id).unwrap().clone();
        let (nf, sg) = (row(night_ferry), row(signal));
        assert_eq!((nf.whole_tracks, nf.copies.iter().map(|c| c.tracks).collect::<Vec<_>>()), (None, vec![7]), "its copy 7, no count before a pick");
        assert_eq!(sg.whole_tracks, None, "whole: none to make up");
        // VR39 (HD12's kind half): the index's kind is `resolve()`'s type, the one the record's Head shows: a had record's by the
        // release type rule over its copy, as built (`Serve::record_types`, what the record's view reads).
        let album = ids::record(night_ferry);
        let built = s.serve.record_types(std::slice::from_ref(&album)).remove(&album).and_then(|(kind, _)| kind);
        assert!(built.is_some(), "typed by the rule at its build");
        assert_eq!(nf.kind, cratarr_domain::facts::resolve_type(None, built.as_deref(), None, &[]).value, "one rule for the index and the Head");
        // Root picks MusicBrainz's list (the list 0.17 kept, keyed by none until the step keys it): the count shows, 10.
        let kept = s.cat.lists_kept(night_ferry).unwrap();
        s.cat.pick_list(night_ferry, Some(&kept[0].reference)).unwrap();
        let picked = s.index().rows().records.iter().find(|r| r.id == night_ferry).unwrap().whole_tracks;
        assert_eq!(picked, Some(10), "from the picked list");
        s.cat.pick_list(night_ferry, None).unwrap();
        let reset = s.index().rows().records.iter().find(|r| r.id == night_ferry).unwrap().whole_tracks;
        assert_eq!(reset, None, "after Reset, none again");

        // VR49: a record's secondaries are one set naming their sources: the served words (`albums.secondary`), the index's and the
        // record's view (the domain's one rule over what the build heard, with the hand's) carry the same words in the same order.
        // Tide Tables: MusicBrainz's Live on its release, Discogs' Soundtrack and Live; a split (two artists under Various Artists):
        // the rule gives none, MusicBrainz's Compilation shows, named; then a hand's list, final.
        let tide: Vec<(String, Vec<(&str, String)>)> = ["Ebb", "Flow"]
            .iter()
            .enumerate()
            .map(|(n, t)| {
                let tags = vec![("album", "Tide Tables".to_string()), ("albumartist", "Glass Harbour".to_string()), ("artist", "Glass Harbour".to_string()), ("title", t.to_string())];
                (format!("Glass Harbour/Tide Tables/{n:02} {t}.flac"), [tags, vec![("musicbrainz_albumid", "rel-tide".to_string())]].concat())
            })
            .collect();
        let split: Vec<(String, Vec<(&str, String)>)> = [("Kelpe", "Drome"), ("Anz", "Ex")]
            .iter()
            .enumerate()
            .map(|(n, (a, t))| (format!("Various/Split/{n:02} {t}.flac"), vec![("album", "Split".to_string()), ("albumartist", "Various Artists".to_string()), ("artist", a.to_string()), ("title", t.to_string()), ("musicbrainz_albumid", "rel-split".to_string())]))
            .collect();
        let pair: Vec<(String, Vec<(&str, String)>)> = [("Kelpe", "Rooms"), ("Anz", "Halls")]
            .iter()
            .enumerate()
            .map(|(n, (a, t))| (format!("Various/Pair/{n:02} {t}.flac"), vec![("album", "Pair".to_string()), ("albumartist", "Various Artists".to_string()), ("artist", a.to_string()), ("title", t.to_string())]))
            .collect();
        for files in [&tide, &split, &pair] {
            let tags: Vec<(&str, Vec<(&str, &str)>)> = files.iter().map(|(rel, t)| (rel.as_str(), t.iter().map(|(k, v)| (*k, v.as_str())).collect())).collect();
            s.add(0, &tags.iter().map(|(rel, t)| (*rel, t.as_slice())).collect::<Vec<_>>());
        }
        s.built();
        let (tide_id, split_id) = (id("Tide Tables"), id("Split"));
        let kept = |k: &str, words: &[&str]| (k.to_string(), (Some("album".to_string()), words.iter().map(|w| w.to_string()).collect::<Vec<String>>()));
        s.serve.library.set_release_types(HashMap::from([
            kept("mb:rel-tide", &["live"]),
            kept(&format!("dc:{}", ids::record(tide_id)), &["soundtrack", "live"]),
            kept("mb:rel-split", &["compilation"]),
        ]));
        s.built();
        let words_of = |record: i64| -> (Vec<String>, Vec<String>, Vec<(String, Vec<String>)>) {
            let album = ids::record(record);
            let served = s.serve.record_types(std::slice::from_ref(&album)).remove(&album).map(|(_, w)| w).unwrap_or_default();
            let indexed = s.index().rows().records.iter().find(|r| r.id == record).unwrap().secondary.clone();
            let h = s.serve.library.secondaries_heard(&album).unwrap().unwrap();
            let said = |source: &str, words: Option<Vec<String>>| words.map(|w| cratarr_domain::facts::Said { reference: None, source: source.to_string(), value: Some(w), guessed: false });
            let hand = s.serve.userdata.overrides_of(&album).unwrap().secondary;
            let heard: Vec<_> = said("musicbrainz", h.musicbrainz).into_iter().chain(said("discogs", h.discogs)).collect();
            let view = cratarr_domain::facts::secondaries(hand.as_deref(), &heard, &h.rule).into_iter().map(|s| (s.word, s.by)).collect();
            (served, indexed, view)
        };
        let named = |pairs: &[(&str, &[&str])]| pairs.iter().map(|(w, by)| (w.to_string(), by.iter().map(|b| b.to_string()).collect())).collect::<Vec<_>>();
        let (served, indexed, view) = words_of(tide_id);
        assert_eq!(view, named(&[("live", &["musicbrainz", "discogs"]), ("soundtrack", &["discogs"])]), "one set, each word naming its sources");
        assert_eq!((served.clone(), indexed), (vec!["live".to_string(), "soundtrack".to_string()], served), "the served words and the index's: the view's, in its order");
        let (served, indexed, view) = words_of(split_id);
        assert_eq!(view, named(&[("compilation", &["musicbrainz"])]), "a split: the rule's none, MusicBrainz's named");
        assert_eq!((served.clone(), indexed), (vec!["compilation".to_string()], served));
        let (served, indexed, view) = words_of(id("Pair"));
        assert!(view.is_empty() && served.is_empty() && indexed.is_empty(), "never the rule's Compilation on a split: {served:?}");
        // A hand's list is final: MusicBrainz's and Discogs' left out; Reset brings back the union.
        let album = ids::record(tide_id);
        s.serve.userdata.set_overrides(std::slice::from_ref(&album), &[("secondary".to_string(), Some(serde_json::json!(["remix"])))], 100).unwrap();
        s.serve.library.set_overrides(s.serve.userdata.overrides().unwrap());
        s.built();
        let (served, indexed, view) = words_of(tide_id);
        assert_eq!((view, served, indexed), (named(&[("remix", &["hand"])]), vec!["remix".to_string()], vec!["remix".to_string()]), "the hand alone");
        s.serve.userdata.set_overrides(std::slice::from_ref(&album), &[("secondary".to_string(), None)], 101).unwrap();
        s.serve.library.set_overrides(s.serve.userdata.overrides().unwrap());
        s.built();
        assert_eq!(words_of(tide_id).0, ["live", "soundtrack"], "after Reset, the union again");
    }

    /// What the library's build makes of what is no file: a year set by hand, a type, a whole release's count. Nothing is written
    /// to the catalogue, and no trigger can see it.
    #[test]
    fn a_records_row_moved_by_the_library_alone_comes_by_the_feed() {
        let s = served("library", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["One"]);
        // Now as production's facts are (the record's year is its tracks' too, SIM.21): a record beside it the change leaves alone,
        // so its tracks' rows that move are a minority, which the feed carries (more than half: the whole index, by design).
        with_album(&s, 0, "B", "Other", "Someone", &["Two", "Three"]);
        s.built();
        let mut device = device_of(&s);
        let head = s.cat.index_rev().unwrap();
        s.serve.library.writer_for_tests().execute("UPDATE albums SET year = 1999 WHERE name = 'Record'", []).unwrap();
        s.serve.build_passed_for_tests();
        assert_eq!(s.cat.index_rev().unwrap(), head, "no write to anything a trigger sees");
        in_step(&s, &mut device);
        assert_eq!(device.rows().records.iter().find(|r| r.title == "Record").and_then(|r| r.year), Some(1999));
    }

    /// `tags`, `labels`, `release_types`, `moods`: read from elsewhere, or worked out over the whole library, so a track's row moves
    /// with no write to it. A reading is what says so.
    #[test]
    fn what_a_new_reading_says_of_a_row_comes_by_the_feed_with_no_write_to_it() {
        let s = served("reading", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["One", "Two"]);
        s.built();
        let facts = s.cat.crate_facts_for_request().unwrap();
        let mut device = device_of(&s);
        let libraries = s.libraries();
        let changed: Vec<(&str, fn(&mut Facts))> = vec![
            ("tags", |f| f.tags = vec!["night".into()]),
            ("labels", |f| f.labels = vec!["Warp".into()]),
            ("types", |f| f.release_types = vec!["EP".into()]),
            ("moods", |f| f.moods = vec!["sad".into()]),
        ];
        let at = s.cat.index_rev().unwrap();
        for (what, change) in changed {
            let mut read: Vec<Facts> = facts.to_vec();
            read.iter_mut().filter(|f| f.rel.contains("One")).for_each(change);
            let read = Arc::new(read);
            let mut turn = s.serve.device_turn();
            let head = s.cat.index_rev().unwrap();
            let asked = Asked { facts: &read, read_at: head, libraries: &libraries, account: Some("ann"), since: device.rev(), takes_gzip: false };
            let Feed::Changes(sent) = feed_on(&s.serve, &mut turn, &asked).unwrap() else { panic!("{what}: no changes") };
            device.apply(&index::Changes::load(&sent.bytes).unwrap()).unwrap();
            let fresh = build(&s.serve, &read, &libraries, device.rev()).unwrap();
            assert!(device.save() == fresh.save(), "{what}");
        }
        assert!(device.rev() > at);
    }

    #[test]
    fn a_tracks_mark_is_its_fit_what_it_is_like_of_the_skipped_and_what_was_done_with_it() {
        use cratarr_rules::crates::Use;
        let fits = HashMap::from([(cratarr_rules::ids::song(1), 0.75), (cratarr_rules::ids::song(2), 0.5), ("al-3".to_string(), 0.1)]);
        let skipped = HashMap::from([(cratarr_rules::ids::song(2), 0.25)]);
        let uses = HashMap::from([(1, Use { plays: 3, last: Some(100), rating: Some(4), skips: 2 }), (5, Use { plays: 1, ..Use::default() })]);
        let marks = index::Marks::build(1, &marks_of(&fits, &skipped, &uses));
        assert_eq!(marks.of(1).unwrap(), index::Mark { track: 1, fit: Some(0.75), skipped: None, plays: 3, last: Some(100), rating: Some(4), skips: 2 });
        assert_eq!(marks.of(2).unwrap(), index::Mark { track: 2, fit: Some(0.5), skipped: Some(0.25), ..index::Mark::default() });
        assert_eq!(marks.of(5).unwrap().plays, 1, "played, and no fit known");
        assert_eq!(marks.rows().len(), 3, "and no row of what is no track");
    }

    /// A reading of `s`'s facts with these tracks heard, for the sounds' feed.
    fn with_sounds(s: &Served, heard: &[(i64, &[f32])]) -> Arc<Vec<Facts>> {
        let mut read: Vec<Facts> = s.cat.crate_facts_for_request().unwrap().to_vec();
        for f in &mut read {
            f.sound = heard.iter().find(|h| Some(h.0) == f.track).map(|h| Arc::from(h.1));
        }
        Arc::new(read)
    }

    fn sounds_at(s: &Served, read: &Arc<Vec<Facts>>, since: i64) -> Feed {
        let (libraries, mut turn) = (s.libraries(), s.serve.device_turn());
        let read_at = s.cat.index_rev().unwrap();
        sounds_feed_on(&s.serve, &mut turn, &Asked { facts: read, read_at, libraries: &libraries, account: Some("ann"), since, takes_gzip: false }).unwrap()
    }

    /// The sounds' own proof: what comes by their feed is what a fresh fetch says, to the byte.
    #[test]
    fn a_sound_comes_by_its_own_feed_as_a_fresh_fetch_says_it() {
        let s = served("sounds", &[CopyKind::Main]);
        let names = ["One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine"];
        with_album(&s, 0, "A", "Record", "Someone", &names);
        s.built();
        let tracks: Vec<i64> = names.iter().enumerate().map(|(n, t)| s.cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), &format!("A/{n:02} {t}.flac")).unwrap()).collect();
        let (near, far) = (vec![1.0f32, 0.0, 0.0], vec![0.0f32, 1.0, 0.0]);
        let heard = |first: &[f32], last: usize| -> Vec<(i64, Vec<f32>)> { (0..8).map(|n| (tracks[if n == 7 { last } else { n }], if n == 0 { first.to_vec() } else { near.clone() })).collect() };
        let reading = |rows: &[(i64, Vec<f32>)]| with_sounds(&s, &rows.iter().map(|(t, v)| (*t, v.as_slice())).collect::<Vec<_>>());
        let read = reading(&heard(&near, 7));
        // The first prints, as a device's first fetch makes them.
        let libraries = s.libraries();
        let index = {
            let mut turn = s.serve.device_turn();
            let read_at = s.cat.index_rev().unwrap();
            settle(&s.serve, &mut turn, &read, read_at, &libraries).unwrap().index.clone()
        };
        let mut held = Sounds::load(&sounds_of(&read, &index).save()).unwrap();
        assert_eq!((held.len(), held.rev()), (8, index.rev()));
        assert_eq!(sounds_at(&s, &read, held.rev()), Feed::Same);

        let read = reading(&heard(&far, 8));
        let Feed::Changes(sent) = sounds_at(&s, &read, held.rev()) else { panic!("no changes") };
        let changes = index::SoundChanges::load(&sent.bytes).unwrap();
        assert_eq!(changes.counts(), (2, 1), "one changed, one new, one gone");
        held.apply(&changes).unwrap();
        let fresh = build(&s.serve, &read, &libraries, changes.to()).unwrap();
        assert!(held.save() == sounds_of(&read, &fresh).save(), "as a fresh fetch says");
        assert_eq!(sounds_at(&s, &read, held.rev()), Feed::Same);
    }

    /// SCENARIOS-S4 S4.1a: a whole fetch at a state already built sends what was kept, and builds nothing (a build would fail here).
    #[test]
    fn a_whole_fetch_at_the_same_state_builds_nothing() {
        keep_for_tests(std::time::Duration::from_secs(60));
        let s = served("kept", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["One"]);
        s.built();
        let first = whole_bytes(&s.serve, &s.libraries(), Some("ann"), true).unwrap();
        s.serve.library.writer_for_tests().execute("ALTER TABLE songs RENAME TO songs_away", []).unwrap();
        let again = whole_bytes(&s.serve, &s.libraries(), Some("ann"), true);
        s.serve.library.writer_for_tests().execute("ALTER TABLE songs_away RENAME TO songs", []).unwrap();
        assert_eq!(again.unwrap(), first, "the kept bytes");
        assert_eq!(whole_bytes(&s.serve, &s.libraries(), Some("ann"), true).unwrap(), Bytes::of(s.index().save(), true).unwrap(), "as a fresh build");
    }

    /// S4.1a: an index kept is sent only while what it was settled from stands. One settled before a build (the library read
    /// in, its credits and types made) is settled again by the next fetch, never sent for the rest of `KEEP_FOR`.
    #[test]
    fn a_whole_fetch_after_a_build_holds_what_the_build_made() {
        keep_for_tests(std::time::Duration::from_secs(60));
        let s = served("kept-built", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["One"]);
        s.built();
        whole_bytes(&s.serve, &s.libraries(), Some("ann"), true).unwrap();
        with_album(&s, 0, "B", "Arrived", "Someone Else", &["Two", "Three"]);
        s.built();
        let index = whole(&s.serve, s.libraries(), Some("ann")).unwrap();
        assert_eq!(index.tracks(), 3, "the record read in, its tracks with the first's: settled again after the build");
    }

    /// The crates' facts wait for the library's first check since it opened (built or not): read before it, every file's facts
    /// would hold none of its credits or release types, and a device's first index would be settled from them.
    #[test]
    fn no_facts_before_the_librarys_first_check_then_its_credits() {
        let s = served("before-check", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["One"]);
        assert!(s.cat.crate_facts_for_request().is_err(), "none yet: they would credit no one");
        s.built();
        let facts = s.cat.crate_facts_for_request().unwrap();
        assert!(!facts.is_empty() && facts.iter().all(|f| !f.credits.is_empty()), "after the check, each file with its credits");
    }

    /// S4.1a: the sounds the same, and sent plain: gzip saves them 1% for 1.25 s of a CPU at 34,000 tracks (`measured_a_build`).
    #[test]
    fn the_sounds_at_the_same_state_build_nothing_and_go_plain() {
        keep_for_tests(std::time::Duration::from_secs(60));
        let s = served("kept-sounds", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["One"]);
        s.built();
        let first = sounds_bytes(&s.serve, &s.libraries(), Some("ann"), true).unwrap();
        assert!(!first.gzip, "plain, whoever takes gzip");
        s.serve.library.writer_for_tests().execute("ALTER TABLE songs RENAME TO songs_away", []).unwrap();
        let again = sounds_bytes(&s.serve, &s.libraries(), Some("ann"), true);
        s.serve.library.writer_for_tests().execute("ALTER TABLE songs_away RENAME TO songs", []).unwrap();
        assert_eq!(again.unwrap(), first, "the kept bytes");
    }

    /// S4.1a: a device behind is fed from the kept index: a second device at the same rev builds nothing.
    #[test]
    fn a_device_behind_is_fed_from_the_kept_index() {
        let s = served("kept-feed", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["One"]);
        s.built();
        let device = device_of(&s);
        with_album(&s, 0, "B", "Another", "Someone Else", &["Two"]);
        s.built();
        let one = feed(&s.serve, &s.libraries(), Some("ann"), device.rev(), false).unwrap();
        assert!(matches!(one, Feed::Changes(_)), "{one:?}");
        // From here what the first feed settled is kept.
        keep_for_tests(std::time::Duration::from_secs(60));
        s.serve.library.writer_for_tests().execute("ALTER TABLE songs RENAME TO songs_away", []).unwrap();
        let two = feed(&s.serve, &s.libraries(), Some("ann"), device.rev(), false);
        s.serve.library.writer_for_tests().execute("ALTER TABLE songs_away RENAME TO songs", []).unwrap();
        assert_eq!(two.unwrap(), one, "the same changes, from the kept index");
    }

    #[test]
    fn with_nothing_moved_a_device_is_told_so_and_nothing_is_built() {
        let s = served("same", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["One"]);
        s.built();
        let device = device_of(&s);
        assert_eq!(feed(&s.serve, &s.libraries(), Some("ann"), device.rev(), false).unwrap(), Feed::Same);
        assert!(s.serve.device_turn().holds(&s.cat.crate_facts_for_request().unwrap(), s.serve.built_at(), s.serve.artist_pictures_stamp(), device.rev(), &s.libraries()));
        // Nothing can be built from this: a build would fail on it, and the answer shows none was tried.
        s.serve.library.writer_for_tests().execute("ALTER TABLE songs RENAME TO songs_away", []).unwrap();
        assert_eq!(feed(&s.serve, &s.libraries(), Some("ann"), device.rev(), false).unwrap(), Feed::Same);
        s.serve.library.writer_for_tests().execute("ALTER TABLE songs_away RENAME TO songs", []).unwrap();
    }

    /// A library's covers take hours on a NAS, and each is logged: a device told "changed" at each would ask for a whole build.
    #[test]
    fn a_cover_made_moves_the_log_and_no_row() {
        let s = served("cover", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["One"]);
        s.built();
        let rev = s.index().rev();
        s.cat.index_note("cover", 1).unwrap();
        let at = || stands_for(&s.serve, &s.libraries(), Some(rev)).unwrap();
        assert_eq!(at(), IndexStands { rev: rev + 1, changed: false, reset: None }, "the rev says a cover's feed has something");
        s.cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(0), "A/00 One.flac", &[("title", "Renamed")]);
        assert!(at().changed, "a row past it");
    }

    #[test]
    fn a_rev_no_longer_kept_or_ahead_of_the_log_starts_again() {
        let s = served("reset", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["One"]);
        s.built();
        let rev = s.index().rev();
        assert_eq!(feed(&s.serve, &s.libraries(), None, rev + 1, false).unwrap(), Feed::Whole { rev }, "ahead of the log");
        assert_eq!(feed(&s.serve, &s.libraries(), None, rev - 1, false).unwrap(), Feed::Whole { rev }, "from before what was first told");
    }

    /// Every line moves, so every row is sent: the whole costs less, and says it in one.
    #[test]
    fn the_first_folder_going_moves_every_line_and_starts_again() {
        let s = served("front", &[CopyKind::Main, CopyKind::Main]);
        with_album(&s, 0, "A", "First", "Someone", &["One"]);
        with_album(&s, 1, "B", "Second", "Someone", &["Two"]);
        with_album(&s, 1, "C", "Third", "Someone", &["Three"]);
        s.built();
        let device = device_of(&s);
        assert!(device.rows().tracks.iter().any(|t| t.facts.rel.starts_with("../")), "lines climb out of the first folder");
        s.cat.set_folders(vec![s.roots[1].clone()]).unwrap();
        s.serve.library.set_kinds(vec![(1, CopyKind::Main)]);
        s.built();
        let libraries = vec![s.libraries().remove(1)];
        let Feed::Whole { rev } = feed(&s.serve, &libraries, Some("ann"), device.rev(), false).unwrap() else { panic!("rows for every line") };
        assert!(rev > device.rev());
    }

    /// A batch names what a device may not hold, or it would refuse the row: a new track's record, its artists, and the record's.
    #[test]
    fn a_new_record_brings_its_artists_and_a_device_takes_it() {
        let s = served("names", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Old", "Someone", &["One"]);
        with_album(&s, 0, "B", "Older", "Someone", &["Two"]);
        with_album(&s, 0, "D", "Oldest", "Someone", &["Four"]);
        s.built();
        let mut device = device_of(&s);
        with_album(&s, 0, "C", "New", "Another", &["Three"]);
        s.built();
        in_step(&s, &mut device);
        assert!(device.rows().records.iter().any(|r| r.title == "New"));
        assert!(device.rows().artists.iter().any(|a| a.name == "Another"));
    }

    /// A compilation's track logged by itself: its record's album artist is no artist of the track, as Radio has it.
    fn one_track_logged(name: &str) -> (Served, Rows, Index) {
        let s = served(name, &[CopyKind::Main]);
        s.add(0, &[("V/01.flac", &[("album", "Hits"), ("albumartist", "Various Artists"), ("artist", "Someone"), ("title", "One")])]);
        s.built();
        let index = s.index();
        let track = index.rows().tracks[0].id;
        let (rows, gone) = batch(&index, &BTreeMap::from([("track".to_string(), vec![track])]));
        assert_eq!((rows.tracks.len(), gone.tracks.len()), (1, 0));
        (s, rows, index)
    }

    /// The brief's "each changed row's record and artists": a device may hold none of what a row names, as a row can come into its
    /// sight with no change to what it names, and it would refuse the row.
    #[test]
    fn a_batch_brings_each_tracks_record() {
        let (_s, rows, _) = one_track_logged("batch-record");
        assert_eq!(rows.records.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["Hits"]);
    }

    #[test]
    fn a_batch_brings_each_tracks_artists() {
        let (_s, rows, _) = one_track_logged("batch-artists");
        assert!(rows.artists.iter().any(|a| a.name == "Someone"), "{:?}", rows.artists);
    }

    /// A compilation (NAMES.18, NAMES.20 row 4): "Various Artists" over five track artists, "Someone" on "One". Changed by design
    /// (DC3a): "Various Artists" over one track artist is that artist's record (row 3), so a compilation takes five.
    fn compilation(s: &Served) {
        let tracks = [("Someone", "One"), ("Another", "Two"), ("A Third", "Three"), ("A Fourth", "Four"), ("A Fifth", "Five")];
        let rows: Vec<(String, Vec<(&str, &str)>)> = tracks
            .iter()
            .enumerate()
            .map(|(n, (artist, title))| (format!("Various/Hits/{:02}.flac", n + 1), vec![("album", "Hits"), ("albumartist", "Various Artists"), ("artist", *artist), ("title", *title)]))
            .collect();
        let files: Vec<(&str, &[(&str, &str)])> = rows.iter().map(|(rel, tags)| (rel.as_str(), tags.as_slice())).collect();
        s.add(0, &files);
        s.built();
    }

    #[test]
    fn a_batch_brings_each_records_artists_who_are_no_artists_of_its_tracks() {
        let s = served("batch-various", &[CopyKind::Main]);
        compilation(&s);
        let index = s.index();
        let one = index.rows().tracks.iter().find(|t| t.title == "One").unwrap().id;
        let (rows, _) = batch(&index, &BTreeMap::from([("track".to_string(), vec![one])]));
        assert!(rows.artists.iter().any(|a| a.name == "Various Artists"), "{:?}", rows.artists);
    }

    /// All that a batch brings of a row makes a device of nothing whole.
    #[test]
    fn a_device_holding_nothing_of_a_batch_takes_it() {
        let (_s, rows, index) = one_track_logged("batch-taken");
        let (mut empty, set) = (Index::build(1, &Rows { libraries: rows.libraries.clone(), ..Rows::default() }).unwrap(), rows);
        empty.apply(&index::Changes::new(1, index.rev(), &set, Gone::default())).unwrap();
        assert_eq!(empty.save(), index.save());
    }

    #[test]
    fn a_feed_for_an_account_that_sees_less_leaves_out_what_it_cannot_see() {
        let s = served("narrow", &[CopyKind::Main, CopyKind::Own]);
        with_album(&s, 0, "A", "Theirs", "Someone", &["One"]);
        with_album(&s, 1, "B", "Hidden", "Another", &["Two"]);
        s.built();
        let facts = s.cat.crate_facts_for_request().unwrap();
        let every = s.libraries();
        let index = s.index();
        let narrow = build(&s.serve, &facts, &every[..1], index.rev()).unwrap();
        let (rows, gone) = batch(&narrow, &BTreeMap::from([("track".to_string(), index.rows().tracks.iter().map(|t| t.id).collect())]));
        assert_eq!(rows.tracks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["One"]);
        assert_eq!(gone.tracks.len(), 1, "what it cannot see, gone if it held it");
    }

    #[test]
    fn a_device_hears_where_the_log_stands_and_whether_to_ask() {
        let s = served("stands", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["One"]);
        s.built();
        let rev = s.index().rev();
        let at = |since: Option<i64>| stands_for(&s.serve, &s.libraries(), since).unwrap();
        assert_eq!(at(Some(rev)), IndexStands { rev, changed: false, reset: None });
        assert_eq!(at(None), IndexStands { rev, changed: true, reset: Some(true) }, "no rev, nothing to go on from");
        assert_eq!(at(Some(rev + 1)), IndexStands { rev, changed: true, reset: Some(true) });
        assert_eq!(at(Some(rev - 1)), IndexStands { rev, changed: true, reset: Some(true) }, "from before what is kept");
        s.cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(0), "A/00 One.flac", &[("title", "Renamed")]);
        assert_eq!(at(Some(rev)), IndexStands { rev: s.cat.index_rev().unwrap(), changed: true, reset: None }, "a write");
        s.index();
        let rev = s.cat.index_rev().unwrap();
        assert!(!at(Some(rev)).changed);
        let mut renamed = s.libraries();
        renamed[0].name = "Renamed".into();
        assert!(stands_for(&s.serve, &renamed, Some(rev)).unwrap().changed, "what has no rev of its own moves it too");
    }

    #[test]
    fn the_rev_is_read_before_the_rows_so_what_is_written_meanwhile_comes_again() {
        let s = served("rev", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["One", "Two", "Three"]);
        s.built();
        let mut device = device_of(&s);
        let (read_at, facts, libraries) = (s.cat.index_rev().unwrap(), s.cat.crate_facts_for_request().unwrap(), s.libraries());
        // Written after the log was read and before the rows are: they hold it or they do not.
        s.cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(0), "A/00 One.flac", &album("Record", "Someone", "Meanwhile").iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>());
        let mut turn = Settled::default();
        let index = settle(&s.serve, &mut turn, &facts, read_at, &libraries).unwrap().index.clone();
        drop(turn);
        assert_eq!(index.rev(), read_at, "not past what the write logged");
        s.built();
        in_step(&s, &mut device);
    }

    #[test]
    fn a_song_not_built_or_not_read_waits_for_both() {
        let s = served("waits", &[CopyKind::Main]);
        with_album(&s, 0, "A/B", "Record", "Someone", &["First"]);
        s.built();
        with_album(&s, 0, "C/D", "Other", "Someone", &["Second"]);
        assert_eq!(s.index().rows().tracks.len(), 1, "read, and no song yet");
        with_album(&s, 0, "E/F", "Third", "Someone", &["Third"]);
        s.built_and_not_read();
        assert_eq!(s.index().rows().tracks.len(), 2, "a song, and no facts read of it yet");
        s.cat.facts_forgotten_for_tests();
        assert_eq!(s.index().rows().tracks.len(), 3);
    }

    #[test]
    fn a_compilations_album_artist_is_nobodys_artist_as_radio_has_it() {
        let s = served("compilation", &[CopyKind::Main]);
        compilation(&s);
        let tracks = s.index().rows().tracks.clone();
        let one = tracks.iter().find(|t| t.title == "One").unwrap();
        assert_eq!(one.artist_ids.len(), 1, "{:?}", one.artist_ids);
    }

    #[test]
    fn every_way_the_files_write_an_artist_is_kept_on_that_artist() {
        let s = served("spelled", &[CopyKind::Main]);
        let (plain, curly) = ("Sinead O'Connor", "Sinead O\u{2019}Connor");
        s.add(0, &[("A/01.flac", &[("album", "One"), ("albumartist", plain), ("artist", plain), ("title", "T")]), ("A/02.flac", &[("album", "One"), ("albumartist", plain), ("artist", curly), ("title", "U")])]);
        s.built();
        let index = s.index();
        let id = index.rows().tracks[0].artist_ids[0];
        let artist = index.artist(id).unwrap();
        assert_eq!(artist.spelled.len(), 1, "{artist:?}");
        assert_ne!(artist.spelled[0], artist.name, "the other way, not the name again");
        let names = index.artist_ids();
        assert_eq!((&names[plain], &names[curly]), (&ids::artist(id), &ids::artist(id)), "an artist seed finds them by either");
    }

    /// The index refuses what names what it does not hold, and one odd row must not cost every device the whole of it.
    #[test]
    fn a_row_naming_what_is_not_served_loses_that_name_and_no_one_their_index() {
        let s = served("odd", &[CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["First"]);
        with_album(&s, 0, "B", "Other", "Another", &["Second"]);
        s.built();
        s.serve.library.writer_for_tests().execute("DELETE FROM artists WHERE name = 'Another'", []).unwrap();
        s.serve.library.writer_for_tests().execute("DELETE FROM albums WHERE name = 'Record'", []).unwrap();
        let rows = s.index().rows();
        assert_eq!(rows.tracks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Second"], "a song of no record waits for one");
        assert!(rows.tracks[0].artist_ids.is_empty(), "{:?}", rows.tracks[0]);
    }

    #[test]
    fn a_records_copies_lie_in_the_order_they_would_play() {
        let s = served("order", &[CopyKind::Incoming, CopyKind::Main]);
        with_album(&s, 0, "A", "Record", "Someone", &["First"]);
        with_album(&s, 1, "A", "Record", "Someone", &["First"]);
        s.built();
        let t = s.index().rows();
        assert_eq!(t.records.len(), 1, "one record");
        assert_eq!(t.records[0].copies.iter().map(|c| c.library).collect::<Vec<_>>(), [1, 0], "Incoming last, whatever its folder's id");
        assert_eq!(t.tracks[0].facts.folders.len(), 2);
    }

    /// What an account cannot see goes from every list of a row, and a device would refuse a row naming it.
    #[test]
    fn a_library_out_of_sight_leaves_a_tracks_folders_and_lines() {
        let f = Facts { rel: "A/1.flac".into(), lines: vec!["../b/A/1.flac".into(), "../c/A/1.flac".into()], folders: vec![0, 1, 2], track: Some(1), ..Facts::default() };
        let of = |line: &str| Some(if line.contains("../b/") { 1 } else if line.contains("../c/") { 2 } else { 0 });
        let seen = |ids: &[i64]| ids.iter().copied().collect::<HashSet<i64>>();
        assert!(matches!(within(&f, &seen(&[0, 1, 2]), &of), Some(Cow::Borrowed(_))), "wholly in sight: no copy");
        let without_b = within(&f, &seen(&[0, 2]), &of).unwrap();
        assert_eq!((without_b.rel.as_str(), without_b.lines.as_slice(), without_b.folders.as_slice()), ("A/1.flac", &["../c/A/1.flac".to_string()][..], &[0, 2][..]));
        let without_own_line = within(&f, &seen(&[1, 2]), &of).unwrap();
        assert_eq!(without_own_line.rel, "../b/A/1.flac", "its line is one it can see");
        assert_eq!((without_own_line.lines.as_slice(), without_own_line.folders.as_slice()), (&["../c/A/1.flac".to_string()][..], &[1, 2][..]));
        let turned = Facts { lines: vec!["../c/A/1.flac".into(), "../b/A/1.flac".into()], ..f.clone() };
        let turned = within(&turned, &seen(&[1, 2]), &of).unwrap();
        assert_eq!((turned.rel.as_str(), turned.folders.as_slice()), ("../c/A/1.flac", &[2, 1][..]), "the folder of its line first");
        let far = within(&f, &seen(&[2]), &of).unwrap();
        assert_eq!((far.rel.as_str(), far.folders.as_slice(), far.lines.len()), ("../c/A/1.flac", &[2][..], 0));
        assert!(within(&f, &seen(&[5]), &of).is_none(), "nothing left: no row");
    }

    #[test]
    fn a_library_left_out_takes_its_copies_and_what_lies_only_there() {
        let s = served("sight", &[CopyKind::Main, CopyKind::Own]);
        with_album(&s, 0, "A", "Both", "Someone", &["First"]);
        with_album(&s, 1, "A", "Both", "Someone", &["First"]);
        with_album(&s, 1, "B", "Only Theirs", "Another", &["Second"]);
        s.built();
        let everything = s.index();
        assert_eq!(everything.rows().tracks.len(), 2);
        let facts = s.cat.crate_facts_for_request().unwrap();
        let one = vec![s.libraries().remove(0)];
        let rows = build(&s.serve, &facts, &one, 1).unwrap().rows();
        assert_eq!(rows.libraries.iter().map(|l| l.id).collect::<Vec<_>>(), [0]);
        assert_eq!(rows.tracks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["First"]);
        assert_eq!(rows.tracks[0].facts.folders, [0]);
        assert!(rows.tracks[0].facts.lines.is_empty(), "{:?}", rows.tracks[0].facts);
        assert_eq!(rows.records.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["Both"], "a record goes with its last track");
        assert_eq!(rows.records[0].copies.iter().map(|c| c.library).collect::<Vec<_>>(), [0]);
        assert_eq!(rows.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Someone"]);
    }

    /// 0084, 0101's point 6: off is the account's own switch, and it rides along so that switching on works offline.
    #[test]
    fn every_account_sees_every_library_whatever_it_has_off() {
        let library = index::Library { id: 3, owner: Some("bob".into()), kind: Kind::Own, ..index::Library::default() };
        assert!(can_see(&library, Some("ann")) && can_see(&library, Some("bob")) && can_see(&library, None));
    }

    #[test]
    fn bytes_are_gzip_only_for_who_takes_it_and_come_back_the_same() {
        let plain = vec![7u8; 10_000];
        let sent = Bytes::of(plain.clone(), true).unwrap();
        assert!(sent.gzip && sent.bytes.len() < 100, "{}", sent.bytes.len());
        let mut back = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&sent.bytes[..]), &mut back).unwrap();
        assert_eq!(back, plain);
        assert_eq!(Bytes::of(plain.clone(), false).unwrap(), Bytes { bytes: plain.into(), gzip: false });
    }

    #[test]
    fn gzip_is_taken_where_it_is_named_and_not_refused() {
        let asking = |said: &str| takes_gzip(&HeaderMap::from_iter([(header::ACCEPT_ENCODING, HeaderValue::from_str(said).unwrap())]));
        assert!(asking("gzip") && asking("gzip, deflate, br") && asking("br, GZIP;q=0.5"));
        assert!(!asking("identity") && !asking("gzip;q=0") && !asking("deflate, gzip; q=0.0"));
        assert!(!takes_gzip(&HeaderMap::new()));
    }

    #[test]
    fn what_a_device_loads_is_what_was_built() {
        let s = served("load", &[CopyKind::Main]);
        with_album(&s, 0, "A/B", "Record", "Someone", &["First", "Second"]);
        s.built();
        let index = s.index();
        assert!(Index::load(&index.save()).unwrap() == index);
    }
}
