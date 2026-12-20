//! Crates (decision 0024): the built-in ones and one's own, Sounds like, the fits and the taste that rank them, Home's
//! crates and what is excluded everywhere (decisions 0083, 0094). Worked out over the playlist service, which keeps their
//! stores, the journal and its Undo, the favourites heard and the rows (SP3-U: split from it; the crates use the
//! playlists, never the reverse).

// An artist Out everywhere, on the one command path (GF).
pub mod out;

use cratarr_domain::ids::{AccountId, CrateId};
use cratarr_core::run::Blocking;
use std::sync::Arc;

use anyhow::Result;
use serde::Serialize;

use cratarr_store::app::error::ToggleError;
use cratarr_served::serve::playlists_row::PlaylistRow;
use cratarr_playlists::{
    app::playlists::account_of, app::playlists::asking_account, app::playlists::asking_user, app::playlists::PlaylistService,
    app::playlists::songs_by_line,
};
use std::collections::{HashMap, HashSet};

use cratarr_store::crates;
use cratarr_rules::{crates::by_fit, crates::CrateDef};
use cratarr_rules::lists::{self, TrackOrderKey};
use cratarr_store::journal::Change;
#[cfg(test)]
use cratarr_base::app::playlists_base::natural;

/// What crates are worked out on (see `CrateService::crate_library`).
/// A page of a crate's rows: the crate's size, and (on the first page) its genres, most shared first.
#[derive(Clone, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct CratePage {
    pub source: String,
    pub total: usize,
    /// The most rows this page could hold (the limit asked for, within what the server serves a page): a page with
    /// fewer is the crate's last.
    pub limit: usize,
    pub rows: Vec<PlaylistRow>,
    pub genres: Vec<String>,
    /// Its tracks' most shared styles (the first page only), as its genres (0.18.5: the header's Style row).
    pub styles: Vec<String>,
    /// What it left out, and why (decision 0095): the libraries switched off, its toggles, what is excluded everywhere,
    /// each condition of the filter on it.
    pub reasons: Vec<cratarr_rules::crates::Reason>,
    /// How many it would hold with every cause lifted (its left-out list kept: that is the crate's own).
    pub all_back: usize,
    /// What keeps each track out, by its `entry`, when asked (`explain`; decision 0095, amended 2026-11-02).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub blocked: Option<cratarr_rules::crates::Blocked>,
    /// A word's crate (`genre:`, `style:`, `mood:`, `tag:`): the word and every source that says it (decision 0097).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub word: Option<cratarr_base::app::words::WordOf>,
    /// Its records asked (`CrateLook::records`): how many records it holds; the page's rows every track of its records.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub records: Option<usize>,
    /// Its records asked: how many rows each of the page's records holds, in order (the rows record by record). The page builds
    /// its records from these, never by a key of its own (0.18.5: one rule, `cratarr_rules::crate_records`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub record_sizes: Option<Vec<usize>>,
}

/// A Sounds like curve (lib/LikeCurve): how alike the closest are, closest first, and the profile at every step its
/// handle can stop at.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "LikeCurveData"))]
#[cfg_attr(test, ts(export))]
pub struct LikeCurve {
    pub alike: Vec<f64>,
    pub profiles: Vec<LikeStep>,
}

#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "LikeCurveStep"))]
pub struct LikeStep {
    pub count: usize,
    pub profile: cratarr_rules::crates::Profile,
}

/// What sounds like a track or an album (`like:<item>[@<count>]`, `crates::like_crate`): named after it, an album's
/// seeds its songs. An artist's too (0.11, quick crates: `ar-…`, seeded by their id, their own tracks left out).
async fn like_crate(served: Option<Arc<cratarr_served::serve::Serve>>, id: &CrateId, item: &str, count: usize, acting: &cratarr_core::serve::who::Acting) -> Result<CrateDef, ToggleError> {
    let served = served.ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
    if item == cratarr_rules::crates::WEEK {
        let me = asking_user(Some(&*served), acting).ok_or_else(|| ToggleError::Refused("Sounds like your week is an account's own: sign in.".into()))?;
        let now = cratarr_store::app::moment::now_secs();
        let since = now - cratarr_rules::crates::WEEK_SECS;
        // The history's week (decision 0064): how often and how lately each was heard; skipped ones left out too. Until
        // the log reaches back a week: the songs last played within it, alike.
        let week = cratarr_core::run::spawn_blocking(move || -> Result<Vec<(String, f32)>> {
            if let Some(heard) = cratarr_base::app::history::since(&served.userdata, &me, since, now)? {
                return Ok(heard);
            }
            // One's own last plays: none heard while following (the owner, 2026-10-30).
            let played = served.userdata.used(&me, cratarr_store::userdata::Kind::Song)?;
            let mut week: Vec<(String, f32)> =
                played.into_iter().filter(|(_, a)| a.own_date.is_some_and(|d| d >= since)).map(|(song, _)| (song, 1.0)).collect();
            week.sort_by(|a, b| a.0.cmp(&b.0));
            Ok(week)
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))??;
        return Ok(cratarr_rules::crates::week_crate(id.as_str(), week, count));
    }
    if item == cratarr_rules::crates::NOW {
        // The asking account's time of day, by its own page's clock; a guest's as Home Assistant's or the last page's gave it.
        let m = match asking_user(Some(&*served), acting) {
            Some(me) => cratarr_store::app::moment::now_for(&me),
            None => cratarr_store::app::moment::now(),
        };
        return Ok(cratarr_rules::crates::moment_crate(id.as_str(), &m.name, m.target, count));
    }
    let item = item.to_string();
    let found = cratarr_core::run::spawn_blocking(move || -> Result<Option<(String, Vec<String>)>> {
        if cratarr_rules::ids::track_of(&item).is_some() {
            return Ok(served.library.songs_by_id(std::slice::from_ref(&item))?.pop().map(|s| (s.title, vec![s.id])));
        }
        if item.starts_with(cratarr_rules::ids::ARTIST) {
            return Ok(served.library.artist(&item)?.map(|a| (a.name, vec![item.clone()])));
        }
        Ok(served.library.album(&item)?.map(|a| (a.name, a.song.unwrap_or_default().into_iter().map(|s| s.id).collect())))
    })
    .await
    .map_err(|e| anyhow::anyhow!("{e}"))??;
    // A seed no longer here: the crate is gone, in a crate's words (T-DC1b-7).
    let (name, songs) = found.ok_or_else(|| ToggleError::NotFound(cratarr_domain::can::subjects::said::CRATE_GONE.into()))?;
    Ok(cratarr_rules::crates::like_crate(id.as_str(), &format!("Sounds like {name}"), songs, count))
}

/// One's own crate not there (deleted since a sheet read it): gone, in a crate's words (T-DC1b-7), never a playlist's.
fn gone() -> ToggleError {
    ToggleError::NotFound(cratarr_domain::can::subjects::said::CRATE_GONE.into())
}

/// What a user did with each line (the crates' Play count, Last played and Rating): the songs' plays and last plays,
/// and their stars: a song's own, else its album's (the filter API, 2026-10-29: one Rating, as the Library's tracks'
/// 4 stars and up reads it), by the files' lines. Blocking.
fn uses_of(serve: Option<&cratarr_served::serve::Serve>, user: &str, files: &[cratarr_rules::crates::Facts]) -> anyhow::Result<HashMap<String, cratarr_rules::crates::Use>> {
    let Some(serve) = serve else { return Ok(HashMap::new()) };
    let line_of: HashMap<i64, &str> = files.iter().filter_map(|f| Some((f.track?, f.rel.as_str()))).collect();
    let line = |song: &str| cratarr_rules::ids::track_of(song).and_then(|t| line_of.get(&t).copied());
    let mut out: HashMap<String, cratarr_rules::crates::Use> = HashMap::new();
    for (song, (plays, last)) in serve.userdata.song_plays(&AccountId::from_raw(user) /* I2: crates next */)? {
        if let Some(l) = line(&song) {
            let u = out.entry(l.to_string()).or_default();
            (u.plays, u.last) = (plays, last);
        }
    }
    let stars = |kind| -> anyhow::Result<HashMap<String, u8>> {
        Ok(serve.userdata.used(&AccountId::from_raw(user) /* I2: crates next */, kind)?.into_iter().filter(|(_, a)| a.rating > 0).map(|(id, a)| (id, a.rating)).collect())
    };
    // Skips as the taste counts them (`sources_in`): plays that ended skipped before they counted.
    for l in cratarr_base::app::history::own(serve.userdata.heard_since(&AccountId::from_raw(user) /* I2: crates next */, 0)?) {
        if l.ended == cratarr_store::userdata::Ended::Skipped
            && !l.counted
            && let Some(line) = line(&l.song)
        {
            out.entry(line.to_string()).or_default().skips += 1;
        }
    }
    let (own, rated) = (stars(cratarr_store::userdata::Kind::Song)?, stars(cratarr_store::userdata::Kind::Album)?);
    if !own.is_empty() || !rated.is_empty() {
        for (song, album) in serve.library.song_albums()? {
            if let (Some(r), Some(l)) = (own.get(&song).or_else(|| rated.get(&album)), line(&song)) {
                out.entry(l.to_string()).or_default().rating = Some(*r);
            }
        }
    }
    Ok(out)
}

/// How much of an album's length heard makes it no longer new to a listener (the owner, 2026-10-23: "5%").
const HEARD_SHARE: f64 = 0.05;

/// How many each of Home's looks back shows; and after how many days unplayed an album is half as far from the listening
/// as one never played (Grave digging).
const DIG: usize = 12;

/// New for you (`new_for_you`), Home's shelf and its crate alike: how many albums it keeps, at most how many of one album
/// artist (the owner, 2026-10-30: "only show the top 3 albums for each album artist"), how many of the newest it reads
/// at a time, and how far down the newest it reads at most.
const NEW_ALBUMS: usize = 12;

const NEW_PER_ARTIST: usize = 3;

const NEW_PAGE: usize = 60;

const NEW_FURTHEST: usize = 300;

const UNPLAYED_HALF_DAYS: f64 = 180.0;

/// Whether tracks, each its length and how often it was heard, were heard `HEARD_SHARE` of their length.
fn heard_share(tracks: impl IntoIterator<Item = (u64, u32)>) -> bool {
    let (length, played) = tracks.into_iter().fold((0u64, 0u64), |(l, p), (secs, plays)| (l + secs, p + secs * u64::from(plays)));
    length > 0 && played as f64 >= HEARD_SHARE * length as f64
}

/// Whether one of Cratarr's own albums was heard (`heard_share`), by these plays (a song's own count first); `None`
/// for an album the library does not have. Blocking.
fn album_heard(serve: &cratarr_served::serve::Serve, plays: &HashMap<String, (u32, Option<i64>)>, album: &str) -> Result<Option<bool>, ToggleError> {
    let Some(album) = serve.library.album(album)? else { return Ok(None) };
    let songs = album.song.unwrap_or_default();
    Ok(Some(heard_share(songs.iter().map(|s| (s.duration, plays.get(&s.id).map_or(0, |p| p.0))))))
}

/// New for you's walk down the newest albums (`new_for_you`): `page` gives `NEW_PAGE` of them from an offset, newest
/// first, each its id and album artist; `out` says which to leave out. At most `NEW_PER_ARTIST` of one album artist,
/// matched loosely (`import::loose`: case, spacing, a leading "the"; an album without one counts toward none), and
/// `NEW_ALBUMS` in all, read on page by page until those are found, a page comes back short, or `NEW_FURTHEST` are read.
/// A compilation counts toward no artist's share (the owner, 2026-10-30: "No cap for compilations"): each on its own.
/// An album the page marks left out everywhere (`album_out`: an album artist excluded everywhere, decision 0083) is left out
/// too, counted toward no one.
fn new_picks(mut page: impl FnMut(usize) -> Result<Vec<(String, String, bool, bool)>, ToggleError>, mut out: impl FnMut(&str) -> Result<bool, ToggleError>) -> Result<Vec<String>, ToggleError> {
    let mut picks = Vec::new();
    let mut of: HashMap<String, usize> = HashMap::new();
    let mut offset = 0;
    while offset < NEW_FURTHEST {
        let albums = page(offset)?;
        let read = albums.len();
        for (id, artist, compilation, everywhere) in albums {
            let artist = artist.trim();
            if everywhere {
                continue;
            }
            let key = if compilation || artist.is_empty() || artist == cratarr_store::serve::library::UNKNOWN_ARTIST { String::new() } else { cratarr_rules::names::loose(artist) };
            // An artist with their share already: the walk does not ask whether this one was heard.
            if !key.is_empty() && of.get(&key).is_some_and(|&n| n >= NEW_PER_ARTIST) {
                continue;
            }
            if out(&id)? {
                continue;
            }
            if !key.is_empty() {
                *of.entry(key).or_default() += 1;
            }
            picks.push(id);
            if picks.len() == NEW_ALBUMS {
                return Ok(picks);
            }
        }
        if read < NEW_PAGE {
            break;
        }
        offset += read;
    }
    Ok(picks)
}

/// An account's taste as Insights' Profile has it (`taste::profiles`): its favourites, playlists, plays and skips, and
/// what it excluded, on `lib`'s libraries switched on; a source the account switched off adds nothing (decision 0094,
/// `taste::off_of`). Blocking.
fn taste_in(lib: &CrateLibrary, ud: &cratarr_store::userdata::UserData, user: &AccountId, excluded: &[String]) -> Result<cratarr_rules::similarity::Profile, ToggleError> {
    Ok(cratarr_base::app::taste::profiles(lib.alike(), &sources_in(lib, ud, user.as_str(), excluded)?, &cratarr_base::app::taste::off_of(ud, user.as_str())).0)
}

/// An account's profile of some of its taste's sources (`taste_in`, `skipped_in`). Blocking.
type ProfileOf = fn(&CrateLibrary, &cratarr_store::userdata::UserData, &AccountId, &[String]) -> Result<cratarr_rules::similarity::Profile, ToggleError>;

/// What an account skips, as a profile (decision 0094: skips keep tracks away in Radio and Autoplay): the avoid
/// profile of its skips alone (excluding is a hard no of its own), none while its skipped source is off. Blocking.
fn skipped_in(lib: &CrateLibrary, ud: &cratarr_store::userdata::UserData, user: &AccountId, excluded: &[String]) -> Result<cratarr_rules::similarity::Profile, ToggleError> {
    let mut off = cratarr_base::app::taste::off_of(ud, user.as_str());
    off.push("excluded");
    Ok(cratarr_base::app::taste::profiles(lib.alike(), &sources_in(lib, ud, user.as_str(), excluded)?, &off).1)
}

/// An account's taste's sources (`taste::Sources`), on `lib`'s libraries switched on. Blocking.
fn sources_in(lib: &CrateLibrary, ud: &cratarr_store::userdata::UserData, user: &str, excluded: &[String]) -> Result<cratarr_base::app::taste::Sources, ToggleError> {
    let alike = lib.alike();
    let place = |song: &str| cratarr_rules::ids::track_of(song).and_then(|t| alike.place_of_track(t)).filter(|&i| lib.on(i));
    let starred = ud.starred(&AccountId::from_raw(user) /* I2: crates next */, cratarr_store::userdata::Kind::Song)?;
    let mut skips: HashMap<usize, u32> = HashMap::new();
    let mut played: HashMap<usize, u32> = HashMap::new();
    for l in cratarr_base::app::history::own(ud.heard_since(&AccountId::from_raw(user) /* I2: crates next */, 0)?) {
        let Some(i) = place(&l.song) else { continue };
        if l.ended == cratarr_store::userdata::Ended::Skipped && !l.counted {
            *skips.entry(i).or_default() += 1;
        } else if l.counted || l.ended == cratarr_store::userdata::Ended::Finished {
            *played.entry(i).or_default() += 1;
        }
    }
    Ok(cratarr_base::app::taste::Sources {
        favourites: starred.iter().filter_map(|s| place(s)).collect(),
        playlists: lib.membership().iter().filter_map(|(line, lists)| Some((alike.place_of_line(line).filter(|&i| lib.on(i))?, lists.len()))).collect(),
        plays: played.into_iter().collect(),
        excluded: excluded.iter().filter_map(|song| place(song)).collect(),
        skipped: skips.into_iter().collect(),
    })
}

/// Whether an album is left out everywhere (decision 0083, the owner 2026-10-30; NAMES.17): one of its album artists by id, the
/// record kept in an entry's own list, or an album artist an entry by name names.
fn album_out(a: &cratarr_store::serve::api::Album, artists: &HashSet<String>) -> bool {
    let (ids, names): (Vec<&str>, Vec<&str>) = a.artists.iter().map(|r| (r.id.as_str(), r.name.as_str())).unzip();
    cratarr_rules::excluded_artists::out_of(&ids, &names, Some(a.id.as_str()), artists)
}

/// The songs of these files that credit an artist excluded everywhere (decision 0083), by their ids: what Radio and
/// Autoplay, the shuffles and Subsonic's random songs leave out.
fn songs_crediting(facts: &[cratarr_rules::crates::Facts], artists: &HashSet<String>) -> Vec<String> {
    facts.iter().filter(|f| cratarr_rules::crates::credits_out(f, artists)).filter_map(|f| Some(cratarr_rules::ids::song(f.track?))).collect()
}

/// An artist a crate leaves out (decision 0083: Not in this crate), as its view lists them: their key (what takes it
/// back) and their name.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(export))]
pub struct NotArtist {
    pub key: String,
    pub name: String,
}

/// How many albums Home's moment shows, drawn from how many of the nearest; how many of an album's tracks must be
/// measured (and at least half of them); how long one played is left out (days).
const MOMENT_ALBUMS: usize = 10;

const MOMENT_POOL: usize = 30;

const MOMENT_TRACKS: u32 = 3;

const MOMENT_RESTED_DAYS: i64 = 14;

/// A ranked crate's fit as its Not for sheet shows it (`CrateService::crate_fit`).
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "CrateFit"))]
#[cfg_attr(test, ts(export))]
pub struct FitView {
    pub learned: Vec<FitTrait>,
    pub rules: Vec<cratarr_rules::crates::Condition>,
    pub turned_down: usize,
}

/// A ranked crate's fit in the list of them all (`CrateService::crate_fits`).
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct FitSummary {
    #[serde(rename = "crate")]
    pub crate_id: String,
    pub name: String,
    /// What it sounds like ("Cobalt Hour", "your week"): its Not for sheet's title is "Not for" it.
    pub of: String,
    pub avoiding: Vec<cratarr_rules::crates::Trait>,
    pub rules: Vec<cratarr_rules::crates::Condition>,
    pub turned_down: usize,
}

#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "CrateFitTrait"))]
pub struct FitTrait {
    #[serde(rename = "trait")]
    pub r#trait: cratarr_rules::crates::Trait,
    pub key: String,
    pub dismissed: bool,
}

/// Home's moment (`CrateService::moment`): its name, its albums (Cratarr's own ids), and the weather it was made of.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "HomeMoment"))]
#[cfg_attr(test, ts(export))]
pub struct MomentView {
    pub name: String,
    /// The sky Home paints behind it, and whether after sunset (`moment::Moment`).
    pub sky: &'static str,
    pub dark: bool,
    pub albums: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub weather: Option<cratarr_store::app::moment::Weather>,
}

/// Home's looks back (`CrateService::digging`).
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct Digging {
    pub past: Vec<DugTrack>,
    pub graves: Vec<DugAlbum>,
}

/// A favourite track and when it was last played (epoch s).
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct DugTrack {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub album: String,
    pub album_id: String,
    /// Its record's type and secondary types (GOTO.S1, S7): a track's Go to names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<String>>", optional))]
    pub album_secondary: Vec<String>,
    pub last_played: i64,
}

/// An album (Cratarr's own) and when anything of it was last played (epoch s; none: never).
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct DugAlbum {
    pub id: String,
    pub last_played: Option<i64>,
}

/// A request's heavy work at `site` runs now: where, for the tests (S4.3; `run::noted`, which keeps every crate's sites).
pub fn noted(site: &'static str) {
    cratarr_core::run::noted(site);
}

/// Tests: whether each run at `site` so far was on the blocking pool, in order (`run::noted_at`).
#[cfg(any(test, feature = "test-utils"))]
pub fn noted_at(site: &str) -> Vec<bool> {
    cratarr_core::run::noted_at(site)
}

/// The one similarity's library over these files and an account's playlists (SCENARIOS-S3.1, a2): the files' core (the catalogue's,
/// built with the facts by their job, `core`; else one made here) and the playlists' layer over it, kept by their stamp. 0.9.7's
/// lesson stands: one core of every file at a time (two at once is what 768 MB cannot hold); a layer holds only the tracks in
/// playlists, each a copy, and its words' tables.
pub(super) fn shared_alike(files: &Arc<Vec<cratarr_rules::crates::Facts>>, core: Option<&Arc<cratarr_rules::crates::AlikeCore>>, membership: &HashMap<String, Vec<String>>) -> Arc<cratarr_rules::crates::Alike> {
    noted("alike layer");
    let core = core.cloned().unwrap_or_else(|| core_of(files));
    let layer = LAYERS.lock().unwrap_or_else(|p| p.into_inner()).of(&core, files, membership);
    Arc::new(cratarr_rules::crates::Alike::join(core, layer))
}

/// The accounts' layers kept, most recently asked last, each by its playlists' stamp: the server's accounts, each with its playlists
/// as they stand (an account whose playlists change has a new stamp, so a new layer).
pub(super) struct Layers(pub(super) Vec<(u64, Arc<cratarr_rules::crates::AlikeLayer>)>);

/// How many layers are kept at once (the server's accounts; each is small, the tracks in its playlists).
const LAYERS_KEPT: usize = 8;

/// The accounts' layers, kept across requests (`shared_alike`).
pub(super) static LAYERS: std::sync::Mutex<Layers> = std::sync::Mutex::new(Layers(Vec::new()));

/// The layers over a core gone let go now, as a new version of the facts is swapped in (the catalogue's `on_facts_swapped`): a
/// layer's library shares its core's sounds, so one kept over a gone core holds that version's sounds until the next ask.
pub(super) fn let_go_of_gone_layers() {
    LAYERS.lock().unwrap_or_else(|p| p.into_inner()).let_go_of_gone();
}

impl Layers {
    /// The layer of these playlists over `core`: kept, or made (its size logged) and kept. One over a core gone (a version before) is
    /// let go: the pair is never mixed.
    pub(super) fn of(&mut self, core: &Arc<cratarr_rules::crates::AlikeCore>, files: &[cratarr_rules::crates::Facts], membership: &HashMap<String, Vec<String>>) -> Arc<cratarr_rules::crates::AlikeLayer> {
        self.let_go_of_gone();
        let stamp = membership_stamp(membership);
        if let Some(at) = self.0.iter().position(|(s, l)| *s == stamp && l.is_over(core)) {
            let kept = self.0.remove(at);
            self.0.push(kept.clone());
            return kept.1;
        }
        let at = std::time::Instant::now();
        let layer = Arc::new(cratarr_rules::crates::AlikeLayer::of(core, files, membership));
        tracing::info!(target: "library", listed = layer.listed(), mb = (layer.bytes() as f64 / 104_857.6).round() / 10.0, ms = at.elapsed().as_millis() as u64, "alike layer built");
        if self.0.len() >= LAYERS_KEPT {
            self.0.remove(0);
        }
        self.0.push((stamp, layer.clone()));
        self.say_kept();
        layer
    }

    /// The layers over a core gone let go: the pair is never mixed, and none holds a version gone's sounds.
    fn let_go_of_gone(&mut self) {
        let before = self.0.len();
        self.0.retain(|(_, l)| !l.core_gone());
        if self.0.len() != before {
            self.say_kept();
        }
    }

    /// Every kept layer's size, summed, for the memory's minute line (S0.2: what the cache holds, not the last one made).
    fn say_kept(&self) {
        cratarr_core::memwatch::kept("alike layers", self.0.iter().map(|(_, l)| l.bytes() as u64).sum());
    }
}

/// The playlists' members as a stamp: the same members, the same layer.
fn membership_stamp(membership: &HashMap<String, Vec<String>>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut members: Vec<(&String, &Vec<String>)> = membership.iter().collect();
    members.sort_unstable_by(|a, b| a.0.cmp(b.0));
    let mut h = std::collections::hash_map::DefaultHasher::new();
    members.hash(&mut h);
    h.finish()
}

/// A core over these files where the catalogue has none for them (a test's, a tool's, no job): made here and kept by the files' list
/// itself, held weakly (batch 7's lesson: never by their address alone), the one before let go first.
fn core_of(files: &Arc<Vec<cratarr_rules::crates::Facts>>) -> Arc<cratarr_rules::crates::AlikeCore> {
    type Kept = (std::sync::Weak<Vec<cratarr_rules::crates::Facts>>, Arc<cratarr_rules::crates::AlikeCore>);
    static KEPT: std::sync::Mutex<Option<Kept>> = std::sync::Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((of, c)) = kept.as_ref()
        && std::ptr::eq(of.as_ptr(), Arc::as_ptr(files))
    {
        return c.clone();
    }
    *kept = None;
    let made = Arc::new(cratarr_rules::crates::AlikeCore::of(files, &HashMap::new()));
    *kept = Some((Arc::downgrade(files), made.clone()));
    made
}

pub struct CrateLibrary {
    pub source: String,
    /// Every library's files (`Catalogue::crate_facts`); `files()` leaves out those switched off.
    files: Arc<Vec<cratarr_rules::crates::Facts>>,
    /// The catalogue folders of the libraries switched off (decision 0024, amended 2026-10-23).
    switched_off: HashSet<i64>,
    /// The catalogue folders of the libraries the one crate it is read for leaves out (`CrateDef.off`; CU19, R8); none read for no
    /// crate, or for many (`select_rows`).
    crate_off: HashSet<i64>,
    membership: HashMap<String, Vec<String>>,
    /// The server it was read for, its request's: what a crate's seeds are asked of (`one_spelling`: an artist joined into another).
    /// None in a test's library, which asks none.
    served: Option<Arc<cratarr_served::serve::Serve>>,
    favourites: Option<HashSet<String>>,
    /// The lines of the viewer's favourite albums (decision 0024, amended 2026-10-19), when asked for.
    favourite_albums: Option<HashSet<String>>,
    /// The library as the one similarity sees it, made when a Sounds like first asks (`crates::Alike`), shared by
    /// every request over the same files and playlists (`shared_alike`).
    alike: std::sync::OnceLock<Arc<cratarr_rules::crates::Alike>>,
    /// The catalogue's core over `files` (a2: built with them by the facts' job), where it has one for this very version.
    core: Option<Arc<cratarr_rules::crates::AlikeCore>>,
    /// What the viewer did with each line (plays, last played, rating: the crates' listener conditions); `None` when
    /// no one asks (Home Assistant, voice).
    uses: Option<HashMap<String, cratarr_rules::crates::Use>>,
    /// What makes music alike to the viewer: their Similar by (the radio's), else all signals alike.
    by: cratarr_rules::similarity::Weights,
    /// The lines that fit the viewer's taste (Fits your taste), when a condition asks (`crate_library_for`).
    fits: Option<HashSet<String>>,
    /// The tracks the facts read twice after a take (`crates::superseded`, SCENARIOS-S3.1): no selection, count or pick reads them.
    superseded: HashSet<i64>,
}

impl CrateLibrary {
    /// The library as the one similarity sees it (`crates::Alike`): every file, any library, with its playlists.
    pub(super) fn alike(&self) -> &cratarr_rules::crates::Alike {
        self.alike.get_or_init(|| shared_alike(&self.files, self.core.as_ref(), &self.membership))
    }

    /// The viewer's Similar by.
    pub(super) fn by(&self) -> &cratarr_rules::similarity::Weights {
        &self.by
    }

    /// Whether the file at a place (`alike`'s, the files' order) is in a library switched on (of its crate's own).
    pub(super) fn on(&self, i: usize) -> bool {
        self.files.get(i).is_some_and(|f| cratarr_rules::crates::on_in(&f.folders, &self.crate_off, &self.switched_off) && !self.is_superseded(f))
    }

    /// Whether these conditions can be worked out: what they need of the favourites is known.
    fn knows(&self, conditions: &[cratarr_rules::crates::Condition]) -> bool {
        (!cratarr_rules::crates::needs_favourites(conditions) || self.favourites.is_some())
            && (!cratarr_rules::crates::needs_favourite_albums(conditions) || self.favourite_albums.is_some())
    }

    /// The files of the libraries switched on (of its crate's own), newest first.
    pub fn files(&self) -> impl Iterator<Item = &cratarr_rules::crates::Facts> {
        self.files.iter().filter(|f| cratarr_rules::crates::on_in(&f.folders, &self.crate_off, &self.switched_off) && !self.is_superseded(f))
    }

