//! The Filter sheet's engine (decision 0061): a filter is a crate's conditions, unsaved, on the list in view. One
//! question for every list: given the conditions and what the list is, which of its items pass, how many of how many,
//! and the axes with their values and counts in this list (the sheet's chips, most common first; the ranges' span; the
//! tempo spread). Items that hold tracks (the Library's albums, the playlists) are tested with each condition's
//! quantifier, any or all of their tracks (`crates::passes`); in a list of tracks each track is an item of one.

use cratarr_domain::ids::FolderKey;
use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use cratarr_rules::lists;

use super::App;
use cratarr_store::app::error::ToggleError;
use cratarr_rules::{crates::Condition, crates::Facts, crates::Value};

/// What the list in view is.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, rename = "FilterList"))]
pub enum List {
    /// The Library's albums on the server asked for, of the libraries switched on (`without`).
    Library,
    /// The Playlists page's list: the account's own playlists and those shared with it.
    Playlists,
    /// A playlist's tracks.
    Playlist { id: String },
    /// A crate's tracks as it is looked at: its toggles as given, else as saved; `without` from the request.
    Crate {
        id: String,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        favourites: Option<cratarr_rules::crates::Favourites>,
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        favourite_albums: Option<cratarr_rules::crates::Favourites>,
    },
    /// An album's tracks, or an artist's, on their own server.
    Album { source: String, id: String },
    Artist { source: String, name: String },
    /// A label's records (0.19.2: a label's panel, a funnel per list), `la-<n>`: its records had (`had`), else those not had, as
    /// its page lists them for the libraries switched on (`without`); each judged on its own facts and its files' (`record_facts`).
    Label { id: String, had: bool },
    /// An artist's records on `source` (0.19.2: an artist's panel, a funnel per list), as their page lists them for the libraries
    /// switched on (`without`): their own, else (`appears`) those they appear on; each judged as the Library's records are.
    #[serde(rename = "artist_records")]
    ArtistRecords { source: String, name: String, appears: bool },
    /// An artist's records Cratarr's library lacks, by their id (`ar-<n>`), else their name, as their page asks: the stored lists
    /// (no source asked), the versions of one title, kind and date one card (`discover::folded`), as their page lists them; each
    /// judged on its own facts, and its files' where a record holds it (`record_facts`).
    #[serde(rename = "artist_missing")]
    ArtistMissing { artist: String },
}

#[derive(Debug, Clone, Deserialize)]
pub struct Request {
    #[serde(default)]
    pub conditions: Vec<cratarr_rules::crates::Condition>,
    pub list: List,
    /// The libraries switched off (`source/library` keys): the Library's albums and a crate's tracks leave theirs out;
    /// a playlist, an album, an artist and the playlists are what they hold.
    #[serde(default)]
    pub without: Vec<String>,
    /// The list's own switches that are on, its kind's in the one table (`kind_of`, shared/lists.json); one the list has not is
    /// refused.
    #[serde(default)]
    pub switches: Vec<String>,
    /// What keeps each item out too (`Filtered::blocked`; decision 0095, amended 2026-11-02), asked when what the page
    /// shows is empty. Not for a crate: its rows say it (`CrateLook::explain`).
    #[serde(default)]
    pub explain: bool,
    /// Where on the page it was asked (the page's own name for a list, the Filter sheet): a newer ask from the same place stops
    /// this one (FB1). None: it stops none, and none stops it.
    #[serde(default)]
    pub place: Option<String>,
}

/// The kind of a list (SCENARIOS-DC1b LK1): its switches and their words are the rules' one table's (`lists::kind`), each with one
/// meaning, worked out here per list beside its conditions (the filter API, 2026-10-29):
/// - the records: Favourites only, the album hearted; Unplayed only, no track of it played; 4 stars and up, the album's own stars
///   (each record under every type it has: 0.13, the owner, the types as layers, no ranking);
/// - the playlists: Favourites only, the playlist hearted; Mine only, the account's own;
/// - every list of tracks (a playlist's, a crate's, an album's, an artist's: LK2's "every list of a kind gets its kind's filter"):
///   Favourites only, the track hearted; Unplayed only, the track never played; Hide missing tracks, rows without a file left out.
///
/// Played is the plays log's, the asking account's (`uses_of`), everywhere. A switch only the device answers is never the server's.
pub fn kind_of(list: &List) -> &'static lists::Kind {
    let name = match list {
        List::Library | List::Label { .. } | List::ArtistRecords { .. } | List::ArtistMissing { .. } => "record",
        List::Playlists => "playlist",
        List::Playlist { .. } | List::Crate { .. } | List::Album { .. } | List::Artist { .. } => "track",
    };
    lists::kind(name).expect("every list's kind is in the one table")
}

/// What a list's items are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(rename = "FilterItems"))]
#[serde(rename_all = "lowercase")]
pub enum Items {
    Albums,
    Playlists,
    Tracks,
}

/// The answer: the items that pass by their keys (an album's id, a playlist's id, a track row's `entry`; none for a
/// crate, whose rows come filtered: `CrateLook::filter`), how many pass of how many, and the list's axes and tempo
/// spread, over all its items (what there is to choose from), not only those that pass.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct Filtered {
    pub source: String,
    pub items: Items,
    pub keys: Vec<String>,
    pub passed: usize,
    pub total: usize,
    pub axes: Vec<cratarr_rules::crates::AxisView>,
    pub tempo: cratarr_rules::crates::TempoBands,
    /// A list of tracks' profile (the owner, 2026-10-23), over all its tracks; none for albums and playlists.
    pub profile: Option<cratarr_rules::crates::Profile>,
    /// What left everything out, when nothing passes (decision 0095): each condition and switch of the filter, the
    /// Library's libraries switched off. None while something passes, or when nothing would with every cause lifted.
    pub reasons: Vec<cratarr_rules::crates::Reason>,
    /// How many would pass with every cause lifted; `total` while something passes.
    pub all_back: usize,
    /// What keeps each item out, by its key, when asked (`Request::explain`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub blocked: Option<cratarr_rules::crates::Blocked>,
}

/// A line's facts; none for a line the catalogue has no file for (a missing one, or switched off).
fn facts_of<'a>(by_line: &HashMap<&str, &'a Facts>, none: &'a Facts, line: Option<&str>) -> &'a Facts {
    line.and_then(|l| by_line.get(l).copied()).unwrap_or(none)
}

/// Works a filter out on a list (`want`: the server, else the first connected; an album's or an artist's own), each
/// item judged once (`crates::Verdicts`, decision 0095 amended 2026-11-02): by the exact set of causes failing it. When
/// nothing passes, or `explain` asks, the list is judged from every library too, so what only the libraries switched
/// off hold is judged with them as one more cause; the reasons, what lifting each brings back, all there would be with
/// every cause lifted, and what keeps each item out are all read from those verdicts.
pub async fn filter(app: &Arc<App>, want: Option<&str>, r: Request, acting: &cratarr_core::serve::who::Acting) -> Result<Filtered, ToggleError> {
    let causes = Causes::of(&r)?;
    // An account's builds one at a time; a newer ask from this place stops this one at its next stage (FB1-FB3). Held to the end.
    let build = app.builds.begin(acting.account().map(|a| a.as_str()), r.place.as_deref()).await?;
    let stop = build.stop();
    let drawn_off = matches!(r.list, List::Library) && !r.without.is_empty();
    let (mut answer, mut verdicts) = work_out(app, want, &r, &causes, true, r.explain || drawn_off, stop, acting).await?;
    let mut named = causes.named.clone();
    if drawn_off && (answer.passed == 0 || r.explain) {
        let mine: Vec<String> = r.without.iter().filter(|k| k.starts_with(&format!("{}/", answer.source))).cloned().collect();
        if !mine.is_empty() {
            let bit = cratarr_rules::crates::cause_bit(named.len());
            named.push(cratarr_rules::crates::Reason::libraries_off(&mine, 0).into());
            stop.reached("drawn off").await?;
            let (every, judged) = work_out(app, want, &Request { without: Vec::new(), ..r.clone() }, &causes, false, true, stop, acting).await?;
            verdicts.add_off(&answer.keys, &judged, &every.keys, bit);
        }
    }
    if r.explain && !matches!(r.list, List::Crate { .. }) {
        answer.blocked = Some(verdicts.blocked(named.clone()));
    }
    answer.all_back = answer.total;
    if answer.passed == 0 {
        answer.reasons = verdicts.reasons(&named);
        answer.all_back = verdicts.all();
    }
    Ok(answer)
}

/// The filter's causes on a list (decision 0095), as the verdicts' bits number them: each condition that is on and
/// asks something, then each switch that is on (the libraries switched off are one more, last: `filter` adds it).
#[derive(Clone)]
struct Causes {
    named: Vec<cratarr_rules::crates::BlockCause>,
    /// Each bit, as the request has its conditions that ask something (`Condition::complete`); 0 for one that is off.
    conditions: Vec<u64>,
    switches: Vec<String>,
}

impl Causes {
    fn of(r: &Request) -> Result<Self, ToggleError> {
        let mut named: Vec<cratarr_rules::crates::BlockCause> = Vec::new();
        let mut conditions = Vec::new();
        for c in r.conditions.iter().filter(|c| c.complete()) {
            conditions.push(match c.enabled {
                true => {
                    named.push(cratarr_rules::crates::Reason::new(cratarr_rules::crates::Why::Filter, Some(c.axis.clone()), cratarr_rules::crates::axis_label(&c.axis).unwrap_or(c.axis.as_str()), 0).into());
                    cratarr_rules::crates::cause_bit(named.len() - 1)
                }
                false => 0,
            });
        }
        let kind = kind_of(&r.list);
        named.extend(r.switches.iter().map(|k| cratarr_rules::crates::Reason::new(cratarr_rules::crates::Why::Filter, Some(k.clone()), lists::switch_word(kind, k).unwrap_or(k), 0).into()));
        // One bit is kept for the libraries switched off.
        if named.len() >= cratarr_rules::crates::MAX_CAUSES {
            return Err(ToggleError::Refused(format!("A filter asks {} things at most.", cratarr_rules::crates::MAX_CAUSES - 1)));
        }
        Ok(Self { named, conditions, switches: r.switches.clone() })
    }

    /// A switch's bit; 0 while it is off.
    fn switch(&self, k: &str) -> u64 {
        let first = self.named.len() - self.switches.len();
        self.switches.iter().position(|s| s == k).map_or(0, |j| cratarr_rules::crates::cause_bit(first + j))
    }
}

/// The bits of the conditions an item's tracks fail (each condition with its bit).
fn fails(tracks: &[&Facts], conditions: &[(Condition, u64)], w: &cratarr_rules::crates::World) -> u64 {
    conditions.iter().filter(|(c, _)| !cratarr_rules::crates::passes(tracks, std::slice::from_ref(c), w)).fold(0, |set, (_, bit)| set | bit)
}

/// The filter's answer on a list (its axes, tempo spread and profile counted when `full`), and the verdict on each of
/// its items (their keys kept with `keys`).
/// `stop`: its build's, read at each stage (FB1-FB3).
#[allow(clippy::too_many_arguments)]
async fn work_out(app: &Arc<App>, want: Option<&str>, r: &Request, causes: &Causes, full: bool, keys: bool, stop: &cratarr_core::run::builds::Stop, acting: &cratarr_core::serve::who::Acting) -> Result<(Filtered, cratarr_rules::crates::Verdicts), ToggleError> {
    if let Some(c) = r.conditions.iter().find(|c| !cratarr_rules::crates::is_axis(&c.axis)) {
        return Err(ToggleError::Refused(format!("Unknown axis: {}.", c.axis)));
    }
    // The one table refuses a switch the list's kind has not (filter.rs:212-218, as before), the device's own too.
    let kind = kind_of(&r.list);
    if let Some(k) = r.switches.iter().find(|k| !lists::server_switches(kind).any(|s| s.key == k.as_str())) {
        return Err(ToggleError::Refused(format!("Unknown switch: {k}.")));
    }
    let on = |k: &str| r.switches.iter().any(|s| s == k);
    // Rows that ask nothing yet are left out: not sent on, not read for (Condition::complete).
    let asked: Vec<Condition> = r.conditions.iter().filter(|c| c.complete()).cloned().collect();
    // A switch on hearts asks for them to be read, as a condition on them would: an album's, a track's.
    let hearts = match &r.list {
        List::Library | List::Label { .. } | List::ArtistRecords { .. } | List::ArtistMissing { .. } if on("favourites") => {
            Some(Condition::new("favourite_album", false, Value::Yes))
        }
        List::Playlist { .. } | List::Crate { .. } | List::Album { .. } | List::Artist { .. } if on("favourites") => Some(Condition::new("favourite", false, Value::Yes)),
        List::Library
        | List::Label { .. }
        | List::ArtistRecords { .. }
        | List::ArtistMissing { .. }
        | List::Playlists
        | List::Playlist { .. }
        | List::Crate { .. }
        | List::Album { .. }
        | List::Artist { .. } => None,
    };
    let want = list_source(&r.list, want);
    // A crate's own conditions, worked out on the same reading of the library as the filter's.
    // Its own rows too (CU19), which the switch then narrows (SCENARIOS-DC1b CU20.2: the Filter sheet agrees with every reader).
    let (shown, rows) = match &r.list {
        List::Crate { id, favourites, favourite_albums } => {
            let look = cratarr_crates::app::crates::CrateLook { favourites: *favourites, favourite_albums: *favourite_albums, ..Default::default() };
            app.crates.crate_shown_with_rows(&cratarr_domain::ids::CrateId::from_raw(id.as_str()), &look, acting).await?
        }
        _ => (Vec::new(), Vec::new()),
    };
    let all: Vec<Condition> = shown.iter().chain(&asked).chain(hearts.iter()).cloned().collect();
    // A crate's switch as any list's, Home's too (CU19, CR3: the every-library exception went).
    let drawn = match &r.list {
        List::Crate { .. } | List::Library | List::Artist { .. } | List::Label { .. } | List::ArtistRecords { .. } | List::ArtistMissing { .. } => true,
        _ => false,
    };
    let lib = app.crates.crate_library_rows(&all, want, if drawn { &r.without } else { &[] }, &rows, Some(stop), acting).await?;
    // The lists of records, read as the Library's.
    let records = |which| held_records(app, which, &lib.source, &r.without, on("topRated"), acting);
    // What the list holds, read here; it is worked out below, off the async workers (SCENARIOS-S3 (d), S4.3).
    let held = match &r.list {
        // A crate's selection: the whole library's, S3.4's to keep (its kept selection), made here as before.
        List::Crate { .. } => Held::Crate(lib.select(&shown)),
        List::Playlist { id } => {
            // The lines that show under the account's switch, as its list (LC11).
            let (rows, led) = app.playlists.shown_entries(id, acting).await?;
            Held::Playlist { rows, led }
        }
        List::Playlists => Held::Playlists {
            lists: app.playlists.snapshot(acting).await?,
            hearted: match on("favourites") {
                true => Some(app.playlists.favorites(Some(&lib.source), acting).await?.into_iter().filter(|(_, on)| *on).map(|(n, _)| n).collect()),
                false => None,
            },
            mine: match on("mine") {
                true => Some(app.playlists.own_playlist_names(acting).await?.into_iter().collect()),
                false => None,
            },
        },
        List::Album { source, id } => {
            let viewed = app.playing.album_view(source, id, acting).await.map(|v| v.rows);
            let none = viewed.is_err() && not_had(app, source, id).await;
            let rows = or_none(viewed, none)?;
            Held::Rows(row_lines(app, source, rows).await)
        }
        List::Artist { source, name } => {
            let rows = app.playing.artist_view(source, name, None, &r.without, acting).await?.rows;
            Held::Rows(row_lines(app, source, rows).await)
        }
        List::Library => records(Records::Library).await?,
        List::Label { id, had } => records(Records::Label { id, had: *had }).await?,
        List::ArtistRecords { source, name, appears } => records(Records::Artist { source, name, appears: *appears }).await?,
        List::ArtistMissing { artist } => records(Records::Missing { artist }).await?,
    };
    let names = if full { app.playlists.own_playlist_names(acting).await? } else { Vec::new() };
    stop.reached("held").await?;
    let (r, causes, stop) = (r.clone(), causes.clone(), stop.clone());
    off_the_workers(move || judged(&lib, &r, &causes, kind, &asked, hearts, held, &names, full, keys, &stop)).await
}