    /// Whether the facts read this file's track twice, the one that took it standing for it (`superseded`).
    fn is_superseded(&self, f: &cratarr_rules::crates::Facts) -> bool {
        f.track.is_some_and(|t| self.superseded.contains(&t))
    }

    /// `conditions` as this library works them out: in one spelling (`one_spelling`), the tracks it reads twice left out.
    fn asked(&self, conditions: &[cratarr_rules::crates::Condition]) -> Vec<cratarr_rules::crates::Condition> {
        let songs: Vec<String> = self.superseded.iter().copied().map(cratarr_rules::ids::song).collect();
        cratarr_rules::crates::leaving_out(&songs, &one_spelling(self.served.as_deref(), conditions))
    }

    /// This library as the rules work its crate out over it.
    fn view<'a>(&'a self) -> cratarr_rules::crates::View<'a, impl Fn() -> &'a cratarr_rules::crates::Alike> {
        self.view_rows(&self.crate_off)
    }

    /// This library as the rules work out a crate leaving out the folders in `rows` (CU19, CR6: one read of the facts for every
    /// crate of a call, each varying only its folders off).
    fn view_rows<'a>(&'a self, rows: &'a HashSet<i64>) -> cratarr_rules::crates::View<'a, impl Fn() -> &'a cratarr_rules::crates::Alike> {
        cratarr_rules::crates::View { files: &self.files, switched_off: &self.switched_off, crate_off: rows, world: self.world(), by: &self.by, alike: || self.alike() }
    }

    /// `select` for a crate leaving out the folders in `rows`.
    pub fn select_rows(&self, conditions: &[cratarr_rules::crates::Condition], rows: &HashSet<i64>) -> Vec<String> {
        self.view_rows(rows).select(&self.asked(conditions), false)
    }

    /// What the axes test about the library as a whole.
    pub fn world(&self) -> cratarr_rules::crates::World<'_> {
        cratarr_rules::crates::World {
            membership: &self.membership,
            favourites: self.favourites.as_ref(),
            favourite_albums: self.favourite_albums.as_ref(),
            uses: self.uses.as_ref(),
            now: cratarr_store::app::moment::now_secs(),
            fits: self.fits.as_ref(),
        }
    }

    /// Which of one's own playlists hold each line.
    pub fn membership(&self) -> &HashMap<String, Vec<String>> {
        &self.membership
    }

    /// What the viewer did with each line, when known.
    pub fn uses(&self) -> Option<&HashMap<String, cratarr_rules::crates::Use>> {
        self.uses.as_ref()
    }

    /// The conditions with their Sounds like worked out (`crates::View::resolved`), once for all the files.
    pub fn resolved(&self, conditions: &[cratarr_rules::crates::Condition]) -> Vec<cratarr_rules::crates::Condition> {
        self.view().resolved(&self.asked(conditions), false)
    }

    /// The crate's lines, newest first; a Sounds like crate's closest first (`crates::closest_first`).
    pub fn select(&self, conditions: &[cratarr_rules::crates::Condition]) -> Vec<String> {
        self.view().select(&self.asked(conditions), false)
    }

    /// `crates::View::select_saying`: `without`, the libraries switched off on the page, this source's of them.
    fn select_saying(&self, conditions: &[cratarr_rules::crates::Condition], causes: &[cratarr_rules::crates::Cause], without: &[String], explain: bool) -> (Vec<String>, Vec<cratarr_rules::crates::Reason>, usize, Option<cratarr_rules::crates::Judged>) {
        let mine: Vec<String> = without.iter().filter(|k| k.starts_with(&format!("{}/", self.source))).cloned().collect();
        self.view().select_saying(&self.asked(conditions), causes, &mine, explain)
    }

    /// The Sounds like curve over this library (`CrateService::like_curve`) of `like`, a crate's own `Value::Like` (its count and
    /// floor aside: the curve shows where they cut): how alike the closest are, closest first, among what its crate picks among.
    /// Those are the files switched on, less those excluded everywhere (`excluded` songs, `artists` by any credit), its own left
    /// out as the crate leaves them (`crates::SeedsOut`), and those the crate's other `conditions` let through. Blocking.
    fn like_curve(&self, like: &cratarr_rules::crates::Value, excluded: &HashSet<String>, artists: &HashSet<String>, conditions: &[cratarr_rules::crates::Condition]) -> LikeCurve {
        let cratarr_rules::crates::Value::Like { of, weights, mode, fresh, own, records, .. } = like else { return LikeCurve { alike: Vec::new(), profiles: Vec::new() } };
        // Its own left out as the crate leaves them (`crates::resolved`): fresh, its track and album seeds; an artist seed's own
        // tracks unless `own` keeps them; with `records` (SL1), its seeds' records, every copy.
        let out = cratarr_rules::crates::SeedsOut::of(of, *fresh, *own, *records, self.alike());
        let w = self.world();
        let among: Vec<&cratarr_rules::crates::Facts> = self
            .files()
            .filter(|f| !f.song().is_some_and(|s| excluded.contains(&s)) && !cratarr_rules::crates::credits_out(f, artists) && !out.holds(f) && cratarr_rules::crates::holds_besides_like(conditions, f, &w))
            .collect();
        let closest = cratarr_rules::crates::closest_weighted(of, weights, mode.unwrap_or_default(), self.alike(), &among, self.by());
        let alike = closest.iter().map(|(_, a)| (a * 10.0).round() / 10.0).collect();
        let tracks: Vec<&cratarr_rules::crates::Facts> = closest.iter().map(|(f, _)| *f).collect();
        let scales = cratarr_rules::crates::Scales::of(&self.files().collect::<Vec<_>>());
        let profiles = cratarr_rules::crates::profiles_along(&tracks, &scales).into_iter().map(|(count, profile)| LikeStep { count, profile }).collect();
        LikeCurve { alike, profiles }
    }
}

/// What keeps each track out (`crates::Judged`), the page's search (`queries`, any of them: lib/search's, on the row's
/// title or file, artist and album) one more cause when it asks one; `passing` the lines the crate shows, `rows` each
/// line's row.
fn what_blocks(judged: cratarr_rules::crates::Judged, passing: &[String], queries: &[String], rows: &HashMap<String, PlaylistRow>) -> cratarr_rules::crates::Blocked {
    let queries: Vec<&str> = queries.iter().map(|q| q.trim()).filter(|q| !q.is_empty()).collect();
    if queries.is_empty() {
        return judged.blocked();
    }
    let found = |line: &str| rows.get(line).is_some_and(|r| words_find(&queries, &[r.name.as_deref().unwrap_or(&r.file), r.artist.as_deref().unwrap_or(""), r.album.as_deref().unwrap_or("")]));
    judged.searched(passing, |line| !found(line)).blocked()
}

/// Whether any of `queries` meets these texts as the page's search meets a row (lib/search `matches`, lib/matcher's
/// TextMatcher: the texts not blank, all as one name and each also its own).
fn words_find(queries: &[&str], texts: &[&str]) -> bool {
    use cratarr_rules::matcher::{Index, Name};
    let kept: Vec<String> = texts.iter().filter(|t| !t.trim().is_empty()).map(|t| t.to_string()).collect();
    if kept.is_empty() {
        return false;
    }
    let aliases = if kept.len() > 1 { kept.clone() } else { Vec::new() };
    let index = Index::new(vec![Name { text: kept.join(" "), aliases }]);
    queries.iter().any(|q| !index.query(q, 1).is_empty())
}

/// Conditions on words as the store spells them (decision 0097, rule 4: one spelling everywhere): "Hip-Hop" or "hip
/// hop" asked finds the Hip Hop the tracks carry. A word the store does not know is asked as written.
fn one_spelling(served: Option<&cratarr_served::serve::Serve>, conditions: &[cratarr_rules::crates::Condition]) -> Vec<cratarr_rules::crates::Condition> {
    // A seed of an artist joined into another plays that one (MATCH.8: `like:ar-262` plays `ar-261`), in the caller's server.
    let merged = served.filter(|s| s.has_catalogue()).and_then(|s| s.catalogue().merged_artists().ok()).unwrap_or_default();
    let stored = cratarr_base::app::words::stored_now();
    conditions
        .iter()
        .map(|c| {
            let mut c = c.clone();
            let axis = c.axis.clone();
            match &mut c.value {
                cratarr_rules::crates::Value::AnyOf { values } | cratarr_rules::crates::Value::AllOf { values } => {
                    for v in values.iter_mut() {
                        if let Some(w) = stored.as_ref().and_then(|s| s.word(&axis, v)) {
                            *v = w.word;
                        }
                    }
                }
                cratarr_rules::crates::Value::Like { of, .. } if !merged.is_empty() => {
                    for seed in of.iter_mut() {
                        if let Some(into) = cratarr_library::ids::artist_number(seed).and_then(|a| merged.get(&a)) {
                            *seed = cratarr_library::ids::artist(*into);
                        }
                    }
                }
                _ => {}
            }
            c
        })
        .collect()
}

/// How a crate is looked at, besides its definition: its two toggles as the page shows them (a tap may be on its way;
/// `None`: as saved), the libraries switched off on the page (`source/library` keys; decision 0024, amended
/// 2026-10-23: a crate draws from every library switched on), and the filter on it (decision 0061: conditions,
/// unsaved, on the list in view). The default is the crate as saved, from every library, unfiltered: what Home
/// Assistant, voice and Play On get.
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
pub struct CrateLook {
    #[serde(default)]
    pub favourites: Option<cratarr_rules::crates::Favourites>,
    #[serde(default)]
    pub favourite_albums: Option<cratarr_rules::crates::Favourites>,
    #[serde(default)]
    pub without: Vec<String>,
    #[serde(default)]
    pub filter: Vec<cratarr_rules::crates::Condition>,
    /// The order its list shows (decision 0060), applied before its rows are paged, and to what Play plays; asked
    /// for none, Best match (`TrackOrderKey::opened`).
    #[serde(default = "TrackOrderKey::opened")]
    pub order: TrackOrderKey,
    #[serde(default)]
    pub down: bool,
    /// Its records asked, in this order (0.18.5, the owner 2026-12-02: "Server groups records"; `cratarr_rules::crate_records`):
    /// a page's `offset` and `limit` count records, `down` turns the records round, its tracks come in `order` as it is.
    #[serde(default)]
    pub records: Option<cratarr_rules::crate_records::RecordOrder>,
    /// What keeps each track out, asked for with the page (decision 0095, amended 2026-11-02): only when what it
    /// shows is empty.
    #[serde(default)]
    pub explain: bool,
    /// The page's search, its queries (any of them), judged as one more cause with `explain`.
    #[serde(default)]
    pub search: Vec<String>,
    /// The crate's own rows (`CrateDef.off`, CU19): never a page's to send, set from the crate where it is read by its id.
    #[serde(skip)]
    pub rows: Vec<String>,
}

/// Rows in an order of the page's list (decision 0060), by the one order rule (SCENARIOS-DC1b LK5, T-DC1b-16: one collation, unknowns
/// last both ways, ties by artist, then title, then id, turned round with the rest): each row's facts as the crate's list knows
/// them, a title its file's name where it has none, plays counting none as 0. Its own order turned round is the rows reversed.
fn sort_rows(rows: &mut Vec<PlaylistRow>, by: TrackOrderKey, down: bool) {
    let field = match by {
        TrackOrderKey::Own => {
            if down {
                rows.reverse();
            }
            return;
        }
        TrackOrderKey::Title => "title",
        TrackOrderKey::Artist => "artist",
        TrackOrderKey::AlbumArtist => "albumArtist",
        TrackOrderKey::Album => "album",
        TrackOrderKey::Year => "year",
        TrackOrderKey::Track => "track",
        TrackOrderKey::Length => "length",
        TrackOrderKey::Tempo => "tempo",
        TrackOrderKey::Plays => "plays",
        TrackOrderKey::LastPlayed => "lastPlayed",
        TrackOrderKey::Added | TrackOrderKey::BestMatch => "added",
    };
    let facts: Vec<lists::Facts> = rows
        .iter()
        .map(|r| lists::Facts {
            id: r.id.clone().unwrap_or_else(|| r.entry.clone()),
            artist: r.artist.clone(),
            title: Some(r.name.clone().unwrap_or_else(|| r.file.clone())),
            album: r.album.clone(),
            album_artist: r.album_artist.clone(),
            year: r.year.map(f64::from),
            number: r.track.map(|t| f64::from(r.disc.unwrap_or(1)) * 10_000.0 + f64::from(t)),
            length: r.duration_secs,
            tempo: r.bpm.map(f64::from),
            plays: Some(f64::from(r.play_count.unwrap_or(0))),
            played: r.last_played.map(|t| t as f64),
            added: r.added.map(|t| t as f64),
            ..Default::default()
        })
        .collect();
    let Some(at) = lists::order(field, down, &facts) else { return };
    let mut taken: Vec<Option<PlaylistRow>> = rows.drain(..).map(Some).collect();
    rows.extend(at.into_iter().filter_map(|i| taken[i].take()));
}

/// A crate saved (TYPED-CONTRACT-T1 rank 8, D2): its id, its Undo where the save changed it, and the rev it made, which its
/// editor keeps to save again (A1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct CrateSaved {
    pub id: String,
    pub undo: Option<String>,
    pub rev: i64,
}

/// A crate as the Crates page lists it (decision 0024); `count` is `None` when not known (the server's favourites could
/// not be read).
#[derive(Debug, Serialize)]
// The page's type (PK10): generated.
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(export))]
pub struct CrateView {
    pub id: String,
    pub name: String,
    /// Its favourites toggle's setting (decision 0024, amended).
    pub favourites: cratarr_rules::crates::Favourites,
    /// Its favourite albums toggle's setting (decision 0024, amended 2026-10-19); `counts` are counted with it.
    pub favourite_albums: cratarr_rules::crates::Favourites,
    /// How many of its tracks were left out by hand (decision 0024, amended 2026-10-19); `counts` leave them out.
    pub left_out: usize,
    /// How many tracks it has with each setting of the toggle (the page shows the one it is set to, and the next at
    /// once on a tap); `None` where the favourites are not known (no server connected).
    pub counts: CrateCounts,
    pub permanent: bool,
    /// What its card shows, as its favourites toggle is set; `None` where that is not known (favourites not read).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub stats: Option<CrateStats>,
    /// A picture of its own was set (`GET /api/crates/{id}/image`).
    pub image: bool,
}

/// A crate's card (the owner's, 2026-10-16): its size and length, how much of it was never played, what came this week,
/// its top genres and a few of its albums' covers.
#[derive(Debug, Default, Serialize, PartialEq)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(export))]
pub struct CrateStats {
    pub tracks: usize,
    pub seconds: u64,
    /// Never played by the owner (Cratarr's own plays); `None` while there is no owner to ask about.
    pub unplayed: Option<usize>,
    /// Came in the last seven days.
    pub new_week: usize,
    /// Its three most common genres, most common first.
    pub genres: Vec<String>,
    /// Up to four of its albums, for a mosaic: those with most of its tracks first, then the newest.
    pub covers: Vec<CoverRef>,
}

/// An album's cover, as `/api/cover/{source}/{album_id}` serves it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(export))]
pub struct CoverRef {
    pub source: String,
    pub album_id: String,
}

/// A crate's card from its lines (`now`: epoch seconds).
fn crate_stats(
    lines: &[String],
    facts: &HashMap<&str, &cratarr_rules::crates::Facts>,
    songs: &HashMap<String, cratarr_store::serve::library::RelSong>,
    played: Option<&HashSet<String>>,
    now: i64,
) -> CrateStats {
    const WEEK: i64 = 7 * 86_400;
    // What Cratarr's first look at the library found was there before it: not new, however young Cratarr is.
    let first_look = songs.values().filter_map(|s| s.created).min().unwrap_or(0) + 86_400;
    let known: Vec<&cratarr_store::serve::library::RelSong> = lines.iter().filter_map(|l| songs.get(l)).collect();
    let mut genres: Vec<(String, usize)> = Vec::new();
    for f in lines.iter().filter_map(|l| facts.get(l.as_str())) {
        for g in &f.genres {
            match genres.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(g)) {
                Some((_, n)) => *n += 1,
                None => genres.push((g.to_string(), 1)),
            }
        }
    }
    genres.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    // Albums: (album, its tracks here, its newest).
    let mut albums: Vec<(&str, usize, i64)> = Vec::new();
    for s in &known {
        let at = s.created.unwrap_or(0);
        match albums.iter_mut().find(|(a, _, _)| *a == s.album) {
            Some((_, n, newest)) => {
                *n += 1;
                *newest = (*newest).max(at);
            }
            None => albums.push((&s.album, 1, at)),
        }
    }
    albums.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)).then(a.0.cmp(b.0)));
    CrateStats {
        tracks: lines.len(),
        seconds: known.iter().filter_map(|s| s.duration_ms).filter(|d| *d > 0).map(|d| d as u64).sum::<u64>() / 1000,
        unplayed: played.map(|p| known.iter().filter(|s| !p.contains(&s.song)).count()),
        new_week: known.iter().filter(|s| s.created.is_some_and(|c| c >= now - WEEK && c > first_look)).count(),
        genres: genres.into_iter().take(3).map(|(g, _)| g).collect(),
        covers: albums
            .into_iter()
            .take(4)
            .map(|(a, _, _)| CoverRef { source: cratarr_base::source::cratarr::KIND.id.to_string(), album_id: a.to_string() })
            .collect(),
    }
}

#[derive(Debug, Serialize, PartialEq)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(export))]
pub struct CrateCounts {
    pub all: Option<usize>,
    pub only: Option<usize>,
    pub none: Option<usize>,
}

/// A crate's lines in an order (decision 0060), by what they were worked out from, and when: its pages are asked for
/// one after the other, and each would otherwise read every row of it again.
type SortedKept = std::sync::Mutex<Option<(String, std::time::Instant, Arc<Vec<String>>)>>;

/// The last crate shown as records (see `crate_records`): its records' lines, record by record, kept a little while for its next
/// pages, by what they were worked out from.
type RecordsKept = std::sync::Mutex<Option<(u64, std::time::Instant, Arc<Vec<Vec<String>>>)>>;

/// An account's fits to its taste, every track's by its song id, as last worked out and when (`fits_of`): a list's
/// pages and its panels ask one after the other.
type FitsKept = std::sync::Mutex<Option<(String, std::time::Instant, Arc<HashMap<String, f64>>)>>;

/// How long a sorted crate is kept: the plays it may be ordered by change as it plays.
const SORTED_KEEP: std::time::Duration = std::time::Duration::from_secs(30);

/// The lines whose album has the asking account's heart on (decision 0024, amended 2026-10-19): the Library's album
/// favourites, the viewer's own whoever's crate it is, and Cratarr's own library telling each line's album, whatever
/// server the crate is shown for. `None` when they cannot be read (no library, no account).
async fn favourite_album_lines(served: Option<Arc<cratarr_served::serve::Serve>>, cat: Arc<cratarr_store::catalogue::Catalogue>, acting: &cratarr_core::serve::who::Acting) -> Option<HashSet<String>> {
    let serve = served?;
    let me = serve.account_for(acting)?;
    cratarr_core::run::spawn_blocking(move || {
        let albums: HashSet<String> = serve.userdata.starred(&me, cratarr_store::userdata::Kind::Album).ok()?.into_iter().collect();
        if albums.is_empty() {
            return Some(HashSet::new());
        }
        let songs = songs_by_line(&serve, &cat);
        Some(songs.into_iter().filter(|(_, s)| albums.contains(&s.album)).map(|(line, _)| line).collect())
    })
    .await
    .ok()
    .flatten()
}

/// Albums' tracks as the library has them now, by album, each by its song id: a crate's albums left out by hand (decision
/// 0024, amended 2026-10-19), a rule, so a track the album gets later is out too.
/// Insights' Listed: each own crate's selection over the whole library (what it shows, of its own rows), made on the blocking pool,
/// never on an async worker (SCENARIOS-S4 S4.3: two workers, one taken for 40 s, left covers and health unbegun).
async fn listed_lines(lib: CrateLibrary, listed: Vec<(Vec<cratarr_rules::crates::Condition>, HashSet<i64>)>) -> Result<HashSet<String>, ToggleError> {
    let select = move || {
        #[cfg(any(test, feature = "test-utils"))]
        SELECTED_ON_POOL.lock().unwrap_or_else(|p| p.into_inner()).push(cratarr_core::run::on_pool());
        let mut lines = HashSet::new();
        for (shown, rows) in &listed {
            if lib.knows(shown) {
                lines.extend(lib.select_rows(shown, rows));
            }
        }
        lines
    };
    cratarr_core::run::spawn_blocking(select).await.map_err(|e| ToggleError::from(anyhow::anyhow!("{e}")))
}

/// Tests (SCENARIOS-S4 S4.3): where Insights' Listed made its selections, in order: true on the blocking pool.
#[cfg(any(test, feature = "test-utils"))]
pub static SELECTED_ON_POOL: std::sync::Mutex<Vec<bool>> = std::sync::Mutex::new(Vec::new());

async fn tracks_of_albums(served: Option<Arc<cratarr_served::serve::Serve>>, cat: Arc<cratarr_store::catalogue::Catalogue>, albums: HashSet<String>) -> HashMap<String, Vec<String>> {
    if albums.is_empty() {
        return HashMap::new();
    }
    let Some(serve) = served else { return HashMap::new() };
    cratarr_core::run::spawn_blocking(move || {
        let mut tracks: HashMap<String, Vec<String>> = HashMap::new();
        for s in songs_by_line(&serve, &cat).into_values() {
            if albums.contains(&s.album) {
                tracks.entry(s.album).or_default().push(s.song);
            }
        }
        tracks
    })
    .await
    .unwrap_or_default()
}

/// A crate's tracks to leave out: its own left out, its albums' tracks now, and the tracks excluded everywhere, each by every id
/// that is its track now (`crates::following`, `moved`: SCENARIOS-S3.1, the move followed at once).
fn left_tracks(left: &cratarr_rules::crates::LeftOut, album_tracks: &HashMap<String, Vec<String>>, excluded: &[String], moved: &HashMap<i64, i64>) -> Vec<String> {
    if left.is_empty() {
        return cratarr_rules::crates::following(excluded, moved);
    }
    let of_albums = left.albums.iter().filter_map(|a| album_tracks.get(a)).flatten();
    let all: Vec<String> = left.tracks.iter().chain(of_albums).chain(excluded).cloned().collect();
    cratarr_rules::crates::following(&all, moved)
}

/// The catalogue's takes (`Catalogue::moved_tracks`), off the workers: what a crate's lists are matched by until its facts are
/// built again (SCENARIOS-S3.1). None where it cannot be read: the lists as they are.
async fn moved_tracks(cat: Arc<cratarr_store::catalogue::Catalogue>) -> HashMap<i64, i64> {
    cratarr_core::run::spawn_blocking(move || cat.moved_tracks()).await.ok().and_then(Result::ok).unwrap_or_default()
}

/// A list with `items` added (the new ones at its end, sorted) or, `add` false, taken out.
fn edited(before: &[String], items: impl IntoIterator<Item = String>, add: bool) -> Vec<String> {
    let items: HashSet<String> = items.into_iter().collect();
    let mut after = before.to_vec();
    if add {
        let mut new: Vec<String> = items.into_iter().filter(|i| !before.contains(i)).collect();
        new.sort();
        after.extend(new);
    } else {
        after.retain(|i| !items.contains(i));
    }
    after
}

/// Albums of Cratarr's own library by id (those it has).
async fn library_albums(served: Option<Arc<cratarr_served::serve::Serve>>, ids: Vec<String>) -> Result<Vec<cratarr_store::serve::api::Album>, ToggleError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let serve = served.ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
    Ok(cratarr_core::run::spawn_blocking(move || serve.library.albums_by_id(&ids)).await.map_err(|e| anyhow::anyhow!("{e}"))??)
}

/// An album left out of a crate, for its editor's list: its title and artist none once it is gone from the library.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "ExcludedAlbum"))]
pub struct LeftOutAlbum {
    pub id: String,
    pub title: Option<String>,
    pub artist: Option<String>,
}

/// Crates over the playlists (the crates' half of the service that held both, SP3-U): what Home, the Crates page, Play,
/// Radio, search and the devices ask of crates. App builds it on the playlist service.
pub struct CrateService {
    /// The playlists, the crates' stores, the journal and its Undo, the favourites heard, the rows: what the crates are
    /// worked out over.
    playlists: Arc<PlaylistService>,
    /// The last crate put in an order other than its own (see `crate_in_order`).
    sorted: SortedKept,
    /// The last crate shown as records (see `crate_records`).
    records: RecordsKept,
    /// The last account's fits to its taste (see `fits_of`).
    fits: FitsKept,
    /// How many times a call read the facts for a crate library (`crate_library`): what a test counts (CU19, CR6).
    #[cfg(any(test, feature = "test-utils"))]
    facts_reads: std::sync::atomic::AtomicUsize,
}

/// The tests here read the playlist service's own through the crate service, as they did when it was one.
#[cfg(test)]
impl std::ops::Deref for CrateService {
    type Target = PlaylistService;

    fn deref(&self) -> &PlaylistService {
        &self.playlists
    }
}

impl CrateService {
    pub fn new(playlists: Arc<PlaylistService>) -> Self {
        Self {
            playlists,
            sorted: SortedKept::default(),
            records: RecordsKept::default(),
            fits: FitsKept::default(),
            #[cfg(any(test, feature = "test-utils"))]
            facts_reads: Default::default(),
        }
    }

    /// How many times a call read the facts for a crate library so far (CU19, CR6).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn facts_reads_for_tests(&self) -> usize {
        self.facts_reads.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The playlist service the crates are worked out over.
    pub fn playlists(&self) -> &Arc<PlaylistService> {
        &self.playlists
    }

    /// Ask the media server for the favourites once, at start, when a crate shows by them: the first visit to Crates
    /// then need not wait the minute that may take.
    pub async fn warm_favourites(&self, acting: &cratarr_core::serve::who::Acting) {
        if let Err(e) = self.favourites_into_conditions(acting).await {
            tracing::warn!(target: "library", reason = %e, "own crates' toggles not written into their conditions");
        }
        let first = self.playlists.crate_stores().first().clone();
        let Ok(set) = first.all_favourites().await else { return };
        let needed = cratarr_rules::crates::permanent().into_iter().chain(first.list().await.unwrap_or_default()).any(|c| {
            cratarr_rules::crates::needs_favourites(&c.conditions) || set.get(&c.id).copied().unwrap_or(cratarr_rules::crates::Favourites::All) != cratarr_rules::crates::Favourites::All
        });
        if let (true, Ok((sid, source))) = (needed, self.playlists.source_of(None)) {
            self.playlists.favourite_lines(&sid, &source, acting).await;
        }
    }