/// A list of records, read as the Library's (`held_records`): the Library's own, a label's (had or not), an artist's (their
/// own or those they appear on), an artist's records Cratarr's library lacks.
enum Records<'a> {
    Library,
    Label { id: &'a str, had: bool },
    Artist { source: &'a str, name: &'a str, appears: bool },
    Missing { artist: &'a str },
}

/// What a list of records holds: its records as listed, Cratarr's own songs' albums on `library` (the library's source), and
/// the albums' stars where 4 stars and up asks (`top_rated`).
async fn held_records(app: &Arc<App>, which: Records<'_>, library: &str, without: &[String], top_rated: bool, acting: &cratarr_core::serve::who::Acting) -> Result<Held, ToggleError> {
    let album_of = own_album_of(app.served.clone(), library).await;
    Ok(match which {
        Records::Library => {
            let (listed, _) = library_albums(app, library, without, acting).await;
            Held::Library { listed, album_of, stars: album_stars(app, library, top_rated, acting).await? }
        }
        Records::Label { id, had } => {
            let rows = label_rows(app, id, had, without).await?;
            Held::Label { rows, album_of, stars: album_stars(app, library, top_rated, acting).await? }
        }
        // An artist's records: the Library's, of those their page shows (`artist_view`'s cards, editions one card), judged as the
        // Library's are.
        Records::Artist { source, name, appears } => {
            let view = app.playing.artist_view(source, name, None, without, acting).await?;
            let cards: Vec<String> = (if appears { view.appears_on } else { view.albums }).into_iter().map(|a| a.id).collect();
            let (listed, _) = library_albums(app, library, without, acting).await;
            Held::Library { listed: on_cards(listed, &cards), album_of, stars: album_stars(app, library, top_rated, acting).await? }
        }
        Records::Missing { artist } => {
            let rows = missing_rows(app, artist).await?;
            Held::Label { rows, album_of, stars: album_stars(app, library, top_rated, acting).await? }
        }
    })
}

/// 4 stars and up (`top_rated`): the albums' own stars on `library`, as the account sees each album; else none read.
async fn album_stars(app: &Arc<App>, library: &str, top_rated: bool, acting: &cratarr_core::serve::who::Acting) -> Result<Option<std::collections::BTreeMap<String, cratarr_store::source::AlbumUse>>, ToggleError> {
    if !top_rated {
        return Ok(None);
    }
    let stars = app.playing.album_uses(library, acting).await.map_err(|_| ToggleError::CannotPlay("The albums' stars could not be read.".into()))?;
    Ok(Some(stars))
}

/// What a list holds, as the filter reads it before working it out (`judged`, off the async workers).
enum Held {
    /// A crate's lines, as its conditions select them.
    Crate(Vec<String>),
    /// A playlist's lines that show, and the line each plays.
    Playlist { rows: Vec<String>, led: Vec<String> },
    /// The playlists with their lines, the hearted ones and one's own, where a switch asks.
    Playlists { lists: Vec<(String, Vec<String>, usize)>, hearted: Option<std::collections::HashSet<String>>, mine: Option<std::collections::HashSet<String>> },
    /// An album's or an artist's rows by their `entry`, each with its file's line.
    Rows(Vec<(String, Option<String>)>),
    /// The Library's records as listed, Cratarr's own songs' albums, and the albums' stars where 4 stars and up asks.
    Library { listed: Vec<Listed>, album_of: HashMap<String, String>, stars: Option<std::collections::BTreeMap<String, cratarr_store::source::AlbumUse>> },
    /// Records as their page lists them, each read into its key and own facts: a label's (`List::Label`, `label_item`), an artist's
    /// not had (`List::ArtistMissing`, `missing_item`); their records' files by `album_of`, as the Library's.
    Label { rows: Vec<LabelItem>, album_of: HashMap<String, String>, stars: Option<std::collections::BTreeMap<String, cratarr_store::source::AlbumUse>> },
}

/// How many items are judged between two looks at the build's stop (FB3): a look is one atomic read, so a stopped build ends within
/// moments and the looks cost nothing.
const JUDGE_STEP: usize = 4096;

/// `f` on the blocking pool, its answer back.
async fn off_the_workers<T: Send + 'static>(f: impl FnOnce() -> Result<T, ToggleError> + Send + 'static) -> Result<T, ToggleError> {
    cratarr_core::run::spawn_blocking(f).await.map_err(|e| ToggleError::from(anyhow::anyhow!("{e}")))?
}

/// The filter worked out on what the list holds (`work_out`'s, on the blocking pool): each item judged, and with `full` the axes, the
/// tempo spread and the profile counted.
#[allow(clippy::too_many_arguments)]
fn judged(lib: &cratarr_crates::app::crates::CrateLibrary, r: &Request, causes: &Causes, kind: &'static lists::Kind, asked: &[Condition], hearts: Option<Condition>, held: Held, names: &[String], full: bool, keys: bool, stop: &cratarr_core::run::builds::Stop) -> Result<(Filtered, cratarr_rules::crates::Verdicts), ToggleError> {
    let bit = |k: &str| causes.switch(k);
    let by_line = cratarr_rules::crates::by_line(lib.files());
    let none = Facts::default();
    let uses = lib.uses();
    // A track of a list of tracks, with its kind's switches (Unplayed only, Hide missing tracks) as a playlist's row has them, by the
    // one engine (LK4).
    let track_switched = |f: &Facts| {
        switched(kind, &r.switches, &bit, |k| match k {
            "unplayed" => Some(cratarr_rules::crates::never_played(f, uses)),
            "missing" => Some(f.rel.is_empty()),
            _ => None,
        })
    };
    let one = |key: String, line: Option<&str>| {
        let f = facts_of(&by_line, &none, line);
        Item::of(key, vec![f], track_switched(f))
    };
    // A heart's switch is its condition (read above): the album's for an album, the track's for a track.
    let w = lib.world();
    let conditions: Vec<(Condition, u64)> =
        lib.resolved(asked).into_iter().zip(causes.conditions.iter().copied()).chain(hearts.map(|h| (h, bit("favourites")))).collect();
    // The Library's records are weighed on their types by the record (0.10): its Type rows apart, on each record's
    // types as listed (Classical among them; 0.13: every one, the layers joined as `crates::types_hold` joins them).
    let (kind_rows, conditions): (Vec<(Condition, u64)>, Vec<(Condition, u64)>) = match r.list {
        List::Library | List::Label { .. } | List::ArtistRecords { .. } | List::ArtistMissing { .. } => conditions.into_iter().partition(|(c, _)| c.axis == "type"),
        _ => (Vec::new(), conditions),
    };
    let mut record_kinds: Option<Vec<Vec<String>>> = None;
    // A label's records' facts, built here (`record_facts`) and lent to their items.
    let label_facts: Vec<Vec<Facts>>;
    let (items, grouped): (Items, Vec<Item>) = match held {
        Held::Crate(lines) => (Items::Tracks, lines.iter().map(|l| one(String::new(), Some(l.as_str()))).collect()),
        Held::Playlist { rows, led } => {
            let row = |(l, at): (&String, &String)| {
                let f = facts_of(&by_line, &none, Some(at.as_str()));
                Item::of(l.clone(), vec![f], track_switched(f))
            };
            (Items::Tracks, rows.iter().zip(&led).map(row).collect())
        }
        Held::Playlists { lists, hearted, mine } => {
            let of = |lines: &[String]| lines.iter().map(|l| facts_of(&by_line, &none, Some(l.as_str()))).collect();
            let item = |(id, lines, _): (String, Vec<String>, usize)| {
                let set = switched(kind, &r.switches, &bit, |k| match k {
                    "favourites" => hearted.as_ref().map(|h| h.contains(&id)),
                    "mine" => mine.as_ref().map(|m| m.contains(&id)),
                    _ => None,
                });
                Item::of(id, of(&lines), set)
            };
            (Items::Playlists, lists.into_iter().map(item).collect())
        }
        Held::Rows(rows) => (Items::Tracks, rows.into_iter().map(|(e, l)| one(e, l.as_deref())).collect()),
        Held::Library { listed, album_of, stars } => {
            // Cratarr's own albums by their own tracks, wherever their files are (2026-10-29, the owner's "Stellar -
            // Tunnel": two copies in two artists' folders, so the album's folder was the library's root, and the
            // filter found none of its files and left it out of every answer, negated ones too).
            let own = by_album(lib.files(), &album_of);
            // Another server's albums by their folder: its tracks are the files whose lines are in its folder's.
            cratarr_core::run::noted("filter albums");
            let mut by_dir: HashMap<&str, Vec<&Facts>> = HashMap::new();
            for f in lib.files() {
                for line in f.every_line() {
                    let tracks = by_dir.entry(line.rsplit_once('/').map_or("", |(d, _)| d)).or_default();
                    if !tracks.last().is_some_and(|t| std::ptr::eq(*t, f)) {
                        tracks.push(f);
                    }
                }
            }
            let tracks_of = |a: &Listed| match own.get(&a.id) {
                Some(files) => files.clone(),
                None => a.dir.as_ref().and_then(|d| by_dir.get(d.as_str()).cloned()).unwrap_or_default(),
            };
            let rated = |id: &str| stars.as_ref().is_none_or(|s| s.get(id).is_some_and(|u| u.rating >= TOP_RATED));
            let albums: Vec<AlbumItem> = listed.iter().map(|a| AlbumItem { id: a.id.clone(), tracks: tracks_of(a), rated: rated(&a.id) }).collect();
            // The Library's records (LK9: the artists list went), each switch judged by the one engine (LK4).
            let kinds: Vec<Vec<String>> = listed.iter().map(|a| a.kinds.clone()).collect();
            let items = albums
                .iter()
                .zip(&kinds)
                .map(|(a, k)| {
                    let switches = switched(kind, &r.switches, &bit, |key| match key {
                        "topRated" => Some(a.rated),
                        "unplayed" => Some(a.tracks.iter().all(|f| cratarr_rules::crates::never_played(f, uses))),
                        _ => None,
                    });
                    let set = switches | kinds_fail(&kind_rows, k);
                    Item::of(a.id.clone(), a.tracks.clone(), set)
                })
                .collect();
            record_kinds = Some(kinds);
            (Items::Albums, items)
        }
        Held::Label { rows, album_of, stars } => {
            // Its records' files by their record, Cratarr's own; a record not had has none and answers from its own facts.
            let own = by_album(lib.files(), &album_of);
            let none: Vec<&Facts> = Vec::new();
            label_facts = rows
                .iter()
                .map(|row| cratarr_rules::crates::record_facts(&row.own, row.record.as_ref().and_then(|id| own.get(id)).unwrap_or(&none)))
                .collect();
            let rated = |row: &LabelItem| stars.as_ref().is_none_or(|s| row.record.as_ref().and_then(|id| s.get(id)).is_some_and(|u| u.rating >= TOP_RATED));
            let items = rows
                .iter()
                .zip(&label_facts)
                .map(|(row, facts)| {
                    let tracks: Vec<&Facts> = facts.iter().collect();
                    let switches = switched(kind, &r.switches, &bit, |key| match key {
                        "topRated" => Some(rated(row)),
                        "unplayed" => Some(tracks.iter().all(|f| cratarr_rules::crates::never_played(f, uses))),
                        _ => None,
                    });
                    let set = switches | kinds_fail(&kind_rows, &row.kinds);
                    Item::of(row.key.clone(), tracks, set)
                })
                .collect();
            record_kinds = Some(rows.iter().map(|row| row.kinds.clone()).collect());
            (Items::Albums, items)
        }
    };
    let mut verdicts = cratarr_rules::crates::Verdicts::new(keys);
    let mut keys: Vec<String> = Vec::new();
    // Each item's causes, for the axes' disjunctive counts.
    let mut sets: Vec<u64> = Vec::with_capacity(grouped.len());
    cratarr_core::run::noted("filter judged");
    for (n, i) in grouped.iter().enumerate() {
        // A newer ask from its place stops it here (FB3).
        if n % JUDGE_STEP == 0 {
            stop.at("judged")?;
        }
        let set = i.set(&conditions, &w);
        sets.push(set);
        if set == 0 {
            keys.push(i.key.clone());
        }
        verdicts.judge(set, || i.key.clone());
    }
    let (source, total, passed) = (lib.source.clone(), grouped.len(), verdicts.passed);
    if !full {
        let answer = Filtered { source, items, keys, passed, total, axes: Vec::new(), tempo: Default::default(), profile: None, reasons: Vec::new(), all_back: 0, blocked: None };
        return Ok((answer, verdicts));
    }
    stop.at("axes")?;
    let tracks: Vec<&[&Facts]> = grouped.iter().map(|i| i.tracks.as_slice()).collect();
    cratarr_core::run::noted("filter axes");
    let bits: Vec<(&str, u64)> = conditions.iter().chain(&kind_rows).map(|(c, bit)| (c.axis.as_str(), *bit)).collect();
    let axes = filter_axes(lib, &tracks, record_kinds.as_deref(), &sets, &bits, names);
    let tempo = cratarr_rules::crates::tempo_bands(tracks.iter().flat_map(|t| t.iter().map(|f| f.bpm)));
    let profile = (items == Items::Tracks).then(|| {
        let mine: Vec<&Facts> = tracks.iter().flat_map(|t| t.iter().copied()).filter(|f| !f.rel.is_empty()).collect();
        let library: Vec<&Facts> = lib.files().collect();
        cratarr_rules::crates::profile(&mine, &library)
    });
    // A crate's rows are paged on the server: they come filtered there, so its thousands of lines are not sent here.
    let keys = if matches!(r.list, List::Crate { .. }) { Vec::new() } else { keys };
    let answer = Filtered { source, items, keys, passed, total, axes, tempo, profile, reasons: Vec::new(), all_back: 0, blocked: None };
    Ok((answer, verdicts))
}

/// The Filter sheet's axes over a list's items (decision 0061, amended by the owner 2026-12-11: as disjunctive facets, each axis
/// counted over the items its other conditions hold, `rules::recount`); the Library's Type axis counts records by their types (a
/// record under each it has: the counts overlap).
fn filter_axes(lib: &cratarr_crates::app::crates::CrateLibrary, tracks: &[&[&Facts]], kinds: Option<&[Vec<String>]>, sets: &[u64], bits: &[(&str, u64)], names: &[String]) -> Vec<cratarr_rules::crates::AxisView> {
    let now = cratarr_store::app::moment::now_secs();
    let count = |at: &[usize]| {
        let some: Vec<&[&Facts]> = at.iter().map(|&i| tracks[i]).collect();
        let mut axes = cratarr_rules::crates::list_axes(&some, names, Some(lib.membership()), lib.uses(), now);
        if let Some(kinds) = kinds
            && let Some(axis) = axes.iter_mut().find(|a| a.key == "type")
        {
            kind_axis(axis, &at.iter().map(|&i| kinds[i].clone()).collect::<Vec<_>>());
        }
        axes
    };
    let all: Vec<usize> = (0..tracks.len()).collect();
    cratarr_rules::crates::recount(count(&all), sets, bits, count)
}

/// A label's record as its list is judged (`List::Label`): its key as the page keys its row (lib/missingRows `rowKey`), its own
/// facts as its row says them (`label_item`), the record that holds it, and its types (the Type rows judge a record by them, as the
/// Library's).
struct LabelItem {
    key: String,
    own: Facts,
    record: Option<String>,
    kinds: Vec<String>,
}

/// A label's row as its list judges it, on the label `label` (`la-<n>`) named `name`: what its row says of it, its own facts.
fn label_item(row: &cratarr_records::app::labels::LabelEntry, label: &str, name: &str) -> LabelItem {
    use cratarr_rules::crates::word_list;
    let kinds: Vec<String> = row.kind.iter().cloned().collect();
    let credit = || Some(row.artist.as_str()).filter(|a| !a.is_empty());
    let own = Facts {
        year: row.year.map(f64::from),
        release_types: word_list(&kinds),
        labels: word_list([name]),
        label_ids: word_list([label]),
        artists: word_list(credit()),
        credit_names: word_list(credit()),
        // Its record's title (issue #5: Record title judges a record not had by it too).
        record_title: Some(row.title.as_str().into()),
        ..Facts::default()
    };
    LabelItem { key: label_row_key(row), own, record: row.record.clone(), kinds }
}

/// A label's row's key, as the page keys it (lib/missingRows `rowKey`): its record, else its release group, else its Discogs master
/// (`d<n>`) or release (`r<n>`), else its credit, title and year.
fn label_row_key(row: &cratarr_records::app::labels::LabelEntry) -> String {
    RowKey {
        record: row.record.as_deref(),
        release_group: row.release_group.as_deref(),
        discogs_master: row.discogs_master,
        discogs_release: row.discogs_release,
        bandcamp: None,
        credit: &row.artist,
        title: &row.title,
        year: row.year,
    }
    .key()
}

/// What a listed record's row is known by (a label's, an artist's not had), as the page keys it (lib/missingRows `rowKey`).
struct RowKey<'a> {
    record: Option<&'a str>,
    release_group: Option<&'a str>,
    discogs_master: Option<u64>,
    discogs_release: Option<u64>,
    bandcamp: Option<&'a str>,
    credit: &'a str,
    title: &'a str,
    year: Option<i32>,
}

impl RowKey<'_> {
    /// Its record, else its release group, else its Discogs master (`d<n>`) or release (`r<n>`), else its Bandcamp page, else its
    /// credit, title and year.
    fn key(&self) -> String {
        if let Some(k) = self.record.or(self.release_group) {
            return k.to_string();
        }
        match (self.discogs_master, self.discogs_release, self.bandcamp) {
            (Some(m), _, _) => format!("d{m}"),
            (None, Some(r), _) => format!("r{r}"),
            (None, None, Some(b)) => b.to_string(),
            (None, None, None) => format!("{}/{}/{}", self.credit, self.title, self.year.map(|y| y.to_string()).unwrap_or_default()),
        }
    }
}

/// An artist's records of the Library's (`listed`), those on their page's cards (`cards`, the ids it shows).
fn on_cards(listed: Vec<Listed>, cards: &[String]) -> Vec<Listed> {
    let cards: std::collections::HashSet<&str> = cards.iter().map(String::as_str).collect();
    listed.into_iter().filter(|l| cards.contains(l.id.as_str())).collect()
}