    /// What every account keeps in its crates follows ids a take moved (`Serve::follow_taken`): lists, seeds and all that goes by
    /// a Sounds like's id, its picture, and what an Undo holds them against. Each changes nothing the second time. One store that
    /// cannot be read stops no other, and says so: the next check goes over them all.
    pub async fn follow_tracks(&self, moved: &cratarr_store::moved::Moved) -> Result<()> {
        let mut followed = Ok(());
        for (account, store) in self.playlists.crate_stores().every() {
            match store.follow(moved).await {
                Ok(false) => {}
                Ok(true) => self.playlists.excluded_tracks_moved(account.as_deref()),
                Err(e) => followed = followed.and(Err(e)),
            }
        }
        followed?;
        // Every account's pictures (T-DC1b-31: each its own), and 0.17's shared ones beside them.
        if let Some(root) = self.images_root() {
            let mut folders = vec![root.clone()];
            if let Ok(read) = std::fs::read_dir(&root) {
                folders.extend(read.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
            }
            for pictures in folders {
                moved.images(&pictures, &mut Default::default())?;
            }
        }
        self.playlists.journal().move_changes(moved)?;
        Ok(())
    }

    /// Every crate (the permanent ones first, then one's own) with how many tracks it holds now (decision 0024), from
    /// the libraries not in `without` (`source/library` keys: those switched off on the page).
    /// Every track in one of the account's own crates (not Unlisted: the one that is about what no playlist has), as
    /// each shows it (its favourites settings, what it leaves out), from the libraries not in `without`: Insights'
    /// Listed (the owner, 2026-10-23).
    pub async fn crated_lines(&self, want: Option<&str>, without: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<HashSet<String>, ToggleError> {
        let own = self.own_crates(acting)?.list().await?;
        if own.is_empty() {
            return Ok(HashSet::new());
        }
        let set = self.own_crates(acting)?.all_favourites().await?;
        let albums_set = self.own_crates(acting)?.all_favourite_albums().await?;
        let left_set = self.own_crates(acting)?.all_left_out().await?;
        let album_tracks = tracks_of_albums(self.playlists.served(), self.playlists.lib().catalogue(), left_set.values().flat_map(|l| l.albums.iter().cloned()).collect()).await;
        let moved = moved_tracks(self.playlists.lib().catalogue()).await;
        let excluded = self.own_crates(acting)?.excluded().await?;
        let artists = self.artists_out(acting).await?;
        let none = cratarr_rules::crates::LeftOut::default();
        // An own crate's toggles are its conditions (one truth): only a built-in's are kept apart.
        let favourites_of = |id: &str| if cratarr_rules::crates::is_fixed(id) { set.get(id).copied().unwrap_or(cratarr_rules::crates::Favourites::All) } else { cratarr_rules::crates::Favourites::All };
        let albums_of = |id: &str| if cratarr_rules::crates::is_fixed(id) { albums_set.get(id).copied().unwrap_or(cratarr_rules::crates::Favourites::All) } else { cratarr_rules::crates::Favourites::All };
        let needed = own.iter().any(|c| cratarr_rules::crates::needs_favourites(&c.conditions) || favourites_of(&c.id) != cratarr_rules::crates::Favourites::All);
        let needed_albums = own.iter().any(|c| cratarr_rules::crates::needs_favourite_albums(&c.conditions) || albums_of(&c.id) != cratarr_rules::crates::Favourites::All);
        let lib = self.crate_library(want, needed, needed_albums, without, acting).await?;
        // Each crate of what it shows, of its own rows, then the switch (CU20.2: Insights' Listed agrees with the crate's every other
        // reader).
        let listed: Vec<(Vec<cratarr_rules::crates::Condition>, HashSet<i64>)> = own
            .iter()
            .map(|c| {
                let gone = left_tracks(left_set.get(&c.id).unwrap_or(&none), &album_tracks, &excluded, &moved);
                let shown = cratarr_rules::crates::leaving_out_artists(&artists, &cratarr_rules::crates::leaving_out(&gone, &cratarr_rules::crates::shown(&c.conditions, favourites_of(&c.id), albums_of(&c.id))));
                (shown, self.playlists.lib().folders_off(&c.off).into_iter().collect())
            })
            .collect();
        listed_lines(lib, listed).await
    }

    pub async fn crates(&self, want: Option<&str>, without: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<Vec<CrateView>, ToggleError> {
        let own = self.own_crates(acting)?.list().await?;
        // The built-in crates (0.9.3, the owner's word): Home's that are crates beside the permanent Unlisted, each made as
        // Home makes it (one that cannot be made now, an account's week without sign-in say, is left out); none removable.
        let mut built_in = Vec::new();
        for id in [cratarr_rules::crates::HOME_NEW, cratarr_rules::crates::HOME_WEEK, cratarr_rules::crates::HOME_GRAVES].map(CrateId::from_raw) {
            match self.crate_def(&id, acting).await {
                Ok(def) => built_in.push(def),
                Err(e) => tracing::debug!("crates: the built-in {} is left out now: {e}", id.as_str()),
            }
        }
        let all: Vec<(bool, CrateDef)> =
            self.permanent_crates(acting).await?.into_iter().chain(built_in).map(|c| (true, c)).chain(own.into_iter().map(|c| (false, c))).collect();
        let set = self.own_crates(acting)?.all_favourites().await?;
        let albums_set = self.own_crates(acting)?.all_favourite_albums().await?;
        let albums_of = |id: &str| if cratarr_rules::crates::is_fixed(id) { albums_set.get(id).copied().unwrap_or(cratarr_rules::crates::Favourites::All) } else { cratarr_rules::crates::Favourites::All };
        let left_set = self.own_crates(acting)?.all_left_out().await?;
        let album_tracks = tracks_of_albums(self.playlists.served(), self.playlists.lib().catalogue(), left_set.values().flat_map(|l| l.albums.iter().cloned()).collect()).await;
        let moved = moved_tracks(self.playlists.lib().catalogue()).await;
        // Out of every crate too (decision 0024, amended 2026-10-19): the tracks excluded everywhere, and every track
        // crediting an artist excluded everywhere (decision 0083).
        let excluded = self.own_crates(acting)?.excluded().await?;
        let artists = self.artists_out(acting).await?;
        // The favourites are asked for only when a crate shows by them (its conditions, or its toggle): asking the
        // media server for every favourite is slow, and a list of crates that need none must not wait for it. The
        // other settings' counts are then unknown (null) until it is asked.
        let needed = all.iter().any(|(_, c)| {
            cratarr_rules::crates::needs_favourites(&c.conditions) || set.get(&c.id).copied().unwrap_or(cratarr_rules::crates::Favourites::All) != cratarr_rules::crates::Favourites::All
        });
        let needed_albums = all.iter().any(|(_, c)| cratarr_rules::crates::needs_favourite_albums(&c.conditions) || albums_of(&c.id) != cratarr_rules::crates::Favourites::All);
        let mut lib = self.crate_library(want, needed, needed_albums, without, acting).await?;
        // Fits your taste where a crate asks it (Second chance): its count unknown where it cannot be (signed out).
        if all.iter().any(|(_, c)| cratarr_rules::crates::needs_fits(&c.conditions)) {
            lib.fits = self.fitting(&lib, without, acting).await.ok();
        }
        // Every crate, Home's too, of its own libraries narrowed by the switch (CU19, R8; CR3: Home's every-library exception went),
        // over this one read of the facts: each varies only its folders off (CR6).
        let rows_of: Vec<HashSet<i64>> = all.iter().map(|(_, c)| self.playlists.lib().folders_off(&c.off).into_iter().collect()).collect();
        // The cards' facts: the songs of every folder by their lines, and what the account asking has played.
        let songs_played = match self.playlists.served() {
            Some(serve) => {
                let (me, c) = (serve.account_for(acting), self.playlists.lib().catalogue());
                cratarr_core::run::spawn_blocking(move || {
                let songs = songs_by_line(&serve, &c);
                let played = me.and_then(|me| serve.userdata.played(&me).ok());
                (songs, played)
                })
                .await
                .map_err(|e| anyhow::anyhow!("{e}"))?
            }
            None => (HashMap::new(), None),
        };
        let (songs, played) = songs_played;
        let images = self.crate_images(acting);
        // Each crate's cards (its counts per setting, its stats over every file; a Sounds like's layer of the one similarity made
        // there): off the async workers (SCENARIOS-S3 (c), S4.3).
        off_the_workers(move || {
            let albums_of = |id: &str| if cratarr_rules::crates::is_fixed(id) { albums_set.get(id).copied().unwrap_or(cratarr_rules::crates::Favourites::All) } else { cratarr_rules::crates::Favourites::All };
            let none = cratarr_rules::crates::LeftOut::default();
            let left_of = |id: &str| left_set.get(id).unwrap_or(&none);
            let count = |lib: &CrateLibrary, rows: &HashSet<i64>, conditions: Vec<cratarr_rules::crates::Condition>| lib.knows(&conditions).then(|| lib.select_rows(&conditions, rows).len());
            let facts = cratarr_rules::crates::by_line(lib.files.iter());
            let now = cratarr_store::app::moment::now_secs();
            all.into_iter()
                .zip(rows_of)
                .map(|((permanent, mut c), rows)| {
                    noted("crate cards");
                    // An own crate's toggles are its conditions (one truth): said as its heart and disc, counted per setting.
                    let (favourites, favourite_albums) = if cratarr_rules::crates::is_fixed(&c.id) {
                        (set.get(&c.id).copied().unwrap_or(cratarr_rules::crates::Favourites::All), albums_of(&c.id))
                    } else {
                        let (rest, tracks, albums) = cratarr_rules::crates::toggles_apart(&c.conditions);
                        c.conditions = rest;
                        (tracks, albums)
                    };
                    let left = left_of(&c.id);
                    let gone = left_tracks(left, &album_tracks, &excluded, &moved);
                    let shown = cratarr_rules::crates::leaving_out_artists(&artists, &cratarr_rules::crates::leaving_out(&gone, &cratarr_rules::crates::shown(&c.conditions, favourites, favourite_albums)));
                    let stats = lib.knows(&shown).then(|| crate_stats(&lib.select_rows(&shown, &rows), &facts, &songs, played.as_ref(), now));
                    // Per setting of the favourites toggle, the albums toggle as it is set and the left-out list.
                    let counted = |tracks: cratarr_rules::crates::Favourites| {
                        count(&lib, &rows, cratarr_rules::crates::leaving_out_artists(&artists, &cratarr_rules::crates::leaving_out(&gone, &cratarr_rules::crates::shown(&c.conditions, tracks, favourite_albums))))
                    };
                    CrateView {
                        counts: CrateCounts {
                            all: counted(cratarr_rules::crates::Favourites::All),
                            only: counted(cratarr_rules::crates::Favourites::Only),
                            none: counted(cratarr_rules::crates::Favourites::None),
                        },
                        favourites,
                        favourite_albums,
                        left_out: left.len(),
                        stats,
                        image: images.as_ref().is_some_and(|d| d.join(crates::image_file(&c.id)).is_file()),
                        id: c.id,
                        name: c.name,
                        permanent,
                    }
                })
                .collect()
        })
        .await
    }

    /// Where the asking account's pictures of crates are kept, in the data folder (SCENARIOS-DC1b CT4, T-DC1b-31: each account's
    /// picture of a crate is its own, a fixed crate's included); `None` without one. 0.17's shared folder moves to the accounts at
    /// 0.18's step (UG4).
    fn crate_images(&self, acting: &cratarr_core::serve::who::Acting) -> Option<std::path::PathBuf> {
        let account = asking_user(self.playlists.served().as_deref(), acting).map(|a| a.to_string()).unwrap_or_default() /* I2: '' = no account */;
        let folder = crates::image_file(&account);
        self.images_root().map(|root| root.join(folder.trim_end_matches(".jpg")))
    }

    /// Where every account's pictures of crates are kept, a folder an account (and 0.17's shared ones until the step moves them).
    fn images_root(&self) -> Option<std::path::PathBuf> {
        self.playlists.lib().data_dir().map(|d| std::path::PathBuf::from(d).join("crate-images"))
    }

    /// Sets a crate's own picture: any picture Cratarr can read, kept as JPEG at most 800 px on its longer side.
    pub async fn set_crate_image(&self, id: &CrateId, data: Vec<u8>, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        self.crate_def(id, acting).await?;
        let Some(dir) = self.crate_images(acting) else { return Err(ToggleError::SettingsReadOnly) };
        let file = dir.join(crates::image_file(id.as_str()));
        cratarr_core::run::spawn_blocking(move || -> Result<()> {
            let jpeg = cratarr_media::serve::art::jpeg_within(&data, 800)?;
            std::fs::create_dir_all(&dir)?;
            let tmp = file.with_extension("jpg.tmp");
            std::fs::write(&tmp, jpeg)?;
            std::fs::rename(&tmp, &file)?;
            Ok(())
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
        self.picture_told(id, acting).await;
        Ok(())
    }

    /// A crate's picture changed (set or removed): the change log's `crate` row of it, the asking account's (CT6: a picture is kept
    /// of the crate, so its open sheets and cards read again). One not logged is logged as a warning; the picture stays changed.
    async fn picture_told(&self, id: &CrateId, acting: &cratarr_core::serve::who::Acting) {
        let Some(serve) = self.playlists.served() else { return };
        let (user, id) = (cratarr_playlists::app::playlists::crate_logger(&serve, acting), id.as_str().to_string());
        let told = cratarr_core::run::spawn_blocking(move || {
            serve.userdata.crates_changed(&user, &[(id.clone(), cratarr_library::change_log::Op::Changed)]).map_err(|e| (user, id, e))
        })
        .await;
        if let Ok(Err((user, id, e))) = told {
            tracing::warn!(target: "server", account = %user, crate_id = %id, reason = %format!("{e:#}"), "a crate's picture change was not logged");
        }
    }

    /// A crate's own picture and when it was set; `None` when it has none.
    pub async fn crate_image(&self, id: &CrateId, acting: &cratarr_core::serve::who::Acting) -> Option<(Vec<u8>, std::time::SystemTime)> {
        self.crate_def(id, acting).await.ok()?;
        let file = self.crate_images(acting)?.join(crates::image_file(id.as_str()));
        cratarr_core::run::spawn_blocking(move || {
            let modified = std::fs::metadata(&file).and_then(|m| m.modified()).ok()?;
            Some((std::fs::read(&file).ok()?, modified))
        })
        .await
        .ok()
        .flatten()
    }

    /// The crate shows its albums' covers again.
    pub async fn remove_crate_image(&self, id: &CrateId, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        self.crate_def(id, acting).await?;
        if let Some(file) = self.crate_images(acting).map(|d| d.join(crates::image_file(id.as_str()))) {
            match tokio::fs::remove_file(&file).await {
                Ok(()) => self.picture_told(id, acting).await,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(anyhow::Error::from(e).into()),
            }
        }
        Ok(())
    }

    /// Every crate the account sees, by id and name: the built-in ones and its own (search, decision 0072).
    pub async fn crate_names(&self, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<(String, String)>, ToggleError> {
        let mut out: Vec<(String, String)> = cratarr_rules::crates::permanent().into_iter().map(|c| (c.id, c.name)).collect();
        for (id, name) in [(cratarr_rules::crates::HOME_NEW, "New for you"), (cratarr_rules::crates::HOME_WEEK, "Sounds like your week"), (cratarr_rules::crates::HOME_GRAVES, "Grave digging")] {
            out.push((id.to_string(), name.to_string()));
        }
        out.extend(self.own_crates(acting)?.list().await?.into_iter().map(|c| (c.id, c.name)));
        Ok(out)
    }

    /// Every crate the account sees with the lines it shows now, as the Crates page shows them from every library
    /// (built-in and its own; one that cannot be made now left out): search finds a crate by its tracks (decision 0072).
    pub async fn crate_members(&self, without: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<Vec<(String, String, Vec<String>)>, ToggleError> {
        let mut all = self.permanent_crates(acting).await?;
        for id in [cratarr_rules::crates::HOME_NEW, cratarr_rules::crates::HOME_WEEK, cratarr_rules::crates::HOME_GRAVES].map(CrateId::from_raw) {
            match self.crate_def(&id, acting).await {
                Ok(def) => all.push(def),
                Err(e) => tracing::debug!("search: the built-in {} is left out now: {e}", id.as_str()),
            }
        }
        all.extend(self.own_crates(acting)?.list().await?);
        let set = self.own_crates(acting)?.all_favourites().await?;
        let albums_set = self.own_crates(acting)?.all_favourite_albums().await?;
        let left_set = self.own_crates(acting)?.all_left_out().await?;
        let album_tracks = tracks_of_albums(self.playlists.served(), self.playlists.lib().catalogue(), left_set.values().flat_map(|l| l.albums.iter().cloned()).collect()).await;
        let moved = moved_tracks(self.playlists.lib().catalogue()).await;
        let excluded = self.own_crates(acting)?.excluded().await?;
        let artists = self.artists_out(acting).await?;
        // An own crate's toggles are its conditions (one truth): only a built-in's are kept apart.
        let favourites_of = move |id: &str| if cratarr_rules::crates::is_fixed(id) { set.get(id).copied().unwrap_or(cratarr_rules::crates::Favourites::All) } else { cratarr_rules::crates::Favourites::All };
        let albums_of = move |id: &str| if cratarr_rules::crates::is_fixed(id) { albums_set.get(id).copied().unwrap_or(cratarr_rules::crates::Favourites::All) } else { cratarr_rules::crates::Favourites::All };
        let needed = all.iter().any(|c| cratarr_rules::crates::needs_favourites(&c.conditions) || favourites_of(&c.id) != cratarr_rules::crates::Favourites::All);
        let needed_albums = all.iter().any(|c| cratarr_rules::crates::needs_favourite_albums(&c.conditions) || albums_of(&c.id) != cratarr_rules::crates::Favourites::All);
        // Of its own libraries switched on, as the crate opens (the owner, 2026-11-02; CU19), Home's too, over one read of the facts.
        let lib = self.crate_library(None, needed, needed_albums, without, acting).await?;
        let rows_of: Vec<HashSet<i64>> = all.iter().map(|c| self.playlists.lib().folders_off(&c.off).into_iter().collect()).collect();
        // Each crate's tracks (a Sounds like's layer of the one similarity made there): off the async workers (SCENARIOS-S3 (c), S4.3).
        off_the_workers(move || {
            let none = cratarr_rules::crates::LeftOut::default();
            all.into_iter()
                .zip(rows_of)
                .filter_map(|(c, rows)| {
                    noted("crate members");
                    let gone = left_tracks(left_set.get(&c.id).unwrap_or(&none), &album_tracks, &excluded, &moved);
                    let shown = cratarr_rules::crates::leaving_out_artists(&artists, &cratarr_rules::crates::leaving_out(&gone, &cratarr_rules::crates::shown(&c.conditions, favourites_of(&c.id), albums_of(&c.id))));
                    lib.knows(&shown).then(|| (c.id, c.name, lib.select_rows(&shown, &rows)))
                })
                .collect()
        })
        .await
    }

    /// A crate's definition: a permanent one, or one's own; a fixed one with the conditions the account added to it
    /// (decision 0083: Not in this crate).
    pub async fn crate_def(&self, id: &CrateId, acting: &cratarr_core::serve::who::Acting) -> Result<CrateDef, ToggleError> {
        let id = self.like_now(id).await.unwrap_or_else(|| id.clone());
        let mut def = self.made_def(&id, acting).await?;
        if cratarr_rules::crates::is_fixed(id.as_str()) {
            def.conditions.extend(self.own_crates(acting)?.added(&CrateId::from_raw(cratarr_rules::crates::kept_id(id.as_str()))).await?);
        }
        Ok(def)
    }

    /// A Sounds like as a link from before 0.16 names it: its seed went, so the crate is the one of what the seed became, its count
    /// kept. None for any other.
    async fn like_now(&self, id: &CrateId) -> Option<CrateId> {
        let (seed, _) = cratarr_rules::crates::like_of(id.as_str())?;
        let (catalogue, old) = (self.playlists.lib().catalogue(), seed.to_string());
        let now = cratarr_core::run::spawn_blocking(move || catalogue.named_now(&old)).await.ok()??;
        Some(CrateId::from_raw(id.as_str().replacen(seed, &now, 1)))
    }

    /// The names of the library ids in conditions (0.13, decision 0088: `crates::named_ids`, a Sounds like's seeds, the
    /// Album axis' values), by id: an artist's name, an album's or a track's title, as the library has them, in one
    /// lookup. An id the library does not have is left out; none without Cratarr's own library.
    pub async fn condition_names(&self, conditions: &[cratarr_rules::crates::Condition]) -> Result<std::collections::BTreeMap<String, cratarr_rules::crates::Named>, ToggleError> {
        let ids = cratarr_rules::crates::named_ids(conditions);
        let Some(serve) = self.playlists.served().filter(|_| !ids.is_empty()) else { return Ok(Default::default()) };
        let found = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<HashMap<String, String>> {
            let mut found = serve.library.names_of(&ids)?;
            // An artist by its one name, numbered where another has it (UPG.4: "Salamanda (1)"), as its Out entry shows it.
            if serve.has_catalogue() {
                for (id, name) in found.iter_mut() {
                    if let Some(shown) = cratarr_domain::ids::ArtistId::of_served(id).map(|a| out::shown_name(&serve, a)).transpose()?.flatten() {
                        *name = shown;
                    }
                }
            }
            Ok(found)
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))??;
        Ok(found
            .into_iter()
            .filter_map(|(id, name)| {
                let kind = cratarr_rules::crates::NameKind::of(&id)?;
                Some((id, cratarr_rules::crates::Named { name, kind }))
            })
            .collect())
    }

    /// The permanent crates, each with the conditions the account added to it (decision 0083).
    async fn permanent_crates(&self, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<CrateDef>, ToggleError> {
        let store = self.own_crates(acting)?;
        let mut all = cratarr_rules::crates::permanent();
        for c in &mut all {
            c.conditions.extend(store.added(&CrateId::from_raw(cratarr_rules::crates::kept_id(&c.id))).await?);
        }
        Ok(all)
    }

    /// A crate's definition as made: a permanent one, a genre's, Home's, a Sounds like, or one's own.
    async fn made_def(&self, id: &CrateId, acting: &cratarr_core::serve::who::Acting) -> Result<CrateDef, ToggleError> {
        if let Some(c) = cratarr_rules::crates::permanent().into_iter().find(|c| c.id == id.as_str()).or_else(|| cratarr_rules::crates::genre_crate(id.as_str())) {
            return Ok(c);
        }
        if cratarr_rules::crates::home_crate(id.as_str()) {
            return self.home_crate(id, acting).await;
        }
        if let Some((item, count)) = cratarr_rules::crates::like_of(id.as_str()) {
            let mut def = match item.strip_prefix(cratarr_rules::crates::LIST) {
                Some(list) => self.playlist_like(id, list, count, acting).await?,
                None => like_crate(self.playlists.served(), id, item, count, acting).await?,
            };
            let (fit, avoid, _) = self.fit_of(item, acting).await?;
            for c in &mut def.conditions {
                if let cratarr_rules::crates::Value::Like { avoid: a, .. } = &mut c.value {
                    *a = avoid.clone();
                }
            }
            def.conditions.extend(fit.rules);
            return Ok(def);
        }
        // One not there (deleted since a sheet or an editor read it, CT6) is gone, in a crate's words (PK3, T-DC1b-7).
        self.own_crates(acting)?.list().await?.into_iter().find(|c| c.id == id.as_str()).ok_or_else(|| ToggleError::NotFound(cratarr_domain::can::subjects::said::CRATE_GONE.into()))
    }

    /// Home's shelf as a crate (`crates::HOME_NEW`): New for you, the shelf's albums (`new_for_you`); Grave digging,
    /// `digging`'s albums. Their tracks album by album, in the shelf's order.
    async fn home_crate(&self, id: &CrateId, acting: &cratarr_core::serve::who::Acting) -> Result<CrateDef, ToggleError> {
        let serve = self.playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
        let (name, albums) = if id.as_str() == cratarr_rules::crates::HOME_NEW {
            ("New for you", self.new_for_you(acting).await?)
        } else {
            ("Grave digging", self.digging(None, &[], acting).await?.graves.into_iter().map(|g| g.id).collect())
        };
        let lines = cratarr_core::run::spawn_blocking(move || -> Result<Vec<String>> {
            let cat = serve.catalogue();
            let mut lines = Vec::new();
            for id in &albums {
                let Some(album) = serve.library.album(id)? else { continue };
                lines.extend(album.song.unwrap_or_default().iter().filter_map(|s| cratarr_served::serve::playlists::line_of_song(cat, &s.id)));
            }
            Ok(lines)
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))??;
        Ok(cratarr_rules::crates::lines_crate(id.as_str(), name, lines))
    }

    /// A playlist's suggestions (`crates::playlist_crate`): its tracks the seeds, named after it.
    async fn playlist_like(&self, id: &CrateId, list: &str, count: usize, acting: &cratarr_core::serve::who::Acting) -> Result<CrateDef, ToggleError> {
        let serve = self.playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
        let lines = self.playlists.entries(list, acting).await?;
        let songs = cratarr_core::run::spawn_blocking(move || {
            let cat = serve.catalogue();
            lines.iter().filter_map(|l| cratarr_served::serve::playlists::song_of_line(cat, l)).collect::<Vec<_>>()
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
        // By its playlist's name, never its id (SCENARIOS-DC1b PK3).
        let name = self.playlists.reach(list, acting)?.name;
        Ok(cratarr_rules::crates::playlist_crate(id.as_str(), &name, songs, count))
    }

    /// A ranked crate's fit (the owner, 2026-10-23: playlist fit models, for every ranked crate), by its item (`like:`'s,
    /// without a count): its rules and dismissals as kept, what it should not be like (the traits learned from what was
    /// turned down for it, its left-out tracks and albums', those dismissed left out), and every trait learned with how
    /// many were turned down.
    async fn fit_of(&self, item: &str, acting: &cratarr_core::serve::who::Acting) -> Result<(cratarr_rules::crates::Fit, cratarr_rules::crates::Avoid, (Vec<cratarr_rules::crates::Trait>, usize)), ToggleError> {
        let base = CrateId::from_raw(format!("{}{item}", cratarr_rules::crates::LIKE));
        let store = self.own_crates(acting)?;
        let fit = store.fit(&base).await?;
        let left = store.left_out(&base).await?;
        if left.is_empty() {
            return Ok((fit, cratarr_rules::crates::Avoid::default(), (Vec::new(), 0)));
        }
        let album_tracks = tracks_of_albums(self.playlists.served(), self.playlists.lib().catalogue(), left.albums.iter().cloned().collect()).await;
        let moved = moved_tracks(self.playlists.lib().catalogue()).await;
        let down: HashSet<String> = left_tracks(&left, &album_tracks, &[], &moved).into_iter().collect();
        let lib = self.crate_library(None, false, false, &[], acting).await?;
        let traits = cratarr_core::run::spawn_blocking(move || {
            let all: Vec<&cratarr_rules::crates::Facts> = lib.files.iter().collect();
            let turned: Vec<&cratarr_rules::crates::Facts> = all.iter().copied().filter(|f| f.song().is_some_and(|s| down.contains(&s))).collect();
            (cratarr_rules::crates::learned(&turned, &all), turned.len())
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
        let kept: Vec<cratarr_rules::crates::Trait> = traits.0.iter().filter(|t| !fit.dismissed.contains(&t.key())).cloned().collect();
        let avoid = cratarr_rules::crates::Avoid::of(kept, traits.1);
        Ok((fit, avoid, traits))
    }

    /// Why a crate that is not a Sounds like crate has no fit: one's own not there is gone (T-DC1b-7), any other learns none.
    async fn only_like(&self, id: &CrateId, acting: &cratarr_core::serve::who::Acting) -> ToggleError {
        match cratarr_rules::crates::is_fixed(id.as_str()) || !matches!(self.own_crate(id, acting).await, Ok(None)) {
            true => ToggleError::Refused("Only a Sounds like crate learns what does not fit.".into()),
            false => gone(),
        }
    }

    /// A ranked crate's fit as its Not for sheet shows it: every trait learned (whether dismissed), its rules, how many
    /// were turned down.
    /// A Sounds like crate's fit. The same ask in flight is worked out once (SCENARIOS-0181.5), as a crate's rows are.
    pub async fn crate_fit(&self, id: &CrateId, acting: &cratarr_core::serve::who::Acting) -> Result<FitView, ToggleError> {
        static FITS: std::sync::LazyLock<cratarr_core::run::join::Joining<FitView, ToggleError>> = std::sync::LazyLock::new(Default::default);
        // By this service too: two servers in one process (the tests) never join each other's ask over a crate of the same id.
        let key = format!("{:p} {}", self, cratarr_core::run::join::ask_key(asking_account(self.playlists.served().as_deref(), acting).as_ref().map(AccountId::as_str), "crate fit", &id));
        let (answer, joined) = FITS.join(&key, self.crate_fit_once(id, acting)).await;
        if let Some(waiting) = joined {
            tracing::info!(target: "crates", id = id.as_str(), waiting, "crate ask joined");
        }
        answer.map(|fit| (*fit).clone()).map_err(|e| e.again())
    }

    async fn crate_fit_once(&self, id: &CrateId, acting: &cratarr_core::serve::who::Acting) -> Result<FitView, ToggleError> {
        let Some((item, _)) = cratarr_rules::crates::like_of(id.as_str()) else { return Err(self.only_like(id, acting).await) };
        let (fit, _, (learned, turned_down)) = self.fit_of(item, acting).await?;
        let learned = learned.into_iter().map(|t| FitTrait { dismissed: fit.dismissed.contains(&t.key()), key: t.key(), r#trait: t }).collect();
        Ok(FitView { learned, rules: fit.rules, turned_down })
    }

    /// Every ranked crate whose fit holds anything (what was turned down for it, rules, dismissals), the asking
    /// account's, for Settings' Musical taste (76): each with its name, what it avoids (the traits
    /// learned, those dismissed left out), its rules and how many were turned down. A crate that no longer resolves (a
    /// playlist gone) is left out.
    pub async fn crate_fits(&self, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<FitSummary>, ToggleError> {
        let store = self.own_crates(acting)?;
        let mut ids: std::collections::BTreeSet<String> = store.all_fits().await?.into_keys().collect();
        ids.extend(store.all_left_out().await?.into_iter().filter(|(id, l)| id.starts_with(cratarr_rules::crates::LIKE) && !l.is_empty()).map(|(id, _)| id));
        let mut out = Vec::new();
        for id in ids {
            let Some((item, count)) = cratarr_rules::crates::like_of(&id) else { continue };
            let name = match item.strip_prefix(cratarr_rules::crates::LIST) {
                Some(list) => match self.playlists.reach(list, acting) {
                    Ok(r) => format!("Sounds like {}", r.name),
                    Err(_) => continue,
                },
                None => match like_crate(self.playlists.served(), &CrateId::from_raw(id.as_str()), item, count, acting).await {
                    Ok(def) => def.name,
                    Err(_) => continue,
                },
            };
            let (fit, avoid, (_, turned_down)) = self.fit_of(item, acting).await?;
            let of = name.strip_prefix("Sounds like ").unwrap_or(&name).to_string();
            out.push(FitSummary { crate_id: id.clone(), name, of, avoiding: avoid.traits, rules: fit.rules, turned_down });
        }
        Ok(out)
    }

    /// Its rules and dismissals, as the sheet leaves them.
    pub async fn set_crate_fit(&self, id: &CrateId, fit: cratarr_rules::crates::Fit, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        let Some((item, _)) = cratarr_rules::crates::like_of(id.as_str()) else { return Err(self.only_like(id, acting).await) };
        if let Some(c) = fit.rules.iter().find(|c| !cratarr_rules::crates::is_axis(&c.axis)) {
            return Err(ToggleError::Refused(format!("Unknown axis: {}.", c.axis)));
        }
        if let Some(why) = cratarr_rules::crates::not_taken(&fit.rules) {
            return Err(ToggleError::Unanswerable(why));
        }
        Ok(self.own_crates(acting)?.set_fit(&CrateId::from_raw(format!("{}{item}", cratarr_rules::crates::LIKE)), fit).await?)
    }

    /// The lines these conditions select from the crate's own rows (`rows`, `CrateDef.off`: CU19), then the libraries not in `without`
    /// (SCENARIOS-DC1b CU20.2), newest first, and the server they are for.
    pub(super) async fn crate_lines_of(&self, conditions: &[cratarr_rules::crates::Condition], want: Option<&str>, without: &[String], rows: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<(String, Vec<String>), ToggleError> {
        let (lib, lines) = self.crate_selection(conditions, want, without, rows, acting).await?;
        Ok((lib.source, lines))
    }

    /// The profile of what these conditions select from the libraries not in `without` (0.17, the owner: a crate being made or
    /// changed shows its profile only when asked, folded until its pill opens it), as a saved crate's is counted (`filter`).
    /// `rows`: the crate's own rows being edited (CU20.1), then the switch.
    pub async fn crate_profile(&self, conditions: &[cratarr_rules::crates::Condition], want: Option<&str>, without: &[String], rows: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<cratarr_rules::crates::Profile, ToggleError> {
        let (lib, lines) = self.crate_selection(conditions, want, without, rows, acting).await?;
        // The profile is counted over the whole library: off the async workers (SCENARIOS-0181.11).
        off_the_workers(move || {
            let chosen: HashSet<&str> = lines.iter().map(String::as_str).collect();
            let mine: Vec<&cratarr_rules::crates::Facts> = lib.files().filter(|f| chosen.contains(f.rel.as_str())).collect();
            let library: Vec<&cratarr_rules::crates::Facts> = lib.files().collect();
            cratarr_rules::crates::profile(&mine, &library)
        })
        .await
    }

    /// The library a crate is worked out from (of its own rows, `rows`: CU19), and its lines.
    async fn crate_selection(&self, conditions: &[cratarr_rules::crates::Condition], want: Option<&str>, without: &[String], rows: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<(CrateLibrary, Vec<String>), ToggleError> {
        let lib = self.crate_library_rows(conditions, want, without, rows, None, acting).await?;
        // The selection, the whole library read: off the async workers (SCENARIOS-0181.11).
        let conditions = conditions.to_vec();
        off_the_workers(move || {
            let lines = lib.select(&conditions);
            (lib, lines)
        })
        .await
    }

    /// `crate_library_for` of a crate leaving out the libraries `rows` names (`CrateDef.off`; CU19, R8). A key naming no library
    /// now (one removed) leaves out nothing; a library added since is in it. `stop`: a filter's build's (FB1).
    pub async fn crate_library_rows(&self, conditions: &[cratarr_rules::crates::Condition], want: Option<&str>, without: &[String], rows: &[String], stop: Option<&cratarr_core::run::builds::Stop>, acting: &cratarr_core::serve::who::Acting) -> Result<CrateLibrary, ToggleError> {
        let mut lib = self.crate_library_for(conditions, want, without, stop, acting).await?;
        lib.crate_off = self.playlists.lib().folders_off(rows).into_iter().collect();
        Ok(lib)
    }

    /// The library these conditions are worked out on, with what they need of the favourites (refused when those
    /// cannot be read): a crate's, a filter's (decision 0061; `stop`: its build's, FB1).
    pub async fn crate_library_for(&self, conditions: &[cratarr_rules::crates::Condition], want: Option<&str>, without: &[String], stop: Option<&cratarr_core::run::builds::Stop>, acting: &cratarr_core::serve::who::Acting) -> Result<CrateLibrary, ToggleError> {
        // Refused before any work (0.13, decision 0088): all of on an axis a track has one value on.
        if let Some(why) = cratarr_rules::crates::not_taken(conditions) {
            return Err(ToggleError::Unanswerable(why));
        }
        let mut lib = self.crate_library_until(want, cratarr_rules::crates::needs_favourites(conditions), cratarr_rules::crates::needs_favourite_albums(conditions), without, stop, acting).await?;
        if cratarr_rules::crates::needs_fits(conditions) {
            lib.fits = Some(self.fitting(&lib, without, acting).await?);
        }
        if cratarr_rules::crates::needs_favourites(conditions) && lib.favourites.is_none() {
            return Err(ToggleError::CannotPlay("The server's favourites could not be read.".into()));
        }
        if cratarr_rules::crates::needs_favourite_albums(conditions) && lib.favourite_albums.is_none() {
            return Err(ToggleError::CannotPlay("The favourite albums could not be read.".into()));
        }
        Ok(lib)
    }

    /// A page of a crate's rows (it can hold thousands): from `offset`, at most `limit`, with the crate's size, as it is
    /// looked at (its toggles, the libraries switched off).
    /// What makes two asks of a crate's rows the same ask (SCENARIOS-0181.2): the account, the crate, and every part of the query
    /// that changes the answer (the server, the page, and the whole look: toggles, libraries off, filter, order, search, rows).
    pub fn crate_rows_key(account: Option<&str>, id: &CrateId, want: Option<&str>, offset: usize, limit: usize, look: &CrateLook) -> String {
        cratarr_core::run::join::ask_key(account, "crate rows", &(id, want, offset, limit, look))
    }

    /// A page of a crate's rows. The same ask in flight is worked out once (SCENARIOS-0181.1): an ask that comes while it works waits
    /// for its answer, said in the log; an ask after it answered works it out anew.
    pub async fn crate_rows(&self, id: &CrateId, want: Option<&str>, offset: usize, limit: usize, look: &CrateLook, acting: &cratarr_core::serve::who::Acting) -> Result<CratePage, ToggleError> {
        static ROWS: std::sync::LazyLock<cratarr_core::run::join::Joining<CratePage, ToggleError>> = std::sync::LazyLock::new(Default::default);
        // By this service too, as `crate_fit`'s: a crate's id is the clock's, and two servers in one process can make the same one.
        let key = format!("{:p} {}", self, Self::crate_rows_key(asking_account(self.playlists.served().as_deref(), acting).as_ref().map(AccountId::as_str), id, want, offset, limit, look));
        let (answer, joined) = ROWS.join(&key, self.crate_rows_once(id, want, offset, limit, look, acting)).await;
        if let Some(waiting) = joined {
            tracing::info!(target: "crates", id = id.as_str(), waiting, "crate ask joined");
        }
        answer.map(|page| (*page).clone()).map_err(|e| e.again())
    }

    async fn crate_rows_once(&self, id: &CrateId, want: Option<&str>, offset: usize, limit: usize, look: &CrateLook, acting: &cratarr_core::serve::who::Acting) -> Result<CratePage, ToggleError> {
        let (shown, causes, rows) = self.crate_causes(id, look, acting).await?;
        let look = CrateLook { rows, ..look.clone() };
        let mut page = self.crate_page_saying(&shown, &causes, want, offset, limit, &look, acting).await?;
        // A word's crate names the word and its sources (decision 0097: its menu's header).
        if let Some((kind, name)) = id.as_str().split_once(':')
            && cratarr_base::app::words::store::Kind::of(kind).is_some()
            && let Some(served) = self.playlists.served()
        {
            let (kind, name) = (kind.to_string(), name.trim().to_string());
            page.word = cratarr_core::run::spawn_blocking(move || cratarr_base::app::words::stored(&served).ok().and_then(|s| s.word(&kind, &name))).await.ok().flatten();
        }
        Ok(page)
    }

    /// A crate's conditions as its toggles show it (as given, else as saved), with its left-out tracks and the filter on
    /// it.
    pub async fn crate_shown(&self, id: &CrateId, look: &CrateLook, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<cratarr_rules::crates::Condition>, ToggleError> {
        Ok(self.crate_causes(id, look, acting).await?.0)
    }

    /// `crate_shown`, with the crate's own rows (`CrateDef.off`, CU19): what a reader of it draws from before the switch narrows it
    /// (SCENARIOS-DC1b CU20.2: the Filter sheet's axes and profile of a crate).
    pub async fn crate_shown_with_rows(&self, id: &CrateId, look: &CrateLook, acting: &cratarr_core::serve::who::Acting) -> Result<(Vec<cratarr_rules::crates::Condition>, Vec<String>), ToggleError> {
        let (shown, _, rows) = self.crate_causes(id, look, acting).await?;
        Ok((shown, rows))
    }

    /// `crate_shown`'s conditions, and which of them each cause added (decision 0095): its own and its left-out list
    /// first (what the crate is), then its toggles, what is excluded everywhere and each condition of the filter; and its own rows
    /// (`CrateDef.off`, CU19).
    async fn crate_causes(&self, id: &CrateId, look: &CrateLook, acting: &cratarr_core::serve::who::Acting) -> Result<(Vec<cratarr_rules::crates::Condition>, Vec<cratarr_rules::crates::Cause>, Vec<String>), ToggleError> {
        let def = self.crate_def(id, acting).await?;
        // An own crate's toggles are its conditions (one truth): a built-in's as the page shows them, else as kept.
        let (fav, albums) = match cratarr_rules::crates::is_fixed(id.as_str()) {
            true => (
                match look.favourites {
                    Some(f) => f,
                    None => self.crate_favourites(id, acting).await?,
                },
                match look.favourite_albums {
                    Some(a) => a,
                    None => self.own_crates(acting)?.favourite_albums(id).await?,
                },
            ),
            false => (cratarr_rules::crates::Favourites::All, cratarr_rules::crates::Favourites::All),
        };
        let left = self.own_crates(acting)?.left_out(id).await?;
        let album_tracks = tracks_of_albums(self.playlists.served(), self.playlists.lib().catalogue(), left.albums.iter().cloned().collect()).await;
        let moved = moved_tracks(self.playlists.lib().catalogue()).await;
        let excluded = cratarr_rules::crates::following(&self.own_crates(acting)?.excluded().await?, &moved);
        let artists = self.artists_out(acting).await?;
        let (shown, causes) = cratarr_rules::crates::shown_saying(&def.conditions, &left_tracks(&left, &album_tracks, &[], &moved), fav, albums, &excluded, &artists, &look.filter);
        Ok((shown, causes, def.off))
    }

    /// What a device holds of `user`'s beside its marks (`index::own`), read as a request of theirs reads it: every crate it has, as it
    /// would be made now, and what those and a pick read.
    pub async fn device_own(&self, user: &str, acting: &cratarr_core::serve::who::Acting) -> Result<cratarr_rules::index::own::Own, ToggleError> {
        use cratarr_rules::index::own::{Kept, List, Own};
        let serve = self.playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
        let cat = self.playlists.lib().catalogue();
        let c = cat.clone();
        let files = cratarr_core::run::spawn_blocking(move || c.crate_facts_for_request()).await.map_err(|e| anyhow::anyhow!("{e}"))??;

        let store = self.own_crates(acting)?;
        let (saved_tracks, saved_albums, left_out) = (store.all_favourites().await?, store.all_favourite_albums().await?, store.all_left_out().await?);
        let album_tracks = tracks_of_albums(self.playlists.served(), cat.clone(), left_out.values().flat_map(|l| l.albums.iter().cloned()).collect()).await;
        let moved = moved_tracks(cat.clone()).await;
        // What the Crates page lists, then every fixed crate the account set something on: those are made on a device with it kept.
        let own: Vec<String> = store.list().await?.into_iter().map(|c| c.id).collect();
        let listed: Vec<(String, bool)> = cratarr_rules::crates::permanent()
            .into_iter()
            .map(|c| c.id)
            .chain([cratarr_rules::crates::HOME_NEW, cratarr_rules::crates::HOME_WEEK, cratarr_rules::crates::HOME_GRAVES].map(str::to_string))
            .map(|id| (id, true))
            .chain(own.iter().map(|id| (id.clone(), false)))
            .collect();
        let set: std::collections::BTreeSet<String> =
            saved_tracks.keys().chain(saved_albums.keys()).chain(left_out.keys()).cloned().chain(store.all_fits().await?.into_keys()).chain(store.all_added().await?.into_keys()).collect();
        // Each crate's definition and toggles, read here; what it is made of is worked out below, off the async workers.
        let mut defs = Vec::new();
        for (id, permanent, listed) in listed.iter().map(|(id, p)| (id.clone(), *p, true)).chain(set.into_iter().filter(|id| !listed.iter().any(|(l, _)| l == id)).map(|id| (id, false, false))) {
            // One that cannot be made now is left out, as the page's list leaves it out.
            let crate_id = CrateId::from_raw(id.as_str());
            let Ok(def) = self.crate_def(&crate_id, acting).await else { continue };
            let favourites = if cratarr_rules::crates::is_fixed(&id) { self.crate_favourites(&crate_id, acting).await? } else { cratarr_rules::crates::Favourites::All };
            let favourite_albums = if cratarr_rules::crates::is_fixed(&id) { store.favourite_albums(&crate_id).await? } else { cratarr_rules::crates::Favourites::All };
            defs.push((id, permanent, listed, def, favourites, favourite_albums));
        }
        let images = self.crate_images(acting);
        let own_store = self.playlists.own_store(acting)?;
        let own_lists: Vec<(String, String, Vec<String>)> = own_store.snapshot().await?.into_iter().map(|(name, lines, _)| (own_store.key(&name).as_str().to_string(), name, lines)).collect();
        let together_lines: Vec<Vec<String>> = self.playlists.snapshot_all().await?.into_iter().map(|(_, lines, _)| lines).collect();
        let (sid, source) = self.playlists.source_of(None)?;
        let hearted = self.playlists.favourite_lines(&sid, &source, acting).await.unwrap_or_default();
        let excluded = store.excluded().await?;
        let (s, who) = (serve.clone(), user.to_string());
        // The index itself, every crate's tracks and the lists' by their lines, with the account's reads: off the async workers
        // (SCENARIOS-S3 (d), S4.3; a crate's picture is a file looked for). `spawn_blocking` by its name, as ST1.6's scan reads it.
        cratarr_core::run::spawn_blocking(move || -> Result<Own, ToggleError> {
            cratarr_core::run::noted("own index");
            let track_of_line: HashMap<&str, i64> = files.iter().filter_map(|f| Some((f.track?, f))).flat_map(|(t, f)| f.every_line().map(move |l| (l, t))).collect();
            let tracks_of = |lines: &[String]| -> Vec<i64> { lines.iter().filter_map(|l| track_of_line.get(l.as_str()).copied()).collect() };
            let numbers = |songs: &[String]| -> Vec<i64> { songs.iter().filter_map(|s| cratarr_rules::ids::track_of(s)).collect() };
            let none = cratarr_rules::crates::LeftOut::default();
            let kept = defs
                .into_iter()
                .map(|(id, permanent, listed, def, favourites, favourite_albums)| {
                    let shelf = cratarr_rules::crates::home_crate(&id).then(|| {
                        let lines = def.conditions.iter().find_map(|c| match &c.value {
                            cratarr_rules::crates::Value::Within { ranked, .. } => Some(tracks_of(ranked)),
                            _ => None,
                        });
                        lines.unwrap_or_default()
                    });
                    let conditions = one_spelling(Some(&*s), &def.conditions).into_iter().filter(|c| !matches!(c.value, cratarr_rules::crates::Value::Within { .. })).collect();
                    let left = left_out.get(&id).unwrap_or(&none);
                    Kept {
                        conditions,
                        favourites,
                        favourite_albums,
                        left_out: numbers(&left_tracks(left, &album_tracks, &[], &moved)),
                        left: left.len(),
                        shelf,
                        listed,
                        permanent,
                        image: images.as_ref().is_some_and(|d| d.join(crates::image_file(&id)).is_file()),
                        // Its own rows, for the device to draw from as the server does (CU19, CR7).
                        off: def.off,
                        name: def.name,
                        id,
                    }
                })
                .collect();
            let lists = own_lists.into_iter().map(|(id, name, lines)| List { id, tracks: tracks_of(&lines), name }).collect();
            let together = together_lines.iter().map(|lines| tracks_of(lines)).collect();
            let favourites = files.iter().filter(|f| f.every_line().any(|l| hearted.contains(l))).filter_map(|f| f.track).collect();
            let albums = s.userdata.starred(&AccountId::from_raw(who.clone()) /* I2: crates next */, cratarr_store::userdata::Kind::Album)?;
            // The device reads the same entries as the server (decision 0083; LBL.7): the artists' and the labels' by id, the index's
            // records saying their labels.
            let mut artists_out: Vec<String> = s.userdata.excluded_artists(&AccountId::from_raw(who.clone()) /* I2: crates next */)?.into_iter().collect();
            let mut labels_out: Vec<String> = s.userdata.excluded_labels(&AccountId::from_raw(who.clone()) /* I2: crates next */)?.into_iter().collect();
            artists_out.sort();
            labels_out.sort();
            let recent = super::crates_from_radio::recent_of(&s, &who)?;
            Ok(Own {
                favourites,
                favourite_albums: albums.iter().filter_map(|a| a.strip_prefix(cratarr_rules::ids::ALBUM)?.parse().ok()).collect(),
                excluded: numbers(&excluded),
                artists_out,
                labels_out,
                lists,
                together,
                similar_by: super::crates_from_radio::similar_by_of(&s, &who),
                libraries: super::crates_from_radio::folders_of(&s, &who),
                crates: kept,
                recent: recent.into_iter().filter_map(|(song, at)| Some((cratarr_rules::ids::track_of(&song)?, at))).collect(),
            })
        })
        .await
        .map_err(|e| ToggleError::Upstream(anyhow::anyhow!("{e}")))?
    }

    /// Not in this crate (decision 0083, the owner 2026-10-30): "Artist is not `name`" added to the crate, once. One's
    /// own crate gets it in its own conditions, as one would set it by hand (its undo the crate's); a fixed crate, which
    /// has no filter of one's own, among the conditions the account added to it. Returns the artists the crate leaves
    /// out so, and the undo token (none when it left them out already).
    pub async fn crate_not_artist(&self, id: &CrateId, name: &str, acting: &cratarr_core::serve::who::Acting) -> Result<(Vec<NotArtist>, Option<String>), ToggleError> {
        // Kept by artist (UPG.4): the artist a bare name or an id is (`out::entry_of`, NAMES.17's way), else the name as said.
        let entry = match self.playlists.served() {
            Some(serve) => {
                let said = name.to_string();
                let (key, _) = cratarr_core::run::spawn_blocking(move || out::entry_of(&serve, &said, "")).await.map_err(|e| anyhow::anyhow!("{e}"))??;
                if cratarr_rules::excluded_artists::by_id(&key) { key } else { name.trim().to_string() }
            }
            None => name.trim().to_string(),
        };
        if cratarr_rules::excluded_artists::entry_key(&entry).is_empty() {
            return Err(ToggleError::Refused("Which artist?".into()));
        }
        let name = entry.as_str();
        let undo = if cratarr_rules::crates::is_fixed(id.as_str()) {
            self.crate_def(id, acting).await?;
            let (store, kept) = (self.own_crates(acting)?, CrateId::from_raw(cratarr_rules::crates::kept_id(id.as_str())));
            let (before, after) = store.edit_added(&kept, |added| cratarr_rules::crates::with_not_artist(added, name).unwrap_or_else(|| added.to_vec())).await?;
            if after == before {
                None
            } else {
                self.playlists.keep(Change::Added { crate_id: kept, before, after }, acting)
            }
        } else {
            let def = self.own_crate(id, acting).await?.ok_or_else(gone)?;
            match cratarr_rules::crates::with_not_artist(&def.conditions, name) {
                Some(after) => self.crate_save(Some(id), &def.name, after, acting).await?.1,
                None => None,
            }
        };
        Ok((self.crate_not_artists(id, acting).await?, undo))
    }

    /// An artist a crate leaves out taken back (by their key): its "Artist is not" rows no longer name them. Returns the
    /// artists it still leaves out so, and the undo token (none when it named them nowhere).
    pub async fn crate_not_artist_back(&self, id: &CrateId, key: &str, acting: &cratarr_core::serve::who::Acting) -> Result<(Vec<NotArtist>, Option<String>), ToggleError> {
        let key = cratarr_rules::excluded_artists::entry_key(key);
        let undo = if cratarr_rules::crates::is_fixed(id.as_str()) {
            let (store, kept) = (self.own_crates(acting)?, CrateId::from_raw(cratarr_rules::crates::kept_id(id.as_str())));
            let (before, after) = store.edit_added(&kept, |added| cratarr_rules::crates::without_not_artist(added, &key).unwrap_or_else(|| added.to_vec())).await?;
            if after == before {
                None
            } else {
                self.playlists.keep(Change::Added { crate_id: kept, before, after }, acting)
            }
        } else {
            let def = self.own_crate(id, acting).await?.ok_or_else(gone)?;
            match cratarr_rules::crates::without_not_artist(&def.conditions, &key) {
                Some(after) => self.crate_save(Some(id), &def.name, after, acting).await?.1,
                None => None,
            }
        };
        Ok((self.crate_not_artists(id, acting).await?, undo))
    }

    /// The artists a crate leaves out by its "Artist is not" rows (decision 0083), as its view lists them: one's own
    /// crate's in its conditions, a fixed crate's among those the account added to it.
    pub async fn crate_not_artists(&self, id: &CrateId, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<NotArtist>, ToggleError> {
        let conditions = if cratarr_rules::crates::is_fixed(id.as_str()) {
            self.own_crates(acting)?.added(&CrateId::from_raw(cratarr_rules::crates::kept_id(id.as_str()))).await?
        } else {
            self.own_crate(id, acting).await?.ok_or_else(gone)?.conditions
        };
        let listed = cratarr_rules::crates::not_artists(&conditions);
        // An artist kept by id shown by its one name (C55's number where another has it).
        let names = match self.playlists.served().filter(|s| s.has_catalogue()) {
            Some(serve) => {
                let ids: Vec<cratarr_domain::ids::ArtistId> = listed.iter().filter_map(|(k, _)| cratarr_domain::ids::ArtistId::of_served(k)).collect();
                cratarr_core::run::spawn_blocking(move || ids.into_iter().map(|a| Ok((a.number(), out::shown_name(&serve, a)?))).collect::<anyhow::Result<HashMap<i64, Option<String>>>>())
                    .await
                    .map_err(|e| anyhow::anyhow!("{e}"))??
            }
            None => HashMap::new(),
        };
        Ok(listed
            .into_iter()
            .map(|(key, name)| {
                let shown = cratarr_library::ids::artist_number(&key).and_then(|a| names.get(&a).cloned().flatten());
                NotArtist { name: shown.unwrap_or(name), key }
            })
            .collect())
    }

    /// The keys of the artists the asking account excluded everywhere (decision 0083), read once per pick.
    async fn artists_out(&self, acting: &cratarr_core::serve::who::Acting) -> Result<HashSet<String>, ToggleError> {
        self.artists_out_of(asking_user(self.playlists.served().as_deref(), acting).map(|a| a.to_string())).await
    }

    /// What `user` left out everywhere, as every pick reads it (`Serve::out_everywhere`): the artists' entries, the labels' ids and the
    /// records tied to those labels now (LBL.7); none without Cratarr's own library or an account.
    async fn artists_out_of(&self, user: Option<String>) -> Result<HashSet<String>, ToggleError> {
        let (Some(serve), Some(user)) = (self.playlists.served(), user) else { return Ok(HashSet::new()) };
        Ok(cratarr_core::run::spawn_blocking(move || serve.out_everywhere(&user)).await.map_err(|e| anyhow::anyhow!("{e}"))??)
    }

    /// The account the everywhere list is the asking one's of, and Cratarr's own library: refused without either.
    fn artist_lister(&self, acting: &cratarr_core::serve::who::Acting) -> Result<(Arc<cratarr_served::serve::Serve>, String), ToggleError> {
        let serve = self.playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
        let user = asking_user(Some(&*serve), acting).ok_or_else(|| ToggleError::Refused("Sign in first: what is excluded is an account's own.".into()))?;
        Ok((serve, user.to_string()))
    }

    /// Exclude everywhere (decision 0083, the owner 2026-10-30): the asking account's every automatic pick (every crate,
    /// Radio and Autoplay, the shuffles, Discover, Home's shelves) leaves out a track crediting the artist anywhere and
    /// an album whose album artist they are. Played by hand, they play. Returns them as listed, and the undo token (none
    /// when they were listed already).
    pub async fn exclude_artist(&self, name: &str, acting: &cratarr_core::serve::who::Acting) -> Result<(cratarr_store::userdata::ExcludedArtist, Option<String>), ToggleError> {
        let (serve, user) = self.artist_lister(acting)?;
        if name.trim().is_empty() {
            return Err(ToggleError::Refused("Which artist?".into()));
        }
        // Kept by artist, shown by name (NAMES.17): the artist the name opens, else the name's key.
        let (s, said) = (serve.clone(), name.trim().to_string());
        let (key, name) = cratarr_core::run::spawn_blocking(move || out::entry_of(&s, &said, "")).await.map_err(|e| anyhow::anyhow!("{e}"))??;
        if key.is_empty() {
            return Err(ToggleError::Refused("Which artist?".into()));
        }
        let (u, k, n) = (user.clone(), key.clone(), name.clone());
        let (new, listed) = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<_> {
            let new = serve.userdata.exclude_artist(&AccountId::from_raw(u.clone()) /* I2: crates next */, &k, &n)?;
            Ok((new, out::named_list(&serve, &u)?.into_iter().find(|a| a.key == k)))
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))??;
        let listed = listed.unwrap_or(cratarr_store::userdata::ExcludedArtist { key: key.clone(), name: name.clone(), at: cratarr_base::app::library::epoch_now(), records: None });
        let undo = new.then(|| self.playlists.keep(Change::ArtistOut { user, entries: vec![cratarr_store::journal::OutEntry::of(&key)], name, out: true }, acting)).flatten();
        Ok((listed, undo))
    }

    /// An artist taken back off the asking account's everywhere list (by their key): picked again. Their key, and the
    /// undo token (none when they were not on it).
    pub async fn include_artist(&self, key: &str, acting: &cratarr_core::serve::who::Acting) -> Result<(String, Option<String>), ToggleError> {
        let (serve, user) = self.artist_lister(acting)?;
        let (s, said) = (serve.clone(), key.trim().to_string());
        let (key, _) = cratarr_core::run::spawn_blocking(move || out::entry_of(&s, &said, "")).await.map_err(|e| anyhow::anyhow!("{e}"))??;
        let (u, k) = (user.clone(), key.clone());
        let gone = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<_> {
            let was = serve.userdata.excluded_artist_list(&AccountId::from_raw(u.clone()) /* I2: crates next */)?.into_iter().find(|a| a.key == k);
            serve.userdata.include_artist(&AccountId::from_raw(u.clone()) /* I2: crates next */, &k)?;
            Ok(was)
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))??;
        let undo = gone.and_then(|a| self.playlists.keep(Change::ArtistOut { user, entries: vec![cratarr_store::journal::OutEntry { key: key.clone(), records: a.records }], name: a.name, out: false }, acting));
        Ok((key, undo))
    }

    /// The asking account's everywhere list, the newest first (Settings › Listening).
    pub async fn excluded_artist_list(&self, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<cratarr_store::userdata::ExcludedArtist>, ToggleError> {
        let (serve, user) = self.artist_lister(acting)?;
        Ok(cratarr_core::run::spawn_blocking(move || out::named_list(&serve, &user)).await.map_err(|e| anyhow::anyhow!("{e}"))??)
    }

    /// Tracks taken out of a crate by hand, or put back (`out` false), by their ids on a server, and whole albums by
    /// their ids (decision 0024, amended 2026-10-19): kept in the crate's left-out list, the tracks by their song ids, an
    /// album as a rule. Returns how many it holds now (tracks and albums) and the undo token.
    pub async fn crate_leave_out(&self, id: &CrateId, want: Option<&str>, ids: &[String], albums: &[String], out: bool, acting: &cratarr_core::serve::who::Acting) -> Result<(usize, Option<String>), ToggleError> {
        self.crate_def(id, acting).await?;
        let tracks = self.playlists.tracks_of(want, ids, out).await?;
        // Only albums the library has go in; any comes back out.
        let albums: Vec<String> = if out { library_albums(self.playlists.served(), albums.to_vec()).await?.into_iter().map(|a| a.id).collect() } else { albums.to_vec() };
        // Worked out from what the crate leaves out as it changes, in one hold of the store: a change made meanwhile stays.
        let store = self.own_crates(acting)?;
        let (before, after) = store.edit_left_out(id, |left| cratarr_rules::crates::LeftOut { tracks: edited(&left.tracks, tracks, out), albums: edited(&left.albums, albums, out) }).await?;
        if after == before {
            return Ok((after.len(), None));
        }
        let undo = self.playlists.keep(Change::LeftOut { crate_id: id.clone(), before, after: after.clone() }, acting);
        Ok((after.len(), undo))
    }

    /// A crate's tracks left out by hand, as rows on a server, and its albums left out, for its editor to put back.
    pub async fn crate_left_out(&self, id: &CrateId, want: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<(String, Vec<PlaylistRow>, Vec<LeftOutAlbum>), ToggleError> {
        self.crate_def(id, acting).await?;
        let (sid, _) = self.playlists.source_of(want)?;
        let left = self.own_crates(acting)?.left_out(id).await?;
        let found = library_albums(self.playlists.served(), left.albums.clone()).await?;
        let albums = left
            .albums
            .iter()
            .map(|a| {
                let f = found.iter().find(|x| &x.id == a);
                LeftOutAlbum { id: a.clone(), title: f.map(|x| x.name.clone()), artist: f.map(|x| x.artist.clone()) }
            })
            .collect();
        let rows = self.playlists.track_rows(left.tracks, &sid).await?;
        Ok((sid, rows, albums))
    }

    /// Tracks excluded from every automatic pick, or put back (`out` false), by their ids on a server (decision 0024,
    /// amended 2026-10-19: global exclusions), the asking account's: out of every crate as a crate's left-out tracks
    /// are, and never picked by Radio, Autoplay, or a shuffle of the library or the favourites; played by hand, they
    /// play. Returns how many there are now and the undo token.
    pub async fn exclude(&self, want: Option<&str>, ids: &[String], out: bool, acting: &cratarr_core::serve::who::Acting) -> Result<(usize, Option<String>), ToggleError> {
        let tracks = self.playlists.tracks_of(want, ids, out).await?;
        let store = self.own_crates(acting)?;
        let (before, after) = store.edit_excluded(|excluded| edited(excluded, tracks, out)).await?;
        if after == before {
            return Ok((after.len(), None));
        }
        self.playlists.excluded_tracks_changed(acting);
        let undo = self.playlists.keep(Change::Excluded { before, after: after.clone() }, acting);
        Ok((after.len(), undo))
    }

    /// The tracks excluded everywhere, how many and as rows on a server, for the Library's list to put back.
    pub async fn excluded_rows(&self, want: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<(String, usize, Vec<PlaylistRow>), ToggleError> {
        let (sid, _) = self.playlists.source_of(want)?;
        let tracks = self.own_crates(acting)?.excluded().await?;
        let n = tracks.len();
        Ok((sid.clone(), n, self.playlists.track_rows(tracks, &sid).await?))
    }

    /// Cratarr's own tracks by their song ids, as rows (Home's Favourite tracks), in the order given; songs whose file is
    /// gone are left out.
    pub async fn song_rows(&self, ids: Vec<String>) -> Result<Vec<PlaylistRow>, ToggleError> {
        let cat = self.playlists.lib().catalogue();
        let lines = cratarr_core::run::spawn_blocking(move || ids.iter().filter_map(|id| cratarr_served::serve::playlists::line_of_song(&cat, id)).collect::<Vec<_>>())
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        self.playlists.rows_of(lines, cratarr_base::source::cratarr::KIND.id).await
    }

    /// The Cratarr song ids of the tracks `user` excluded everywhere (`None`: the first administrator), for the picks
    /// that leave them out: Radio's and Autoplay's, the shuffles of the library and the favourites, Subsonic's random songs.
    /// With them every song crediting an artist `user` excluded everywhere (decision 0083), by the crates' facts.
    pub async fn excluded_songs_of(&self, user: Option<&str>) -> Result<HashSet<String>, ToggleError> {
        let account = user.and_then(|u| account_of(self.playlists.served().as_deref(), u));
        let mut songs: HashSet<String> = self.playlists.crate_stores().of(account.as_deref())?.excluded().await?.into_iter().collect();
        let whose = user.map(str::to_string).or_else(|| self.playlists.served().as_ref().and_then(|s| s.users.owner()));
        let artists = self.artists_out_of(whose).await?;
        if artists.is_empty() {
            return Ok(songs);
        }
        let (cat, served) = (self.playlists.lib().catalogue(), self.playlists.served());
        Ok(cratarr_core::run::spawn_blocking(move || -> Result<HashSet<String>, ToggleError> {
            songs.extend(songs_crediting(&super::facts_job::facts_for_request(&cat)?, &artists));
            // A record tied to an out label now (`out_everywhere`'s `al-<n>`): its songs from the library as it stands, so one tied
            // after the facts' last build is out of Radio from the moment it is tied, not at their next build (the owner, 11-29,
            // question tool: "Radio checks the label itself"; credits' rebuilds are spaced).
            let records: Vec<String> = artists.iter().filter(|k| cratarr_library::ids::record_number(k).is_some()).cloned().collect();
            if let (Some(s), false) = (served.as_ref(), records.is_empty()) {
                songs.extend(s.library.songs_of_albums(&records)?.into_iter().map(|song| song.id));
            }
            Ok(songs)
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))??)
    }

    /// A crate's tempo spread (decision 0041), its tracks chosen as its rows are (as it is looked at): counted here, so
    /// a genre of thousands of tracks does not send them all to be counted.
    pub async fn crate_tempo(&self, id: &CrateId, want: Option<&str>, look: &CrateLook, acting: &cratarr_core::serve::who::Acting) -> Result<cratarr_rules::crates::TempoBands, ToggleError> {
        let (shown, _, rows) = self.crate_causes(id, look, acting).await?;
        let (lib, lines) = self.crate_selection(&shown, want, &look.without, &rows, acting).await?;
        let chosen: HashSet<&str> = lines.iter().map(String::as_str).collect();
        Ok(cratarr_rules::crates::tempo_bands(lib.files().filter(|f| chosen.contains(f.rel.as_str())).map(|f| f.bpm)))
    }

    /// A crate's favourites toggle as set; all of them where it was not, as the Crates page shows it (`CrateStore::favourites`).
    async fn crate_favourites(&self, id: &CrateId, acting: &cratarr_core::serve::who::Acting) -> Result<cratarr_rules::crates::Favourites, ToggleError> {
        Ok(self.own_crates(acting)?.favourites(id).await?)
    }

    /// Sets a crate's favourites toggle (decision 0024, amended): an own crate's is its Favourite condition (the owner,
    /// 2026-11-02: one truth), saved as the crate is, with its Undo; a built-in's one setting per crate, for every device,
    /// not journaled (a tap undoes it by tapping again).
    pub async fn set_crate_favourites(&self, id: &CrateId, fav: cratarr_rules::crates::Favourites, acting: &cratarr_core::serve::who::Acting) -> Result<Option<String>, ToggleError> {
        self.set_toggle(id, "favourite", fav, acting).await
    }

    /// Sets a crate's favourite albums toggle (decision 0024, amended 2026-10-19), as the favourites toggle is set.
    pub async fn set_crate_favourite_albums(&self, id: &CrateId, albums: cratarr_rules::crates::Favourites, acting: &cratarr_core::serve::who::Acting) -> Result<Option<String>, ToggleError> {
        self.set_toggle(id, "favourite_album", albums, acting).await
    }

    async fn set_toggle(&self, id: &CrateId, axis: &str, to: cratarr_rules::crates::Favourites, acting: &cratarr_core::serve::who::Acting) -> Result<Option<String>, ToggleError> {
        let def = self.crate_def(id, acting).await?;
        if !cratarr_rules::crates::is_fixed(id.as_str()) {
            return Ok(self.crate_save(Some(id), &def.name, cratarr_rules::crates::with_toggle(&def.conditions, axis, to), acting).await?.1);
        }
        match axis {
            "favourite_album" => self.own_crates(acting)?.set_favourite_albums(id, to).await?,
            _ => self.own_crates(acting)?.set_favourites(id, to).await?,
        }
        Ok(None)
    }

    /// Own crates' toggles kept apart before 0.14 written into their conditions, once (the owner, 2026-11-02: one
    /// truth): each as it showed (a crate never set showed no favourites), the setting kept apart then all.
    pub async fn favourites_into_conditions(&self, acting: &cratarr_core::serve::who::Acting) -> Result<(), ToggleError> {
        const DONE: &str = "crates:favourites-in-conditions";
        let Some(served) = self.playlists.served() else { return Ok(()) };
        if served.userdata.blocking(move |ud| ud.import_choice(DONE)).await.ok().flatten().is_some_and(|c| c == "1") {
            return Ok(());
        }
        let store = self.own_crates(acting)?;
        for c in store.list().await? {
            let id = CrateId::from_raw(c.id.as_str());
            let (tracks, albums) = (store.favourites(&id).await?, store.favourite_albums(&id).await?);
            if (tracks, albums) != (cratarr_rules::crates::Favourites::All, cratarr_rules::crates::Favourites::All) {
                let conditions = cratarr_rules::crates::with_toggle(&cratarr_rules::crates::with_toggle(&c.conditions, "favourite", tracks), "favourite_album", albums);
                store.save(Some(&id), &c.name, conditions).await.map_err(ToggleError::Refused)?;
            }
            store.set_favourites(&id, cratarr_rules::crates::Favourites::All).await?;
            store.set_favourite_albums(&id, cratarr_rules::crates::Favourites::All).await?;
        }
        served.userdata.blocking(move |ud| ud.set_import_choice(DONE, "1")).await?;
        tracing::info!(target: "library", "own crates' favourites toggles are their conditions now");
        Ok(())
    }

    /// A page of the rows these conditions select (a crate's, as `crate_shown` gives them; the builder's live preview,
    /// decision 0024, issue 6), from the libraries not in `look.without`, in `look`'s order (its toggles and filter are
    /// in the conditions already).
    pub async fn crate_page(&self, conditions: &[cratarr_rules::crates::Condition], want: Option<&str>, offset: usize, limit: usize, look: &CrateLook, acting: &cratarr_core::serve::who::Acting) -> Result<CratePage, ToggleError> {
        self.crate_page_saying(conditions, &[], want, offset, limit, look, acting).await
    }

    /// These lines of `lib`'s facts as they are to be read now (`Catalogue::lines_now`): a file moved since the facts were built
    /// is read where its track lies, at once (SCENARIOS-S3.1's version, the move followed), never as a row with no track.
    async fn lines_now(&self, lib: &CrateLibrary, lines: Vec<String>) -> Result<Vec<String>, ToggleError> {
        let wanted: HashSet<&str> = lines.iter().map(String::as_str).collect();
        let tracks: HashMap<&str, i64> = lib.files().filter(|f| wanted.contains(f.rel.as_str())).filter_map(|f| Some((f.rel.as_str(), f.track?))).collect();
        let asked: Vec<(String, Option<i64>)> = lines.iter().map(|line| (line.clone(), tracks.get(line.as_str()).copied())).collect();
        let cat = self.playlists.lib().catalogue();
        // Spelled as the stores-on-workers guard reads a hop (SCENARIOS-ST1.6): `spawn_blocking` itself.
        cratarr_core::run::spawn_blocking(move || cat.lines_now(&asked)).await.map_err(|e| ToggleError::Upstream(anyhow::anyhow!("{e}")))?.map_err(ToggleError::Upstream)
    }

    /// `crate_page`, saying which of `causes` (and the libraries switched off) left what out (decision 0095).
    async fn crate_page_saying(&self, conditions: &[cratarr_rules::crates::Condition], causes: &[cratarr_rules::crates::Cause], want: Option<&str>, offset: usize, limit: usize, look: &CrateLook, acting: &cratarr_core::serve::who::Acting) -> Result<CratePage, ToggleError> {
        let lib = self.crate_library_rows(conditions, want, &look.without, &look.rows, None, acting).await?;
        // The selection (for a Sounds like, the whole library ranked) and the first page's genres and styles, off the async workers
        // (0181.11).
        let (lib, (lines, reasons, all_back, judged), (genres, styles)) = {
            let (conditions, causes, without, explain, first) = (conditions.to_vec(), causes.to_vec(), look.without.clone(), look.explain, offset == 0);
            off_the_workers(move || {
                let selected = lib.select_saying(&conditions, &causes, &without, explain);
                // On the first page only: the panel shows them on top.
                let words = if first {
                    let chosen: HashSet<&str> = selected.0.iter().map(String::as_str).collect();
                    let of = || lib.files().filter(|f| chosen.contains(f.rel.as_str()));
                    let n = super::crates_from_radio::GENRES_SHOWN;
                    (cratarr_rules::crates::top_words(of().map(|f| f.genres.as_slice()), n), cratarr_rules::crates::top_words(of().map(|f| f.styles.as_slice()), n))
                } else {
                    (Vec::new(), Vec::new())
                };
                (lib, selected, words)
            })
            .await?
        };
        let blocked = match judged {
            Some(judged) => {
                // The page's words are judged on each track's row: read for every track a cause keeps out, and those shown.
                let searched = look.search.iter().any(|q| !q.trim().is_empty());
                let rows: HashMap<String, PlaylistRow> = match searched {
                    true => {
                        let all: Vec<String> = judged.verdicts.kept_keys().chain(lines.iter().map(String::as_str)).map(str::to_string).collect();
                        self.playlists.rows_of(all, &lib.source).await?.into_iter().map(|r| (r.entry.clone(), r)).collect()
                    }
                    false => HashMap::new(),
                };
                Some(what_blocks(judged, &lines, &look.search, &rows))
            }
            None => None,
        };
        let total = lines.len();
        let lib = Arc::new(lib);
        // An ask for what keeps tracks out alone (`explain`, a page of one) needs no records: every line's row is not read for it.
        if let Some(by) = look.records.filter(|_| !look.explain) {
            // As records: the tracks in `order` as it is, grouped and the records ordered; a page of records, every track of each.
            let lines = self.crate_in_order(&lib, lines, conditions, &CrateLook { down: false, ..look.clone() }, acting).await?;
            let records = self.crate_records(&lib, &lines, by, look.down).await?;
            let page: Vec<String> = records.iter().skip(offset).take(limit).flatten().cloned().collect();
            let sizes: Vec<usize> = records.iter().skip(offset).take(limit).map(Vec::len).collect();
            let page = self.lines_now(&lib, page).await?;
            let mut rows = self.playlists.rows_of(page, &lib.source).await?;
            self.with_plays_and_added(&mut rows, &lib, acting).await;
            return Ok(CratePage { source: lib.source.clone(), total, limit, rows, genres, styles, reasons, all_back, blocked, word: None, records: Some(records.len()), record_sizes: Some(sizes) });
        }
        let lines = self.crate_in_order(&lib, lines, conditions, look, acting).await?;
        let page: Vec<String> = lines.iter().skip(offset).take(limit).cloned().collect();
        let page = self.lines_now(&lib, page).await?;
        let mut rows = self.playlists.rows_of(page, &lib.source).await?;
        self.with_plays_and_added(&mut rows, &lib, acting).await;
        Ok(CratePage { source: lib.source.clone(), total, limit, rows, genres, styles, reasons, all_back, blocked, word: None, records: None, record_sizes: None })
    }

    /// The lines these conditions select, in `look`'s order, and the server they are for: what Play plays as the list
    /// shows it.
    pub async fn crate_lines_in_order(&self, conditions: &[cratarr_rules::crates::Condition], want: Option<&str>, look: &CrateLook, acting: &cratarr_core::serve::who::Acting) -> Result<(String, Vec<String>), ToggleError> {
        let (lib, lines) = self.crate_selection(conditions, want, &look.without, &look.rows, acting).await?;
        let lib = Arc::new(lib);
        if let Some(by) = look.records {
            // As records, as they are shown (0.18.5): record by record.
            let lines = self.crate_in_order(&lib, lines, conditions, &CrateLook { down: false, ..look.clone() }, acting).await?;
            let records = self.crate_records(&lib, &lines, by, look.down).await?;
            let lines = self.lines_now(&lib, records.iter().flatten().cloned().collect()).await?;
            return Ok((lib.source.clone(), lines));
        }
        let lines = self.crate_in_order(&lib, lines, conditions, look, acting).await?;
        let lines = self.lines_now(&lib, lines.to_vec()).await?;
        Ok((lib.source.clone(), lines))
    }

    /// A crate's lines (in its own order) in `look`'s order. By a field, every row of it is read and sorted (by Best
    /// match, every line's fit), and the answer kept a little while for the next pages (`SORTED_KEEP`).
    async fn crate_in_order(&self, lib: &Arc<CrateLibrary>, mut lines: Vec<String>, conditions: &[cratarr_rules::crates::Condition], look: &CrateLook, acting: &cratarr_core::serve::who::Acting) -> Result<Arc<Vec<String>>, ToggleError> {
        if look.order == TrackOrderKey::Own {
            if look.down {
                lines.reverse();
            }
            return Ok(Arc::new(lines));
        }
        // What the order was worked out from: the conditions, the server, the libraries, the order, who asks (their
        // plays), and the library's facts as read (a new reading after any change).
        // The crate's own rows too (CU20.2: two crates of one set of conditions and other rows are two lists).
        let key = format!("{conditions:?}\n{}\n{:?} {:?}\n{:?} {}\n{:?}\n{:p}", lib.source, look.without, look.rows, look.order, look.down, asking_user(self.playlists.served().as_deref(), acting), Arc::as_ptr(&lib.files));
        if let Some((k, at, kept)) = self.sorted.lock().unwrap_or_else(|p| p.into_inner()).as_ref()
            && *k == key
            && at.elapsed() < SORTED_KEEP
        {
            return Ok(kept.clone());
        }
        let sorted = if look.order == TrackOrderKey::BestMatch {
            // By fit to the asking account's taste; no one asking: its own order.
            let fit = match asking_user(self.playlists.served().as_deref(), acting) {
                Some(user) => self.taste_fits(&user, &look.without, acting).await?,
                None => HashMap::new(),
            };
            // The whole list ranked: off the async workers (SCENARIOS-0181.11).
            let (lib, conditions, down) = (lib.clone(), conditions.to_vec(), look.down);
            off_the_workers(move || {
                let alike = lib.alike();
                let song = |line: &str| Some(cratarr_rules::ids::song(lib.files[alike.place_of_line(line)?].track?));
                let fit = |l: &str| fit.get(&song(l)?).copied();
                // A Sounds like's crate: Most alike, its closeness first and the taste among those as alike (0.17).
                if cratarr_rules::crates::ranks_alike(&conditions) { Arc::new(cratarr_rules::crates::most_alike(lines, &lib.resolved(&conditions), fit, down)) } else { Arc::new(by_fit(lines, fit, down)) }
            })
            .await?
        } else {
            let mut rows = self.playlists.rows_of(lines, &lib.source).await?;
            self.with_plays_and_added(&mut rows, lib, acting).await;
            sort_rows(&mut rows, look.order, look.down);
            Arc::new(rows.into_iter().map(|r| r.entry).collect::<Vec<_>>())
        };
        *self.sorted.lock().unwrap_or_else(|p| p.into_inner()) = Some((key, std::time::Instant::now(), sorted.clone()));
        Ok(sorted)
    }

    /// A crate's lines (in its tracks' order) as records (`cratarr_rules::crate_records`), in `by`'s order turned round with
    /// `down`: each record's lines, in the crate's order. Every line's row is read (its album, album artist, year, length; when it
    /// came, the catalogue's first sight), so the answer is kept a little while for the next pages (`SORTED_KEEP`).
    async fn crate_records(&self, lib: &Arc<CrateLibrary>, lines: &[String], by: cratarr_rules::crate_records::RecordOrder, down: bool) -> Result<Arc<Vec<Vec<String>>>, ToggleError> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (lines, &lib.source, format!("{by:?} {down} {:p}", Arc::as_ptr(&lib.files))).hash(&mut h);
        let key = h.finish();
        if let Some((k, at, kept)) = self.records.lock().unwrap_or_else(|p| p.into_inner()).as_ref()
            && *k == key
            && at.elapsed() < SORTED_KEEP
        {
            return Ok(kept.clone());
        }
        let mut rows = self.playlists.rows_of(lines.to_vec(), &lib.source).await?;
        let facts = cratarr_rules::crates::by_line(lib.files.iter());
        for r in rows.iter_mut() {
            r.added = facts.get(r.entry.as_str()).and_then(|f| f.born);
        }
        let tracks: Vec<cratarr_rules::crate_records::Track> = rows
            .iter()
            .map(|r| cratarr_rules::crate_records::Track {
                album_id: r.album_id.as_deref(),
                album: r.album.as_deref(),
                album_artist: r.album_artist.as_deref(),
                artist: r.artist.as_deref(),
                year: r.year.map(i64::from),
                added: r.added,
                secs: r.duration_secs,
            })
            .collect();
        let records = cratarr_rules::crate_records::records(&tracks, by, down);
        let kept = Arc::new(records.into_iter().map(|r| r.at.into_iter().map(|i| rows[i].entry.clone()).collect()).collect::<Vec<Vec<String>>>());
        *self.records.lock().unwrap_or_else(|p| p.into_inner()) = Some((key, std::time::Instant::now(), kept.clone()));
        Ok(kept)
    }

    /// A crate's rows with what its list orders by besides the files' tags (decision 0060): the asking account's plays
    /// of each track and when it last played it (Cratarr's own plays, by the line's song, whatever server the crate is
    /// shown for), and when it came into the library (the catalogue's first sight of it).
    async fn with_plays_and_added(&self, rows: &mut [PlaylistRow], lib: &CrateLibrary, acting: &cratarr_core::serve::who::Acting) {
        let facts = cratarr_rules::crates::by_line(lib.files.iter());
        for r in rows.iter_mut() {
            r.added = facts.get(r.entry.as_str()).and_then(|f| f.born);
        }
        let Some(serve) = self.playlists.served() else { return };
        let Some(me) = serve.account_for(acting) else { return };
        let (c, lines) = (self.playlists.lib().catalogue(), rows.iter().map(|r| r.entry.clone()).collect::<Vec<_>>());
        let plays = cratarr_core::run::spawn_blocking(move || {
            let songs: Vec<Option<String>> = lines.iter().map(|l| cratarr_served::serve::playlists::song_of_line(&c, l)).collect();
            let known: Vec<String> = songs.iter().flatten().cloned().collect();
            let stats = serve.userdata.play_stats(&me, &known).unwrap_or_default();
            songs.into_iter().map(|s| s.and_then(|s| stats.get(&s).copied())).collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        for (r, p) in rows.iter_mut().zip(plays) {
            if let Some((count, last)) = p {
                r.play_count = Some(count);
                r.last_played = last;
            }
        }
    }

    /// Make playlist: the crate's tracks now, as a new, ordinary playlist (a snapshot; decision 0024).
    /// The crate as its toggles are saved, from the libraries not in `without`. Returns how many tracks it got, and the
    /// undo token.
    pub async fn crate_to_playlist(&self, id: &CrateId, want: Option<&str>, name: &str, without: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<(usize, Option<String>), ToggleError> {
        // "Change playlists" before the crate is read (SCENARIOS-DC1b RI2).
        self.playlists.may_change_playlists(acting)?;
        // Its own rows, then the switch (CU20.2): the copy holds what the crate shows.
        let (shown, _, rows) = self.crate_causes(id, &CrateLook::default(), acting).await?;
        let (_, lines) = self.crate_lines_of(&shown, want, without, &rows, acting).await?;
        if lines.is_empty() {
            return Err(ToggleError::Refused("That crate is empty.".into()));
        }
        let undo = self.playlists.create_with(name, &lines, acting).await?;
        Ok((lines.len(), undo))
    }

    /// One's own crate, if there is one with that id.
    async fn own_crate(&self, id: &CrateId, acting: &cratarr_core::serve::who::Acting) -> Result<Option<CrateDef>> {
        Ok(self.own_crates(acting)?.list().await?.into_iter().find(|c| c.id == id.as_str()))
    }

    /// Saves one's own crate (a new one without `id`); returns its id and the undo token.
    pub async fn crate_save(&self, id: Option<&CrateId>, name: &str, conditions: Vec<cratarr_rules::crates::Condition>, acting: &cratarr_core::serve::who::Acting) -> Result<(String, Option<String>), ToggleError> {
        self.crate_save_with(id, name, conditions, None, acting).await
    }

    /// `crate_save` with the libraries the crate leaves out (`CrateDef.off`; CU19, R8): `None` keeps a known crate's as they were.
    /// The Undo puts back the crate whole, its rows with it.
    pub async fn crate_save_with(&self, id: Option<&CrateId>, name: &str, conditions: Vec<cratarr_rules::crates::Condition>, off: Option<Vec<String>>, acting: &cratarr_core::serve::who::Acting) -> Result<(String, Option<String>), ToggleError> {
        self.crate_save_checked(id, name, conditions, off, &|| Ok(()), acting).await
    }

    /// `crate_save_with`, `check` heard inside the store's write (`CrateStore::save_checked`): what it refuses is refused, nothing
    /// written.
    async fn crate_save_checked(
        &self,
        id: Option<&CrateId>,
        name: &str,
        conditions: Vec<cratarr_rules::crates::Condition>,
        off: Option<Vec<String>>,
        check: &(dyn Fn() -> Result<(), String> + Send + Sync),
        acting: &cratarr_core::serve::who::Acting,
    ) -> Result<(String, Option<String>), ToggleError> {
        if id.is_some_and(|id| cratarr_rules::crates::is_permanent(id.as_str())) {
            return Err(ToggleError::Refused("A permanent crate cannot be changed.".into()));
        }
        if let Some(why) = cratarr_rules::crates::not_taken(&conditions) {
            return Err(ToggleError::Unanswerable(why));
        }
        let conditions = self.by_artist(conditions).await?;
        let before = match id {
            Some(id) => self.own_crate(id, acting).await?,
            None => None,
        };
        let id = self.own_crates(acting)?.save_checked(id, name, conditions, off, check).await.map_err(ToggleError::Refused)?;
        let after = self.own_crate(&CrateId::from_raw(id.as_str()), acting).await?;
        let undo = (before != after).then(|| self.playlists.keep(Change::Crate { before, after }, acting)).flatten();
        Ok((id, undo))
    }

    /// "Artist is" values said by a name (the filter offers one value a name) kept by artist (UPG.4, crate conditions by id): each
    /// name every artist here of its one name is (`excluded_artists::resolved`, as an Out entry by a name after a build); a name none
    /// has stays by name (T-NAMES-8). Without Cratarr's own library, as said.
    async fn by_artist(&self, mut conditions: Vec<cratarr_rules::crates::Condition>) -> Result<Vec<cratarr_rules::crates::Condition>, ToggleError> {
        let said = |c: &cratarr_rules::crates::Condition| -> Vec<String> {
            match (&c.value, c.axis.as_str()) {
                (cratarr_rules::crates::Value::AnyOf { values }, "artist") => values.iter().filter(|v| !cratarr_rules::excluded_artists::by_id(v)).cloned().collect(),
                _ => Vec::new(),
            }
        };
        let names: Vec<String> = conditions.iter().flat_map(said).collect();
        let Some(serve) = self.playlists.served().filter(|s| !names.is_empty() && s.has_catalogue()) else { return Ok(conditions) };
        let artists = cratarr_core::run::spawn_blocking(move || serve.catalogue().artists_shown()).await.map_err(|e| anyhow::anyhow!("{e}"))??;
        let keyed: Vec<(String, String)> = names.iter().map(|n| (n.clone(), cratarr_rules::excluded_artists::key(n))).collect();
        let keys: Vec<String> = keyed.iter().map(|(_, k)| k.clone()).collect();
        let found = cratarr_rules::excluded_artists::resolved(&keys, &artists);
        for c in conditions.iter_mut().filter(|c| c.axis == "artist") {
            if let cratarr_rules::crates::Value::AnyOf { values } = &mut c.value {
                let mut now: Vec<String> = Vec::with_capacity(values.len());
                for v in values.drain(..) {
                    let of = keyed.iter().find(|(n, _)| *n == v).and_then(|(_, k)| found.get(k));
                    for id in of.map_or_else(|| vec![v.clone()], |of| of.iter().map(|(id, _)| id.clone()).collect()) {
                        if !now.contains(&id) {
                            now.push(id);
                        }
                    }
                }
                *values = now;
            }
        }
        Ok(conditions)
    }

    /// One's own crate edited in its editor, read at `read` (the change log's rev its answer carried; SCENARIOS-DC1b CT6, T-DC1b-19):
    /// refused, nothing written, where the crate changed after it, as a playlist's stale edit is (decision 0023's `expected`). Its
    /// id, the undo token, and the change log's rev after it.
    pub async fn crate_edit(&self, id: &CrateId, read: i64, name: &str, conditions: Vec<cratarr_rules::crates::Condition>, off: Option<Vec<String>>, acting: &cratarr_core::serve::who::Acting) -> Result<(String, Option<String>, i64), ToggleError> {
        let serve = self.playlists.served();
        let check = stale_check(serve.as_ref(), id, read, acting);
        let (id, undo) = self.crate_save_checked(Some(id), name, conditions, off, &*check, acting).await?;
        let rev = match serve {
            Some(s) => cratarr_core::run::spawn_blocking(move || s.userdata.change_rev()).await.map_err(|e| anyhow::anyhow!("{e}"))??,
            None => 0,
        };
        Ok((id, undo, rev))
    }

    /// Returns the undo token.
    pub async fn crate_delete(&self, id: &CrateId, acting: &cratarr_core::serve::who::Acting) -> Result<Option<String>, ToggleError> {
        if cratarr_rules::crates::is_permanent(id.as_str()) {
            return Err(ToggleError::Refused("A permanent crate cannot be deleted.".into()));
        }
        let before = self.own_crate(id, acting).await?;
        // A crate not there is refused in a crate's words (SCENARIOS-DC1b PK3, T-DC1b-7), never a playlist's.
        if !self.own_crates(acting)?.delete(id).await? {
            return Err(ToggleError::NotFound(cratarr_domain::can::subjects::said::CRATE_GONE.into()));
        }
        Ok(self.playlists.keep(Change::Crate { before, after: None }, acting))
    }

    /// How alike the tracks that sound most like these seeds (song ids; 0.11, quick crates: an album's or an artist's,
    /// `crates::Alike::seed_places`) are, closest first, 0 to 100 (the scale of a Sounds like's `min`, so the page shows
    /// where that cut falls), at most `crates::LIKE_MOST` of them: the Sounds like curve (lib/LikeCurve), cut where the
    /// crate ends.
    /// Over what a seed crate may show, as its tracks are picked (`CrateLibrary::resolved`): the libraries not in
    /// `without`, less the tracks excluded everywhere. With the profile at every step its handle can stop at
    /// (`crates::profiles_along`), so the profile follows a drag (the owner, 2026-10-23). Among only the tracks that pass
    /// the crate's other `conditions` (0.11, quick crates; the owner: "Filtered curve in 0.11"), as its Sounds like picks
    /// its closest among them, so the curve counts what the crate's preview counts. Its seeds read by `mode` (0.13,
    /// decision 0088), as the crate's Sounds like reads them (`crates::closest_fit`). `fresh`, `own` and `records` are the
    /// crate's own Sounds like's (`crates::Value::Like`): with `records`, its seeds' records left out as its crate leaves them
    /// (SL1 (b)), so the curve counts what the crate holds.
    #[allow(clippy::too_many_arguments)]
    pub async fn like_curve(
        &self,
        of: &[String],
        weights: &[f32],
        mode: cratarr_rules::crates::LikeMode,
        want: Option<&str>,
        without: &[String],
        fresh: bool,
        own: Option<bool>,
        records: bool,
        conditions: &[cratarr_rules::crates::Condition],
        acting: &cratarr_core::serve::who::Acting,
    ) -> Result<LikeCurve, ToggleError> {
        let lib = self.crate_library_for(conditions, want, without, None, acting).await?;
        let excluded: HashSet<String> = self.own_crates(acting)?.excluded().await?.into_iter().collect();
        let artists = self.artists_out(acting).await?;
        let like = cratarr_rules::crates::Value::Like {
            of: of.to_vec(),
            count: cratarr_rules::crates::LIKE_MOST,
            min: None,
            own,
            mode: Some(mode),
            fresh,
            weights: weights.to_vec(),
            unlisted: false,
            records,
            avoid: Default::default(),
        };
        let (lib, conditions) = (Arc::new(lib), conditions.to_vec());
        cratarr_core::run::spawn_blocking(move || lib.like_curve(&like, &excluded, &artists, &conditions))
            .await
            .map_err(|e| ToggleError::from(anyhow::anyhow!("{e}")))
    }

    /// The axes and their domains in the libraries not in `without`, for the builder (decision 0024, issue 4).
    /// `rows`: the crate's own rows being edited (`CrateDef.off`, SCENARIOS-DC1b CU20.1), then the switch.
    pub async fn crate_axes(&self, want: Option<&str>, without: &[String], rows: &[String], conditions: &[cratarr_rules::crates::Condition], acting: &cratarr_core::serve::who::Acting) -> Result<Vec<cratarr_rules::crates::AxisView>, ToggleError> {
        let mut lib = self.crate_library_for(conditions, want, without, None, acting).await?;
        lib.crate_off = self.playlists.lib().folders_off(rows).into_iter().collect();
        let (names, now) = (self.playlists.own_playlist_names(acting).await?, cratarr_store::app::moment::now_secs());
        let files: Vec<&cratarr_rules::crates::Facts> = lib.files().collect();
        let count = |some: &[&cratarr_rules::crates::Facts]| {
            let items: Vec<&[&cratarr_rules::crates::Facts]> = some.iter().map(std::slice::from_ref).collect();
            cratarr_rules::crates::list_axes(&items, &names, None, lib.uses(), now)
        };
        // Disjunctive facets (the owner, 2026-12-08): each axis counted over what the editor's other conditions hold.
        Ok(cratarr_rules::crates::disjunctive(count(&files), &files, &lib.asked(conditions), &lib.world(), count))
    }

    /// What a crate is worked out on: every library's files newest first with their facts, less the folders of those in
    /// `without` (decision 0024, amended 2026-10-23), which playlists hold each line, and (when needed) the favourites,
    /// kept for a minute (decision 0024, issue 5).
    async fn crate_library(&self, want: Option<&str>, favourites: bool, albums: bool, without: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<CrateLibrary, ToggleError> {
        self.crate_library_until(want, favourites, albums, without, None, acting).await
    }

    /// `crate_library`, for a filter's build: stopped before the facts are read when a newer ask from its place came (FB1).
    async fn crate_library_until(&self, want: Option<&str>, favourites: bool, albums: bool, without: &[String], stop: Option<&cratarr_core::run::builds::Stop>, acting: &cratarr_core::serve::who::Acting) -> Result<CrateLibrary, ToggleError> {
        let (sid, source) = self.playlists.source_of(want)?;
        // First, so a request waiting for them holds nothing large meanwhile.
        let favourites = if favourites { self.playlists.favourite_lines(&sid, &source, acting).await } else { None };
        let favourite_albums = if albums { favourite_album_lines(self.playlists.served(), self.playlists.lib().catalogue(), acting).await } else { None };
        let c = self.playlists.lib().catalogue();
        let switched_off = self.playlists.lib().folders_off(without).into_iter().collect();
        if let Some(stop) = stop {
            stop.reached("library").await?;
        }
        #[cfg(any(test, feature = "test-utils"))]
        self.facts_reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // The playlists as they stand (a store's read, its own turn); then all the work on them on the blocking pool, in one hop
        // (SCENARIOS-S4 S4.3, S3 (b)): the facts, the last complete version at once, or "being prepared" before the first (S3.1:
        // never built in a request), with their core; which playlists hold each line; the account's Similar by and its uses.
        let lists = self.playlists.own_store(acting)?.snapshot().await?;
        let (user, served) = (asking_user(self.playlists.served().as_deref(), acting), self.playlists.served());
        let (files, core, membership, by, uses, superseded) = cratarr_core::run::spawn_blocking(move || {
            super::facts_job::facts_for_request(&c).map(|files| {
                let core = c.crate_core_of(&files);
                noted("membership");
                let mut membership: HashMap<String, Vec<String>> = HashMap::new();
                for (name, lines, _) in lists {
                    for line in lines {
                        membership.entry(line).or_default().push(name.clone());
                    }
                }
                let by = user.as_ref().map(AccountId::as_str).and_then(|u| served.as_deref().and_then(|s| super::crates_from_radio::similar_by_of(s, u))).map_or(cratarr_rules::similarity::Weights::EQUAL, |o| cratarr_rules::similarity::Weights::ranked(&o));
                let uses = user.and_then(|user| uses_of(served.as_deref(), user.as_str(), &files).ok());
                let moved = c.moved_tracks().unwrap_or_default();
                let superseded = cratarr_rules::crates::superseded(&files, &moved).iter().filter_map(|s| cratarr_rules::ids::track_of(s)).collect();
                (files, core, membership, by, uses, superseded)
            })
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))??;
        Ok(CrateLibrary { source: sid, files, switched_off, crate_off: HashSet::new(), membership, served: self.playlists.served(), favourites, favourite_albums, alike: Default::default(), core, uses, by, fits: None, superseded })
    }

    /// The asking account's own crates.
    fn own_crates(&self, acting: &cratarr_core::serve::who::Acting) -> Result<Arc<crates::CrateStore>, ToggleError> {
        self.playlists.crate_stores().of(asking_account(self.playlists.served().as_deref(), acting).as_ref().map(AccountId::as_str))
    }

    /// The asking account's taste and what it avoids (app::taste; Insights › Listening › Profile): from its favourites,
    /// its own playlists, its plays and skips (the log's, none while it slept), its exclusions; only tracks of the
    /// libraries switched on (`without`: those off, Insights' switches), over the whole library's rarity. `period`
    /// (Insights' one) narrows the plays and skips; favourites, playlists and exclusions have no time.
    /// The sources the account switched off add nothing (decision 0094, `taste::off_of`).
    pub async fn taste(&self, want: Option<&str>, without: &[String], period: cratarr_base::app::history::Period, acting: &cratarr_core::serve::who::Acting) -> Result<cratarr_base::app::taste::TasteView, ToggleError> {
        let now = cratarr_store::app::moment::now_secs();
        let since = period.since(now).unwrap_or(0);
        let user = asking_user(self.playlists.served().as_deref(), acting).ok_or_else(|| ToggleError::Refused("A taste is an account's own: sign in.".into()))?;
        let serve = self.playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
        let lib = self.crate_library(want, false, false, without, acting).await?;
        let excluded = self.own_crates(acting)?.excluded().await?;
        cratarr_core::run::spawn_blocking(move || -> Result<cratarr_base::app::taste::TasteView, ToggleError> {
            let alike = lib.alike();
            let place = |song: &str| cratarr_rules::ids::track_of(song).and_then(|t| alike.place_of_track(t)).filter(|&i| lib.on(i));
            let ud = &serve.userdata;
            let favourites = ud.starred(&user, cratarr_store::userdata::Kind::Song)?.iter().filter_map(|s| place(s)).collect();
            let playlists = lib.membership().iter().filter_map(|(line, lists)| Some((alike.place_of_line(line).filter(|&i| lib.on(i))?, lists.len()))).collect();
            // Plays from the log (the counts have no times), finished or counted.
            let mut played: HashMap<usize, u32> = HashMap::new();
            // What was heard while following another is not one's taste (the owner, 2026-10-30).
            let heard = cratarr_base::app::history::own(ud.heard_since(&user, since)?);
            for l in heard.iter().filter(|l| l.counted || l.ended == cratarr_store::userdata::Ended::Finished) {
                if let Some(i) = place(&l.song) {
                    *played.entry(i).or_default() += 1;
                }
            }
            let plays = played.into_iter().collect();
            let excluded = excluded.iter().filter_map(|song| place(song)).collect();
            let mut skips: HashMap<usize, u32> = HashMap::new();
            for l in heard.iter().filter(|l| l.ended == cratarr_store::userdata::Ended::Skipped && !l.counted) {
                if let Some(i) = place(&l.song) {
                    *skips.entry(i).or_default() += 1;
                }
            }
            let sources = cratarr_base::app::taste::Sources { favourites, playlists, plays, excluded, skipped: skips.into_iter().collect() };
            Ok(cratarr_base::app::taste::taste(alike, &sources, &cratarr_base::app::taste::off_of(ud, user.as_str())))
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?
    }

    /// Of these albums (Cratarr's own), those the asking account has heard a good part of (`HEARD_SHARE` of their length,
    /// by their tracks' own plays times their lengths, none heard while following, `album_heard`): what New for you
    /// leaves out (the owner, 2026-10-23).
    pub async fn heard_albums(&self, ids: Vec<String>, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<String>, ToggleError> {
        let user = asking_user(self.playlists.served().as_deref(), acting).ok_or_else(|| ToggleError::Refused("What was heard is an account's own: sign in.".into()))?;
        let serve = self.playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
        cratarr_core::run::spawn_blocking(move || -> Result<Vec<String>, ToggleError> {
            let plays = serve.userdata.own_song_plays(&user)?;
            let mut heard = Vec::new();
            for id in ids {
                if album_heard(&serve, &plays, &id)? == Some(true) {
                    heard.push(id);
                }
            }
            Ok(heard)
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?
    }

    /// New for you, Home's shelf and its crate alike (the owner, 2026-10-23 and 2026-10-30): of Cratarr's own library
    /// (every folder in use, Music's and the Incoming ones', as the crates are), the newest albums by when the library
    /// added them, less those without a cover and those the asking account heard `HEARD_SHARE` of (one's own plays, none
    /// heard while following), at most `NEW_PER_ARTIST` of one album artist (`new_picks`); none whose album artist
    /// the account excluded everywhere (decision 0083). Their ids, newest first. Without an account to ask about
    /// (sign-in off), none is heard.
    pub async fn new_for_you(&self, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<String>, ToggleError> {
        let user = asking_user(self.playlists.served().as_deref(), acting);
        let serve = self.playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
        let artists = self.artists_out(acting).await?;
        cratarr_core::run::spawn_blocking(move || -> Result<Vec<String>, ToggleError> {
            let plays = match &user {
                Some(user) => serve.userdata.own_song_plays(&user)?,
                None => HashMap::new(),
            };
            let coverless = serve.library.coverless()?;
            new_picks(
                |offset| {
                    let page = serve.library.album_list(&cratarr_store::serve::read::AlbumOrder::Newest, NEW_PAGE, offset, None)?;
                    // Those the library has no date for come last, and none of them is new: the walk ends at the first.
                    Ok(page
                        .into_iter()
                        .take_while(|a| a.created.is_some())
                        .map(|a| {
                            let compilation = a.is_compilation || a.release_types.iter().any(|t| t == "Compilation");
                            let everywhere = album_out(&a, &artists);
                            (a.id, a.artist, compilation, everywhere)
                        })
                        .collect())
                },
                |id| Ok(coverless.contains(id) || album_heard(&serve, &plays, id)? != Some(false)),
            )
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?
    }

    /// Home's two looks back (the owner, 2026-10-23), of the libraries switched on: Blast from the past, the favourite
    /// tracks unplayed longest (played before: a favourite never played was never buried); Grave digging, the albums
    /// most like the taste (`taste::profiles`, the sources switched on) and furthest from the listening, never played
    /// furthest. Both read one's own plays, none heard while following (the owner, 2026-10-30).
    pub async fn digging(&self, want: Option<&str>, without: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<Digging, ToggleError> {
        let user = asking_user(self.playlists.served().as_deref(), acting).ok_or_else(|| ToggleError::Refused("Home's looks back are an account's own: sign in.".into()))?;
        let serve = self.playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
        let lib = self.crate_library(want, false, false, without, acting).await?;
        let excluded = self.own_crates(acting)?.excluded().await?;
        // Neither shows what credits an artist excluded everywhere (decision 0083): a track by its credits, an album by
        // its album artist.
        let artists = self.artists_out(acting).await?;
        cratarr_core::run::spawn_blocking(move || -> Result<Digging, ToggleError> {
            let alike = lib.alike();
            let place = |song: &str| cratarr_rules::ids::track_of(song).and_then(|t| alike.place_of_track(t)).filter(|&i| lib.on(i));
            // Grave digging is of every library, whatever is switched off: its crate is Home's (the owner's one exception,
            // 2026-11-02); Blast from the past of those switched on.
            let place_any = |song: &str| cratarr_rules::ids::track_of(song).and_then(|t| alike.place_of_track(t));
            let ud = &serve.userdata;
            let plays = ud.own_song_plays(&user)?;
            let starred = ud.starred(&user, cratarr_store::userdata::Kind::Song)?;
            // Blast from the past: the favourites by their last play, the oldest first.
            let mut past: Vec<(String, i64)> = starred
                .iter()
                .filter(|s| place(s).is_some_and(|i| !cratarr_rules::crates::credits_out(&lib.files[i], &artists)))
                .filter_map(|s| Some((s.clone(), plays.get(s)?.1?)))
                .collect();
            past.sort_by_key(|p| p.1);
            // Of albums with a cover only (Home shows none without, the owner 2026-10-24).
            let coverless = serve.library.coverless()?;
            let album_of: HashMap<String, String> = serve.library.albums_of(&past.iter().map(|p| p.0.clone()).collect::<Vec<_>>())?.into_iter().collect();
            past.retain(|(s, _)| album_of.get(s).is_none_or(|a| !coverless.contains(a)));
            past.truncate(DIG);
            let songs: HashMap<String, cratarr_store::serve::api::Song> = serve.library.songs_by_id(&past.iter().map(|p| p.0.clone()).collect::<Vec<_>>())?.into_iter().map(|s| (s.id.clone(), s)).collect();
            let mut past: Vec<DugTrack> = past
                .into_iter()
                .filter_map(|(id, last)| {
                    let s = songs.get(&id)?;
                    Some(DugTrack { id, name: s.title.clone(), artist: s.artist.clone(), album: s.album.clone(), album_id: s.album_id.clone(), album_type: None, album_secondary: Vec::new(), last_played: last })
                })
                .collect();
            // GOTO.S1, S7: each with its record's type, one read for the answer (code-reads read this file whole: the old cut at its
            // first test gate hid it from no_track_answer_is_missed).
            let types = serve.record_types(&past.iter().map(|t| t.album_id.clone()).collect::<Vec<_>>());
            for t in &mut past {
                if let Some((kind, secondary)) = types.get(&t.album_id) {
                    (t.album_type, t.album_secondary) = (kind.clone(), secondary.clone());
                }
            }
            // Grave digging: the taste as Insights' Profile has it, the sources switched on; the albums played before,
            // each as one profile against it; of the closest, the ones unplayed longest.
            let taste = taste_in(&lib, ud, &user, &excluded)?;
            // Every album of every library, its tracks' places; its last play, and how much its artist is played (of the
            // most played artist's plays).
            let songs = serve.library.all_song_ids()?;
            let mut by_album: HashMap<String, Vec<(usize, f64)>> = HashMap::new();
            for (song, album) in serve.library.albums_of(&songs)? {
                if let Some(i) = place_any(&song) {
                    by_album.entry(album).or_default().push((i, 1.0));
                }
            }
            let last: HashMap<String, i64> = ud.used(&user, cratarr_store::userdata::Kind::Album)?.into_iter().filter_map(|(id, a)| Some((id, a.own_date?))).collect();
            let artist_plays: HashMap<String, u32> = ud.used(&user, cratarr_store::userdata::Kind::Artist)?.into_iter().map(|(id, a)| (id, a.own_count)).collect();
            let most = artist_plays.values().copied().max().unwrap_or(0).max(1) as f64;
            let ids: Vec<String> = by_album.keys().cloned().collect();
            let found = serve.library.albums_by_id(&ids)?;
            let out: HashSet<String> = found.iter().filter(|a| album_out(a, &artists)).map(|a| a.id.clone()).collect();
            let artist_of: HashMap<String, String> = found.into_iter().map(|a| (a.id, a.artist_id)).collect();
            let now = cratarr_store::app::moment::now_secs();
            // How far an album is from the listening (the owner, 2026-10-23: weigh the unplayed, "the albums that are
            // totally opposite our actual listening behaviour while matching our profile"): never played, 1; played,
            // nearer the more lately (half at UNPLAYED_HALF_DAYS); an artist played much pulls it nearer, up to half.
            let distance = |id: &str| {
                let unplayed = match last.get(id) {
                    None => 1.0,
                    Some(&t) => {
                        let days = ((now - t).max(0) as f64) / 86_400.0;
                        days / (days + UNPLAYED_HALF_DAYS)
                    }
                };
                let familiar = artist_of.get(id).and_then(|a| artist_plays.get(a)).map_or(0.0, |&n| n as f64 / most);
                unplayed * (1.0 - 0.5 * familiar)
            };
            // Home shows no album without a cover (the owner, 2026-10-24).
            let coverless = serve.library.coverless()?;
            let mut albums: Vec<(String, f64)> = by_album
                .iter()
                .filter(|(id, _)| !coverless.contains(*id) && !out.contains(*id))
                .filter_map(|(id, set)| Some((id.clone(), alike.compare(&taste, &alike.profile(set), lib.by())? * distance(id))))
                .collect();
            albums.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let graves = albums.into_iter().take(DIG).map(|(id, _)| DugAlbum { last_played: last.get(&id).copied(), id }).collect();
            Ok(Digging { past, graves })
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?
    }

        /// Home's moment (the owner, 2026-10-23; `moment::moment`): its name, and a few albums near it of the libraries
    /// switched on (their heard tracks, on average), one per artist, those played lately left out; a new draw of the
    /// nearest each day and each moment. `tz`: the page's clock (seconds east of UTC).
    pub async fn moment(&self, want: Option<&str>, without: &[String], tz: Option<i64>, acting: &cratarr_core::serve::who::Acting) -> Result<MomentView, ToggleError> {
        let user = asking_user(self.playlists.served().as_deref(), acting).ok_or_else(|| ToggleError::Refused("Home's moment is an account's own: sign in.".into()))?;
        let serve = self.playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
        if let Some(tz) = tz {
            cratarr_store::app::moment::page_tz(&user, tz);
        }
        let m = cratarr_store::app::moment::now_for(&user);
        let lib = self.crate_library(want, false, false, without, acting).await?;
        let artists_out = self.artists_out(acting).await?;
        cratarr_core::run::spawn_blocking(move || -> Result<MomentView, ToggleError> {
            let alike = lib.alike();
            let scales = cratarr_rules::crates::Scales::of(&lib.files().collect::<Vec<_>>());
            let off = |song: &str| {
                let i = cratarr_rules::ids::track_of(song).and_then(|t| alike.place_of_track(t)).filter(|&i| lib.on(i))?;
                scales.off(&lib.files[i], &m.target)
            };
            // Per album: how many of its tracks were measured, how far they are in all, and how many it has.
            let mut by_album: HashMap<String, (u32, f64, u32)> = HashMap::new();
            // Every song's album in one read (S4.12), not one read a song.
            for (song, album) in serve.library.song_album_map()? {
                let a = by_album.entry(album).or_default();
                a.2 += 1;
                if let Some(o) = off(&song) {
                    a.0 += 1;
                    a.1 += o;
                }
            }
            let now = cratarr_store::app::moment::now_secs();
            let rested = now - MOMENT_RESTED_DAYS * 86_400;
            // Played lately as one's own: what was heard while following leaves an album in (the owner, 2026-10-30).
            let last: HashMap<String, i64> = serve.userdata.used(&user, cratarr_store::userdata::Kind::Album)?.into_iter().filter_map(|(id, a)| Some((id, a.own_date?))).collect();
            let mut near: Vec<(String, f64)> = by_album
                .into_iter()
                .filter(|(id, (n, _, all))| *n >= MOMENT_TRACKS && *n * 2 >= *all && last.get(id).is_none_or(|&t| t < rested))
                .map(|(id, (n, sum, _))| (id, sum / f64::from(n)))
                .collect();
            // Home shows no album without a cover (the owner, 2026-10-24).
            let coverless = serve.library.coverless()?;
            near.retain(|(id, _)| !coverless.contains(id));
            near.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
            near.truncate(MOMENT_POOL * 4);
            let found = serve.library.albums_by_id(&near.iter().map(|a| a.0.clone()).collect::<Vec<_>>())?;
            // None whose album artist is excluded everywhere (decision 0083).
            let out: HashSet<&str> = found.iter().filter(|a| album_out(a, &artists_out)).map(|a| a.id.as_str()).collect();
            near.retain(|(id, _)| !out.contains(id.as_str()));
            let artist_of: HashMap<String, String> = found.iter().map(|a| (a.id.clone(), a.artist_id.clone())).collect();
            let mut artists = HashSet::new();
            let mut pool: Vec<(String, f64)> = near.into_iter().filter(|(id, _)| artist_of.get(id).is_none_or(|a| artists.insert(a.clone()))).take(MOMENT_POOL).collect();
            // A draw of the pool that holds through the day and the moment, then nearest first.
            let draw = |id: &str| {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (id, now.div_euclid(86_400), &m.name).hash(&mut h);
                h.finish()
            };
            pool.sort_by_key(|a| draw(&a.0));
            pool.truncate(MOMENT_ALBUMS);
            pool.sort_by(|a, b| a.1.total_cmp(&b.1));
            Ok(MomentView { name: m.name, sky: m.sky, dark: m.dark, albums: pool.into_iter().map(|a| a.0).collect(), weather: cratarr_store::app::moment::told(now) })
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?
    }

    /// How well each track of the libraries not in `without` fits `user`'s taste (`taste_in`, `Alike::fit`; decision
    /// 0094: Best match, Radio's Your taste), by its song id; none while there is no taste.
    pub async fn taste_fits(&self, user: &AccountId, without: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<HashMap<String, f64>, ToggleError> {
        self.fits_to(user, without, taste_in, acting).await
    }

    /// How well these tracks (song ids) fit the asking account's taste (decision 0094: Best match on every list; the
    /// lists the page orders itself, a playlist's, a record's, an artist's, order by these): those whose fit is known.
    /// Every library's, kept a little while (`SORTED_KEEP`). Signed out: refused.
    pub async fn fits_of(&self, ids: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<HashMap<String, f64>, ToggleError> {
        let user = asking_user(self.playlists.served().as_deref(), acting).ok_or_else(|| ToggleError::Refused("Best match is an account's own: sign in.".into()))?;
        let kept = self.fits.lock().unwrap_or_else(|p| p.into_inner()).as_ref().filter(|(u, at, _)| *u == user.as_str() && at.elapsed() < SORTED_KEEP).map(|(_, _, f)| f.clone());
        let all = match kept {
            Some(all) => all,
            None => {
                let all = Arc::new(self.taste_fits(&user, &[], acting).await?);
                *self.fits.lock().unwrap_or_else(|p| p.into_inner()) = Some((user.to_string(), std::time::Instant::now(), all.clone()));
                all
            }
        };
        Ok(ids.iter().filter_map(|id| Some((id.clone(), *all.get(id)?))).collect())
    }

    /// What `user` did with each track, by its id: the crates' Play count, Last played, Rating and Skips, as `uses_of` has them by
    /// line, for a device to count on when it cannot ask (0101's point 18).
    pub async fn uses_by_track(&self, user: &str) -> Result<HashMap<i64, cratarr_rules::crates::Use>, ToggleError> {
        let (serve, cat, user) = (self.playlists.served(), self.playlists.lib().catalogue(), user.to_string());
        cratarr_core::run::spawn_blocking(move || -> Result<HashMap<i64, cratarr_rules::crates::Use>, ToggleError> {
            let files = cat.crate_facts_for_request()?;
            let by_line = uses_of(serve.as_deref(), &user, &files)?;
            Ok(files.iter().filter_map(|f| Some((f.track?, *by_line.get(&f.rel)?))).collect())
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?
    }

    /// How like each track of the libraries not in `without` is to what `user` skips (`skipped_in`; decision 0094:
    /// skips keep tracks away in Radio and Autoplay), by its song id; none while nothing is skipped or skips are off.
    pub async fn skipped_fits(&self, user: &AccountId, without: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<HashMap<String, f64>, ToggleError> {
        self.fits_to(user, without, skipped_in, acting).await
    }

    /// The lines of `lib`'s libraries switched on (those not in `without`) that fit the asking account's taste (Fits
    /// your taste): the best fitting `crates::FITS_SHARE` of those whose fit is known, as Best match orders them.
    /// Signed out, or no taste yet: refused.
    async fn fitting(&self, lib: &CrateLibrary, without: &[String], acting: &cratarr_core::serve::who::Acting) -> Result<HashSet<String>, ToggleError> {
        let user = asking_user(self.playlists.served().as_deref(), acting).ok_or_else(|| ToggleError::CannotPlay("Fits your taste is an account's own: sign in.".into()))?;
        let fit = self.taste_fits(&user, without, acting).await?;
        if fit.is_empty() {
            return Err(ToggleError::CannotPlay("Fits your taste needs a taste: favourites, playlists or plays.".into()));
        }
        // The fitting share and their lines picked on the blocking pool (S4.3, S3 (b)): every track's fit ordered, every file of
        // the library looked at.
        let files = lib.files.clone();
        cratarr_core::run::spawn_blocking(move || {
            noted("fits selection");
            let mut fit: Vec<(String, f64)> = fit.into_iter().collect();
            fit.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let keep = ((fit.len() as f64 * cratarr_rules::crates::FITS_SHARE).ceil() as usize).max(1);
            let songs: HashSet<String> = fit.into_iter().take(keep).map(|(song, _)| song).collect();
            files.iter().filter(|f| f.track.is_some_and(|t| songs.contains(&cratarr_rules::ids::song(t)))).map(|f| f.rel.clone()).collect()
        })
        .await
        .map_err(|e| ToggleError::from(anyhow::anyhow!("{e}")))
    }

    async fn fits_to(&self, user: &AccountId, without: &[String], profile: ProfileOf, acting: &cratarr_core::serve::who::Acting) -> Result<HashMap<String, f64>, ToggleError> {
        let serve = self.playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
        let lib = self.crate_library(None, false, false, without, acting).await?;
        let excluded = self.own_crates(acting)?.excluded().await?;
        let user = user.clone();
        cratarr_core::run::spawn_blocking(move || -> Result<HashMap<String, f64>, ToggleError> {
            let taste = profile(&lib, &serve.userdata, &user, &excluded)?;
            let alike = lib.alike();
            Ok(lib.files.iter().enumerate().filter(|(i, _)| lib.on(*i)).filter_map(|(i, f)| Some((cratarr_rules::ids::song(f.track?), alike.fit(&taste, i, lib.by())?))).collect())
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?
    }

    /// An artist's Top recommendations (the owner, 2026-10-23: "a list of tracks which follows taste", in place of
    /// their most played): their tracks of the libraries switched on, those that fit the asking account's taste best
    /// first (`taste_in`, `Alike::fit`: as Best match), at most `count`, as song ids.
    /// `only`: their tracks by song id where the page knows the artist by id (G6), so a namesake's tracks are not theirs; else by name.
    pub async fn artist_picks(&self, name: &str, without: &[String], count: usize, only: Option<std::collections::HashSet<String>>, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<String>, ToggleError> {
        let user = asking_user(self.playlists.served().as_deref(), acting).ok_or_else(|| ToggleError::Refused("Recommendations are an account's own: sign in.".into()))?;
        let serve = self.playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?;
        let lib = self.crate_library(None, false, false, without, acting).await?;
        let excluded = self.own_crates(acting)?.excluded().await?;
        let name = name.to_string();
        cratarr_core::run::spawn_blocking(move || -> Result<Vec<String>, ToggleError> {
            let taste = taste_in(&lib, &serve.userdata, &user, &excluded)?;
            let alike = lib.alike();
            let mut fit: Vec<(String, f64)> = lib
                .files
                .iter()
                .enumerate()
                .filter(|(i, f)| lib.on(*i) && (only.is_some() || f.artists.iter().any(|a| a.eq_ignore_ascii_case(&name))))
                .filter_map(|(i, f)| Some((cratarr_rules::ids::song(f.track?), i)))
                .filter(|(song, _)| only.as_ref().is_none_or(|o| o.contains(song)))
                .filter_map(|(song, i)| Some((song, alike.fit(&taste, i, lib.by())?)))
                .collect();
            fit.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            Ok(fit.into_iter().take(count).map(|(id, _)| id).collect())
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?
    }
}

/// A crate's save's check (crate_edit): whether it changed since `read`, heard inside the store's write, so no other save lands
/// between it and this one (two saves at once never both pass). Whose the crate is, read here: the store's write does not carry
/// the request's account. Built here, outside the async edit, as it runs on the blocking pool inside that write (ST1c2).
fn stale_check(serve: Option<&Arc<cratarr_served::serve::Serve>>, id: &CrateId, read: i64, acting: &cratarr_core::serve::who::Acting) -> Box<dyn Fn() -> Result<(), String> + Send + Sync> {
    let Some(serve) = serve else { return Box::new(|| Ok(())) };
    let (s, crate_id, user) = (serve.clone(), id.as_str().to_string(), cratarr_playlists::app::playlists::crate_logger(serve, acting));
    Box::new(move || {
        let (logged, floor) = s.userdata.crate_logged(&user, &crate_id).map_err(|e| {
            tracing::warn!(target: "server", account = %user, reason = %format!("{e:#}"), "a crate's last change was not read");
            format!("{e:#}")
        })?;
        match cratarr_domain::live::stale(read, logged, floor) {
            true => Err(cratarr_domain::can::subjects::said::CRATE_CHANGED.into()),
            false => Ok(()),
        }
    })
}

#[cfg(test)]
mod card_tests {
    use super::*;
    use cratarr_store::serve::library::RelSong;

    #[test]
    fn a_crates_card_counts_its_lines() {
        let now = 1_000_000_000;
        let facts = [
            cratarr_rules::crates::Facts { rel: "A/1.flac".into(), genres: vec!["Dub".into(), "Reggae".into()], year: None, bpm: None, ..Default::default() },
            cratarr_rules::crates::Facts { rel: "A/2.flac".into(), genres: vec!["dub".into()], year: None, bpm: None, ..Default::default() },
            cratarr_rules::crates::Facts { rel: "B/1.flac".into(), genres: vec!["Jazz".into()], year: None, bpm: None, ..Default::default() },
        ];
        let by: HashMap<&str, &cratarr_rules::crates::Facts> = facts.iter().map(|f| (f.rel.as_str(), f)).collect();
        let song = |id: &str, album: &str, ms: i64, created: i64| RelSong { song: id.into(), album: album.into(), duration_ms: Some(ms), created: Some(created), genres: Vec::new() };
        let songs: HashMap<String, RelSong> = [
            ("old.flac".to_string(), song("tr-0", "al-z", 1_000, now - 300 * 86_400)),
            ("A/1.flac".to_string(), song("tr-1", "al-a", 200_000, now - 30 * 86_400)),
            ("A/2.flac".to_string(), song("tr-2", "al-a", 100_500, now - 30 * 86_400)),
            ("B/1.flac".to_string(), song("tr-3", "al-b", 60_000, now - 86_400)),
        ]
        .into_iter()
        .collect();
        let played: HashSet<String> = ["tr-1".to_string()].into_iter().collect();
        let lines: Vec<String> = ["A/1.flac", "A/2.flac", "B/1.flac", "gone.flac"].iter().map(|s| s.to_string()).collect();
        let s = crate_stats(&lines, &by, &songs, Some(&played), now);
        assert_eq!((s.tracks, s.seconds, s.unplayed, s.new_week), (4, 360, Some(2), 1));
        assert_eq!(s.genres, vec!["Dub", "Jazz", "Reggae"], "spelt as first met, counted regardless of capitals");
        assert_eq!(s.covers.iter().map(|c| c.album_id.as_str()).collect::<Vec<_>>(), vec!["al-a", "al-b"]);
        assert_eq!(crate_stats(&lines, &by, &songs, None, now).unplayed, None, "no owner: not known");
        assert_eq!(crates::image_file("c-12ab"), "c-12ab.jpg");
        assert_eq!(crates::image_file("../x"), "x2e2e2f78.jpg");
    }
}

#[cfg(test)]
mod undo_tests {
    use super::*;
    use cratarr_base::app::library::Library;
    use cratarr_playlists::app::playlists::testing::refused;
    use cratarr_store::journal::Journal;
    use std::path::PathBuf;

    /// The playlists' tests' service (`playlists::testing`), with the crates over it.
    async fn service() -> (PathBuf, CrateService) {
        service_with(None).await
    }

    /// `service`, with Cratarr's own library as `main` hands it.
    async fn service_with(served: Option<Arc<cratarr_served::serve::Serve>>) -> (PathBuf, CrateService) {
        let (d, playlists) = cratarr_playlists::app::playlists::testing::service_with(served).await;
        (d, CrateService::new(Arc::new(playlists)))
    }

    /// SCENARIOS-S4 S4.3: Insights' Listed works its own crates' selections on the blocking pool, never on an async worker (two
    /// workers, one taken for 40 s in the speed gate, left covers and health unbegun).
    #[tokio::test]
    async fn insights_listed_selects_off_the_async_workers() {
        let lib = CrateLibrary {
            served: None,
            source: "s".into(),
            files: Arc::new(Vec::new()),
            switched_off: HashSet::new(),
            crate_off: HashSet::new(),
            membership: HashMap::new(),
            favourites: None,
            favourite_albums: None,
            alike: Default::default(),
            core: None,
            uses: None,
            by: cratarr_rules::similarity::Weights::EQUAL,
            fits: None,
            superseded: HashSet::new(),
        };
        let jazz = vec![cratarr_rules::crates::Condition::new("genre", false, cratarr_rules::crates::Value::AnyOf { values: vec!["Jazz".into()] })];
        let before = SELECTED_ON_POOL.lock().unwrap().len();
        listed_lines(lib, vec![(jazz, HashSet::new())]).await.unwrap();
        let seen = SELECTED_ON_POOL.lock().unwrap()[before..].to_vec();
        assert_eq!(seen, vec![true], "one selection, on the blocking pool");
    }

    #[tokio::test]
    async fn a_bandcamp_preview_goes_in_no_playlist_and_seeds_no_crate() {
        let (d, s) = service().await;
        s.create("Chill", &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let preview = cratarr_outside::bandcamp::track_id("https://a.bandcamp.com/album/b", 1);
        let added = s.append_tracks("Chill", cratarr_store::bandcamp_ids::SOURCE, std::slice::from_ref(&preview), false, &cratarr_core::serve::who::Acting::Cratarr).await;
        assert!(matches!(added, Err(ToggleError::Refused(m)) if m == cratarr_store::bandcamp_ids::NOT_KEPT));
        assert!(s.entries("Chill", &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().is_empty());
        let like = cratarr_rules::crates::like_crate("like", "Like it", vec![preview], cratarr_rules::crates::LIKE_COUNT).conditions;
        assert!(matches!(s.crate_save(None, "Like it", like, &cratarr_core::serve::who::Acting::Cratarr).await, Err(ToggleError::Refused(m)) if m == cratarr_store::bandcamp_ids::NOT_KEPT));
        std::fs::remove_dir_all(&d).ok();
    }

    #[tokio::test]
    async fn crates_and_spoken_names_are_put_back() {
        let (d, s) = service().await;
        let cond = |v: &str| cratarr_rules::crates::Condition::new("genre", false, cratarr_rules::crates::Value::AnyOf { values: vec![v.into()] });
        let (id, made) = s.crate_save(None, "Jazz", vec![cond("Jazz")], &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let (_, changed) = s.crate_save(Some(&cratarr_domain::ids::CrateId::from_raw(id.as_str())), "Jazzy", vec![cond("Bebop")], &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        s.undo(&changed.unwrap(), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(s.crate_def(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().name, "Jazz");
        let gone = s.crate_delete(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().unwrap();
        assert!(s.crate_def(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), &cratarr_core::serve::who::Acting::Cratarr).await.is_err());
        s.undo(&gone, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(s.crate_def(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().conditions, vec![cond("Jazz")], "back with its own id");
        s.crate_save(Some(&cratarr_domain::ids::CrateId::from_raw(id.as_str())), "Jazz", vec![cond("Swing")], &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(refused(s.undo(&made.unwrap(), &cratarr_core::serve::who::Acting::Cratarr).await), "It changed since; nothing was undone.");

        s.create("Chill", &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let said = s.set_spoken("Chill", &["calm".into()], &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().unwrap();
        assert_eq!(s.set_spoken("Chill", &["calm".into()], &cratarr_core::serve::who::Acting::Cratarr).await.unwrap(), None, "no change, no token");
        s.undo(&said, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert!(s.sync().spoken().remove("Chill").unwrap_or_default().is_empty());
        std::fs::remove_dir_all(&d).ok();
    }

    /// `service` with its crates and pictures in a data folder, as a take finds them, and the take: `tr-5` went to `tr-1`.
    async fn before_a_take(name: &str) -> (PathBuf, CrateService, cratarr_store::moved::Moved) {
        let d = std::env::temp_dir().join(format!("cratarr-take-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        let dir = d.to_string_lossy().into_owned();
        let db = Arc::new(cratarr_store::userdata::UserData::open(None).unwrap());
        let lib = Library::new(Some(dir.clone()), Some(dir), Vec::new(), Default::default(), None, db, None, None).await.unwrap();
        let journal = Arc::new(Journal::open(None).unwrap());
        let sync = Arc::new(cratarr_base::app::sync::SyncService::new(lib.clone(), cratarr_store::sync_state::SyncState::open(None).unwrap(), journal.clone()));
        let moved = cratarr_store::moved::Moved { ids: [("tr-5".to_string(), "tr-1".to_string())].into(), ..Default::default() };
        (d, CrateService::new(Arc::new(PlaylistService::for_tests(lib, sync, journal, None))), moved)
    }

    /// A take names no account, so one store's trouble is no reason to leave the others: each is followed, and the answer says one
    /// was not, so nothing marks it done. The next check goes over them all.
    #[tokio::test]
    async fn a_store_that_cannot_be_read_stops_no_other_and_is_gone_over_again() {
        let (d, s, taken) = before_a_take("unread").await;
        let others = ["bob", "cy", "dan", "eve", "fay"];
        let excluded = r#"{ "version": 1, "crates": [], "excluded": ["tr-5"] }"#;
        for account in others {
            std::fs::create_dir_all(d.join("users").join(account)).unwrap();
            std::fs::write(d.join("users").join(account).join("crates.json"), excluded).unwrap();
        }
        std::fs::create_dir_all(d.join("users/amy")).unwrap();
        std::fs::write(d.join("users/amy/crates.json"), "{ half written").unwrap();

        assert!(s.follow_tracks(&taken).await.is_err(), "not all followed");
        for account in others {
            assert_eq!(s.crate_stores().of(Some(account)).unwrap().excluded().await.unwrap(), ["tr-1"], "{account}");
        }
        std::fs::write(d.join("users/amy/crates.json"), excluded).unwrap();
        s.follow_tracks(&taken).await.unwrap();
        assert_eq!(s.crate_stores().of(Some("amy")).unwrap().excluded().await.unwrap(), ["tr-1"], "mended, the next check reaches it");
        std::fs::remove_dir_all(&d).ok();
    }

    /// A Sounds like's picture is named by its seed: left behind, the crate shows its albums' covers again.
    #[tokio::test]
    async fn a_sounds_likes_picture_goes_with_its_seed_at_a_take() {
        let (d, s, taken) = before_a_take("picture").await;
        std::fs::create_dir_all(d.join("crate-images")).unwrap();
        std::fs::write(d.join("crate-images").join(crates::image_file("like:tr-5")), "a picture").unwrap();
        s.follow_tracks(&taken).await.unwrap();
        assert!(d.join("crate-images").join(crates::image_file("like:tr-1")).is_file());
        std::fs::remove_dir_all(&d).ok();
    }

    /// Undo holds a list against what the change left, so a change from before a take must read as the list does now, or it says
    /// the list changed since.
    #[tokio::test]
    async fn an_undo_from_before_a_take_finds_the_list_as_it_left_it() {
        let (d, s, taken) = before_a_take("undo").await;
        let (first, left) = (s.crate_stores().first().clone(), cratarr_rules::crates::LeftOut { tracks: vec!["tr-5".into()], albums: Vec::new() });
        first.set_left_out(&cratarr_domain::ids::CrateId::from_raw("c1"), left.clone()).await.unwrap();
        let undo = s.keep(Change::LeftOut { crate_id: CrateId::from_raw("c1"), before: cratarr_rules::crates::LeftOut::default(), after: left }, &cratarr_core::serve::who::Acting::Cratarr).unwrap();
        s.follow_tracks(&taken).await.unwrap();
        assert_eq!(first.left_out(&cratarr_domain::ids::CrateId::from_raw("c1")).await.unwrap().tracks, ["tr-1"]);
        s.undo(&undo, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert!(first.left_out(&cratarr_domain::ids::CrateId::from_raw("c1")).await.unwrap().is_empty());
        std::fs::remove_dir_all(&d).ok();
    }

    #[tokio::test]
    async fn all_of_where_a_track_has_one_value_is_refused_saved_previewed_or_drawn() {
        // 0.13, decision 0088: refused as unanswerable (422), naming the axis; on the axes of several values, kept.
        let (d, s) = service().await;
        let years = vec![cratarr_rules::crates::Condition::new("year", false, cratarr_rules::crates::Value::AllOf { values: vec!["1994".into(), "2005".into()] })];
        let said = |e: Option<ToggleError>| match e {
            Some(ToggleError::Unanswerable(m)) => m,
            other => panic!("not refused as unanswerable: {other:?}"),
        };
        assert!(said(s.crate_save(None, "Years", years.clone(), &cratarr_core::serve::who::Acting::Cratarr).await.err()).contains("Year"));
        assert!(said(s.crate_page(&years, None, 0, 50, &CrateLook::default(), &cratarr_core::serve::who::Acting::Cratarr).await.err()).contains("Year"));
        assert!(said(s.crate_lines_in_order(&years, None, &CrateLook::default(), &cratarr_core::serve::who::Acting::Cratarr).await.err()).contains("Year"), "what Play plays");
        assert!(said(s.crate_profile(&years, None, &[], &[], &cratarr_core::serve::who::Acting::Cratarr).await.err()).contains("Year"), "its profile, asked while it is made");
        let curve = s.like_curve(&["tr-1".to_string()], &[], cratarr_rules::crates::LikeMode::Either, None, &[], false, None, false, &years, &cratarr_core::serve::who::Acting::Cratarr).await;
        assert!(said(curve.err()).contains("Year"));
        let jazz_funk = vec![cratarr_rules::crates::Condition::new("genre", false, cratarr_rules::crates::Value::AllOf { values: vec!["Jazz".into(), "Funk".into()] })];
        let (id, _) = s.crate_save(None, "Jazz-funk", jazz_funk.clone(), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(s.crate_def(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().conditions, jazz_funk);
        assert!(s.condition_names(&jazz_funk).await.unwrap().is_empty(), "no library ids, no names");
        std::fs::remove_dir_all(&d).ok();
    }

    #[tokio::test]
    async fn not_in_this_crate_goes_in_ones_own_crates_filter_once_and_is_taken_back() {
        // Decision 0083: one's own crate's "Artist is not", as set by hand; its undo the crate's.
        let (d, s) = service().await;
        let cond = |v: &str| cratarr_rules::crates::Condition::new("genre", false, cratarr_rules::crates::Value::AnyOf { values: vec![v.into()] });
        let not_air = cratarr_rules::crates::Condition::new("artist", true, cratarr_rules::crates::Value::AnyOf { values: vec!["Air".into()] });
        let (id, _) = s.crate_save(None, "Jazz", vec![cond("Jazz")], &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let (other, _) = s.crate_save(None, "Bebop", vec![cond("Bebop")], &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        let (listed, undo) = s.crate_not_artist(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), "Air", &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(listed, [NotArtist { key: "air".into(), name: "Air".into() }]);
        let (_, again) = s.crate_not_artist(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), "AIR", &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert!(undo.is_some() && again.is_none(), "once");
        assert_eq!(s.crate_def(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().conditions, vec![cond("Jazz"), not_air.clone()]);
        assert_eq!(s.crate_def(&cratarr_domain::ids::CrateId::from_raw(other.as_str()), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().conditions, vec![cond("Bebop")], "that crate only");
        let (left, back) = s.crate_not_artist_back(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), "air", &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert!(left.is_empty());
        assert_eq!(s.crate_def(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().conditions, vec![cond("Jazz")], "taken back");
        assert_eq!(s.crate_not_artist_back(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), "air", &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().1, None, "nothing left to take back");
        s.undo(&back.unwrap(), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(s.crate_def(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().conditions, vec![cond("Jazz"), not_air], "the take-back undone");
        assert!(matches!(s.crate_not_artist(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), "  ", &cratarr_core::serve::who::Acting::Cratarr).await, Err(ToggleError::Refused(_))));
        // A crate not there is gone, in a crate's words (DC1b.5, T-DC1b-7).
        assert!(matches!(s.crate_not_artist(&cratarr_domain::ids::CrateId::from_raw("c-none"), "Air", &cratarr_core::serve::who::Acting::Cratarr).await, Err(ToggleError::NotFound(w)) if w == "That crate is gone."));
        std::fs::remove_dir_all(&d).ok();
    }

    #[tokio::test]
    async fn a_fixed_crate_keeps_the_artists_left_out_of_it_beside_it() {
        // Decision 0083: a fixed crate has no filter of one's own; what is added is kept by its id, applied with its
        // own conditions.
        let (d, s) = service().await;
        let not_air = cratarr_rules::crates::Condition::new("artist", true, cratarr_rules::crates::Value::AnyOf { values: vec!["Air".into()] });
        let (listed, undo) = s.crate_not_artist(&cratarr_domain::ids::CrateId::from_raw("genre:Jazz"), "Air", &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(listed, [NotArtist { key: "air".into(), name: "Air".into() }]);
        assert_eq!(s.crate_def(&cratarr_domain::ids::CrateId::from_raw("genre:Jazz"), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().conditions[1..], [not_air]);
        assert_eq!(s.crate_def(&cratarr_domain::ids::CrateId::from_raw("genre:Rock"), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().conditions.len(), 1, "that crate only");
        assert_eq!(s.crate_not_artist(&cratarr_domain::ids::CrateId::from_raw("genre:Jazz"), "air", &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().1, None, "once");
        assert_eq!(s.crate_not_artists(&cratarr_domain::ids::CrateId::from_raw("genre:Jazz"), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().len(), 1);
        // The permanent Unlisted, as the Crates page lists it.
        s.crate_not_artist(&cratarr_domain::ids::CrateId::from_raw("unlisted"), "Bonobo", &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(s.permanent_crates(&cratarr_core::serve::who::Acting::Cratarr).await.unwrap()[0].conditions.len(), 2);
        let (left, _) = s.crate_not_artist_back(&cratarr_domain::ids::CrateId::from_raw("unlisted"), "bonobo", &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert!(left.is_empty() && s.permanent_crates(&cratarr_core::serve::who::Acting::Cratarr).await.unwrap()[0].conditions.len() == 1, "taken back");
        s.undo(&undo.unwrap(), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert!(s.crate_not_artists(&cratarr_domain::ids::CrateId::from_raw("genre:Jazz"), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().is_empty(), "undone");
        assert_eq!(s.crate_def(&cratarr_domain::ids::CrateId::from_raw("genre:Jazz"), &cratarr_core::serve::who::Acting::Cratarr).await.unwrap().conditions.len(), 1);
        std::fs::remove_dir_all(&d).ok();
    }

    /// `data` section 9: a Sounds like kept as a link goes to the crate of what its seed became, its count kept. Anything else is
    /// what it says it is.
    #[tokio::test]
    async fn an_old_sounds_like_is_the_crate_of_what_its_seed_became() {
        let (d, s) = service().await;
        s.lib().catalogue().artist_for("Björk").unwrap();
        s.lib().catalogue().note_artists_moved().unwrap();
        let old = "ar-5vcUvYmuWJAgyxLXEUmaPz";
        assert_eq!(s.like_now(&cratarr_domain::ids::CrateId::from_raw(format!("like:{old}@50"))).await.as_ref().map(CrateId::as_str), Some("like:ar-1@50"));
        assert_eq!(s.like_now(&cratarr_domain::ids::CrateId::from_raw(format!("like:{old}"))).await.as_ref().map(CrateId::as_str), Some("like:ar-1"));
        for stands in ["like:ar-1", "like:al-5vcUvYmuWJAgyxLXEUmaPz", "like:list:Chill", "genre:Dub", "c-mine"] {
            assert_eq!(s.like_now(&cratarr_domain::ids::CrateId::from_raw(stands)).await, None, "{stands}");
        }
        std::fs::remove_dir_all(&d).ok();
    }

    #[tokio::test]
    async fn an_artist_is_excluded_everywhere_once_per_account_and_taken_back() {
        let served = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
        served.users.set("me", "pw").unwrap();
        served.sessions.set_required(false).unwrap();
        let (d, s) = service_with(Some(served.clone())).await;
        // As a request while signing in is off: the owner's account (A3: Cratarr's own work is no one's).
        let me = cratarr_core::serve::who::Acting::Account { account: cratarr_domain::ids::AccountId::from_raw("me"), admin: true, scope: cratarr_core::serve::who::Scope::Full, home: true };
        let (a, undo) = s.exclude_artist("The Avalanches", &me).await.unwrap();
        assert_eq!((a.key.as_str(), a.name.as_str()), ("avalanches", "The Avalanches"));
        assert!(undo.is_some());
        assert_eq!(s.exclude_artist("the avalanches", &me).await.unwrap().1, None, "once, by their key");
        assert_eq!(s.artists_out(&me).await.unwrap(), HashSet::from(["avalanches".to_string()]), "what every pick reads");
        assert_eq!(s.excluded_songs_of(Some("me")).await.unwrap(), HashSet::new(), "no file credits them here");
        assert!(served.userdata.excluded_artists(&AccountId::from_raw("you")).unwrap().is_empty(), "each account its own");
        let (key, back) = s.include_artist("avalanches", &me).await.unwrap();
        assert!(key == "avalanches" && s.excluded_artist_list(&me).await.unwrap().is_empty(), "taken back");
        assert_eq!(s.include_artist("avalanches", &me).await.unwrap().1, None, "not on it any more");
        s.undo(&back.unwrap(), &me).await.unwrap();
        assert_eq!(s.excluded_artist_list(&me).await.unwrap().len(), 1, "the take-back undone");
        assert!(matches!(s.exclude_artist(" ", &me).await, Err(ToggleError::Refused(_))));
        let (d2, none) = service().await;
        assert!(matches!(none.exclude_artist("Air", &cratarr_core::serve::who::Acting::Cratarr).await, Err(ToggleError::Refused(_))), "Cratarr's own library is needed");
        assert!(none.artists_out(&cratarr_core::serve::who::Acting::Cratarr).await.unwrap().is_empty());
        for d in [d, d2] {
            std::fs::remove_dir_all(&d).ok();
        }
    }

    #[test]
    fn radio_and_autoplay_leave_out_every_song_crediting_an_artist_excluded_everywhere() {
        // Decision 0083: the songs `excluded_songs_of` adds, which the radio marks excluded (`radio::ready`).
        // Each track's credited artists as the catalogue credits them (3a-3), by id: "Bonobo feat. Air" is Bonobo's, Air featured.
        let f = |track: i64, artists: &[&str]| {
            let (credits, credit_names) = artists.iter().map(|a| (std::sync::Arc::<str>::from(format!("ar-{}", a.to_lowercase())), std::sync::Arc::<str>::from(*a))).unzip();
            cratarr_rules::crates::Facts { rel: format!("{track}.flac"), track: Some(track), artists: cratarr_rules::crates::word_list(artists), credits, credit_names, ..Default::default() }
        };
        let facts = [f(1, &["Air"]), f(2, &["Bonobo", "Air"]), f(3, &["Bonobo"]), f(4, &["Air"])];
        let out = HashSet::from(["ar-air".to_string()]);
        assert_eq!(songs_crediting(&facts, &out), [cratarr_rules::ids::song(1), cratarr_rules::ids::song(2), cratarr_rules::ids::song(4)]);
        assert!(songs_crediting(&facts, &HashSet::new()).is_empty());
    }

    #[test]
    fn an_album_is_out_when_its_album_artist_is() {
        // Its album artists as the catalogue credits them, by id (3a-3; NAMES.17): an entry by id, by a name no artist here has, or
        // a list's record.
        let album = |id: &str, artist: &str, credited: &[&str]| cratarr_store::serve::api::Album {
            id: id.into(),
            artist: artist.into(),
            artists: credited.iter().map(|n| cratarr_store::serve::api::ArtistRef { id: format!("ar-{}", n.to_lowercase()), name: n.to_string() }).collect(),
            ..Default::default()
        };
        let out = HashSet::from(["ar-beck".to_string()]);
        assert!(album_out(&album("al-1", "Beck", &["Beck"]), &out));
        assert!(album_out(&album("al-2", "Air & Beck", &["Air", "Beck"]), &out), "a collaboration the files name each of");
        assert!(!album_out(&album("al-3", "Air & Beck", &["Air & Beck"]), &out), "one artist of that name: never a cut of it (F54.4 (3))");
        assert!(!album_out(&album("al-4", "Air", &["Air"]), &out));
        let by_name = HashSet::from([cratarr_rules::excluded_artists::key("Low Tide Choir"), "al-4".to_string()]);
        assert!(album_out(&album("al-5", "Low Tide Choir", &["Low Tide Choir"]), &by_name), "an entry by a name");
        assert!(album_out(&album("al-4", "Air", &["Air"]), &by_name), "a list's record");
    }
}

#[cfg(test)]
mod left_out_tests {
    use super::*;

    #[test]
    fn what_a_crate_leaves_out_is_its_tracks_its_albums_tracks_now_and_those_excluded_everywhere() {
        let left = cratarr_rules::crates::LeftOut { tracks: vec!["tr-1".into()], albums: vec!["al-1".into(), "al-gone".into()] };
        let album_tracks: HashMap<String, Vec<String>> = [("al-1".to_string(), vec!["tr-2".to_string(), "tr-3".to_string()])].into();
        let none = HashMap::new();
        assert_eq!(left_tracks(&left, &album_tracks, &["tr-4".to_string()], &none), ["tr-1", "tr-2", "tr-3", "tr-4"]);
        assert!(left_tracks(&cratarr_rules::crates::LeftOut::default(), &HashMap::new(), &[], &none).is_empty());
        // A take since the facts were built (SCENARIOS-S3.1): tr-9 went into tr-1, tr-8 into tr-4; both still out by the ids that went.
        let mut taken = left_tracks(&left, &album_tracks, &["tr-4".to_string()], &HashMap::from([(9, 1), (8, 4)]));
        taken.sort();
        assert_eq!(taken, ["tr-1", "tr-2", "tr-3", "tr-4", "tr-8", "tr-9"]);
    }

    #[test]
    fn a_list_takes_new_items_at_its_end_sorted_and_gives_items_back() {
        let before = vec!["b".to_string(), "a".to_string()];
        assert_eq!(edited(&before, ["d".to_string(), "a".to_string(), "c".to_string()], true), ["b", "a", "c", "d"], "a stays where it was");
        assert_eq!(edited(&before, ["b".to_string(), "z".to_string()], false), ["a"]);
    }
}

#[cfg(test)]
mod library_tests {
    use super::*;

    /// Music's files (folder 0) and an Incoming folder's (1), newest first; "../in/X/1.flac" is in a playlist.
    fn library(switched_off: &[i64]) -> CrateLibrary {
        let f = |line: &str, folder: i64, genre: &str| cratarr_rules::crates::Facts { rel: line.into(), folders: vec![folder], genres: vec![genre.into()], ..Default::default() };
        let files = vec![f("../in/X/1.flac", 1, "Dub"), f("A/1.flac", 0, "Dub"), f("../in/X/2.flac", 1, "Jazz"), f("B/1.flac", 0, "Rock")];
        let membership = HashMap::from([("../in/X/1.flac".to_string(), vec!["Road".to_string()])]);
        CrateLibrary {
            served: None,
            source: "cratarr".into(),
            files: Arc::new(files),
            switched_off: switched_off.iter().copied().collect(),
            crate_off: HashSet::new(),
            membership,
            favourites: None,
            favourite_albums: None,
            alike: Default::default(),
            core: None,
            uses: None,
            by: cratarr_rules::similarity::Weights::EQUAL,
            fits: None,
            superseded: HashSet::new(),
        }
    }

    #[test]
    fn a_track_is_on_while_any_copy_is() {
        let unlisted = &cratarr_rules::crates::permanent()[0].conditions;
        let held = |off: &[i64]| {
            let mut lib = library(off);
            let mut files = lib.files.to_vec();
            // Rock's track has a copy in own music, folder 2, beside the one in Music.
            files[3].folders = vec![0, 2];
            lib.files = Arc::new(files);
            lib
        };
        let lib = held(&[0]);
        assert_eq!(lib.select(unlisted), ["../in/X/2.flac", "B/1.flac"], "Music off: it stays, by its other copy");
        assert!(lib.on(3));
        assert_eq!(lib.files().count(), 3);
        let lib = held(&[2]);
        assert!(lib.on(3) && lib.select(unlisted).contains(&"B/1.flac".to_string()), "own music off: it stays, by Music's");
        let lib = held(&[0, 2]);
        assert!(!lib.on(3) && !lib.select(unlisted).contains(&"B/1.flac".to_string()), "with every copy off it goes");
        assert_eq!(lib.files().count(), 2);
        let (facts, album_of) = (held(&[]).files, HashMap::from([("tr-4".to_string(), "al-1".to_string())]));
        let mut files = facts.to_vec();
        files[3].track = Some(4);
        let words = |off: &[i64]| cratarr_base::app::words::index(&files, &album_of, &off.iter().copied().collect()).len();
        assert_eq!((words(&[0]), words(&[0, 2])), (1, 0), "a word's count too");
    }

    #[test]
    fn a_crate_draws_from_every_library_switched_on() {
        let unlisted = &cratarr_rules::crates::permanent()[0].conditions;
        assert_eq!(library(&[]).select(unlisted), ["A/1.flac", "../in/X/2.flac", "B/1.flac"], "Incoming's tracks too, newest first");
        assert_eq!(library(&[1]).select(unlisted), ["A/1.flac", "B/1.flac"], "Incoming switched off");
        assert_eq!(library(&[0]).select(unlisted), ["../in/X/2.flac"], "Music switched off");
        // A crate of Music's tracks only is the same whether Incoming is on or not.
        let rock = [cratarr_rules::crates::Condition::new("genre", false, cratarr_rules::crates::Value::AnyOf { values: vec!["rock".into()] })];
        assert_eq!(library(&[]).select(&rock), library(&[1]).select(&rock));
        let off = library(&[1]);
        let one: Vec<[&cratarr_rules::crates::Facts; 1]> = off.files().map(|f| [f]).collect();
        let items: Vec<&[&cratarr_rules::crates::Facts]> = one.iter().map(|f| f.as_slice()).collect();
        assert_eq!(cratarr_rules::crates::list_axes(&items, &[], None, None, 0).iter().find(|a| a.key == "genre").unwrap().values, ["Dub", "Rock"], "the axes of what is on");
        assert_eq!((0..4).map(|i| off.on(i)).collect::<Vec<_>>(), [false, true, false, true], "the taste's places: Incoming off");
    }

    #[test]
    fn a_crate_says_why_it_left_things_out() {
        // Decision 0095: the libraries switched off, a toggle, nothing; the page makes them chips.
        let genre = |g: &str| cratarr_rules::crates::Condition::new("genre", false, cratarr_rules::crates::Value::AnyOf { values: vec![g.into()] });
        let without = ["cratarr/Incoming".to_string(), "other/Music".to_string()];
        let (lines, reasons, all, _) = library(&[1]).select_saying(&[genre("Jazz")], &[], &without, false);
        assert!(lines.is_empty());
        let off = cratarr_rules::crates::Reason::new(cratarr_rules::crates::Why::LibrariesOff, Some("cratarr/Incoming".into()), "1 library off", 1);
        assert_eq!((reasons, all), (vec![off], 1), "Incoming's one jazz track would come back; another server's library is not this one's");
        let mut hearted = library(&[]);
        hearted.favourites = Some(HashSet::from(["B/1.flac".to_string()]));
        let shown = [vec![genre("Dub")], cratarr_rules::crates::Favourites::Only.with(&[])].concat();
        let only = [cratarr_rules::crates::Cause { kind: cratarr_rules::crates::Why::Favourites, key: None, label: "Favourites only".into(), at: 1..2 }];
        let heart = cratarr_rules::crates::Reason::new(cratarr_rules::crates::Why::Favourites, None, "Favourites only", 2);
        assert_eq!(hearted.select_saying(&shown, &only, &[], false), (Vec::new(), vec![heart], 2, None), "no dub favourite");
        // Asked to explain: the verdicts with their causes; the page's words judged on rows, as its search does.
        let judged = hearted.select_saying(&shown, &only, &[], true).3.unwrap();
        assert_eq!(judged.causes.len(), 1);
        let row = |entry: &str, name: &str| (entry.to_string(), PlaylistRow { entry: entry.into(), name: Some(name.into()), ..Default::default() });
        let rows: HashMap<String, PlaylistRow> = [row("A/1.flac", "Kingston Town"), row("../in/X/2.flac", "Other")].into();
        let blocked = what_blocks(judged, &[], &["kingston".to_string()], &rows);
        assert_eq!(blocked.causes.last().map(|c| c.kind), Some(cratarr_rules::crates::Why::Search));
        assert!(words_find(&["kings"], &["Kingston Town", "UB40"]), "a word's start, as the page's search finds it");
        assert!(!words_find(&["polka"], &["Kingston Town", "UB40"]));
        assert_eq!(hearted.select_saying(&shown[..1], &[], &[], false).0, hearted.select(&shown[..1]), "what it keeps is `select`'s");
        assert_eq!(library(&[1]).select_saying(&[genre("Polka")], &[], &without, false), (Vec::new(), Vec::new(), 0, None), "truly empty: no reason");
    }

    /// SL1 (b): a Sounds like's "how alike" curve counts what its crate holds. SL1's own case: Dots and Loops (12 tracks, and two
    /// more of it in another library, the same record) sounds like itself first; three other records sound alike to it, each a
    /// little further. For a record seed and a track seed, the curve of the crate's own `Value::Like` holds, at each threshold, as
    /// many as the crate with that floor holds rows, its count the cap. A Sounds like that keeps its seed's record (the builder's
    /// condition, `records` false) agrees as well.
    #[test]
    fn a_sounds_likes_curve_counts_what_the_crate_holds() {
        let heard = |rel: String, track: i64, album: &str, folder: i64, v: [f32; 3]| {
            let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            cratarr_rules::crates::Facts { rel, track: Some(track), folders: vec![folder], album: Some(Arc::from(album)), sound: Some(v.iter().map(|x| x / length).collect()), ..Default::default() }
        };
        let mut files = Vec::new();
        for t in 1..=12i64 {
            files.push(heard(format!("dots/{t:02}.flac"), t, "al-dots", 0, [1.0, 0.01 * t as f32, 0.0]));
        }
        for t in 13..=14i64 {
            files.push(heard(format!("other/dots/{t:02}.flac"), t, "al-dots", 1, [1.0, 0.0, 0.01 * t as f32]));
        }
        let mut track = 14;
        for (album, y) in [("al-near", 0.3f32), ("al-mid", 0.5), ("al-far", 0.8)] {
            for t in 1..=4 {
                track += 1;
                files.push(heard(format!("{}/{t:02}.flac", album.trim_start_matches("al-")), track, album, 0, [1.0, y + 0.01 * t as f32, 0.0]));
            }
        }
        let lib = CrateLibrary {
            served: None,
            source: "cratarr".into(),
            files: Arc::new(files),
            switched_off: HashSet::new(),
            crate_off: HashSet::new(),
            membership: HashMap::new(),
            favourites: None,
            favourite_albums: None,
            alike: Default::default(),
            core: None,
            uses: None,
            by: cratarr_rules::similarity::Weights::EQUAL,
            fits: None,
            superseded: HashSet::new(),
        };
        let none: HashSet<String> = HashSet::new();
        let floored = |def: &CrateDef, floor: u8| -> Vec<cratarr_rules::crates::Condition> {
            let mut conditions = def.conditions.clone();
            if let cratarr_rules::crates::Value::Like { min, .. } = &mut conditions[0].value {
                *min = Some(floor);
            }
            conditions
        };
        let agrees = |def: &CrateDef, count: usize, what: &str| {
            let curve = lib.like_curve(&def.conditions[0].value, &none, &none, &[]);
            let shown: Vec<f64> = curve.alike.iter().take(count).copied().collect();
            assert_eq!(shown.len(), count, "{what}: a curve to tell by");
            // How alike each of the crate's rows is, unrounded.
            let rows_alike: Vec<f32> = match &lib.resolved(&def.conditions)[0].value {
                cratarr_rules::crates::Value::Within { alike, .. } => alike.to_vec(),
                v => panic!("{what}: not worked out: {v:?}"),
            };
            for t in 0..=100u8 {
                // A row the curve's rounding (to 0.1) puts across the threshold says nothing of the rule.
                if rows_alike.iter().any(|x| (f64::from(*x) - f64::from(t)).abs() < 0.05) {
                    continue;
                }
                let held = lib.select(&floored(def, t)).len();
                let counted = shown.iter().filter(|a| **a >= f64::from(t)).count();
                assert_eq!(counted, held, "{what}: at {t} the curve counts {counted}, the crate holds {held}: curve {shown:?}, crate {rows_alike:?}");
            }
        };
        // A record seed: the caller turns it into its songs, the other library's copy's among them.
        let record: Vec<String> = (1..=14).map(|t| format!("tr-{t}")).collect();
        agrees(&cratarr_rules::crates::like_crate("like:al-dots@8", "Sounds like Dots and Loops", record, 8), 8, "a record seed");
        agrees(&cratarr_rules::crates::like_crate("like:tr-3@8", "Sounds like Lo Boob Oscillator", vec!["tr-3".into()], 8), 8, "a track seed");
        let kept = cratarr_rules::crates::Value::Like { of: vec!["tr-3".into()], count: 8, min: None, own: None, mode: None, fresh: false, weights: Vec::new(), unlisted: false, records: false, avoid: Default::default() };
        let builders = CrateDef { id: "c-built".into(), name: "Like it".into(), conditions: vec![cratarr_rules::crates::Condition::new("like", false, kept)], off: Default::default() };
        agrees(&builders, 8, "the builder's Sounds like");
    }
}

#[cfg(test)]
mod order_tests {
    use super::*;

    fn row(entry: &str, name: Option<&str>, bpm: Option<u32>, plays: Option<u32>) -> PlaylistRow {
        PlaylistRow { entry: entry.into(), file: format!("{entry}.flac"), name: name.map(str::to_string), bpm, play_count: plays, ..Default::default() }
    }

    fn entries(rows: &[PlaylistRow]) -> Vec<&str> {
        rows.iter().map(|r| r.entry.as_str()).collect()
    }

    #[test]
    fn a_crate_sorts_as_the_pages_list_does() {
        let rows = || vec![row("a", Some("Track 10"), Some(120), Some(3)), row("b", Some("track 9"), None, None), row("c", None, Some(90), Some(3)), row("d", Some("Été"), Some(120), None)];
        let sorted = |by, down| {
            let mut r = rows();
            sort_rows(&mut r, by, down);
            entries(&r).iter().map(|e| e.to_string()).collect::<Vec<_>>()
        };
        assert_eq!(sorted(TrackOrderKey::Own, false), ["a", "b", "c", "d"]);
        assert_eq!(sorted(TrackOrderKey::Own, true), ["d", "c", "b", "a"]);
        // Names: case and accents aside, numbers as numbers; no title: the file's name ("c.flac").
        assert_eq!(sorted(TrackOrderKey::Title, false), ["c", "d", "b", "a"]);
        assert_eq!(sorted(TrackOrderKey::Title, true), ["a", "b", "d", "c"]);
        // Numbers by the one order rule (LK5): none last both ways; equals by artist, then title, then id, turned round too.
        assert_eq!(sorted(TrackOrderKey::Tempo, false), ["c", "d", "a", "b"]);
        assert_eq!(sorted(TrackOrderKey::Tempo, true), ["a", "d", "c", "b"]);
        // Plays: none is 0.
        assert_eq!(sorted(TrackOrderKey::Plays, true), ["a", "c", "b", "d"]);
    }

    #[test]
    fn names_compare_as_the_page_compares_them() {
        use std::cmp::Ordering::*;
        assert_eq!(natural("Track 9", "track 10"), Less);
        assert_eq!(natural("abc", "ABC"), Equal);
        assert_eq!(natural("Émile", "emile"), Equal);
        assert_eq!(natural("a02", "a2"), Equal);
        assert_eq!(natural("ab", "abc"), Less);
    }

    #[test]
    fn the_order_is_named_as_the_page_names_it() {
        let look: CrateLook = serde_json::from_value(serde_json::json!({ "order": "albumArtist", "down": true })).unwrap();
        assert_eq!((look.order, look.down), (TrackOrderKey::AlbumArtist, true));
        let look: CrateLook = serde_json::from_value(serde_json::json!({ "order": "lastPlayed" })).unwrap();
        assert_eq!((look.order, look.down), (TrackOrderKey::LastPlayed, false));
        assert_eq!(CrateLook::default().order, TrackOrderKey::Own, "as saved, for those asking no one's taste");
        let look: CrateLook = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(look.order, TrackOrderKey::BestMatch, "a crate opens on Best match");
        let look: CrateLook = serde_json::from_value(serde_json::json!({ "order": "bestMatch" })).unwrap();
        assert_eq!(look.order, TrackOrderKey::BestMatch);
    }

    #[test]
    fn best_match_puts_the_closest_to_the_taste_first_and_without_one_keeps_its_own_order() {
        let lines = || ["a", "b", "c", "d"].map(str::to_string).to_vec();
        let fit = |l: &str| match l {
            "a" => Some(0.2),
            "c" => Some(0.9),
            "d" => Some(0.5),
            _ => None,
        };
        assert_eq!(by_fit(lines(), fit, false), ["c", "d", "a", "b"], "nothing known of b: last");
        assert_eq!(by_fit(lines(), fit, true), ["b", "a", "d", "c"]);
        assert_eq!(by_fit(lines(), |_| None, false), ["a", "b", "c", "d"], "no taste: the list's own order");
    }
}

#[cfg(test)]
mod new_for_you_tests {
    use super::*;

    /// Albums newest first, by these album artists: `al-0` the newest.
    fn newest(artists: &[&str]) -> Vec<(String, String, bool)> {
        artists.iter().enumerate().map(|(i, a)| (format!("al-{i}"), a.to_string(), false)).collect()
    }

    /// New for you's picks of `albums`, read a page at a time as from the library, `heard` left out.
    fn walk(albums: &[(String, String, bool)], heard: &[&str]) -> Vec<String> {
        walk_without(albums, heard, &[])
    }

    /// As `walk`, these artists excluded everywhere (by id, 3a-3): each album's credited artists its line's names joined by " & "
    /// (the fixture's shorthand for a collaboration the files name each of), each `ar-` its name, marked out as the library's page
    /// marks it (`album_out`).
    fn walk_without(albums: &[(String, String, bool)], heard: &[&str], out: &[&str]) -> Vec<String> {
        let out: HashSet<String> = out.iter().map(|a| format!("ar-{}", a.to_lowercase())).collect();
        let marked: Vec<(String, String, bool, bool)> = albums
            .iter()
            .map(|(id, artist, compilation)| {
                let artists = artist.split(" & ").filter(|n| !n.trim().is_empty()).map(|n| cratarr_store::serve::api::ArtistRef { id: format!("ar-{}", n.trim().to_lowercase()), name: n.to_string() }).collect();
                let a = cratarr_store::serve::api::Album { id: id.clone(), artist: artist.clone(), artists, ..Default::default() };
                (id.clone(), artist.clone(), *compilation, album_out(&a, &out))
            })
            .collect();
        new_picks(|offset| Ok(marked.iter().skip(offset).take(NEW_PAGE).cloned().collect()), |id| Ok(heard.contains(&id))).unwrap()
    }

    #[test]
    fn an_album_by_an_artist_excluded_everywhere_is_left_out_and_counted_toward_no_one() {
        // Decision 0083: the album artist counts, by any credit; the next albums take their places.
        let artists = ["Air", "Bonobo", "Air & Beck", "Caribou"];
        assert_eq!(walk_without(&newest(&artists), &[], &["Air"]), ["al-1", "al-3"]);
        assert_eq!(walk_without(&newest(&artists), &[], &["beck"]), ["al-0", "al-1", "al-3"]);
        assert_eq!(walk_without(&newest(&artists), &[], &[]).len(), 4, "none excluded, none left out");
    }

    #[test]
    fn one_artists_ten_newest_give_three_of_theirs_then_the_next_artists() {
        let mut artists = vec!["The Avalanches"; 10];
        artists.extend(["Bonobo", "Caribou", "Bonobo"]);
        assert_eq!(walk(&newest(&artists), &[]), ["al-0", "al-1", "al-2", "al-10", "al-11", "al-12"]);
    }

    #[test]
    fn compilations_count_toward_no_artists_three() {
        // Five Various Artists compilations among the newest: all of them, each on its own.
        let mut albums = newest(&["Various Artists"; 5]);
        for a in &mut albums {
            a.2 = true;
        }
        albums.extend(newest(&["Bonobo"; 2]).into_iter().map(|(id, a, c)| (format!("{id}-b"), a, c)));
        assert_eq!(walk(&albums, &[]), ["al-0", "al-1", "al-2", "al-3", "al-4", "al-0-b", "al-1-b"]);
    }

    #[test]
    fn an_album_heard_five_percent_or_more_is_left_out() {
        // A 50-minute album: 2½ minutes heard is 5%; a second less is not.
        assert!(heard_share([(150, 1), (2850, 0)]));
        assert!(!heard_share([(149, 1), (2851, 0)]));
        assert!(heard_share([(75, 2), (2925, 0)]), "a track heard twice counts twice");
        assert!(!heard_share(Vec::<(u64, u32)>::new()) && !heard_share([(0, 3)]), "nothing to hear is not heard");
        // Left out, and not counted toward its artist's three.
        let artists = ["Air", "Air", "Air", "Air", "Air", "Moby"];
        assert_eq!(walk(&newest(&artists), &["al-0", "al-1"]), ["al-2", "al-3", "al-4", "al-5"]);
    }

    #[test]
    fn no_more_than_twelve() {
        let artists: Vec<String> = (0..30).map(|i| format!("Artist {i}")).collect();
        let picks = walk(&newest(&artists.iter().map(String::as_str).collect::<Vec<_>>()), &[]);
        assert_eq!(picks.len(), NEW_ALBUMS);
        assert_eq!(picks.last().map(String::as_str), Some("al-11"), "the twelve newest");
    }

    #[test]
    fn an_album_without_an_album_artist_counts_toward_no_one() {
        let artists = ["", "", "", "", " ", cratarr_store::serve::library::UNKNOWN_ARTIST, cratarr_store::serve::library::UNKNOWN_ARTIST, ""];
        assert_eq!(walk(&newest(&artists), &[]).len(), artists.len());
    }

    #[test]
    fn the_album_artist_is_matched_loosely() {
        let artists = ["The Avalanches", "the avalanches ", "THE AVALANCHES", "Avalanches", "Bonobo"];
        assert_eq!(walk(&newest(&artists), &[]), ["al-0", "al-1", "al-2", "al-4"]);
    }

    #[test]
    fn the_walk_reads_on_past_the_first_page_and_no_further_than_its_bound() {
        // The 90 newest by three artists: their nine, then three from the second page.
        let mut artists: Vec<String> = (0..90).map(|i| ["Air", "Bonobo", "Caribou"][i % 3].to_string()).collect();
        artists.extend((0..10).map(|i| format!("Artist {i}")));
        let picks = walk(&newest(&artists.iter().map(String::as_str).collect::<Vec<_>>()), &[]);
        assert_eq!(picks.len(), NEW_ALBUMS);
        assert_eq!(picks[9..].to_vec(), ["al-90", "al-91", "al-92"]);
        // One artist's newest further down than it reads: theirs alone.
        let mut artists = vec!["Air".to_string(); NEW_FURTHEST + 20];
        artists.extend((0..10).map(|i| format!("Artist {i}")));
        assert_eq!(walk(&newest(&artists.iter().map(String::as_str).collect::<Vec<_>>()), &[]), ["al-0", "al-1", "al-2"]);
    }
}

#[cfg(test)]
mod shared_alike_tests {
    use super::*;

    /// The shared similarity library is never another file list's (batch 7's proof, 2026-11-26: a crate's rows panicked at
    /// `Alike::fit`, "the len is 12 but the index is 12", under load). It was kept by the address of the files' `Arc` alone: a list
    /// let go and a longer one made at the same address (the allocator hands an `Arc`'s box of one size straight back) found the old
    /// one's library. Red first: a longer list made after the first is let go gets the first one's library.
    #[test]
    fn a_new_file_list_never_gets_another_lists_library() {
        let facts = |n: usize| Arc::new((0..n).map(|i| cratarr_rules::crates::Facts { rel: format!("A/{i}.flac"), ..Default::default() }).collect::<Vec<_>>());
        let members = HashMap::new();
        for _ in 0..50 {
            let first = facts(12);
            assert_eq!(shared_alike(&first, None, &members).tracks().len(), 12);
            drop(first);
            let longer = facts(13);
            assert_eq!(shared_alike(&longer, None, &members).tracks().len(), 13, "a longer list made after the first was let go: its own library");
        }
    }
}

/// SCENARIOS-0181.11: a crate's selection and ordering are whole-library work: they run on the blocking pool, and the async worker
/// only awaits them (as ST1c2 moved the stores' calls).
pub(crate) async fn off_the_workers<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, ToggleError> {
    cratarr_core::run::spawn_blocking(work).await.map_err(|e| ToggleError::Upstream(anyhow::anyhow!("{e}")))
}

/// SCENARIOS-0181.2 (red first): what joins a crate ask in flight, by hand.
#[cfg(test)]
mod joining {
    use super::*;

    #[test]
    fn what_joins_a_crate_ask_in_flight() {
        let look = CrateLook::default();
        let off = CrateLook { without: vec!["cratarr/1".into()], ..CrateLook::default() };
        let key = |account: &str, id: &str, offset: usize, limit: usize, look: &CrateLook| {
            CrateService::crate_rows_key(Some(account), &cratarr_domain::ids::CrateId::from_raw(id), Some("cratarr"), offset, limit, look)
        };
        let first = key("ann", "like:list:pl-1", 0, 10, &look);
        let rows: [(&str, String, bool); 6] = [
            ("A, C, Q", key("ann", "like:list:pl-1", 0, 10, &look), true),
            ("another offset", key("ann", "like:list:pl-1", 10, 10, &look), false),
            ("another limit", key("ann", "like:list:pl-1", 0, 50, &look), false),
            ("another without", key("ann", "like:list:pl-1", 0, 10, &off), false),
            ("B, another account", key("bob", "like:list:pl-1", 0, 10, &look), false),
            ("another crate", key("ann", "like:list:pl-2", 0, 10, &look), false),
        ];
        for (row, k, joins) in rows {
            assert_eq!(k == first, joins, "{row}");
        }
        assert_ne!(CrateService::crate_rows_key(None, &cratarr_domain::ids::CrateId::from_raw("c"), None, 0, 10, &look), CrateService::crate_rows_key(Some(""), &cratarr_domain::ids::CrateId::from_raw("c"), None, 0, 10, &look), "no account is not an empty one");
    }

    /// 0181.11 (red first): a stand-in selection waits on a latch that only a light route's task lets go; on a one-worker runtime the
    /// light route answers meanwhile. And the crate's page runs its selection through the seam (read from the source).
    #[test]
    fn a_crates_selection_never_holds_an_async_worker() {
        let one_worker = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        one_worker.block_on(async {
            let (let_go, latch) = std::sync::mpsc::channel::<()>();
            let light = tokio::spawn(async move {
                let_go.send(()).ok();
                "answered"
            });
            let selected = off_the_workers(move || latch.recv_timeout(std::time::Duration::from_secs(2)).is_ok()).await.unwrap();
            assert!(selected, "the light route answered while the selection ran");
            assert_eq!(light.await.unwrap(), "answered");
        });
        let src = cratarr_test_utils::code::production(include_str!("crates.rs"));
        let page = &src[src.find("async fn crate_page_saying(").unwrap()..];
        let page = &page[..page.find("\n    }\n").unwrap()];
        // The selection is called inside the seam's closure: after it opens, never before it on the worker.
        let (off, selected) = (page.find("off_the_workers(move ||"), page.find("lib.select_saying("));
        assert!(off.is_some() && selected.is_some_and(|s| Some(s) > off), "not called on the worker:\n{page}");
    }
}