/// An artist's record not had as its list judges it: its key as the page keys its card (lib/missingRows `missingKey`: a card of
/// several versions by theirs, `v:<key>+<key>`), its own facts as the card says them (its type, year and credit), its record
/// where one holds it, and its types.
fn missing_item(m: &cratarr_records::app::discover::Missing) -> LabelItem {
    use cratarr_rules::crates::word_list;
    let kinds: Vec<String> = m.kind.iter().cloned().collect();
    let credit = || Some(m.artist.as_str()).filter(|a| !a.is_empty());
    let own = Facts {
        year: m.year.map(f64::from),
        release_types: word_list(&kinds),
        artists: word_list(credit()),
        credit_names: word_list(credit()),
        // Its record's title (issue #5).
        record_title: Some(m.title.as_str().into()),
        ..Facts::default()
    };
    LabelItem { key: missing_key(m), own, record: m.record.clone(), kinds }
}

/// A missing card's key (lib/missingRows `missingKey`): a card of several versions by theirs (`v:<key>+<key>`), else its own.
fn missing_key(m: &cratarr_records::app::discover::Missing) -> String {
    let one = |m: &cratarr_records::app::discover::Missing| {
        RowKey {
            record: m.record.as_deref(),
            release_group: m.release_group.as_deref(),
            discogs_master: m.discogs_master,
            discogs_release: m.discogs_release,
            bandcamp: m.bandcamp.as_deref(),
            credit: &m.artist,
            title: &m.title,
            year: m.year,
        }
        .key()
    };
    match m.versions.as_slice() {
        [] => one(m),
        versions => format!("v:{}", versions.iter().map(one).collect::<Vec<_>>().join("+")),
    }
}

/// An artist's records not had (`ar-<n>`, else a name), as their page lists them: the stored lists, asking no source (the GET's
/// read, never its job's), the versions of one title, kind and date one card. Cratarr's own catalogue's.
async fn missing_rows(app: &Arc<App>, artist: &str) -> Result<Vec<LabelItem>, ToggleError> {
    use cratarr_records::app::discover;
    let serve = app.served.clone().ok_or_else(|| ToggleError::Refused("The artists' records are not read here.".into()))?;
    let sources = discover::artist_sources(&cratarr_records::app::discogs::Discogs::of(&serve));
    let by = cratarr_outside::app::outside::By::listed_page(&serve.outside());
    let cat = app.library.catalogue();
    let read = match cratarr_library::ids::artist_number(artist) {
        Some(id) => discover::missing_albums(cat, cratarr_domain::ids::ArtistId::from_raw(id), &sources, by).await,
        None => discover::missing_by_name(cat, artist, &sources, by).await,
    };
    let missing = read.map_err(|e| ToggleError::Refused(format!("{e:#}")))?;
    Ok(discover::folded(missing.albums).iter().map(missing_item).collect())
}

/// A label's rows had, or not had (`had`), for the libraries switched on (`without` the rest), as its page lists them; read off the
/// async workers. A label never given is refused.
async fn label_rows(app: &Arc<App>, id: &str, had: bool, without: &[String]) -> Result<Vec<LabelItem>, ToggleError> {
    let label = cratarr_library::ids::label_number(id).ok_or_else(|| ToggleError::Refused("That is not a label.".into()))?;
    let served = app.served.clone().ok_or_else(|| ToggleError::Refused("The labels are not read here.".into()))?;
    let off = app.library.folders_off(without);
    let id = id.to_string();
    let read = cratarr_core::run::spawn_blocking(move || -> Result<Vec<LabelItem>, String> {
        let Some((kept, had_rows, not_had)) = cratarr_records::app::labels::kept_lists(served.catalogue(), label, &off).map_err(|e| e.to_string())? else {
            return Err("That label is not known.".into());
        };
        let rows = if had { had_rows } else { not_had };
        Ok(rows.iter().map(|row| label_item(row, &id, &kept.label.name)).collect())
    })
    .await;
    match read {
        Ok(Ok(rows)) => Ok(rows),
        Ok(Err(e)) => Err(ToggleError::Refused(e)),
        Err(e) => Err(ToggleError::Refused(format!("{e}"))),
    }
}

/// The server a list is read on: an album's, an artist's own; a label's and an artist's records not had Cratarr's own; else the one
/// asked for (`asked`; none: the first connected).
fn list_source<'a>(list: &'a List, asked: Option<&'a str>) -> Option<&'a str> {
    match list {
        List::Album { source, .. } | List::Artist { source, .. } | List::ArtistRecords { source, .. } => Some(source.as_str()),
        // Cratarr's own lists (its catalogue's): their records' files and stars are its library's.
        List::Label { .. } | List::ArtistMissing { .. } => Some(cratarr_base::source::cratarr::KIND.id),
        _ => asked,
    }
}

/// Cratarr's own songs' albums (`source` its own library's), by each song's id, through the library; none for another server's (an
/// album there is its folder).
async fn own_album_of(served: Option<Arc<cratarr_served::serve::Serve>>, source: &str) -> HashMap<String, String> {
    if source != cratarr_base::source::cratarr::KIND.id {
        return HashMap::new();
    }
    let Some(served) = served else { return HashMap::new() };
    let Ok(Ok(album_of)) = cratarr_core::run::spawn_blocking(move || served.library.song_album_map()).await else { return HashMap::new() };
    album_of
}

/// The files of each album, by its id (`album_of`: a song's album, by the song's id): each file with a catalogue track
/// goes to its song's album.
fn by_album<'a>(files: impl Iterator<Item = &'a Facts>, album_of: &HashMap<String, String>) -> HashMap<String, Vec<&'a Facts>> {
    let mut out: HashMap<String, Vec<&Facts>> = HashMap::new();
    for f in files {
        if let Some(album) = f.track.and_then(|t| album_of.get(&cratarr_rules::ids::song(t))) {
            out.entry(album.clone()).or_default().push(f);
        }
    }
    out
}

/// An album's or an artist's rows by their `entry`, each with its file's line (the catalogue's link of the server's
/// id), none for one it cannot place.
async fn row_lines(app: &Arc<App>, source: &str, rows: Vec<cratarr_served::serve::playlists_row::PlaylistRow>) -> Vec<(String, Option<String>)> {
    let (c, sid, ids) = (app.library.catalogue(), source.to_string(), rows.iter().map(|r| r.id.clone().unwrap_or_default()).collect::<Vec<_>>());
    let lines: Vec<Option<String>> = cratarr_core::run::spawn_blocking(move || {
        ids.iter().map(|id| c.track_of_source(&sid, id).and_then(|t| c.row_line(t))).collect()
    })
    .await
    .unwrap_or_default();
    rows.into_iter().map(|r| r.entry).zip(lines.into_iter().chain(std::iter::repeat(None))).collect()
}

/// An album of the Library as listed: its id, its folder's line (none where the server's path for it is not known),
/// its album artists (as the page's Artists view takes them: its artists, else its artist), its kinds (its release
/// type's and Classical, `classical::kinds_of`).
struct Listed {
    id: String,
    dir: Option<String>,
    kinds: Vec<String>,
}

/// The Library's albums on a server, of the libraries not switched off (as the Library page shows them), each with
/// the line of its folder, as its files' lines begin, and its kinds; and the album artists of each album the
/// libraries switched off leave out (decision 0095: what they hold).
async fn library_albums(app: &Arc<App>, source: &str, without: &[String], acting: &cratarr_core::serve::who::Acting) -> (Vec<Listed>, Vec<Vec<String>>) {
    let view = app.albums(Some(source), acting).await;
    let Some(s) = view.sources.into_iter().find(|s| s.id == source) else { return (Vec::new(), Vec::new()) };
    let roots = app.library.connected().into_iter().find(|(a, _)| a.cfg.id == source).map(|(a, _)| a.placement.roots.clone()).unwrap_or_default();
    let cat = app.library.catalogue();
    let folders = cat.folders();
    // Each album artist by the name the page keys the Library's artists by (the row carries their ids too, MORE.1).
    let album_artists = |artist: Option<String>, artists: Vec<cratarr_store::source::AlbumArtist>| -> Vec<String> {
        if artists.is_empty() { artist.into_iter().collect() } else { artists.into_iter().map(|a| a.name).collect() }
    };
    // On while any copy is (the one rule, LC9): a record's list entry names the copy that plays, and that one can be the library
    // switched off. One with no library has nothing to switch off.
    let (on, off): (Vec<_>, Vec<_>) = s.albums.into_iter().partition(|a| {
        let held = a.libraries();
        lists::record_on((!held.is_empty()).then_some(held.as_slice()), |l| !without.contains(&format!("{source}/{l}")))
    });
    let listed = on
        .into_iter()
        .map(|a| {
            let dir = a.path.as_deref().and_then(|p| folder_of(&roots, &folders, p)).and_then(|(i, rel)| cat.line_of(FolderKey::of_row(i), &rel));
            let kinds = cratarr_records::app::classical::kinds_of(&a.release);
            Listed { id: a.id, dir, kinds }
        })
        .collect();
    (listed, off.into_iter().map(|a| album_artists(a.artist, a.artists)).collect())
}

/// 4 stars and up.
const TOP_RATED: u8 = 4;

/// Whether a record's kinds (as weighed: its primary view, or all) pass the Type rows, as a condition on a value axis
/// holds (`crates::holds`): any of the values, or none of them negated; a value the axis does not take never holds.
/// The bits of the Type rows a record's kinds fail (each row with its bit).
fn kinds_fail(rows: &[(Condition, u64)], kinds: &[String]) -> u64 {
    rows.iter().filter(|(c, _)| !kinds_pass(std::slice::from_ref(c), kinds)).fold(0, |set, (_, bit)| set | bit)
}

fn kinds_pass(rows: &[Condition], kinds: &[String]) -> bool {
    rows.iter().filter(|c| c.enabled && c.complete()).all(|c| {
        let matched = match &c.value {
            Value::AnyOf { values } => cratarr_rules::crates::types_hold(values, kinds),
            _ => false,
        };
        matched != c.not
    })
}

/// The Type axis over records by their kinds as weighed: each kind with how many records have it, most first.
fn kind_axis(axis: &mut cratarr_rules::crates::AxisView, kinds: &[Vec<String>]) {
    let mut seen: Vec<(String, usize)> = Vec::new();
    for ks in kinds {
        let mut here: Vec<String> = Vec::new();
        for k in ks {
            let low = k.to_lowercase();
            if here.contains(&low) {
                continue;
            }
            here.push(low.clone());
            match seen.iter_mut().find(|(n, _)| n.to_lowercase() == low) {
                Some(e) => e.1 += 1,
                None => seen.push((k.clone(), 1)),
            }
        }
    }
    seen.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    (axis.values, axis.counts) = seen.into_iter().unzip();
    axis.layers = axis.values.iter().map(|v| cratarr_rules::crates::type_layer(v)).collect();
    axis.known = kinds.iter().filter(|k| !k.is_empty()).count();
    axis.varies = false;
}

/// An item of a list: the keys it is answered by (an artist by every spelling of their name), its tracks (what its
/// axes count), whether its switches hold, and whether that is its whole answer (an artist, judged by their albums).
struct Item<'a> {
    key: String,
    tracks: Vec<&'a Facts>,
    /// The causes it fails besides the conditions over its tracks (its switches, its types); or, `judged` (an
    /// artist's, album by album), all it fails.
    set: u64,
    judged: bool,
}

impl<'a> Item<'a> {
    fn of(key: String, tracks: Vec<&'a Facts>, set: u64) -> Self {
        Self { key, tracks, set, judged: false }
    }

    /// The causes it fails (none: it passes): its own, and the conditions its tracks fail.
    fn set(&self, conditions: &[(Condition, u64)], w: &cratarr_rules::crates::World) -> u64 {
        if self.judged { self.set } else { self.set | fails(&self.tracks, conditions, w) }
    }
}

/// The causes the switches on (`on`) leave an item out by: the one engine's answer (LK4, `lists::judge`), each one's bit. `is` says, by
/// a switch's key, whether the item is what it names; one it does not answer here (a heart's, read as its condition) leaves nothing
/// out. The keys were taken against the kind already (`work_out`).
fn switched(kind: &lists::Kind, on: &[String], bit: &dyn Fn(&str) -> u64, is: impl Fn(&str) -> Option<bool>) -> u64 {
    lists::judge(kind, on, is).map_or(0, |j| j.out.iter().fold(0, |set, k| set | bit(k)))
}

/// The switches on a list from no library that has a Filter sheet (Discover, Spotify, the Crates page: LK4's doors), as its answer is
/// asked for: its kind's (`lists::kind`), a key it has not refused in words, as the filter refuses one.
pub fn door_switches(kind: &str, on: Vec<String>) -> Result<Vec<String>, ToggleError> {
    let of = lists::kind(kind).expect("every door's kind is in the one table");
    if let Err(k) = lists::judge(of, &on, |_| None) {
        return Err(ToggleError::Refused(format!("Unknown switch: {k}.")));
    }
    Ok(on)
}

/// Whether the Crates page's switches on (`door_switches`) leave a crate out, the one engine's answer (LK4): Hide built-in crates one
/// built in.
pub fn crate_left_out(on: &[String], built_in: bool) -> bool {
    let of = lists::kind("crate").expect("the crate kind is in the one table");
    lists::leaves_out(of, on, |k| lists::crate_is(k, built_in)).unwrap_or(false)
}

/// An album as the Library weighs it: its id, its tracks, and whether its own stars pass 4 stars and up (or that switch is
/// off).
struct AlbumItem<'a> {
    id: String,
    tracks: Vec<&'a Facts>,
    rated: bool,
}

/// Where an album's folder is in the catalogue (folder, its path there), from the server's path for it: the server's
/// root for it exchanged for the folder Cratarr sees there (`Placement::roots`), or the path as it is (Cratarr's own
/// library names its folders as Cratarr sees them).
fn folder_of(roots: &[cratarr_store::placement::FolderRoot], folders: &cratarr_store::catalogue::InUse, path: &str) -> Option<(i64, String)> {
    let path = path.replace('\\', "/");
    let path = path.trim_end_matches('/');
    let seen = roots
        .iter()
        .find_map(|r| {
            let rest = path.strip_prefix(r.root.trim_end_matches('/'))?;
            rest.starts_with('/').then(|| format!("{}{rest}", r.folder.trim_end_matches('/')))
        })
        .unwrap_or_else(|| path.to_string());
    let seen = std::path::Path::new(&seen);
    folders.iter().find_map(|(i, f)| {
        let rel = seen.strip_prefix(f).ok()?.to_string_lossy().replace('\\', "/");
        (!rel.is_empty()).then_some((i.number(), rel))
    })
}

/// An album's own list's rows (the owner, 2026-12-07, for 0.18.11): a record not had holds none, an empty list, never the error
/// its view answers ("The server could not read this album.", 409).
fn or_none<T>(viewed: Result<Vec<T>, ToggleError>, not_had: bool) -> Result<Vec<T>, ToggleError> {
    match viewed {
        Err(_) if not_had => Ok(Vec::new()),
        v => v,
    }
}

/// Whether `id` is a record not had on Cratarr's own source: a record the catalogue holds, none of it had.
async fn not_had(app: &Arc<App>, source: &str, id: &str) -> bool {
    let Some(n) = cratarr_library::ids::record_number(id).filter(|_| source == cratarr_base::source::cratarr::KIND.id) else { return false };
    let cat = app.library.catalogue();
    matches!(cratarr_core::run::spawn_blocking(move || cat.record(n)).await, Ok(Ok(Some(r))) if !r.had)
}

#[cfg(test)]
mod tests {
    /// SCENARIOS-S3 T2: a list's answer's parts (the rules crate's, beside `List`'s own export), written for the page.
    #[test]
    fn a_lists_answers_parts_are_written() {
        use ts_rs::TS;
        let cfg = ts_rs::Config::from_env();
        cratarr_rules::crates::Reason::export_all(&cfg).unwrap();
        cratarr_rules::crates::Blocked::export_all(&cfg).unwrap();
        cratarr_rules::crates::Profile::export_all(&cfg).unwrap();
    }

    use super::*;
    use cratarr_rules::crates::Use;

    /// 0.19.2 (a label's panel, a funnel per list): a label's row is judged as a record of its list, keyed as the page keys it
    /// (lib/missingRows `rowKey`: its record, else its release group, else `d<master>`, `r<release>`, else credit/title/year), its
    /// own facts what the row says (its type, year and credit, the label it is listed on by name and id). Red: no key, no facts.
    #[test]
    fn a_label_rows_item_is_keyed_and_known_as_its_row_says() {
        use cratarr_records::app::labels::LabelEntry;
        let said = |w: &[Arc<str>]| w.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let row = LabelEntry { title: "Anti EP".into(), artist: "Autechre".into(), year: Some(1994), kind: Some("EP".into()), discogs_master: Some(42), ..Default::default() };
        let item = label_item(&row, "la-3", "Warp");
        assert_eq!(item.key, "d42");
        assert_eq!((item.record.clone(), item.kinds.clone()), (None, vec!["EP".to_string()]));
        assert_eq!(item.own.year, Some(1994.0));
        assert_eq!(said(&item.own.release_types), ["EP"]);
        assert_eq!((said(&item.own.labels), said(&item.own.label_ids)), (vec!["Warp".to_string()], vec!["la-3".to_string()]));
        assert_eq!(said(&item.own.credit_names), ["Autechre"]);
        assert!(item.own.rel.is_empty() && item.own.quality.is_none(), "no file of it");
        let had = LabelEntry { record: Some("al-7".into()), release_group: Some("rg-1".into()), had: true, ..row.clone() };
        assert_eq!((label_item(&had, "la-3", "Warp").key, label_item(&had, "la-3", "Warp").record), ("al-7".to_string(), Some("al-7".to_string())));
        assert_eq!(label_item(&LabelEntry { record: None, ..had.clone() }, "la-3", "Warp").key, "rg-1");
        let bare = LabelEntry { title: "Untitled".into(), artist: "X".into(), kind: None, year: None, ..Default::default() };
        assert_eq!(label_item(&LabelEntry { discogs_release: Some(5), ..bare.clone() }, "la-3", "Warp").key, "r5");
        assert_eq!(label_item(&bare, "la-3", "Warp").key, "X/Untitled/");
        assert_eq!(label_item(&LabelEntry { year: Some(2001), ..bare.clone() }, "la-3", "Warp").key, "X/Untitled/2001");
        assert!(label_item(&bare, "la-3", "Warp").kinds.is_empty());
    }

    /// 0.19.2: a label's records and an artist's records not had are Cratarr's own lists (its catalogue's), read on its own library
    /// whichever server is asked for or first connected: their records' files and stars are its. An album's or an artist's list
    /// is read on its own server, the rest on the one asked for. Red: a label's list on the server asked for.
    #[test]
    fn a_labels_and_an_artists_missing_lists_are_read_on_cratarrs_own() {
        let own = Some(cratarr_base::source::cratarr::KIND.id);
        assert_eq!(list_source(&List::Label { id: "la-3".into(), had: true }, Some("jellyfin-1")), own);
        assert_eq!(list_source(&List::Label { id: "la-3".into(), had: false }, None), own);
        assert_eq!(list_source(&List::ArtistMissing { artist: "ar-9".into() }, Some("jellyfin-1")), own);
        let records = List::ArtistRecords { source: "jellyfin-1".into(), name: "Autechre".into(), appears: false };
        assert_eq!(list_source(&records, Some("cratarr")), Some("jellyfin-1"), "an artist's records on their own server");
        assert_eq!(list_source(&List::Library, Some("jellyfin-1")), Some("jellyfin-1"));
        assert_eq!(list_source(&List::Library, None), None, "none asked: the first connected");
    }

    /// 0.19.2 (an artist's panel, a funnel per list): an artist's records are the Library's records on their page's cards (its
    /// ids), judged as the Library's; a record of the Library not on them is no item of the list. Red: every record of the Library.
    #[test]
    fn an_artists_records_are_the_librarys_on_their_cards() {
        let listed = |id: &str| Listed { id: id.into(), dir: None, kinds: vec!["Album".into()] };
        let kept = on_cards(vec![listed("al-1"), listed("al-2"), listed("al-3")], &["al-3".to_string(), "al-1".to_string(), "al-9".to_string()]);
        assert_eq!(kept.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(), ["al-1", "al-3"], "the Library's own order, the cards' ids, none made up");
        assert!(on_cards(vec![listed("al-1")], &[]).is_empty(), "no cards, no records");
    }

    /// 0.19.2: an artist's record not had is keyed as the page keys its card (lib/missingRows `missingKey`: its own row key, a card
    /// of several versions `v:` and theirs joined by `+`), its own facts its type, year and credit, its record where one holds it.
    /// Red: no key, no facts.
    #[test]
    fn an_artists_missing_record_is_keyed_and_known_as_its_card_says() {
        use cratarr_records::app::discover::Missing;
        let said = |w: &[Arc<str>]| w.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let m = Missing { title: "Tri Repetae".into(), artist: "Autechre".into(), year: Some(1995), kind: Some("Album".into()), release_group: Some("rg-9".into()), ..Default::default() };
        let item = missing_item(&m);
        assert_eq!((item.key.as_str(), item.record.clone(), item.kinds.clone()), ("rg-9", None, vec!["Album".to_string()]));
        assert_eq!(item.own.year, Some(1995.0));
        assert_eq!(said(&item.own.release_types), ["Album"]);
        assert_eq!((said(&item.own.artists), said(&item.own.credit_names)), (vec!["Autechre".to_string()], vec!["Autechre".to_string()]));
        assert!(item.own.labels.is_empty() && item.own.rel.is_empty(), "no label said, no file of it");
        assert_eq!(missing_item(&Missing { record: Some("al-4".into()), ..m.clone() }).record, Some("al-4".to_string()));
        let bare = Missing { title: "Peel Session".into(), artist: "Autechre".into(), ..Default::default() };
        assert_eq!(missing_item(&Missing { bandcamp: Some("https://x.bandcamp.com/album/p".into()), ..bare.clone() }).key, "https://x.bandcamp.com/album/p");
        assert_eq!(missing_item(&bare).key, "Autechre/Peel Session/");
        let card = Missing { versions: vec![Missing { discogs_master: Some(7), ..bare.clone() }, Missing { discogs_release: Some(8), ..bare.clone() }], ..bare.clone() };
        assert_eq!(missing_item(&card).key, "v:d7+r8");
    }

    /// A record not had answers "none" (the owner, 2026-12-07: 0.18.10's log, 25 record pages opened, each refused in the
    /// background): its own list's filter is the empty list. A record had whose tracks will not read still says its error.
    #[test]
    fn a_record_not_hads_own_list_is_empty() {
        let refused = || Err::<Vec<u8>, _>(ToggleError::Refused("The server could not read this album.".into()));
        assert_eq!(or_none(refused(), true).ok(), Some(Vec::new()), "not had: none");
        assert!(or_none(refused(), false).is_err(), "had, its tracks not read: its error");
        assert_eq!(or_none(Ok(vec![1, 2]), true).ok(), Some(vec![1, 2]));
    }

    /// This file without its tests.
    fn source() -> String {
        cratarr_test_utils::code::production(include_str!("filter.rs"))
    }

    /// LK1's scan (the server's half): no switch table outside lists.rs. The filter takes a list's switches and their words from the
    /// rules' one table (`lists::kind`), never a table or a word of its own. Red first: `switches_of` and `switch_label` here.
    #[test]
    fn no_switch_table_outside_lists_rs() {
        let rules = source();
        assert!(!rules.contains("fn switches_of") && !rules.contains("fn switch_label"), "a switch table in filter.rs");
        for kind in &cratarr_rules::lists::KINDS {
            for s in kind.switches {
                assert!(!rules.contains(&format!("\"{}\"", s.word)), "{}: its word written again in filter.rs", s.word);
            }
        }
        assert!(rules.contains("lists::kind("), "the filter reads the one table");
    }

    /// LK4's scan (the server's half, TP16): the Library's switches are the one engine's. filter.rs says what an item is by each
    /// switch's key and `lists::judge` leaves it out; Unplayed only is the rules' `crates::never_played`. Red first: filter.rs's own
    /// `never_played` and its switch meanings (`unless(!on(…))`, `unless(a.rated, …)`).
    #[test]
    fn every_switch_of_the_filter_is_the_engines() {
        let filter = source();
        assert!(!filter.contains("fn never_played("), "filter.rs keeps its own never_played");
        assert!(!filter.contains("unless(!on(") && !filter.contains("unless(a.rated") && !filter.contains("unless(!look."), "a switch's meaning of filter.rs's own");
        assert!(filter.contains("lists::judge(") && filter.contains("crates::never_played("), "the filter asks the one engine and the rules' Unplayed only");
    }

    /// LC9's scan (the server's half): one "a record is on" rule. The Library's list and the crates call the rules' `record_on`; no
    /// rule of their own. Red first: three implementations (filter.rs's `library_albums`, crates' `on_for`, copiesRule's `recordOn`).
    #[test]
    fn one_record_on_rule() {
        let filter = source();
        let albums = &filter[filter.find("async fn library_albums(").unwrap()..];
        let albums = &albums[..albums.find("\n}\n").unwrap()];
        assert!(albums.contains("record_on("), "library_albums asks the one rule");
        assert!(!albums.contains(".any(|l| !without"), "library_albums has a rule of its own");
        let crates = cratarr_test_utils::code::production(include_str!("../../../../rules/src/crates.rs"));
        let on_for = &crates[crates.find("pub fn on_for(").unwrap()..];
        let on_for = &on_for[..on_for.find("\n}\n").unwrap()];
        assert!(on_for.contains("record_on("), "on_for asks the one rule");
        let on_in = &crates[crates.find("pub fn on_in(").unwrap()..];
        let on_in = &on_in[..on_in.find("\n}\n").unwrap()];
        assert!(on_in.contains("record_on("), "on_in asks the one rule");
    }

    /// A list takes only its kind's own switches, from the one table (LK1), the device's own never; every list of tracks its kind's
    /// (T-DC1b-17: a crate's, an album's and an artist's tracks as a playlist's).
    #[test]
    fn a_list_takes_only_its_own_switches() {
        let switches = |list: &List| lists::server_switches(kind_of(list)).map(|s| s.key).collect::<Vec<_>>();
        assert_eq!(switches(&List::Library), ["favourites", "unplayed", "topRated"]);
        assert_eq!(switches(&List::Playlists), ["favourites", "mine"]);
        assert_eq!(switches(&List::Playlist { id: "x".into() }), ["favourites", "unplayed", "missing"]);
        assert_eq!(switches(&List::Crate { id: "c".into(), favourites: None, favourite_albums: None }), ["favourites", "unplayed", "missing"]);
        // LK9: the Library's artists list went (no page asked it).
        assert!(serde_json::from_value::<Request>(serde_json::json!({ "list": { "kind": "artists" } })).is_err());
    }

    #[test]
    fn the_library_s_type_rows_join_within_a_layer_by_or_and_across_by_and() {
        let k = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let records = [k(&["Album"]), k(&["Album", "Classical"]), k(&["Album", "Compilation"]), k(&["EP", "Live"]), k(&["Album", "Live"]), k(&["Broadcast"])];
        let row = |not: bool, values: &[&str]| Condition::new("type", not, Value::AnyOf { values: values.iter().map(|v| v.to_string()).collect() });
        let passing = |rows: &[Condition]| -> Vec<usize> { records.iter().enumerate().filter(|(_, r)| kinds_pass(rows, r)).map(|(n, _)| n).collect() };
        // Every record under each type it has: no ranking.
        assert_eq!(passing(&[row(false, &["Album"])]), [0, 1, 2, 4]);
        assert_eq!(passing(&[row(false, &["Classical"])]), [1]);
        // One layer: or. Two layers: and.
        assert_eq!(passing(&[row(false, &["Album", "EP"])]), [0, 1, 2, 3, 4]);
        assert_eq!(passing(&[row(false, &["Album", "Live"])]), [4], "live albums, not the live EP");
        assert_eq!(passing(&[row(false, &["Album", "EP", "Live"])]), [3, 4]);
        assert_eq!(passing(&[row(false, &["Compilation", "Live"])]), [2, 3, 4]);
        assert_eq!(passing(&[row(false, &["Album", "Classical"])]), [1]);
        // A negated row holds where the row does not; two rows join with and.
        assert_eq!(passing(&[row(true, &["Compilation"])]), [0, 1, 3, 4, 5]);
        assert_eq!(passing(&[row(false, &["Album"]), row(true, &["Compilation"])]), [0, 1, 4]);
        assert_eq!(passing(&[row(false, &["Broadcast"])]), [5]);
        // The Type axis counts each record under every type it has, and says each value's layer.
        let mut axis = cratarr_rules::crates::list_axes(&[], &[], None, None, 0).into_iter().find(|a| a.key == "type").unwrap();
        kind_axis(&mut axis, &records);
        let at = |v: &str| axis.values.iter().position(|x| x == v).map(|i| (axis.counts[i], axis.layers[i]));
        assert_eq!((at("Album"), at("Live"), at("Classical"), at("Broadcast")), (Some((4, 1)), Some((2, 2)), Some((1, 3)), Some((1, 1))));
        assert_eq!(axis.known, 6);
    }

    #[test]
    fn a_filter_that_leaves_nothing_names_each_of_its_causes() {
        // Decision 0095: "No records." was said as if there were none; now each condition and switch is a chip.
        let r: Request = serde_json::from_value(serde_json::json!({
            "conditions": [
                { "axis": "energy", "value": { "kind": "range", "min": 80 } },
                { "axis": "genre", "value": { "kind": "any_of", "values": [] } },
                { "axis": "genre", "value": { "kind": "any_of", "values": ["Dub"] }, "enabled": false }
            ],
            "list": { "kind": "library" },
            "switches": ["favourites"]
        }))
        .unwrap();
        let causes = Causes::of(&r).unwrap();
        let said: Vec<(Option<&str>, &str)> = causes.named.iter().map(|c| (c.key.as_deref(), c.label.as_str())).collect();
        assert_eq!(said, [(Some("energy"), "Energy"), (Some("favourites"), "Favourites only")], "a row asking nothing, or muted, is no cause");
        assert!(causes.named.iter().all(|c| c.kind == cratarr_rules::crates::Why::Filter));
        // The bits: the energy row's first, the muted row none (the row asking nothing is not among them), the switch's next.
        assert_eq!((causes.conditions.as_slice(), causes.switch("favourites"), causes.switch("unplayed")), (&[1, 0][..], 2, 0));
        let json = serde_json::to_value(&causes.named[0]).unwrap();
        assert_eq!(json, serde_json::json!({ "kind": "filter", "key": "energy", "label": "Energy" }));
        let off = serde_json::to_value(cratarr_rules::crates::Reason::libraries_off(&["cratarr/A".into(), "cratarr/B".into()], 3)).unwrap();
        assert_eq!(off, serde_json::json!({ "kind": "libraries_off", "label": "2 libraries off", "back": 3 }));
    }

    #[test]
    fn never_played_is_the_plays_logs() {
        let f = Facts { rel: "a/1".into(), ..Facts::default() };
        let mut uses: HashMap<String, Use> = HashMap::new();
        assert!(cratarr_rules::crates::never_played(&f, None), "no account: nothing known played");
        assert!(cratarr_rules::crates::never_played(&f, Some(&uses)), "no entry: never played");
        uses.insert("a/1".into(), Use { plays: 0, last: Some(5), rating: None, skips: 0 });
        assert!(!cratarr_rules::crates::never_played(&f, Some(&uses)), "a last play counts, whatever the count says");
        uses.insert("a/1".into(), Use { plays: 2, last: None, rating: None, skips: 0 });
        assert!(!cratarr_rules::crates::never_played(&f, Some(&uses)));
    }

    #[test]
    fn an_albums_files_are_its_tracks_wherever_they_are() {
        // The owner's "Stellar - Tunnel": two copies in two artists' folders, one album; its folder would be the root.
        let f = |rel: &str, track: i64| Facts { rel: rel.into(), track: Some(track), ..Facts::default() };
        let files = [f("Steve Brenner & Peter D. Gulch/Stellar - Tunnel (1985)/01.flac", 1), f("Steve Brenner & Peter Gulch/Stellar - Tunnel (1985)/01.flac", 2), f("Other/Album/01.flac", 3), Facts { rel: "Loose/02.flac".into(), ..Facts::default() }];
        let album_of: HashMap<String, String> = [(cratarr_rules::ids::song(1), "al-st".to_string()), (cratarr_rules::ids::song(2), "al-st".to_string()), (cratarr_rules::ids::song(3), "al-o".to_string())].into();
        let by = by_album(files.iter(), &album_of);
        assert_eq!(by["al-st"].iter().map(|x| x.rel.as_str()).collect::<Vec<_>>(), [files[0].rel.as_str(), files[1].rel.as_str()]);
        assert_eq!(by["al-o"].len(), 1);
        assert_eq!(by.values().map(Vec::len).sum::<usize>(), 3, "a file of no catalogue track goes nowhere");
    }

    #[test]
    fn an_albums_folder_is_found_through_the_servers_root() {
        let roots = [cratarr_store::placement::FolderRoot { folder: "/media/Music".into(), root: "/data/music/".into() }];
        let folders: cratarr_store::catalogue::InUse = [(0, "/media/Music"), (1, "/media/lidarr-music")].into_iter().map(|(i, p)| (cratarr_domain::ids::FolderKey::of_row(i), std::path::PathBuf::from(p))).collect();
        assert_eq!(folder_of(&roots, &folders, "/data/music/A/B (2020)/"), Some((0, "A/B (2020)".into())));
        assert_eq!(folder_of(&roots, &folders, "/media/lidarr-music/X/New"), Some((1, "X/New".into())), "Cratarr's own: as it is");
        assert_eq!(folder_of(&roots, &folders, "/data/musical/A"), None, "a root is a whole folder");
        assert_eq!(folder_of(&roots, &folders, "/media/Music"), None, "the folder itself is no album");
    }

    #[test]
    fn a_list_is_named_by_its_kind() {
        let r: Request = serde_json::from_value(serde_json::json!({
            "conditions": [{ "axis": "genre", "value": { "kind": "any_of", "values": ["Dub"] }, "quantifier": "all" }],
            "list": { "kind": "album", "source": "cratarr", "id": "al-1" },
            "without": ["cratarr//media/Incoming"]
        }))
        .unwrap();
        assert_eq!(r.list, List::Album { source: "cratarr".into(), id: "al-1".into() });
        assert_eq!((r.conditions[0].quantifier, r.conditions[0].enabled), (cratarr_rules::crates::Quantifier::All, true));
        let r: Request = serde_json::from_value(serde_json::json!({ "list": { "kind": "library" } })).unwrap();
        assert_eq!((r.list, r.conditions.len(), r.without.len()), (List::Library, 0, 0));
    }
}
