//! Crates (decision 0024): dynamic cross-sections of the library. A crate is a list of conditions on the library's axes
//! (all must hold, each negatable; OR within an axis through several values or a range), worked out when it is looked
//! at. The permanent crates are definitions in the same model. The axes are a registry: each declares its kind and
//! domain, and how a file is tested, so the builder draws its controls from it. How one's own are kept is the server's
//! (`crates.json`); how a crate is worked out is here, so a player that plays on its own gets the server's answer.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use rustc_hash::{FxHashMap, FxHashSet};

use serde::{Deserialize, Serialize};

use crate::similarity::{Library, Track, Weights};

/// The stored format's version (decision 0024: groups, OR across axes, may come later).
pub const VERSION: u32 = 1;

/// One condition: an axis, the value(s) it is tested against, and whether it is negated. A filter's (decision 0061)
/// can be muted (`enabled` false: ignored, kept to switch back on) and, on items that hold tracks, says of how many of
/// them it must hold (`quantifier`). Saved crates without either are on, of any track.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Condition {
    pub axis: String,
    #[serde(default)]
    pub not: bool,
    pub value: Value,
    #[serde(default = "on", skip_serializing_if = "is_on")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Quantifier::is_any")]
    pub quantifier: Quantifier,
}

impl Condition {
    /// A condition that is on, of any track.
    pub fn new(axis: impl Into<String>, not: bool, value: Value) -> Self {
        Self { axis: axis.into(), not, value, enabled: true, quantifier: Quantifier::Any }
    }

    /// Whether it asks anything yet (the filter API, 2026-10-29: one meaning with the page's `complete`, both reading
    /// web/tests/fixtures/conditions.json): any of none asks nothing, but a playlist's (in any playlist); a range open at
    /// both ends asks nothing; a like with no seeds asks nothing. Not, Any and All change nothing about it. A row that
    /// asks nothing filters nothing: it is left out, as a muted one is.
    pub fn complete(&self) -> bool {
        match &self.value {
            Value::AnyOf { values } => !values.is_empty() || self.axis == "playlist",
            Value::AllOf { values } => !values.is_empty(),
            Value::Range { min, max } => min.is_some() || max.is_some(),
            Value::Like { of, .. } => !of.is_empty(),
            // Empty text asks nothing (issue #5): the row filters nothing until text is typed.
            Value::Text { text, .. } => !text.trim().is_empty(),
            _ => true,
        }
    }
}

fn on() -> bool {
    true
}

fn is_on(b: &bool) -> bool {
    *b
}

/// Of how many of an item's tracks a condition must hold (decision 0061: an album, an artist, a playlist).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Quantifier {
    /// At least one of them.
    #[default]
    Any,
    /// Every one of them that has a value on the axis (see `item_holds`).
    All,
}

impl Quantifier {
    fn is_any(&self) -> bool {
        *self == Quantifier::Any
    }
}

/// What an axis is tested against: holds (a yes/no axis), any of these values (values, membership: none = any), all of
/// them (0.13, decision 0088: the axes a track has several values on, `ALL_OF_AXES`), or a range (either end open).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "CrateValue"))]
pub enum Value {
    Yes,
    AnyOf {
        #[serde(default)]
        values: Vec<String>,
    },
    /// Every one of these values, any case (0.13, decision 0088: "and" within an axis, Jazz and Funk). Only on the axes
    /// a track has several values on (`ALL_OF_AXES`); anywhere else it is refused (`not_taken`). None asks nothing.
    /// Negated: not all of them.
    AllOf {
        #[serde(default)]
        values: Vec<String>,
    },
    Range {
        min: Option<f64>,
        max: Option<f64>,
    },
    /// Sounds like its seeds (song ids; an album's are its songs'; 0.11, quick crates: an album's id or an artist's,
    /// `al-…`, `ar-…`, stands for its songs, `Alike::seed_places`): the `count` tracks that sound most like them
    /// (the owner, 2026-10-23: how many, not how alike; one setting means one size for every seed).
    /// `fresh`: its track and album seeds themselves left out (Sounds like your week: what was played is not offered
    /// again); an artist seed's own tracks go by `own` (`SeedsOut`).
    /// `weights`: how much each seed counts, by `of`'s order (Sounds like your week: how often and how lately it was
    /// heard, decision 0064); none, all alike.
    Like {
        of: Vec<String>,
        count: usize,
        /// How alike a pick must be at least, 0 to 100 (the curve's scale, `closest_fit`'s): those less are left out,
        /// and `count` still caps (0.11, quick crates: a cut by how alike as well as how many). None: no floor.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<u8>,
        /// An artist seed's own tracks kept (0.11, quick crates): left out unless true, by any credit, as the Artist
        /// filter counts them (a crate like Air is not Air's).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        own: Option<bool>,
        /// How several seeds are read (0.13, decision 0088): none, blended into one sound (`LikeMode::Blend`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mode: Option<LikeMode>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fresh: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        weights: Vec<f32>,
        /// Leaning towards tracks in no playlist yet (a playlist's suggestions take in forgotten music), mildly: each
        /// moves ahead of at most `LEAN_UNLISTED` closer ones that are in a playlist.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        unlisted: bool,
        /// Its seeds' records left out (SL1): a Sounds like of a record, or of one of its tracks, is not that record's,
        /// so every file of a seed's record, any copy, is left out before the closest are picked (`SeedsOut`).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        records: bool,
        /// What it should not be like: the traits learned from what was turned down for it, those dismissed left out
        /// (its fit model's other side, `closest_fit`).
        #[serde(default, skip_serializing_if = "Avoid::is_empty")]
        avoid: Avoid,
    },
    /// Close to a moment (Home's weather and time of day, `app::moment`): the `count` tracks nearest its energy and
    /// moods (`Scales::off`). Made when asked for, never kept.
    Moment {
        target: Target,
        count: usize,
    },
    /// A `Like` or a `Moment` worked out (`resolved`): the lines of those tracks, and the same closest first
    /// (`closest_first`); a Like's `alike`, how alike each of `ranked` is (0 to 100, the curve's scale), none where not
    /// known. Never kept.
    #[serde(skip)]
    Within { lines: Arc<FxHashSet<String>>, ranked: Arc<Vec<String>>, alike: Arc<Vec<f32>> },
    /// A title by text (issue #5: a record's title, `title`; a track's own, `track_title`): one of four ways, case and accents
    /// ignored, no article skipped (`text_matches`). Empty text asks nothing.
    Text {
        how: TextHow,
        #[serde(default)]
        text: String,
    },
}

/// How a title is matched by text (issue #5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "CrateTextHow"))]
pub enum TextHow {
    /// It starts with the text.
    Starts,
    /// It holds the text anywhere.
    Contains,
    /// It ends with the text.
    Ends,
    /// It is the text, whole.
    Is,
}

/// Whether `value` matches `text` the way `how` says (issue #5): both folded (`matcher::fold`: case and accents), nothing else
/// changed, no article skipped. One rule for both title axes.
pub fn text_matches(how: TextHow, text: &str, value: &str) -> bool {
    let (text, value) = (crate::matcher::fold(text), crate::matcher::fold(value));
    match how {
        TextHow::Starts => value.starts_with(&text),
        TextHow::Contains => value.contains(&text),
        TextHow::Ends => value.ends_with(&text),
        TextHow::Is => value == text,
    }
}

/// How a Sounds like reads several seeds (0.13, decision 0088): blended into one sound, what is like all of them
/// together (as it always did); or either, each seed on its own, a track as alike as it is to the seed it is most like
/// (like this one or like that one: `closest_fit`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum LikeMode {
    #[default]
    Blend,
    Either,
}

/// A crate: its id never changes; its name is unique among crates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "CrateDefinition"))]
#[cfg_attr(all(test, feature = "ts"), ts(export))]
pub struct CrateDef {
    pub id: String,
    pub name: String,
    pub conditions: Vec<Condition>,
    /// The libraries it leaves out, by their keys (`source/library`, as the account's switch names them; CU19, R8): none is every
    /// library, so a library added later is in it. A fixed crate has none. Which copy of a track plays is the switch's (R9).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<String>,
}

/// A genre, viewed in the panel: a crate of one condition, made when asked for (`genre:<name>`), never saved. Its tracks
/// are those whose genre holds the name (as the crate builder's genre axis matches: the files' genres and the
/// library's words of that kind, `app::words`). A style, a mood and a tag are crates the same way (0.9.7, the owner:
/// the words' page is the genre crate's): `style:`, `mood:`, `tag:`. A label too (0.11, quick crates: what search's
/// label opens), `label:`.
pub const GENRE: &str = "genre:";
const WORDS: [&str; 5] = ["genre", "style", "mood", "tag", "label"];

pub fn genre_crate(id: &str) -> Option<CrateDef> {
    let (axis, name) = id.split_once(':')?;
    let name = name.trim();
    if !WORDS.contains(&axis) || name.is_empty() {
        return None;
    }
    let word = Condition::new(axis, false, Value::AnyOf { values: vec![name.to_string()] });
    Some(CrateDef { id: id.to_string(), name: name.to_string(), conditions: vec![word], off: Vec::new() })
}

/// A track or an album, viewed in the panel as a crate of what sounds like it (the owner, 2026-10-23: "just like genre,
/// albums and tracks can now become seeds for crates"): made when asked for (`like:<id>`), never saved. The caller
/// names it and turns an album into its songs (`like_crate`).
/// Home's shelves as crates (the owner, 2026-10-24: New for you's and Grave digging's › open them, not the Library,
/// whose own filter could hide them): made when asked for, never saved; their tracks the albums the shelf shows, album
/// by album in its order, narrowed by the switch as every crate is (CU19, CR3: their every-library exception went).
pub const HOME_NEW: &str = "home:new";
pub const HOME_GRAVES: &str = "home:graves";
/// Sounds like your week, Home's crate of what sounds like the account's week (`like_crate`'s `WEEK`).
pub const HOME_WEEK: &str = "like:week";
pub const fn home_crate(id: &str) -> bool {
    matches!(id.as_bytes(), b"home:new" | b"home:graves")
}

/// A crate of exactly these lines, in this order (a Home shelf's).
pub fn lines_crate(id: &str, name: &str, lines: Vec<String>) -> CrateDef {
    let within = Condition::new("like", false, Value::Within { lines: Arc::new(lines.iter().cloned().collect()), ranked: Arc::new(lines), alike: Arc::default() });
    CrateDef { id: id.to_string(), name: name.to_string(), conditions: vec![within], off: Vec::new() }
}

pub const LIKE: &str = "like:";
/// The seed of "Sounds like your week" (`like:week[@<count>]`): the songs the asking account played in the last 7
/// days, the closest not among them (the owner, 2026-10-23; for 75's Home).
pub const WEEK: &str = "week";
/// How far back "your week" reaches (s).
pub const WEEK_SECS: i64 = 7 * 24 * 3600;

/// "Sounds like your week": seeded with `played` (song ids, each with how much it counts: none, all alike), which it
/// leaves out.
pub fn week_crate(id: &str, played: Vec<(String, f32)>, count: usize) -> CrateDef {
    let (of, weights) = played.into_iter().unzip();
    let like = Condition::new("like", false, Value::Like { of, count, min: None, own: None, mode: None, fresh: true, weights, unlisted: false, records: false, avoid: Avoid::default() });
    CrateDef { id: id.to_string(), name: "Sounds like your week".into(), conditions: vec![like], off: Vec::new() }
}
/// Home's moment (`like:now[@<count>]`, `app::moment`): the tracks nearest what the weather and the time of day ask,
/// named after the moment ("Music for a Rainy Evening"); Home's radio plays inside it.
pub const NOW: &str = "now";

pub fn moment_crate(id: &str, name: &str, target: Target, count: usize) -> CrateDef {
    let near = Condition::new("like", false, Value::Moment { target, count });
    CrateDef { id: id.to_string(), name: name.to_string(), conditions: vec![near], off: Vec::new() }
}

/// How many tracks it holds until its curve says otherwise, and the fewest and most it can.
pub const LIKE_COUNT: usize = 200;
pub const LIKE_FEWEST: usize = 10;
pub const LIKE_MOST: usize = 1000;

/// A seed crate's id: the item (a song's or an album's id), and how many it holds when not the default
/// (`like:<item>@<count>`).
pub fn like_of(id: &str) -> Option<(&str, usize)> {
    let rest = id.strip_prefix(LIKE)?;
    Some(match rest.rsplit_once('@') {
        Some((item, n)) => (item, n.parse().map_or(LIKE_COUNT, |n: usize| n.clamp(LIKE_FEWEST, LIKE_MOST))),
        None => (rest, LIKE_COUNT),
    })
}

pub fn like_crate(id: &str, name: &str, songs: Vec<String>, count: usize) -> CrateDef {
    let like = Condition::new("like", false, Value::Like { of: songs, count, min: None, own: None, mode: None, fresh: false, weights: Vec::new(), unlisted: false, records: true, avoid: Avoid::default() });
    CrateDef { id: id.to_string(), name: name.to_string(), conditions: vec![like], off: Vec::new() }
}

/// A playlist's suggestions (`like:list:<playlist id>`; the owner, 2026-10-23: tracks to add to it, "secretly each
/// playlist would get a crate"): what sounds like its tracks, its own left out, leaning towards tracks in no playlist
/// yet; its fit (`Fit`) as every ranked crate's.
pub const LIST: &str = "list:";

pub fn playlist_crate(id: &str, name: &str, songs: Vec<String>, count: usize) -> CrateDef {
    let like = Condition::new("like", false, Value::Like { of: songs, count, min: None, own: None, mode: None, fresh: true, weights: Vec::new(), unlisted: true, records: false, avoid: Avoid::default() });
    CrateDef { id: id.to_string(), name: format!("Sounds like {name}"), conditions: vec![like], off: Vec::new() }
}

/// How many closer tracks in a playlist one in none may pass (`Value::Like`'s `unlisted`), and how many beyond its
/// count a Sounds like weighs for that.
const LEAN_UNLISTED: usize = 3;
const LEAN_POOL: usize = 50;

/// A trait of what a ranked crate should not be like (its fit model's other side; the owner, 2026-10-23: learned from
/// what was turned down for it, shown, and each one can be dismissed: "that's not why").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Trait {
    /// An AudioMuse style.
    Style { name: String },
    /// An artist credited on two or more of them (main or featured), by their id (`Facts::credits`), named by their one name: what
    /// a dismissal keeps (UPG.4), never a namesake.
    Artist {
        #[serde(default)]
        id: String,
        name: String,
    },
    /// One of CLAP's moods standing out.
    Mood { name: String },
    /// A tempo band (BPM).
    Tempo { lo: f64, hi: f64 },
    /// An energy band (AudioMuse's, 0 to 100): calm or lively against the library.
    Energy { lo: f64, hi: f64 },
}

impl Trait {
    /// What it is dismissed by: one of each band, a name of the others.
    pub fn key(&self) -> String {
        match self {
            Trait::Style { name } => format!("style:{}", name.to_lowercase()),
            Trait::Artist { id, .. } => format!("artist:{id}"),
            Trait::Mood { name } => format!("mood:{}", name.to_lowercase()),
            Trait::Tempo { .. } => "tempo".into(),
            Trait::Energy { .. } => "energy".into(),
        }
    }

    /// Whether a file has it.
    pub fn holds(&self, f: &Facts) -> bool {
        let named = |names: &[Arc<str>], name: &str| names.iter().any(|n| n.eq_ignore_ascii_case(name));
        match self {
            Trait::Style { name } => named(&f.styles, name),
            Trait::Artist { id, .. } => f.credits.iter().any(|c| **c == **id),
            Trait::Mood { name } => named(&f.moods, name),
            Trait::Tempo { lo, hi } => f.bpm.is_some_and(|b| (*lo..=*hi).contains(&b)),
            Trait::Energy { lo, hi } => f.energy.is_some_and(|e| (*lo..=*hi).contains(&e)),
        }
    }
}

/// What a ranked crate should not be like, and how much that counts against its own pull.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "CrateAvoid"))]
pub struct Avoid {
    pub traits: Vec<Trait>,
    pub weight: f64,
}

/// How much what was turned down counts against a crate's own pull at most, and after how many turned down half that
/// (one or two are mostly noise, a handful shape it).
const AVOID_MOST: f64 = 0.75;
const AVOID_HALF: f64 = 3.0;

impl Avoid {
    /// `traits` (those not dismissed), learned from `turned_down` tracks.
    pub fn of(traits: Vec<Trait>, turned_down: usize) -> Self {
        let n = turned_down as f64;
        Avoid { weight: if traits.is_empty() { 0.0 } else { AVOID_MOST * n / (n + AVOID_HALF) }, traits }
    }

    pub fn is_empty(&self) -> bool {
        self.traits.is_empty()
    }

    /// What a file loses of its closeness: the share of the traits it has, weighed.
    pub fn against(&self, f: &Facts) -> f64 {
        if self.traits.is_empty() {
            return 0.0;
        }
        self.weight * self.traits.iter().filter(|t| t.holds(f)).count() as f64 / self.traits.len() as f64
    }
}

/// The fewest turned down to learn from; how many styles, artists and moods at most; how narrow a tempo band (BPM) and
/// how far from the library's middle an energy (its scale's share) to count.
const LEARN_FROM: usize = 2;
const LEARN_NAMES: usize = 3;
const TEMPO_SPAN: f64 = 16.0;
const ENERGY_OFF: f64 = 0.25;

/// What the tracks turned down for a crate share, against the library: their telling styles, an artist on two or more,
/// a mood standing out on half of them, a narrow tempo band, an energy far from the library's middle.
pub fn learned(down: &[&Facts], library: &[&Facts]) -> Vec<Trait> {
    if down.len() < LEARN_FROM {
        return Vec::new();
    }
    let scales = Scales::of(library);
    let mut out: Vec<Trait> =
        telling(down, &scales.styles, scales.tracks, |f| &f.styles).into_iter().take(LEARN_NAMES).map(|name| Trait::Style { name }).collect();
    let by_count = |names: fn(&Facts) -> &[Arc<str>], least: usize| {
        let mut c: Vec<(usize, String)> = name_counts(down, names).into_values().filter(|(n, _)| *n >= least).collect();
        c.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        c.into_iter().take(LEARN_NAMES).map(|(_, name)| name).collect::<Vec<_>>()
    };
    // An artist by id (UPG.4), named by their one name as a turned-down track credits them.
    let named = |id: &str| down.iter().find_map(|f| f.credits.iter().position(|c| &**c == id).and_then(|i| f.credit_names.get(i).map(|n| n.to_string()))).unwrap_or_else(|| id.to_string());
    out.extend(by_count(|f| &f.credits, 2).into_iter().map(|id| Trait::Artist { name: named(&id), id }));
    out.extend(by_count(|f| &f.moods, LEARN_FROM.max(down.len().div_ceil(2))).into_iter().map(|name| Trait::Mood { name }));
    let bpms = sorted(down.iter().filter_map(|f| f.bpm));
    if bpms.len() >= 3 {
        let (lo, hi) = (crate::similarity::quantile(&bpms, 0.25), crate::similarity::quantile(&bpms, 0.75));
        if hi - lo <= TEMPO_SPAN {
            out.push(Trait::Tempo { lo: lo.floor(), hi: hi.ceil() });
        }
    }
    let energies = sorted(down.iter().filter_map(|f| f.energy));
    if energies.len() >= LEARN_FROM {
        let (lo, hi) = scales.numbers[1];
        let middle = (crate::similarity::quantile(&energies, 0.5) - lo) / (hi - lo).max(f64::EPSILON);
        if middle >= 0.5 + ENERGY_OFF {
            out.push(Trait::Energy { lo: crate::similarity::quantile(&energies, 0.25).floor(), hi: 100.0 });
        } else if middle <= 0.5 - ENERGY_OFF {
            out.push(Trait::Energy { lo: 0.0, hi: crate::similarity::quantile(&energies, 0.75).ceil() });
        }
    }
    out
}

/// A ranked crate's fit kept beside it (the owner, 2026-10-23): its strict rules (conditions it holds besides its
/// own), and the learned traits dismissed (`Trait::key`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Fit {
    #[serde(default)]
    pub rules: Vec<Condition>,
    #[serde(default)]
    pub dismissed: Vec<String>,
}

impl Fit {
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty() && self.dismissed.is_empty()
    }
}

/// `ranked` with each line in no playlist moved ahead of at most `LEAN_UNLISTED` listed ones just before it, the
/// unlisted keeping their order among themselves.
fn lean_unlisted(ranked: &mut Vec<String>, listed: impl Fn(&str) -> bool) {
    let mut out: Vec<String> = Vec::with_capacity(ranked.len());
    for line in ranked.drain(..) {
        let mut at = out.len();
        if !listed(&line) {
            let mut passed = 0;
            while at > 0 && passed < LEAN_UNLISTED && listed(&out[at - 1]) {
                at -= 1;
                passed += 1;
            }
        }
        out.insert(at, line);
    }
    *ranked = out;
}

/// The permanent crates, in the same model (decision 0024). Favourites and Unlisted favourites went (amended
/// 2026-10-14): any crate shows only its favourites, or none of them, with the panel's favourites toggle.
pub fn permanent() -> Vec<CrateDef> {
    let unlisted = Condition::new("playlist", true, Value::AnyOf { values: Vec::new() });
    // Second chance (the owner, 2026-11-02): what one keeps skipping though it fits one's taste, not hearted, in no
    // playlist; Best match first, as every crate opens.
    let second = vec![
        Condition::new("skips", false, Value::Range { min: Some(SECOND_CHANCE_SKIPS), max: None }),
        Condition::new("fit", false, Value::Yes),
        Condition::new("favourite", true, Value::Yes),
        unlisted.clone(),
    ];
    vec![
        CrateDef { id: "unlisted".into(), name: "Unlisted".into(), conditions: vec![unlisted], off: Vec::new() },
        CrateDef { id: SECOND_CHANCE.into(), name: "Second chance".into(), conditions: second, off: Vec::new() },
    ]
}

/// Second chance's id, and how often a track is skipped to be in it.
pub const SECOND_CHANCE: &str = "second-chance";
const SECOND_CHANCE_SKIPS: f64 = 3.0;

/// Whether conditions ask the viewer's taste (Fits your taste): the library's fits are worked out for them.
pub fn needs_fits(conditions: &[Condition]) -> bool {
    conditions.iter().any(|c| c.enabled && c.axis == "fit")
}

/// The crate panel's favourites toggle (decision 0024, amended): all a crate's tracks, only its favourites, or none of
/// them. Not part of the crate's definition (its undo, its conditions): one setting per crate, kept beside the crates
/// in `crates.json` (amended 2026-10-14; it was the browser's), and it adds one condition when the crate is looked at.
/// A crate not set yet takes them all, as it plays and on the Crates page alike (the owner, 2026-11-07).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "CrateFavourites"))]
pub enum Favourites {
    #[default]
    All,
    Only,
    None,
}

impl Favourites {
    /// The crate's conditions with the toggle's.
    pub fn with(self, conditions: &[Condition]) -> Vec<Condition> {
        self.on("favourite", conditions)
    }

    /// The crate's conditions with the favourite albums toggle's, set as this (decision 0024, amended 2026-10-19: a
    /// second toggle, the same three settings, all a crate's tracks until set).
    pub fn with_albums(self, conditions: &[Condition]) -> Vec<Condition> {
        self.on("favourite_album", conditions)
    }

    fn on(self, axis: &str, conditions: &[Condition]) -> Vec<Condition> {
        let mut all = conditions.to_vec();
        if self != Favourites::All {
            all.push(Condition::new(axis, self == Favourites::None, Value::Yes));
        }
        all
    }
}

/// An own crate's heart and disc are its Favourite and Favourite album conditions (the owner, 2026-11-02: "Keep both
/// but as one truth"): its conditions apart from those, and the toggles' settings they say (no such condition: all; a
/// Favourite one: only; a Favourite not: none).
pub fn toggles_apart(conditions: &[Condition]) -> (Vec<Condition>, Favourites, Favourites) {
    let setting = |axis: &str| match conditions.iter().find(|c| c.enabled && c.axis == axis && c.value == Value::Yes) {
        None => Favourites::All,
        Some(c) if c.not => Favourites::None,
        Some(_) => Favourites::Only,
    };
    let (tracks, albums) = (setting("favourite"), setting("favourite_album"));
    let rest = conditions.iter().filter(|c| !(c.enabled && matches!(c.axis.as_str(), "favourite" | "favourite_album") && c.value == Value::Yes)).cloned().collect();
    (rest, tracks, albums)
}

/// An own crate's conditions with its heart (`favourite`) or disc (`favourite_album`) set: that condition replaced.
pub fn with_toggle(conditions: &[Condition], axis: &str, to: Favourites) -> Vec<Condition> {
    let (rest, tracks, albums) = toggles_apart(conditions);
    let (tracks, albums) = if axis == "favourite_album" { (tracks, to) } else { (to, albums) };
    shown(&rest, tracks, albums)
}

/// A crate's conditions as its two toggles show it: favourite tracks (`tracks`), and favourite albums (`albums`).
pub fn shown(conditions: &[Condition], tracks: Favourites, albums: Favourites) -> Vec<Condition> {
    albums.with_albums(&tracks.with(conditions))
}

pub fn is_permanent(id: &str) -> bool {
    permanent().iter().any(|c| c.id == id)
}

/// Whether a crate is one of the fixed ones, made by Cratarr with no filter of the listener's (decision 0083): the
/// permanent Unlisted, a genre's (or a style's, a mood's, a tag's), Home's (New for you, Grave digging), and every
/// Sounds like (Sounds like your week, the moment's, a track's, an album's, a playlist's suggestions).
pub fn is_fixed(id: &str) -> bool {
    is_permanent(id) || genre_crate(id).is_some() || home_crate(id) || id.starts_with(LIKE)
}

/// The id a fixed crate's own conditions are kept by: a Sounds like's without its count (as its fit), else its own.
pub fn kept_id(id: &str) -> String {
    match like_of(id) {
        Some((item, _)) => format!("{LIKE}{item}"),
        None => id.to_string(),
    }
}

// --- The axes ---

/// How an axis is chosen from in the builder.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "AxisKind"))]
pub enum Kind {
    /// Holds or not (favourite).
    YesNo,
    /// One or more of its values (genre).
    Values,
    /// In one or more of the playlists, or in any.
    Membership,
    /// Between two numbers (year, BPM).
    Range,
    /// Like its seeds, a track's or an album's, by how much (sounds like).
    Like,
    /// A title by text, one of four ways (issue #5).
    Text,
}

/// An axis as the builder sees it: its kind and its domain (the values there are, or the numbers' span).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "Axis"))]
pub struct AxisView {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub values: Vec<String>,
    /// How many items have each of `values` (a list in view's, decision 0061; a track list's items are its tracks);
    /// empty where not counted (the builder's playlists).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<Vec<usize>>", optional))]
    pub counts: Vec<usize>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// How many of the files (a list's items) have a value on this axis (BPM is only where the files say it).
    pub known: usize,
    /// A range's density (the owner, 2026-10-23: the profile's bars as the sliders): how many tracks fall in each of
    /// `DENSITY_BINS` equal steps from `min` to `max`; empty for other kinds.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<Vec<u32>>", optional))]
    pub bins: Vec<u32>,
    /// Whether the tracks within one item differ on it, so "any" or "all of its tracks" can mean different things (an
    /// album's tracks share its year and its heart: they cannot; a playlist's can). False where items are tracks.
    pub varies: bool,
    /// The Type axis' values' layers (`type_layer`), as `values`: what joins with "or" and what with "and"; empty for
    /// other axes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<Vec<u8>>", optional))]
    pub layers: Vec<u8>,
}

/// The release types, a record's first layer of types (MusicBrainz's primary types; 0.13, the owner: Broadcast its own).
pub const RELEASE_TYPES: [&str; 5] = ["Album", "EP", "Single", "Broadcast", "Other"];

/// The kind as the filter's Type axis and the page name it.
pub const CLASSICAL: &str = "Classical";

/// A Type value's layer (0.13, the owner, 2026-10-31): 1 a release type, 2 an extra type (Compilation, Live,
/// Soundtrack…), 3 Classical. A Type row's values of one layer join with "or", layers with "and".
pub fn type_layer(value: &str) -> u8 {
    if RELEASE_TYPES.iter().any(|t| t.eq_ignore_ascii_case(value)) {
        1
    } else if value.eq_ignore_ascii_case(CLASSICAL) {
        3
    } else {
        2
    }
}

/// Whether a record's types hold a Type row's values: one of each layer's the row names ("Album, EP" either; "Album,
/// Live" a live album). A row negated holds where this does not.
pub fn types_hold<S: AsRef<str>>(values: &[String], types: &[S]) -> bool {
    let has = |v: &String| types.iter().any(|t| t.as_ref().eq_ignore_ascii_case(v));
    !values.is_empty()
        && [1, 2, 3].into_iter().all(|layer| {
            let mut of = values.iter().filter(|v| type_layer(v) == layer).peekable();
            of.peek().is_none() || of.any(has)
        })
}

/// How many steps a range's density has.
pub const DENSITY_BINS: usize = 24;

/// How many of `vals` fall in each of `DENSITY_BINS` equal steps from `lo` to `hi` (those outside in the end ones).
pub fn density(vals: impl IntoIterator<Item = f64>, lo: f64, hi: f64) -> Vec<u32> {
    let mut bins = vec![0; DENSITY_BINS];
    let width = (hi - lo).max(f64::EPSILON);
    for v in vals.into_iter().filter(|v| v.is_finite()) {
        bins[(((v - lo) / width) * DENSITY_BINS as f64).floor().clamp(0.0, (DENSITY_BINS - 1) as f64) as usize] += 1;
    }
    bins
}

/// The tempo spread (decision 0041): 5-BPM bands from 60 to 180 BPM, always the same scale; a tempo under 60 counts in
/// the first band, one from 180 up in the last. The page's lib/Spread keeps the same scale.
pub const TEMPO_LO: f64 = 60.0;
pub const TEMPO_BAND: f64 = 5.0;
pub const TEMPO_BANDS: usize = 24;

/// How many tracks fall in each tempo band, how many have a tempo, and how many there are.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TempoBands {
    pub bands: Vec<u32>,
    pub with_tempo: usize,
    pub total: usize,
}

/// The spread of some tracks' tempos (`None`: no tempo, counted in `total` only). Pure, for a crate's tracks and, later,
/// the crate editor's BPM axis over the whole library.
pub fn tempo_bands(bpms: impl IntoIterator<Item = Option<f64>>) -> TempoBands {
    let mut out = TempoBands { bands: vec![0; TEMPO_BANDS], ..TempoBands::default() };
    for bpm in bpms {
        out.total += 1;
        let Some(b) = bpm.filter(|b| b.is_finite() && *b > 0.0) else { continue };
        let band = ((b - TEMPO_LO) / TEMPO_BAND).floor().clamp(0.0, (TEMPO_BANDS - 1) as f64) as usize;
        out.bands[band] += 1;
        out.with_tempo += 1;
    }
    out
}

/// A list's profile (the owner, 2026-10-23): what its tracks are like, shown on top of it. Its most telling style tags
/// and artists (common in the list, rare in the library, on at least a few of its tracks), each number's density with
/// its middle half and middle on one scale for every list (the library's own, tempo today's 60 to 180 BPM), and how
/// far each of CLAP's moods sits above or below the library's. A number all its tracks share (an album's year) is
/// that one value, no spread (`one`; the owner, 2026-10-23: shown as the value, not as a graph).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "ListProfileData"))]
pub struct Profile {
    pub tracks: usize,
    /// How many CLAP heard (the moods, danceability).
    pub heard: usize,
    pub styles: Vec<String>,
    pub artists: Vec<String>,
    pub numbers: Vec<NumberRow>,
    pub moods: Vec<MoodLift>,
}

/// One number of a profile: its scale (`lo` to `hi`), the density over it (`DENSITY_BINS`), its middle half and middle.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "ListProfileNumber"))]
pub struct NumberRow {
    /// "tempo", "energy", "danceability", "year": the only keys `profile_in` writes, so the page may switch on them.
    #[cfg_attr(feature = "ts", ts(type = "\"tempo\" | \"energy\" | \"danceability\" | \"year\""))]
    pub key: &'static str,
    pub lo: f64,
    pub hi: f64,
    pub bins: Vec<u32>,
    pub q1: f64,
    pub mid: f64,
    pub q3: f64,
    /// Every track has this one value: the row is the value, no density.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub one: Option<f64>,
    /// Drawn on the library's percentiles (energy, danceability; `lo` 0, `hi` 100, the rest in percent): the measure's
    /// value at each hundredth, 0% to 100%, for the page to place a filter's range (in the measure's own values) on
    /// the bar (the owner, 2026-11-02: the filter's window lit on the panel's bars).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub percentiles: Option<Vec<f64>>,
}

/// The profile's numbers drawn on the library's percentiles, not in their own values.
const PERCENTILE_KEYS: [&str; 2] = ["energy", "danceability"];

/// Where `v` falls among the library's hundredths (`table`, 101 values ascending), 0 to 100, between two of them in
/// proportion.
fn percent_in(table: &[f64], v: f64) -> f64 {
    let above = table.partition_point(|t| *t <= v);
    match above {
        0 => 0.0,
        n if n >= table.len() => 100.0,
        n => {
            let (a, b) = (table[n - 1], table[n]);
            (n - 1) as f64 + if b > a { (v - a) / (b - a) } else { 0.0 }
        }
    }
}

/// One of CLAP's moods: the list's middle against the library's, -1 (far below) to 1 (far above).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "ListProfileMood"))]
pub struct MoodLift {
    pub name: &'static str,
    pub lift: f64,
}

/// How many telling style tags and artists a profile names.
const TELLING: usize = 4;

/// The profile of `list` (its tracks' facts) against `library` (every file's).
pub fn profile(list: &[&Facts], library: &[&Facts]) -> Profile {
    profile_in(list, &Scales::of(library))
}

/// What a profile measures a list against, worked out once for the library: each number's scale, each mood's middle
/// and half its spread, and how many tracks have each style tag and artist (their rarity).
pub struct Scales {
    numbers: [(f64, f64); 4],
    /// Energy's and danceability's values at each hundredth of the library, 0% to 100% (`PERCENTILE_KEYS`): their
    /// profile rows are drawn on the library's percentiles; none for tempo and year, kept in their units.
    percentiles: [Option<Vec<f64>>; 4],
    moods: [(f64, f64); 5],
    styles: HashMap<String, usize>,
    artists: HashMap<String, usize>,
    tracks: usize,
}

/// The numbers a profile has, in its order, and where each is in a file's facts.
const PROFILE_NUMBERS: [(&str, fn(&Facts) -> Option<f64>); 4] =
    [("tempo", |f| f.bpm), ("energy", |f| f.energy), ("danceability", |f| f.danceability), ("year", |f| f.year)];

fn sorted(vals: impl IntoIterator<Item = f64>) -> Vec<f64> {
    let mut v: Vec<f64> = vals.into_iter().filter(|x| x.is_finite()).collect();
    v.sort_by(f64::total_cmp);
    v
}

/// How many of `fs` have each name (lowercased), each once per file.
fn name_counts<S: AsRef<str>>(fs: &[&Facts], names: fn(&Facts) -> &[S]) -> HashMap<String, (usize, String)> {
    let mut c: HashMap<String, (usize, String)> = HashMap::new();
    for f in fs {
        for name in names(f).iter().map(AsRef::as_ref).collect::<std::collections::BTreeSet<&str>>() {
            c.entry(name.to_lowercase()).or_insert((0, name.to_string())).0 += 1;
        }
    }
    c
}

impl Scales {
    pub fn of(library: &[&Facts]) -> Self {
        let numbers = PROFILE_NUMBERS.map(|(key, get)| match key {
            "tempo" => (TEMPO_LO, TEMPO_LO + TEMPO_BAND * TEMPO_BANDS as f64),
            // The library's oldest to newest (the owner: its 1950s albums were lost at the 5th percentile, 1993), a
            // year before 1900 being a broken tag ("1").
            "year" => {
                let all = sorted(library.iter().filter_map(|f| f.year).filter(|y| *y >= 1900.0));
                (all.first().copied().unwrap_or(1900.0), all.last().copied().unwrap_or(2100.0))
            }
            _ => {
                let all = sorted(library.iter().filter_map(|f| get(f)));
                (crate::similarity::quantile(&all, 0.05), crate::similarity::quantile(&all, 0.95))
            }
        });
        let moods = std::array::from_fn(|k| {
            let all = sorted(library.iter().filter_map(|f| f.clap_moods.map(|m| m[k] as f64)));
            let half = (crate::similarity::quantile(&all, 0.95) - crate::similarity::quantile(&all, 0.05)) / 2.0;
            (crate::similarity::quantile(&all, 0.5), half.max(f64::EPSILON))
        });
        let percentiles = PROFILE_NUMBERS.map(|(key, get)| {
            let all = sorted(library.iter().filter_map(|f| get(f)));
            (PERCENTILE_KEYS.contains(&key) && !all.is_empty())
                .then(|| (0..=100).map(|p| crate::similarity::quantile(&all, f64::from(p) / 100.0)).collect())
        });
        let counts = |names| name_counts(library, names).into_iter().map(|(k, (c, _))| (k, c)).collect();
        Scales { numbers, percentiles, moods, styles: counts(|f| &f.styles), artists: counts(|f| &f.artists), tracks: library.len() }
    }
}

/// The profile of `list` against the library's `scales`.
pub fn profile_in(list: &[&Facts], scales: &Scales) -> Profile {
    let n = list.len();
    let mut out = Profile { tracks: n, heard: list.iter().filter(|f| f.clap_moods.is_some()).count(), ..Profile::default() };
    out.styles = telling(list, &scales.styles, scales.tracks, |f| &f.styles);
    out.artists = telling(list, &scales.artists, scales.tracks, |f| &f.artists);
    for (((key, get), (lo, hi)), table) in PROFILE_NUMBERS.into_iter().zip(scales.numbers).zip(&scales.percentiles) {
        // Energy and danceability as the library's percentiles (the owner, 2026-11-02): "more than 40% of my library",
        // evenly spread whatever the measure's own range, nothing off the bar; tempo and year in BPM and years.
        let at = |v: f64| table.as_deref().map_or(v, |t| percent_in(t, v));
        let (lo, hi) = if table.is_some() { (0.0, 100.0) } else { (lo, hi) };
        let mine = sorted(list.iter().filter_map(|f| get(f)).map(at));
        let Some(&first) = mine.first() else { continue };
        let percentiles = table.clone();
        if mine.last() == Some(&first) {
            out.numbers.push(NumberRow { key, lo: first, hi: first, bins: Vec::new(), q1: first, mid: first, q3: first, one: Some(first), percentiles });
            continue;
        }
        let q = |p| crate::similarity::quantile(&mine, p);
        out.numbers.push(NumberRow { key, lo, hi, bins: density(mine.iter().copied(), lo, hi), q1: q(0.25), mid: q(0.5), q3: q(0.75), one: None, percentiles });
    }
    if out.heard > 0 {
        for (k, name) in crate::similarity::MOODS.into_iter().enumerate() {
            let mine = sorted(list.iter().filter_map(|f| f.clap_moods.map(|m| m[k] as f64)));
            let (middle, half) = scales.moods[k];
            let lift = (crate::similarity::quantile(&mine, 0.5) - middle) / half;
            out.moods.push(MoodLift { name, lift: lift.clamp(-1.0, 1.0) });
        }
    }
    out
}

/// What a moment asks of the music (`app::moment`): its energy, where on the library's scale (its 5th to 95th
/// percentile: 0 calm, 1 intense), and, when the weather is known, how happy, sad and relaxed against the library (a
/// `MoodLift`'s scale: -1 far below its middle, 1 far above).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "MomentTarget"))]
pub struct Target {
    pub energy: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mood: Option<[f64; 3]>,
}

/// How much each part of a target counts: energy, then happy, sad and relaxed.
const TARGET_WEIGHTS: [f64; 4] = [2.0, 1.0, 0.7, 0.5];
/// What a track CLAP has not heard is further away, its moods unknown.
const MOODS_UNHEARD: f64 = 0.1;

impl Scales {
    /// How far a file is from a target (0 on it); none without AudioMuse's energy.
    pub fn off(&self, f: &Facts, t: &Target) -> Option<f64> {
        let (lo, hi) = self.numbers[1];
        let energy = ((f.energy? - lo) / (hi - lo).max(f64::EPSILON)).clamp(0.0, 1.0);
        let mut off = TARGET_WEIGHTS[0] * (energy - t.energy).powi(2);
        if let Some(mood) = t.mood {
            match f.clap_moods {
                Some(m) => {
                    for (k, want) in mood.into_iter().enumerate() {
                        let (middle, half) = self.moods[k];
                        let lift = ((m[k] as f64 - middle) / half).clamp(-1.0, 1.0);
                        off += TARGET_WEIGHTS[k + 1] * ((lift - want) / 2.0).powi(2);
                    }
                }
                None => off += MOODS_UNHEARD,
            }
        }
        Some(off)
    }
}

/// The files AudioMuse heard, nearest a target first, each with how far.
pub fn nearest<'a>(among: &[&'a Facts], scales: &Scales, t: &Target) -> Vec<(&'a Facts, f64)> {
    let mut all: Vec<(&Facts, f64)> = among.iter().filter_map(|f| Some((*f, scales.off(f, t)?))).collect();
    all.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.rel.cmp(&b.0.rel)));
    all
}

/// Where a Sounds like crate's handle can stop (as lib/LikeCurve tidies it): every 5 up to 100, every 10 up to 400,
/// every 50 after, from `LIKE_FEWEST` to `most`.
pub fn like_steps(most: usize) -> Vec<usize> {
    (LIKE_FEWEST..=most.min(LIKE_MOST)).filter(|n| if *n < 100 { n % 5 == 0 } else if *n < 400 { n % 10 == 0 } else { n % 50 == 0 }).collect()
}

/// The profile of each of the first `n` of `closest` at every step a handle can stop at (the owner, 2026-10-23: the
/// profile follows the drag), against the library's `scales`, worked out at once so a drag asks nothing more.
pub fn profiles_along(closest: &[&Facts], scales: &Scales) -> Vec<(usize, Profile)> {
    like_steps(closest.len()).into_iter().map(|n| (n, profile_in(&closest[..n], scales))).collect()
}

/// The names most telling of a list: on many of its tracks and few of the library's (`library`: how many of its
/// `total` tracks have each, lowercased; tf-idf, as one similarity weighs words), on at least two of its tracks or a
/// twentieth of them (one odd tag does not lead an album).
fn telling<S: AsRef<str>>(list: &[&Facts], library: &HashMap<String, usize>, total: usize, names: fn(&Facts) -> &[S]) -> Vec<String> {
    let mine = name_counts(list, names);
    let least = if list.len() < 2 { 1 } else { 2.max(list.len().div_ceil(20)) };
    let total = total.max(1) as f64;
    let mut weighed: Vec<(f64, String)> = mine
        .into_iter()
        .filter(|(_, (c, _))| *c >= least)
        .map(|(k, (c, name))| (c as f64 / list.len() as f64 * (total / library.get(&k).copied().unwrap_or(1).max(1) as f64).ln(), name))
        .filter(|(w, _)| *w > 0.0)
        .collect();
    weighed.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    weighed.into_iter().take(TELLING).map(|(_, n)| n).collect()
}

/// What the axes test about one track of the libraries: read from one of its files, the copy that plays for most people.
/// A file with no track yet stands for itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    /// The playlist line of the file it is read from: relative to Music, climbing out of it for a file in an Incoming
    /// folder ("../lidarr-music/X/01.flac"), so a Music file's line never is an Incoming one's.
    pub rel: String,
    /// The lines of its other files. What was said of a track was said by the line of whichever file it was then, so what
    /// is kept by line goes through `every_line`, or a playlist entry on another copy would seem to name nothing.
    pub lines: Vec<String>,
    /// The catalogue folders it lies in, the file it is read from first (what a library switched off leaves out:
    /// `on_for`).
    pub folders: Vec<i64>,
    /// When the catalogue first saw its track (epoch seconds; a moved file keeps it): when it came into the library.
    pub born: Option<i64>,
    pub genres: Vec<Arc<str>>,
    pub year: Option<f64>,
    pub bpm: Option<f64>,
    /// Rhythm (0.15, `analysis::rhythm`): four on the floor as measured (0 to 1), and the time signature Beat this!'s
    /// downbeats make sure ("4/4"); none where not measured or not sure.
    pub four: Option<f32>,
    pub meter: Option<String>,
    /// AudioMuse's (decision 0054): its energy and CLAP's danceability as 0 to 100, CLAP's moods that stand out, its
    /// style tags; none where AudioMuse has not heard the file.
    pub energy: Option<f64>,
    pub danceability: Option<f64>,
    pub moods: Vec<Arc<str>>,
    pub styles: Vec<Arc<str>>,
    /// The library's words of its album that are tags (0.9.7, `app::words`): Last.fm's, MusicBrainz's, the household's.
    pub tags: Vec<Arc<str>>,
    /// Its track in the catalogue, and AudioMuse's "sounds like" vector of it (unit length; none where not heard): the
    /// one vector, which `similarity::Library` shares.
    pub track: Option<i64>,
    pub sound: Option<Arc<[f32]>>,
    /// Its artists and album artist (a compilation's left out), for a list's profile.
    pub artists: Vec<Arc<str>>,
    /// Every artist its track credits, main and featured, by the catalogue's credit (`ar-<n>`; a library of its own may key them so
    /// otherwise): what the artists excluded everywhere (decision 0083) and an artist seed are matched against (NAMES.11, NAMES.17,
    /// CRED.26; DC3a 3a-3). Never a credit's text cut into names (F54.4 (3)).
    pub credits: Vec<Arc<str>>,
    /// Each of `credits`' one name, in its order: what the Artist filter offers and matches by (OQ-NAMES-5 (a)).
    pub credit_names: Vec<Arc<str>>,
    /// CLAP's score of each mood, in `similarity::MOODS`' order; none until CLAP heard it.
    pub clap_moods: Option<[f32; 5]>,
    /// Its length (s); lossless or its bitrate's class (`quality_of`); its key, as one spelling (`key_name`).
    pub length: Option<f64>,
    pub quality: Option<String>,
    pub key: Option<String>,
    /// Its album's release types as shown ("EP", "Live"), primary first (0.9.6); empty where not known.
    pub release_types: Vec<Arc<str>>,
    /// Its album's id (0.11, quick crates: the Album axis, an album seed); one copy shared by its tracks. None where
    /// the library has not built it.
    pub album: Option<Arc<str>>,
    /// Its labels (0.11, quick crates): its tags' (LABEL, ID3 TPUB, PUBLISHER), else what Discogs said of its album
    /// where that is kept (never asked for here: the Discogs rounds fill it in).
    pub labels: Vec<Arc<str>>,
    /// Its record's labels by their ids for life (`la-<n>`), as the catalogue ties them (SCENARIOS-DC3 LBL.7, UPG.10): what a label
    /// put out everywhere and a crate's "Label is" kept by id match. Never a label's name: `labels` is the words'.
    pub label_ids: Vec<Arc<str>>,
    /// What the words' store (decision 0097) weighs as read ([`ReadWords`]): none where there is nothing, and once read.
    pub read_words: Option<Box<ReadWords>>,
    /// Its record's title and its own, as served (issue #5: the title axes); none where not known. The record's one copy is
    /// shared by its tracks.
    pub record_title: Option<Arc<str>>,
    pub title: Option<Arc<str>>,
}

/// Words as [`Facts`] holds them (genres, styles, moods, artists, labels and the rest): each a copy of its own. A build shares
/// one copy of each word among its files instead (0.19 memory, stage C: ~60 MB of the same words copied per file).
pub fn word_list<S: AsRef<str>>(words: impl IntoIterator<Item = S>) -> Vec<Arc<str>> {
    words.into_iter().map(|w| Arc::from(w.as_ref())).collect()
}

/// Every word of the facts (each list of [`Facts`]' words) pointed at one copy of its text, the same for every file that says
/// it: a build's words held once (0.19 memory, stage C). Its words' count, one a text.
pub fn share_words(facts: &mut [Facts]) -> usize {
    let mut one: HashSet<Arc<str>> = HashSet::new();
    for f in facts {
        for list in f.word_lists_mut() {
            for w in list.iter_mut() {
                match one.get(&**w) {
                    Some(kept) => *w = kept.clone(),
                    None => {
                        one.insert(w.clone());
                    }
                }
            }
        }
    }
    one.len()
}

/// A file's words as read, for the words' store (decision 0097) to sort and weigh before it makes `Facts`' words its own:
/// its files' STYLE and MOOD words, and AudioMuse's top styles with their scores (GEN.26: a record's AudioMuse word rises by
/// its average score over the heard tracks; `styles` holds their names until then).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReadWords {
    pub style: Vec<String>,
    pub mood: Vec<String>,
    pub heard: Vec<(String, f32)>,
}

/// What a listener did with a line (the owner, 2026-10-23: crates on plays, last played and rating): how often it was
/// played, when last (epoch s), and its album's stars. An account's own: `World::uses`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Use {
    pub plays: u32,
    pub last: Option<i64>,
    pub rating: Option<u8>,
    /// How often it was skipped (the owner, 2026-11-02: Second chance's Skips): its history's plays that ended skipped
    /// before they counted.
    pub skips: u32,
}

/// A score at or over this is four on the floor.
pub const FOUR_ON_THE_FLOOR: f32 = 0.55;

/// Whether a track is four on the floor, as measured (`analysis::rhythm`).
fn four_on_the_floor(f: &Facts) -> bool {
    f.four.is_some_and(|s| s >= FOUR_ON_THE_FLOOR)
}

/// A file's quality as the crates offer it: lossless, else its bitrate's class.
pub fn quality_of(format: Option<&str>, kbps: Option<i64>) -> Option<String> {
    let lossless = format.is_some_and(|f| ["FLAC", "ALAC", "WAV", "AIFF", "APE", "WAVPACK", "WV"].iter().any(|l| f.eq_ignore_ascii_case(l)));
    Some(match kbps {
        _ if lossless => "Lossless",
        Some(k) if k >= 300 => "320 kbps",
        Some(k) if k >= 240 => "256 kbps",
        Some(k) if k >= 180 => "192 kbps",
        Some(_) => "Under 192 kbps",
        None => return None,
    }
    .to_string())
}

/// A key as one spelling ("D minor", "F# major"), from a tag's ("Dm", "F#maj", "Eb minor") or AudioMuse's; none for
/// what is not a key (Camelot's "8A" and the like).
pub fn key_name(raw: &str) -> Option<String> {
    let t = raw.trim();
    let mut c = t.chars();
    let letter = c.next()?.to_ascii_uppercase();
    if !('A'..='G').contains(&letter) {
        return None;
    }
    let rest: String = c.collect();
    let (accidental, rest) = match rest.chars().next() {
        Some('#' | '♯') => ("#", &rest[rest.chars().next().map_or(0, char::len_utf8)..]),
        // Right after the letter, a "b" is always a flat ("Bb", "Eb minor"); the minor is an "m".
        Some('b' | '♭') => ("b", &rest[rest.chars().next().map_or(0, char::len_utf8)..]),
        _ => ("", rest.as_str()),
    };
    let mode = match rest.trim().to_lowercase().as_str() {
        "" | "maj" | "major" | "ma" => "major",
        "m" | "min" | "minor" | "mi" => "minor",
        _ => return None,
    };
    Some(format!("{letter}{accidental} {mode}"))
}

impl Facts {
    /// Its lists of words, every one: what a build shares (`share_words`) and the facts' gauge counts.
    pub fn word_lists(&self) -> [&Vec<Arc<str>>; 10] {
        [&self.genres, &self.moods, &self.styles, &self.tags, &self.artists, &self.credits, &self.credit_names, &self.release_types, &self.labels, &self.label_ids]
    }

    /// [`Facts::word_lists`], to change.
    pub fn word_lists_mut(&mut self) -> [&mut Vec<Arc<str>>; 10] {
        [
            &mut self.genres,
            &mut self.moods,
            &mut self.styles,
            &mut self.tags,
            &mut self.artists,
            &mut self.credits,
            &mut self.credit_names,
            &mut self.release_types,
            &mut self.labels,
            &mut self.label_ids,
        ]
    }

    /// Every playlist line it goes by, the file it is read from first.
    pub fn every_line(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.rel.as_str()).chain(self.lines.iter().map(String::as_str))
    }

    /// Its song id, as what is left out and excluded name it: none for a file no track holds yet.
    pub fn song(&self) -> Option<String> {
        self.track.map(crate::ids::song)
    }

    /// The playlists holding it, by any of its lines, each once.
    fn lists<'a>(&self, membership: &'a HashMap<String, Vec<String>>) -> Vec<&'a String> {
        let mut lists: Vec<&String> = Vec::new();
        for l in self.every_line().filter_map(|l| membership.get(l)).flatten() {
            if !lists.contains(&l) {
                lists.push(l);
            }
        }
        lists
    }

    /// What the one similarity knows of the file from its facts (the radio's and the crates' alike: one reading of a
    /// track, the owner's "one profile computation", 2026-10-23): genres, AudioMuse's styles, year, tempo, energy,
    /// danceability and CLAP's moods. `intern` numbers a name of a kind (2 genres, 3 styles; any case). Its playlists,
    /// artists and album tags are the caller's (the radio knows the artists' ids, the crates the playlists' lines).
    pub fn like(&self, mut intern: impl FnMut(usize, &str) -> u32) -> Track {
        Track {
            genres: self.genres.iter().map(|g| intern(2, g)).collect(),
            styles: self.styles.iter().map(|x| intern(3, x)).collect(),
            // The library's words that are tags (0.9.7: the household's album tags among them, with Last.fm's,
            // MusicBrainz's and the files' grouping).
            tags: self.tags.iter().map(|x| intern(4, x)).collect(),
            year: self.year.filter(|y| y.is_finite() && *y > 0.0).map(|y| y as u32),
            bpm: self.bpm.filter(|b| b.is_finite() && *b > 0.0).map(|b| b as f32),
            energy: self.energy.map(|e| (e / 100.0) as f32),
            danceability: self.danceability.map(|d| (d / 100.0) as f32),
            moods: self.clap_moods,
            ..Track::default()
        }
    }
}

/// The tracks by every line they go by: a line kept from before finds its track, whichever copy it names.
pub fn by_line<'a>(files: impl IntoIterator<Item = &'a Facts>) -> HashMap<&'a str, &'a Facts> {
    files.into_iter().flat_map(|f| f.every_line().map(move |l| (l, f))).collect()
}

/// A compilation's album artist ("Various Artists"): no artist.
pub fn various(name: &str) -> bool {
    matches!(name.trim().to_lowercase().as_str(), "various artists" | "various" | "va" | "verschiedene interpreten")
}

/// A placeholder part of a credit ("Carlos Niño & Friends"'s "Friends"; a title's "(feat. Friends)"): no one, never an artist, a
/// chip, a filter value, an Out entry or a featured credit (SCENARIOS-DC3 F54, OQ-DC3-5 (a): a short fixed list, beside
/// `various()`; SCENARIOS-CRED CRED.24 (p16), T-CRED-30). For a credit's parts only: a whole credit that is a band's name stays its
/// artist (T-DC3-38), which is the caller's to keep.
pub fn placeholder(name: &str) -> bool {
    matches!(name.trim().to_lowercase().as_str(), "friends" | "others" | "guests")
}

/// What the axes test about the library as a whole: which playlists hold a line, which lines are favourites.
pub struct World<'a> {
    pub membership: &'a HashMap<String, Vec<String>>,
    /// `None`: the favourites are not known (the media server could not be asked).
    pub favourites: Option<&'a HashSet<String>>,
    /// The lines whose album has the viewer's heart on (the Library's album favourites); `None`: not known.
    pub favourite_albums: Option<&'a HashSet<String>>,
    /// What the viewer did with each line (plays, last played, rating); `None`: not known.
    pub uses: Option<&'a HashMap<String, Use>>,
    /// Now (epoch s): Last played and Added are counted in days back from it.
    pub now: i64,
    /// The lines that fit the viewer's taste (Fits your taste: `FITS_SHARE` of the library, the best fitting), when a
    /// condition asks; `None`: not known.
    pub fits: Option<&'a HashSet<String>>,
}

/// The share of the library, the best fitting, that fits a taste (Fits your taste, the owner 2026-11-02: a yes or no
/// where Best match is an order).
pub const FITS_SHARE: f64 = 0.25;

const AXES: [(&str, &str, Kind); 29] = [
    ("favourite", "Favourite", Kind::YesNo),
    ("favourite_album", "Favourite album", Kind::YesNo),
    // The viewer's taste as a yes or no (the owner, 2026-11-02, Second chance): the best-fitting share of the library.
    ("fit", "Fits your taste", Kind::YesNo),
    ("playlist", "In playlist", Kind::Membership),
    // The listener's (the owner, 2026-10-23: "a big oversight"): how often and how lately played (days ago; never played
    // is longer ago than any), how lately added (days ago), the album's stars.
    ("plays", "Play count", Kind::Range),
    // How often skipped (the owner, 2026-11-02: "skipped often but fits your taste").
    ("skips", "Skips", Kind::Range),
    ("played", "Last played", Kind::Range),
    ("added", "Added", Kind::Range),
    ("rating", "Rating", Kind::Range),
    ("genre", "Genre", Kind::Values),
    ("artist", "Artist", Kind::Values),
    // By album (its id: names alike are not one album; no values listed, its chips come from search) and by label
    // (0.11, quick crates: "by this album" a chip as well as a seed; the label the tags name, else Discogs').
    ("album", "Record", Kind::Values),
    // A record's title and a track's own, by text (issue #5, the owner: both, one rule).
    ("title", "Record title", Kind::Text),
    ("track_title", "Track title", Kind::Text),
    ("label", "Label", Kind::Values),
    // The album's release type (0.9.6, the owner: hide EPs and singles); an album of no known type has none.
    ("type", "Type", Kind::Values),
    ("year", "Year", Kind::Range),
    ("bpm", "BPM", Kind::Range),
    // Rhythm (the owner, 2026-11-02): a kick on every beat, and the beats a bar.
    ("four", "Four on the floor", Kind::YesNo),
    ("meter", "Time signature", Kind::Values),
    // Length in minutes; quality (lossless or a bitrate's class); key.
    ("length", "Length", Kind::Range),
    ("quality", "Quality", Kind::Values),
    ("key", "Key", Kind::Values),
    // AudioMuse's (decision 0054; the owner: crates select on all four).
    ("mood", "Mood", Kind::Values),
    ("energy", "Energy", Kind::Range),
    ("danceability", "Danceability", Kind::Range),
    ("style", "Style", Kind::Values),
    // The library's words that are tags (0.9.7).
    ("tag", "Tag", Kind::Values),
    // One similarity's sound (the owner, 2026-10-23); seeded from a track or an album, not added by hand.
    ("like", "Sounds like", Kind::Like),
];

/// Names as the items have them, the most common first (a genre's or a style's, in any case), each with how many items
/// have it among their tracks.
fn by_count<'a, S: AsRef<str> + 'a>(items: &[&[&'a Facts]], names: fn(&'a Facts) -> &'a [S]) -> Vec<(String, usize)> {
    keyed_count(items, |f| names(f).iter().map(|n| (n.as_ref().to_lowercase(), n.as_ref())))
}

/// [`by_count`]'s names and counts apart, as an axis keeps them.
fn counted<'a, S: AsRef<str> + 'a>(items: &[&[&'a Facts]], names: fn(&'a Facts) -> &'a [S]) -> (Vec<String>, Vec<usize>) {
    by_count(items, names).into_iter().unzip()
}

/// Each credited artist's one name (`Facts::credit_names`, the catalogue's credits by id), once a name, the most common first,
/// with how many items credit it among their tracks: a featured artist counts for her track (CRED.26). By name until conditions
/// keep ids (the UPG run): two namesakes are one value.
fn credits_by_count(items: &[&[&Facts]]) -> Vec<(String, usize)> {
    keyed_count(items, |f| crate::excluded_artists::keyed(&f.credit_names))
}

/// `by_count` by each name's key (`each`: a file's names, each with its key), each named as first met.
fn keyed_count<'a, I: Iterator<Item = (String, &'a str)>>(items: &[&[&'a Facts]], each: impl Fn(&'a Facts) -> I) -> Vec<(String, usize)> {
    let mut seen: HashMap<String, (String, usize)> = HashMap::new();
    for tracks in items {
        let mut here = HashSet::new();
        for (key, n) in tracks.iter().flat_map(|f| each(*f)) {
            if here.insert(key.clone()) {
                seen.entry(key).or_insert_with(|| (n.to_string(), 0)).1 += 1;
            }
        }
    }
    let mut all: Vec<(String, usize)> = seen.into_values().collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    all
}

pub fn is_axis(key: &str) -> bool {
    AXES.iter().any(|(k, _, _)| *k == key)
}

/// The axes a track has several values on (0.13, decision 0088): the only ones "all of" asks on (`Value::AllOf`).
pub const ALL_OF_AXES: [&str; 4] = ["genre", "style", "mood", "tag"];

/// Why these conditions cannot be worked out, where one asks what its axis cannot answer (0.13, decision 0088: all of
/// on an axis a track has one value on, a year, a key): one short line naming the axis. None: all can.
pub fn not_taken(conditions: &[Condition]) -> Option<String> {
    let c = conditions.iter().find(|c| matches!(c.value, Value::AllOf { .. }) && !ALL_OF_AXES.contains(&c.axis.as_str()))?;
    let label = AXES.iter().find(|(k, _, _)| *k == c.axis).map_or(c.axis.as_str(), |(_, l, _)| *l);
    Some(format!("{label} takes one value, not all of several."))
}

/// What an id in a crate's conditions names (0.13, decision 0088): the page shows the name, not the id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "CrateNameKind"))]
pub enum NameKind {
    Artist,
    Album,
    Track,
}

impl NameKind {
    /// By the id's prefix (`ar-`, `al-`, `tr-`); none for anything else.
    pub fn of(id: &str) -> Option<Self> {
        use crate::ids::{ALBUM, ARTIST, SONG};
        if id.starts_with(ARTIST) {
            Some(NameKind::Artist)
        } else if id.starts_with(ALBUM) {
            Some(NameKind::Album)
        } else if id.starts_with(SONG) {
            Some(NameKind::Track)
        } else {
            None
        }
    }
}

/// An id's name as the library has it (an artist's name, an album's or a track's title), and what it names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "CrateName"))]
pub struct Named {
    pub name: String,
    pub kind: NameKind,
}

/// The library ids in conditions (0.13, decision 0088), each once, in order: a Sounds like's seeds, the Album axis'
/// values. A seed that is no library id (a Bandcamp preview) is not one.
pub fn named_ids(conditions: &[Condition]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for c in conditions {
        let these: &[String] = match (&c.value, c.axis.as_str()) {
            (Value::Like { of, .. }, _) => of,
            // An "Artist is" kept by id (UPG.4): its artists, and an own list's records and tracks.
            (Value::AnyOf { values } | Value::AllOf { values }, "album" | "artist") => values,
            _ => &[],
        };
        for id in these {
            if NameKind::of(id).is_some() && !ids.contains(id) {
                ids.push(id.clone());
            }
        }
    }
    ids
}

/// The same ids moved (the first start of 0.16): `new` says what an id became, none for one that stays as it is. Two that become
/// one are one, a seed's weight added to the seed it joined, as both counted. What `named_ids` reads and this moves must be the
/// same places, or a saved crate shows one seed and keeps another.
pub fn move_named(conditions: &mut [Condition], new: &mut dyn FnMut(&str) -> Option<String>) {
    for c in conditions {
        let (these, weights) = match (&mut c.value, c.axis.as_str()) {
            (Value::Like { of, weights, .. }, _) => (of, Some(weights)),
            (Value::AnyOf { values } | Value::AllOf { values }, "album" | "artist") => (values, None),
            _ => continue,
        };
        let (mut moved, mut weighed): (Vec<String>, Vec<f32>) = (Vec::with_capacity(these.len()), Vec::new());
        for (i, id) in these.iter().enumerate() {
            let id = if NameKind::of(id).is_some() { new(id).unwrap_or_else(|| id.clone()) } else { id.clone() };
            let weight = weights.as_ref().and_then(|w| w.get(i)).copied();
            match moved.iter().position(|m| *m == id) {
                Some(at) => {
                    if let (Some(w), Some(kept)) = (weight, weighed.get_mut(at)) {
                        *kept += w;
                    }
                }
                None => {
                    moved.push(id);
                    weighed.extend(weight);
                }
            }
        }
        *these = moved;
        if let Some(weights) = weights {
            *weights = weighed;
        }
    }
}

/// The axes with their domains in this library: genres, moods and styles most common first, the years', BPMs',
/// energies' and danceabilities' span.
// The tests' own: nothing else uses it (no warning in the server's build).
#[cfg(test)]
pub fn axes<'a>(files: impl IntoIterator<Item = &'a Facts>, playlists: &[String]) -> Vec<AxisView> {
    let one: Vec<[&Facts; 1]> = files.into_iter().map(|f| [f]).collect();
    let items: Vec<&[&Facts]> = one.iter().map(|f| f.as_slice()).collect();
    list_axes(&items, playlists, None, None, 0)
}

/// The crate editor's axes as disjunctive facets (the owner, 2026-12-08, from 0.19.0's staging hour: Hip Hop chosen, the Style
/// chips still counted the whole library, Downtempo first): each axis's values counted over the files every other condition that
/// is on holds for, its own left out (Meilisearch's disjunctive facets, Solr's JSON faceting with `excludeTags`); sorted by that
/// count, a value at 0 last and still there to be found. `whole`: the axes over all `files`; `count` the axes over some of them.
/// A Sounds like or a moment picks among the files rather than judging each (`Value::ranks`): no count leaves it out.
pub fn disjunctive(whole: Vec<AxisView>, files: &[&Facts], conditions: &[Condition], w: &World, count: impl Fn(&[&Facts]) -> Vec<AxisView>) -> Vec<AxisView> {
    let judging: Vec<&Condition> = conditions.iter().filter(|c| c.enabled && c.complete() && !c.value.ranks()).take(64).collect();
    // Each file's failing conditions, a bit each.
    let sets: Vec<u64> = files.iter().map(|f| judging.iter().enumerate().filter(|(_, c)| !item_holds(c, &[*f], w)).fold(0, |set, (k, _)| set | (1 << k))).collect();
    let bits: Vec<(&str, u64)> = judging.iter().enumerate().map(|(k, c)| (c.axis.as_str(), 1 << k)).collect();
    recount(whole, &sets, &bits, |at| count(&at.iter().map(|&i| files[i]).collect::<Vec<_>>()))
}

/// Disjunctive facets over items already judged (the Filter sheet's, the owner 2026-12-11: as the crate editor's): `sets` each
/// item's failing causes, a bit each; `bits` the bits of each axis's conditions. An item counts on an axis when it fails nothing,
/// or only that axis's conditions; a cause of no axis (a switch) leaves it out of every count. `count` gives the axes over the
/// items at some places; `whole`, over all of them, keeps every value.
pub fn recount(whole: Vec<AxisView>, sets: &[u64], bits: &[(&str, u64)], count: impl Fn(&[usize]) -> Vec<AxisView>) -> Vec<AxisView> {
    let over = |own: u64| -> Vec<AxisView> { count(&sets.iter().enumerate().filter(|(_, s)| **s & !own == 0).map(|(i, _)| i).collect::<Vec<_>>()) };
    let held = over(0);
    let mut by_axis: Vec<(&str, u64)> = Vec::new();
    for &(axis, bit) in bits {
        match by_axis.iter_mut().find(|(a, _)| *a == axis) {
            Some(e) => e.1 |= bit,
            None => by_axis.push((axis, bit)),
        }
    }
    let own: HashMap<&str, Vec<AxisView>> = by_axis.iter().map(|&(axis, bit)| (axis, over(bit))).collect();
    whole
        .into_iter()
        .map(|mut a| {
            if a.counts.is_empty() {
                return a;
            }
            let from = own.get(a.key).unwrap_or(&held);
            let counted: HashMap<&str, usize> = from.iter().find(|b| b.key == a.key).map(|b| b.values.iter().map(String::as_str).zip(b.counts.iter().copied()).collect()).unwrap_or_default();
            let mut rows: Vec<(String, usize, Option<u8>)> =
                a.values.iter().enumerate().map(|(i, v)| (v.clone(), counted.get(v.as_str()).copied().unwrap_or(0), a.layers.get(i).copied())).collect();
            if a.kind == Kind::Values {
                // Stable: values of one count keep the library's order.
                rows.sort_by_key(|r| std::cmp::Reverse(r.1));
            }
            a.values = rows.iter().map(|r| r.0.clone()).collect();
            a.counts = rows.iter().map(|r| r.1).collect();
            if !a.layers.is_empty() {
                a.layers = rows.iter().filter_map(|r| r.2).collect();
            }
            a
        })
        .collect()
}

/// The axes over a list in view (decision 0061, the Filter sheet), its items each a group of tracks (a list of tracks:
/// one each): genres, moods and styles most common first with how many items have each among their tracks, the
/// ranges' span over the tracks, and how many items have a value on each axis. `membership` counts the playlists'
/// items too. `now` (epoch s): Last played and Added are counted in days back from it.
pub fn list_axes(items: &[&[&Facts]], playlists: &[String], membership: Option<&HashMap<String, Vec<String>>>, uses: Option<&HashMap<String, Use>>, now: i64) -> Vec<AxisView> {
    let tracks = || items.iter().flat_map(|t| t.iter().copied());
    let used = |f: &Facts| uses.map(|u| u.get(&f.rel).copied().unwrap_or_default());
    // A number axis' value of a file (none where not known; never played has no last play here, only in a test).
    let number = |key: &str, f: &Facts| -> Option<f64> {
        match key {
            "year" => f.year,
            "bpm" => f.bpm,
            "energy" => f.energy,
            "danceability" => f.danceability,
            "length" => f.length.map(minutes),
            "added" => f.born.map(|b| days_ago(now, b)),
            "plays" => used(f).map(|u| f64::from(u.plays)),
            "skips" => used(f).map(|u| f64::from(u.skips)),
            "played" => used(f).and_then(|u| u.last).map(|t| days_ago(now, t)),
            "rating" => used(f).and_then(|u| u.rating).map(f64::from),
            _ => None,
        }
    };
    let span = |key: &str| {
        let vals: Vec<f64> = tracks().filter_map(|f| number(key, f)).collect();
        let min = vals.iter().copied().fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.min(v))));
        let max = vals.iter().copied().fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
        (min, max, items.iter().filter(|t| t.iter().any(|f| number(key, f).is_some())).count())
    };
    let known = |has: fn(&Facts) -> bool| items.iter().filter(|t| t.iter().any(|f| has(f))).count();
    // Whether some item's tracks differ on an axis: by what each says on it.
    let varies = |key: &str| {
        let said = |f: &Facts| -> String {
            match key {
                "favourite" | "like" => f.rel.clone(),
                // One album, one heart: its tracks are in one folder.
                "favourite_album" => f.rel.rsplit_once('/').map_or("", |(d, _)| d).to_string(),
                "playlist" => membership.map(|m| f.lists(m).into_iter().map(String::as_str).collect::<Vec<_>>().join("|")).unwrap_or_default(),
                "genre" => f.genres.iter().map(|g| g.to_lowercase()).collect::<Vec<_>>().join("|"),
                "artist" => f.credits.join("|"),
                "album" => f.album.as_deref().unwrap_or_default().to_string(),
                "label" => f.labels.join("|"),
                "type" => f.release_types.join("|"),
                "mood" => f.moods.join("|"),
                "style" => f.styles.join("|"),
                "tag" => f.tags.join("|"),
                "quality" => f.quality.clone().unwrap_or_default(),
                "key" => f.key.clone().unwrap_or_default(),
                "four" => format!("{}", four_on_the_floor(f)),
                "meter" => f.meter.clone().unwrap_or_default(),
                "played" => format!("{:?}", used(f).map(|u| u.last)),
                key => format!("{:?}", number(key, f)),
            }
        };
        items.iter().any(|t| t.len() > 1 && t.iter().any(|f| said(f) != said(t[0])))
    };
    AXES.iter()
        .map(|&(key, label, kind)| {
            let mut a = AxisView {
                key,
                label,
                kind,
                values: Vec::new(),
                counts: Vec::new(),
                min: None,
                max: None,
                known: items.len(),
                bins: Vec::new(),
                varies: varies(key),
                layers: Vec::new(),
            };
            match key {
                "playlist" => {
                    a.values = playlists.to_vec();
                    if let Some(m) = membership {
                        let holds = |t: &[&Facts], p: &String| t.iter().any(|f| f.lists(m).contains(&p));
                        a.counts = playlists.iter().map(|p| items.iter().filter(|t| holds(t, p)).count()).collect();
                    }
                }
                "genre" => {
                    (a.values, a.counts) = counted(items, |f| &f.genres);
                    a.known = known(|f| !f.genres.is_empty());
                }
                // Every artist credited, featured and joint ones too (the owner, 2026-10-30), as the axis matches.
                "artist" => {
                    (a.values, a.counts) = credits_by_count(items).into_iter().unzip();
                    a.known = known(|f| !f.credits.is_empty());
                }
                // No values: the library's every album is no list to choose from (0.11, quick crates: an album's chip
                // comes from search's albums, its value the album's id).
                "album" => a.known = known(|f| f.album.is_some()),
                "label" => {
                    (a.values, a.counts) = counted(items, |f| &f.labels);
                    a.known = known(|f| !f.labels.is_empty());
                }
                "type" => {
                    (a.values, a.counts) = counted(items, |f| &f.release_types);
                    a.known = known(|f| !f.release_types.is_empty());
                    a.layers = a.values.iter().map(|v| type_layer(v)).collect();
                }
                "mood" => {
                    (a.values, a.counts) = counted(items, |f| &f.moods);
                    a.known = known(|f| f.danceability.is_some());
                }
                "style" => {
                    (a.values, a.counts) = counted(items, |f| &f.styles);
                    a.known = known(|f| !f.styles.is_empty());
                }
                "tag" => {
                    (a.values, a.counts) = counted(items, |f| &f.tags);
                    a.known = known(|f| !f.tags.is_empty());
                }
                "quality" => {
                    (a.values, a.counts) = counted(items, |f| f.quality.as_slice());
                    a.known = known(|f| f.quality.is_some());
                }
                "key" => {
                    (a.values, a.counts) = counted(items, |f| f.key.as_slice());
                    a.known = known(|f| f.key.is_some());
                }
                "four" => a.known = known(|f| f.four.is_some()),
                "meter" => {
                    (a.values, a.counts) = counted(items, |f| f.meter.as_slice());
                    a.known = known(|f| f.meter.is_some());
                }
                "like" => a.known = known(|f| f.sound.is_some()),
                _ if kind == Kind::Range => (a.min, a.max, a.known) = span(key),
                _ => {}
            }
            if let (Some(lo), Some(hi)) = (a.min, a.max) {
                a.bins = density(tracks().filter_map(|f| number(key, f)), lo, hi);
            }
            a
        })
        .collect()
}

/// Days from `t` to `now` (epoch s).
fn days_ago(now: i64, t: i64) -> f64 {
    ((now - t).max(0) as f64 / 86_400.0).floor()
}

/// Seconds as minutes, to a tenth.
fn minutes(secs: f64) -> f64 {
    (secs / 6.0).round() / 10.0
}

/// Whether every condition that is on, but Sounds like, holds for a file: the files a Sounds like picks its closest
/// among (`resolved`).
pub fn holds_besides_like(conditions: &[Condition], f: &Facts, w: &World) -> bool {
    conditions.iter().filter(|c| c.enabled && !c.value.ranks()).all(|c| holds(c, f, w))
}

impl Value {
    /// Whether it picks the closest among the files (`resolved`): a Sounds like, a moment.
    pub fn ranks(&self) -> bool {
        matches!(self, Value::Like { .. } | Value::Moment { .. })
    }
}

/// Whether a condition holds for a file. A condition on an unknown axis, or with a value its axis does not take, never
/// holds (negated: always), so a crate from a newer version is shown narrower rather than wider.
fn holds(c: &Condition, f: &Facts, w: &World) -> bool {
    // A title by text where there is none (issue #5: a track with no record, or no title) matches neither way, Not included.
    if matches!(c.value, Value::Text { .. }) && !has_value(c, f, w) {
        return false;
    }
    matches(c, f, w) != c.not
}

/// Whether a file matches a condition, its negation aside.
fn matches(c: &Condition, f: &Facts, w: &World) -> bool {
    let within = |v: Option<f64>, min: &Option<f64>, max: &Option<f64>| {
        v.is_some_and(|v| min.is_none_or(|m| v >= m) && max.is_none_or(|m| v <= m))
    };
    let used = || w.uses.map(|u| u.get(&f.rel).copied().unwrap_or_default());
    // All of them, any case (0.13, decision 0088); all of none matches nothing, as any of none.
    // A word compared by its key (0.18.5: "Drum n Bass" is "Drum & Bass"), case ignored as ever.
    let all_of = |values: &[String], has: &[Arc<str>]| !values.is_empty() && values.iter().all(|v| has.iter().any(|h| crate::genres::same(h, v)));
    match (c.axis.as_str(), &c.value) {
        ("plays", Value::Range { min, max }) => within(used().map(|u| f64::from(u.plays)), min, max),
        ("skips", Value::Range { min, max }) => within(used().map(|u| f64::from(u.skips)), min, max),
        // Never played: longer ago than any (in "not in the last year", out of "this month").
        ("played", Value::Range { min, max }) => within(used().map(|u| u.last.map_or(f64::INFINITY, |t| days_ago(w.now, t))), min, max),
        ("added", Value::Range { min, max }) => within(f.born.map(|b| days_ago(w.now, b)), min, max),
        ("rating", Value::Range { min, max }) => within(used().and_then(|u| u.rating).map(f64::from), min, max),
        // Any credited artist (the owner, 2026-10-30), kept by id (UPG.4, T-DC3-36): an artist's its tracks', main or featured,
        // never a namesake's; an own list's record or track by its id; a name no artist here has by a credited artist's one name
        // (T-NAMES-8). "Beck" is never Becky Hill's, never a part of "Beck & Air" (F54.4 (3)).
        ("artist", Value::AnyOf { values }) => {
            let song = f.song();
            values.iter().any(|v| crate::excluded_artists::credits_entry(&f.credits, &f.credit_names, f.album.as_deref(), song.as_deref(), v))
        }
        ("album", Value::AnyOf { values }) => f.album.as_deref().is_some_and(|a| values.iter().any(|v| v == a)),
        // A record's title or a track's own by text, by the one rule (issue #5).
        ("title", Value::Text { how, text }) => f.record_title.as_deref().is_some_and(|t| text_matches(*how, text, t)),
        ("track_title", Value::Text { how, text }) => f.title.as_deref().is_some_and(|t| text_matches(*how, text, t)),
        // A label kept by id (`la-<n>`, UPG.10) matches the records tied to it, by any of their labels; a name no label here has is
        // matched by name, as before the step (T-NAMES-8's way).
        ("label", Value::AnyOf { values }) => values.iter().any(|v| crate::excluded_labels::label_is(&f.label_ids, &f.labels, v)),
        ("type", Value::AnyOf { values }) => types_hold(values, &f.release_types),
        ("length", Value::Range { min, max }) => within(f.length.map(minutes), min, max),
        ("quality", Value::AnyOf { values }) => f.quality.as_ref().is_some_and(|q| values.contains(q)),
        ("key", Value::AnyOf { values }) => f.key.as_ref().is_some_and(|k| values.iter().any(|v| v.eq_ignore_ascii_case(k))),
        ("favourite", Value::Yes) => w.favourites.is_some_and(|s| f.every_line().any(|l| s.contains(l))),
        ("favourite_album", Value::Yes) => w.favourite_albums.is_some_and(|s| f.every_line().any(|l| s.contains(l))),
        ("fit", Value::Yes) => w.fits.is_some_and(|s| f.every_line().any(|l| s.contains(l))),
        ("four", Value::Yes) => four_on_the_floor(f),
        ("meter", Value::AnyOf { values }) => f.meter.as_ref().is_some_and(|m| values.iter().any(|v| v.eq_ignore_ascii_case(m))),
        (LEFT_OUT, Value::AnyOf { values }) => f.song().is_some_and(|s| values.contains(&s)),
        (CREDITED, Value::AnyOf { values }) => {
            crate::excluded_artists::out_by(&f.credits, &f.credit_names, f.album.as_deref(), |e| values.iter().any(|v| v == e))
                || f.song().is_some_and(|s| values.contains(&s))
                || f.label_ids.iter().any(|l| values.iter().any(|v| v.as_str() == &**l))
        }
        ("playlist", Value::AnyOf { values }) => {
            let lists = f.lists(w.membership);
            if values.is_empty() { !lists.is_empty() } else { values.iter().any(|v| lists.contains(&v)) }
        }
        ("genre", Value::AnyOf { values }) => values.iter().any(|v| f.genres.iter().any(|g| crate::genres::same(g, v))),
        ("year", Value::Range { min, max }) => within(f.year, min, max),
        ("bpm", Value::Range { min, max }) => within(f.bpm, min, max),
        ("mood", Value::AnyOf { values }) => values.iter().any(|v| f.moods.iter().any(|m| crate::genres::same(m, v))),
        ("style", Value::AnyOf { values }) => values.iter().any(|v| f.styles.iter().any(|s| crate::genres::same(s, v))),
        ("tag", Value::AnyOf { values }) => values.iter().any(|v| f.tags.iter().any(|t| crate::genres::same(t, v))),
        ("genre", Value::AllOf { values }) => all_of(values, f.genres.as_slice()),
        ("style", Value::AllOf { values }) => all_of(values, f.styles.as_slice()),
        ("mood", Value::AllOf { values }) => all_of(values, f.moods.as_slice()),
        ("tag", Value::AllOf { values }) => all_of(values, f.tags.as_slice()),
        ("energy", Value::Range { min, max }) => within(f.energy, min, max),
        ("danceability", Value::Range { min, max }) => within(f.danceability, min, max),
        ("like", Value::Within { lines, .. }) => f.every_line().any(|l| lines.contains(l)),
        _ => false,
    }
}

/// Whether a file has a value on a condition's axis: what All counts (decision 0061). A yes/no axis has one where it
/// is known (the favourites read), membership always; genres, styles where the tags or AudioMuse give some; moods
/// where CLAP heard the file; a range where there is a number.
fn has_value(c: &Condition, f: &Facts, w: &World) -> bool {
    match c.axis.as_str() {
        "favourite" => w.favourites.is_some(),
        "favourite_album" => w.favourite_albums.is_some(),
        "fit" => w.fits.is_some(),
        "playlist" | LEFT_OUT | CREDITED => true,
        // How it was used, where that is read: every track has a count and a last play (never: longer ago than any).
        // These seven had none (2026-10-29, the Filter sheet's audit): All on them matched nothing, and All negated
        // everything.
        "plays" | "played" | "skips" => w.uses.is_some(),
        // Stars only where some were given: All goes by the rated tracks, as All on a genre goes by the tagged ones.
        "rating" => w.uses.is_some_and(|u| u.get(&f.rel).is_some_and(|u| u.rating.is_some())),
        "added" => f.born.is_some(),
        "artist" => !f.credits.is_empty(),
        "album" => f.album.is_some(),
        "title" => f.record_title.is_some(),
        "track_title" => f.title.is_some(),
        "label" => !f.labels.is_empty() || !f.label_ids.is_empty(),
        "length" => f.length.is_some(),
        "quality" => f.quality.is_some(),
        "key" => f.key.is_some(),
        "four" => f.four.is_some(),
        "meter" => f.meter.is_some(),
        "genre" => !f.genres.is_empty(),
        "type" => !f.release_types.is_empty(),
        "year" => f.year.is_some(),
        "bpm" => f.bpm.is_some(),
        // Heard by CLAP, or given moods by the library's words.
        "mood" => f.danceability.is_some() || !f.moods.is_empty(),
        "style" => !f.styles.is_empty(),
        "tag" => !f.tags.is_empty(),
        "energy" => f.energy.is_some(),
        "danceability" => f.danceability.is_some(),
        "like" => f.sound.is_some(),
        _ => false,
    }
}

/// Whether an item that holds tracks (an album, an artist, a playlist) passes one condition (decision 0061).
/// - Any: at least one of its tracks holds it, as a crate tests a track (negation included).
/// - All: every one of its tracks that has a value on the axis matches; a track without one (not analysed yet, no
///   genre tag) does not count. Not negated, at least one track must have a value: an album none of whose tracks is
///   analysed is not "all high energy". Negated, none of the tracks with a value matches, which an item with none
///   passes, as a single track without a value passes a negated condition.
///
/// A track alone is an item of one: Any and All say the same of it.
fn item_holds(c: &Condition, tracks: &[&Facts], w: &World) -> bool {
    match c.quantifier {
        Quantifier::Any => tracks.iter().any(|f| holds(c, f, w)),
        Quantifier::All => {
            let mut valued = tracks.iter().filter(|f| has_value(c, f, w)).peekable();
            if c.not {
                valued.all(|f| !matches(c, f, w))
            } else {
                valued.peek().is_some() && valued.all(|f| matches(c, f, w))
            }
        }
    }
}

/// A track never played by the asking account (its plays as `uses` holds them, the plays log's on the server, the server's last and
/// this device's since on a device): Unplayed only's meaning, one for both. With no account, nothing is known played.
pub fn never_played(f: &Facts, uses: Option<&HashMap<String, Use>>) -> bool {
    uses.is_none_or(|u| u.get(&f.rel).is_none_or(|u| u.plays == 0 && u.last.is_none()))
}

/// Whether an item passes the conditions (decision 0061): every one that is on and asks something (a muted one, or
/// one not finished, is ignored), each with its quantifier over the item's tracks. None: every item passes.
pub fn passes(tracks: &[&Facts], conditions: &[Condition], w: &World) -> bool {
    conditions.iter().filter(|c| c.enabled && c.complete()).all(|c| item_holds(c, tracks, w))
}

/// What a record is judged on in a list of records (0.19.2, the Filter's North Star (3): one rule judges everything, on the server):
/// its facts built one way. Its own (`own`: what its row says of it, its types, year, credits and labels) where it has no files, so
/// a record without files answers every file condition truly from them (no lossless copy of it is had, it was never played);
/// else its files', each with what its own says that the file does not (a file read without its record's year or type).
pub fn record_facts(own: &Facts, files: &[&Facts]) -> Vec<Facts> {
    if files.is_empty() {
        return vec![own.clone()];
    }
    files.iter().map(|f| with_own(f, own)).collect()
}

/// A record's file with what its record's own facts say that it does not.
fn with_own(file: &Facts, own: &Facts) -> Facts {
    let mut f = file.clone();
    let words = |mine: &mut Vec<Arc<str>>, theirs: &[Arc<str>]| {
        if mine.is_empty() {
            mine.extend(theirs.iter().cloned());
        }
    };
    f.year = f.year.or(own.year);
    words(&mut f.release_types, &own.release_types);
    words(&mut f.labels, &own.labels);
    words(&mut f.label_ids, &own.label_ids);
    words(&mut f.artists, &own.artists);
    words(&mut f.credits, &own.credits);
    words(&mut f.credit_names, &own.credit_names);
    f
}

/// The conditions with each Sounds like worked out once, not for every file: its closest `count` among `among` (the
/// files the crate may show: its other conditions hold for them, so the cut and the count agree; the owner saw 3
/// tracks where the curve was cut at 20), its seeds found in `alike`'s files (they may be anywhere, a library switched
/// off, left out), by the one similarity (`closest_weighted`). Seeds none of which is known: never holds.
// The tests' own: nothing else uses it (no warning in the server's build).
#[cfg(test)]
pub fn resolved(conditions: &[Condition], alike: &Alike, among: &[&Facts], by: &Weights) -> Vec<Condition> {
    resolved_in(conditions, alike, among, by, &HashMap::new())
}

/// `resolved`, with the playlists holding each line (`membership`) for a Sounds like that leans towards tracks in none.
pub fn resolved_in(conditions: &[Condition], alike: &Alike, among: &[&Facts], by: &Weights, membership: &HashMap<String, Vec<String>>) -> Vec<Condition> {
    conditions
        .iter()
        .map(|c| match &c.value {
            Value::Like { of, count, min, own, mode, fresh, weights, unlisted, records, avoid } => {
                // Its own left out before the closest are picked, so they take no place among them (`SeedsOut`).
                let out = SeedsOut::of(of, *fresh, *own, *records, alike);
                let among: Vec<&Facts> = among.iter().copied().filter(|f| !out.holds(f)).collect();
                let picks: Vec<(&Facts, f64)> = closest_fit(of, weights, mode.unwrap_or_default(), avoid, alike, &among, by)
                    .into_iter()
                    // How alike falls down the list (`closest_fit`): the cut is where it goes below `min`.
                    .take_while(|(_, x)| min.is_none_or(|m| *x >= f64::from(m)))
                    .take(if *unlisted { count + LEAN_POOL } else { *count })
                    .collect();
                let mut ranked: Vec<String> = picks.iter().map(|(f, _)| f.rel.clone()).collect();
                if *unlisted {
                    let listed: HashSet<&str> = picks.iter().filter(|(f, _)| !f.lists(membership).is_empty()).map(|(f, _)| f.rel.as_str()).collect();
                    lean_unlisted(&mut ranked, |l| listed.contains(l));
                    ranked.truncate(*count);
                }
                let how: HashMap<&str, f64> = picks.iter().map(|(f, x)| (f.rel.as_str(), *x)).collect();
                let alike: Vec<f32> = ranked.iter().map(|l| how.get(l.as_str()).copied().unwrap_or(0.0) as f32).collect();
                Condition { value: Value::Within { lines: Arc::new(ranked.iter().cloned().collect()), ranked: Arc::new(ranked), alike: Arc::new(alike) }, ..c.clone() }
            }
            Value::Moment { target, count } => {
                let ranked: Vec<String> = nearest(among, &Scales::of(among), target).into_iter().take(*count).map(|(f, _)| f.rel.clone()).collect();
                Condition { value: Value::Within { lines: Arc::new(ranked.iter().cloned().collect()), ranked: Arc::new(ranked), alike: Arc::default() }, ..c.clone() }
            }
            _ => c.clone(),
        })
        .collect()
}

/// What a Sounds like leaves out of its picks as its own (0.11, quick crates): with `fresh`, its track and album seeds'
/// tracks (Sounds like your week: what was played is not offered again); an artist seed's own tracks, by any credit,
/// unless `own` keeps them (a crate like Air is not Air's: they are the seed); with `records` (SL1), its track and album
/// seeds' records, every copy (a Sounds like of a record, or of one of its tracks, is not that record's).
pub struct SeedsOut {
    tracks: HashSet<i64>,
    albums: HashSet<String>,
    credits: HashSet<String>,
}

impl SeedsOut {
    pub fn of(of: &[String], fresh: bool, own: Option<bool>, records: bool, alike: &Alike) -> Self {
        let mut out = SeedsOut { tracks: HashSet::new(), albums: HashSet::new(), credits: HashSet::new() };
        for id in of {
            if let Some(k) = alike.artist_key(id) {
                if own != Some(true) {
                    out.credits.insert(k.to_string());
                }
                continue;
            }
            if records {
                // A track's record (none built: the track itself), an album's itself.
                if let Some(t) = crate::ids::track_of(id) {
                    match alike.record_of_track(t) {
                        Some(a) => out.albums.insert(a.to_string()),
                        None => out.tracks.insert(t),
                    };
                } else if id.starts_with(crate::ids::ALBUM) {
                    out.albums.insert(id.clone());
                }
            }
            if !fresh {
                continue;
            } else if let Some(t) = crate::ids::track_of(id) {
                out.tracks.insert(t);
            } else if id.starts_with(crate::ids::ALBUM) {
                out.albums.insert(id.clone());
            }
        }
        out
    }

    /// Whether a file is one of them.
    pub fn holds(&self, f: &Facts) -> bool {
        f.track.is_some_and(|t| self.tracks.contains(&t))
            || f.album.as_deref().is_some_and(|a| self.albums.contains(a))
            || (!self.credits.is_empty() && f.credits.iter().any(|k| self.credits.contains(&**k)))
    }
}

/// The library as the one similarity sees it (`crate::similarity`; the owner, 2026-10-23: Sounds like on it, as the
/// radio and the similar lists): every file's facts as a similarity track (its playlists, artists, genres, AudioMuse's
/// styles, year, tempo, energy, danceability, CLAP's moods and its sound), by the files' places.
///
/// Two parts (SCENARIOS-S3.1): its core, of the files alone and the same for every account (built once per facts version, by the
/// facts' job), and an account's layer over it, of what that account's playlists hold (word kind 0: each track's playlists, their
/// rarity, their names). An Alike is a core and a layer made over that very core, never another's (`join` asserts it); it ranks and
/// fits as one made of the files and that account's playlists at once.
pub struct Alike {
    core: Arc<AlikeCore>,
    layer: Arc<AlikeLayer>,
}

/// An Alike's account-free part: every file's track with no playlists, the library of them, and every way to a file's place.
pub struct AlikeCore {
    base: Library,
    base_tracks: Vec<Track>,
    /// The names by their numbers, per kind (0 playlists: the layer's, empty here; 1 artists, 2 genres, 3 styles, 4 tags), as first
    /// spelled.
    names: [Vec<String>; 5],
    /// Each file's place, by its line.
    place: FxHashMap<String, usize>,
    /// Each file's place, by its track in the catalogue.
    of_track: HashMap<i64, usize>,
    /// Each album's files' places, by its id (0.11, quick crates: an album seed).
    albums: HashMap<Arc<str>, Vec<usize>>,
    /// Each credited artist's files' places, by their key (`Facts::credits`: an artist seed's songs, any credit).
    credited: HashMap<String, Vec<usize>>,
    /// Each artist's key by their library id (`ar-…`, `Alike::of`'s `artist_ids`), as an artist seed names them (the
    /// radio's `of_item` too).
    artist_keys: HashMap<String, String>,
    /// Where the files it was made of lay, and each place's line where that line is the place's own (`place` says the same of it):
    /// a file of those files is found where it lies, as a Sounds like reads every one of them, and looking each up cost a fifth of it.
    origin: usize,
    own_lines: Vec<Option<Box<str>>>,
    /// Each place's record (`Facts::album`), where built: a track seed's, left out with it (SL1, `SeedsOut`).
    record_at: Vec<Option<Arc<str>>>,
}

/// An account's playlists over a core (`Alike`): the tracks in any of them, each its core's track with its playlists; the library with
/// the playlists' rarity (its core's otherwise, the sounds shared); their names by number. Made of the files the core was made of.
pub struct AlikeLayer {
    lib: Library,
    listed: FxHashMap<usize, Track>,
    names: Vec<String>,
    /// The core it was made over, held weakly: an Alike joins it to that core alone (its box stays while this is kept, so no other core
    /// is made at its address and taken for it, batch 7's lesson).
    over: std::sync::Weak<AlikeCore>,
}

impl std::ops::Deref for Alike {
    type Target = AlikeCore;
    fn deref(&self) -> &AlikeCore {
        &self.core
    }
}

/// Each artist the files name, once, with their key: what a library's ids are asked for (`Alike::of`).
pub fn credited_names(all: &[Facts]) -> HashMap<&str, String> {
    let mut named: HashMap<&str, String> = HashMap::new();
    for f in all {
        for (k, n) in f.credits.iter().zip(&f.credit_names) {
            named.entry(&**n).or_insert_with(|| k.to_string());
        }
        // A credit as the tags write it whole ("Air feat. Beck"): the library's artist of that name is its first's.
        for n in &f.artists {
            if !named.contains_key(&**n) {
                named.insert(&**n, crate::excluded_artists::key(n));
            }
        }
    }
    named
}

impl Alike {
    /// From the files, the playlists holding each line, and each artist's library id by their name (`credited_names`
    /// says who): the ids are data here, as how a library makes one is its own business. A name without an id is no
    /// artist seed.
    pub fn of(all: &[Facts], membership: &HashMap<String, Vec<String>>, artist_ids: &HashMap<String, String>) -> Self {
        let core = Arc::new(AlikeCore::of(all, artist_ids));
        let layer = Arc::new(AlikeLayer::of(&core, all, membership));
        Alike::join(core, layer)
    }

    /// A core and a layer made over it. Panics for a layer made over another core (another facts version's): the pair is never mixed.
    pub fn join(core: Arc<AlikeCore>, layer: Arc<AlikeLayer>) -> Self {
        assert!(layer.is_over(&core), "an account's layer joined to a core it was not made over");
        Alike { core, layer }
    }

    /// Today's Alike (0.18.1, before S3.1's split), its builder verbatim: one library of the files and the account's playlists at once,
    /// the playlists in its tracks. The equivalence test's reference alone.
    #[cfg(test)]
    fn of_whole(all: &[Facts], membership: &HashMap<String, Vec<String>>, artist_ids: &HashMap<String, String>) -> Self {
        let mut numbers: [HashMap<String, u32>; 5] = Default::default();
        let mut names: [Vec<String>; 5] = Default::default();
        let mut intern = |kind: usize, key: &str, name: &str| {
            let key = key.trim().to_lowercase();
            let next = numbers[kind].len() as u32;
            *numbers[kind].entry(key).or_insert_with(|| {
                names[kind].push(name.trim().to_string());
                next
            })
        };
        let mut tracks = Vec::with_capacity(all.len());
        let mut sounds = Vec::with_capacity(all.len());
        for f in all {
            let mut t = f.like(|kind, name| intern(kind, name, name));
            t.playlists = f.lists(membership).into_iter().map(|p| intern(0, p, p)).collect();
            t.artists = f.credits.iter().zip(&f.credit_names).map(|(k, n)| intern(1, k, n)).collect();
            tracks.push(t);
            sounds.push(f.sound.clone());
        }
        let mut lib = Library::new(&tracks, sounds);
        for (k, kind) in [(2, crate::similarity::Signal::Genres), (3, crate::similarity::Signal::Styles), (4, crate::similarity::Signal::Tags)] {
            let decades: Vec<u32> = names[k].iter().enumerate().filter(|(_, w)| crate::similarity::era_word(w)).map(|(n, _)| n as u32).collect();
            lib = lib.untold(kind, decades);
        }
        // The rest is the core's, the same of the files alone; the library and the tracks, today's, stand in for its own.
        let mut core = AlikeCore::of(all, artist_ids);
        let playlists = std::mem::take(&mut names[0]);
        core.base = lib.clone();
        core.base_tracks = tracks;
        let core = Arc::new(core);
        let layer = Arc::new(AlikeLayer { lib, listed: FxHashMap::default(), names: playlists, over: Arc::downgrade(&core) });
        Alike { core, layer }
    }

    /// Its core, as shared by every account's Alike over these files.
    pub fn core(&self) -> &Arc<AlikeCore> {
        &self.core
    }

    /// The library as this account's similarity sees it: its core's with its playlists' rarity.
    pub fn lib(&self) -> &Library {
        &self.layer.lib
    }

    /// The file at a place as this account's similarity sees it: its core's track, with its playlists where it is in any.
    pub fn track(&self, i: usize) -> &Track {
        self.layer.listed.get(&i).unwrap_or(&self.core.base_tracks[i])
    }

    /// Its account's layer.
    pub fn layer(&self) -> &Arc<AlikeLayer> {
        &self.layer
    }
}

impl AlikeLayer {
    /// An account's playlists (`membership`: each line's) over a core made of `all`, these very files: their kind-0 words numbered
    /// as `Alike::of` numbers them (first met, in the files' order), the tracks in any of them, and their rarity among every file.
    /// Panics for files other than the core's (its facts version's): a layer is made over its own core alone.
    pub fn of(core: &Arc<AlikeCore>, all: &[Facts], membership: &HashMap<String, Vec<String>>) -> Self {
        assert!(all.as_ptr() as usize == core.origin && all.len() == core.base_tracks.len(), "a layer made of files other than its core's");
        let mut numbers: HashMap<String, u32> = HashMap::new();
        let mut names: Vec<String> = Vec::new();
        let mut listed: FxHashMap<usize, Track> = FxHashMap::default();
        for (i, f) in all.iter().enumerate() {
            let lists = f.lists(membership);
            if lists.is_empty() {
                continue;
            }
            let mut t = core.base_tracks[i].clone();
            t.playlists = lists
                .into_iter()
                .map(|p| {
                    let next = numbers.len() as u32;
                    *numbers.entry(p.trim().to_lowercase()).or_insert_with(|| {
                        names.push(p.trim().to_string());
                        next
                    })
                })
                .collect();
            listed.insert(i, t);
        }
        let lib = core.base.clone().with_words(crate::similarity::Signal::Playlists, listed.values(), all.len());
        AlikeLayer { lib, listed, names, over: Arc::downgrade(core) }
    }

    /// Whether it was made over this very core (`Alike::join` asks it too).
    pub fn is_over(&self, core: &Arc<AlikeCore>) -> bool {
        std::ptr::eq(self.over.as_ptr(), Arc::as_ptr(core))
    }

    /// Whether the core it was made over is gone (a version before's, let go): of no use again.
    pub fn core_gone(&self) -> bool {
        self.over.strong_count() == 0
    }

    /// How many tracks are in its playlists.
    pub fn listed(&self) -> usize {
        self.listed.len()
    }

    /// Roughly how many bytes it holds of its own (logged): its tracks in playlists, its words' tables, its names.
    pub fn bytes(&self) -> usize {
        let track = |t: &Track| std::mem::size_of::<Track>() + 4 * (t.playlists.len() + t.artists.len() + t.genres.len() + t.tags.len() + t.styles.len());
        self.listed.values().map(|t| 8 + track(t)).sum::<usize>() + self.lib.words_bytes() + self.names.iter().map(|n| n.len() + 24).sum::<usize>()
    }
}

impl AlikeCore {
    /// The files' account-free part: as `Alike::of` made it, with no playlists (each account's layer holds its own).
    pub fn of(all: &[Facts], artist_ids: &HashMap<String, String>) -> Self {
        let mut numbers: [HashMap<String, u32>; 5] = Default::default();
        let mut names: [Vec<String>; 5] = Default::default();
        // Each word by its key (a name's, or an artist's id), named as first met.
        let mut intern = |kind: usize, key: &str, name: &str| {
            let key = key.trim().to_lowercase();
            let next = numbers[kind].len() as u32;
            *numbers[kind].entry(key).or_insert_with(|| {
                names[kind].push(name.trim().to_string());
                next
            })
        };
        let mut tracks = Vec::with_capacity(all.len());
        let mut sounds = Vec::with_capacity(all.len());
        for f in all {
            let mut t = f.like(|kind, name| intern(kind, name, name));
            // Its credited artists, featured ones too, by the catalogue's credits (CRED.26: similarity counts a featured artist as a
            // credited artist of her track), each named by its one name.
            t.artists = f.credits.iter().zip(&f.credit_names).map(|(k, n)| intern(1, k, n)).collect();
            tracks.push(t);
            sounds.push(f.sound.clone());
        }
        let mut lib = Library::new(&tracks, sounds);
        // A decade is a number in words, never telling when shared (SIM, T-SIM-6): of the genres, styles and tags.
        for (k, kind) in [(2, crate::similarity::Signal::Genres), (3, crate::similarity::Signal::Styles), (4, crate::similarity::Signal::Tags)] {
            let decades: Vec<u32> = names[k].iter().enumerate().filter(|(_, w)| crate::similarity::era_word(w)).map(|(n, _)| n as u32).collect();
            lib = lib.untold(kind, decades);
        }
        // By every line: a playlist's entry may name any copy.
        let place: FxHashMap<String, usize> = all.iter().enumerate().flat_map(|(i, f)| f.every_line().map(move |l| (l.to_string(), i))).collect();
        let of_track = all.iter().enumerate().filter_map(|(i, f)| Some((f.track?, i))).collect();
        let mut albums: HashMap<Arc<str>, Vec<usize>> = HashMap::new();
        let mut credited: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, f) in all.iter().enumerate() {
            if let Some(a) = &f.album {
                albums.entry(a.clone()).or_default().push(i);
            }
            for k in &f.credits {
                match credited.get_mut(&**k) {
                    Some(places) => places.push(i),
                    None => {
                        credited.insert(k.to_string(), vec![i]);
                    }
                }
            }
        }
        let mut artist_keys: HashMap<String, String> = credited_names(all).into_iter().filter_map(|(n, k)| Some((artist_ids.get(n)?.clone(), k))).collect();
        // A file credited by the catalogue's ids (3a-3) names its artists' seeds itself: `like:ar-<n>` is that artist's alone (T-DC3-15).
        for k in credited.keys().filter(|k| k.starts_with(crate::ids::ARTIST)) {
            artist_keys.insert(k.clone(), k.clone());
        }
        let own_lines = all.iter().enumerate().map(|(i, f)| (place.get(&f.rel) == Some(&i)).then(|| f.rel.as_str().into())).collect();
        let record_at = all.iter().map(|f| f.album.clone()).collect();
        AlikeCore { base: lib, base_tracks: tracks, names, place, of_track, albums, credited, artist_keys, origin: all.as_ptr() as usize, own_lines, record_at }
    }

    /// Roughly how many bytes it holds (logged with the facts): its tracks and their words, its words' tables and names, its ways to
    /// a place. Not the sounds, the facts' own (shared).
    pub fn bytes(&self) -> usize {
        let words = |t: &Track| 4 * (t.artists.len() + t.genres.len() + t.tags.len() + t.styles.len());
        let tracks: usize = self.base_tracks.iter().map(|t| std::mem::size_of::<Track>() + words(t)).sum();
        let names: usize = self.names.iter().flatten().map(|n| n.len() + 24).sum();
        let places: usize = self.place.keys().map(|l| l.len() + 40).sum::<usize>() + self.of_track.len() * 24 + self.own_lines.len() * 16 + self.record_at.len() * 16;
        let by: usize = self.albums.values().map(|v| v.len() * 8 + 48).sum::<usize>() + self.credited.iter().map(|(k, v)| k.len() + v.len() * 8 + 48).sum::<usize>();
        tracks + names + places + by + self.base.words_bytes() + self.base_tracks.len() * 16
    }

    /// The files it was made of: how many.
    pub fn len(&self) -> usize {
        self.base_tracks.len()
    }

    /// Whether it was made of no files.
    pub fn is_empty(&self) -> bool {
        self.base_tracks.is_empty()
    }
}

impl Alike {

    /// A track's record (`Facts::album`), where it is known here and its record built.
    pub fn record_of_track(&self, track: i64) -> Option<&Arc<str>> {
        self.record_at.get(*self.of_track.get(&track)?)?.as_ref()
    }

    /// The places a seed stands for (0.11, quick crates; as the radio's `of_item`): a song's (`tr-…`), an album's songs'
    /// (`al-…`), an artist's (`ar-…`) by any credit, as the Artist filter counts them. None for one not known here.
    pub fn seed_places(&self, id: &str) -> Vec<usize> {
        if let Some(t) = crate::ids::track_of(id) {
            return self.of_track.get(&t).copied().into_iter().collect();
        }
        if id.starts_with(crate::ids::ALBUM) {
            return self.albums.get(id).cloned().unwrap_or_default();
        }
        self.artist_key(id).and_then(|k| self.credited.get(k)).cloned().unwrap_or_default()
    }

    /// An artist seed's key (`ar-…`, as `Facts::credits` has it), where the files credit them.
    pub fn artist_key(&self, id: &str) -> Option<&str> {
        if !id.starts_with(crate::ids::ARTIST) {
            return None;
        }
        self.artist_keys.get(id).map(String::as_str)
    }

    /// The profile of places, each weighing its weight (`similarity::Profile::of_weighted`).
    pub fn profile(&self, set: &[(usize, f64)]) -> crate::similarity::Profile {
        crate::similarity::Profile::of_weighted(self.lib(), set, |i| self.track(i))
    }

    /// A word's name: its kind (`Signal::Playlists`, `Artists`, `Genres`, `Styles`, `Tags`) and number.
    pub fn name(&self, kind: crate::similarity::Signal, id: u32) -> Option<&str> {
        use crate::similarity::Signal;
        let k = match kind {
            Signal::Playlists => 0,
            Signal::Artists => 1,
            Signal::Genres => 2,
            Signal::Styles => 3,
            Signal::Tags => 4,
            _ => return None,
        };
        if k == 0 {
            return self.layer.names.get(id as usize).map(String::as_str);
        }
        self.names[k].get(id as usize).map(String::as_str)
    }

    /// A file's place, by its line.
    /// A file's place: where it lies among the files this was made of, when it is one of them, else by its line.
    fn place_of(&self, f: &Facts) -> Option<usize> {
        let at = (f as *const Facts as usize).wrapping_sub(self.origin) / std::mem::size_of::<Facts>();
        match self.own_lines.get(at) {
            Some(Some(line)) if **line == *f.rel => Some(at),
            _ => self.place.get(&f.rel).copied(),
        }
    }

    pub fn place_of_line(&self, line: &str) -> Option<usize> {
        self.place.get(line).copied()
    }

    /// A file's place, by its track in the catalogue.
    pub fn place_of_track(&self, track: i64) -> Option<usize> {
        self.of_track.get(&track).copied()
    }

    /// How alike two profiles are, by `by` (the listener's Similar by); none when nothing is known of it.
    pub fn compare(&self, a: &crate::similarity::Profile, b: &crate::similarity::Profile, by: &Weights) -> Option<f64> {
        let signals = a.to_profile(self.lib(), b);
        signals.known().then(|| signals.score(by))
    }

    /// How well the file at a place fits a profile (a taste: decision 0094's Best match, an artist's top tracks), by
    /// `by`, as Sounds like ranks a file against its seed; none when nothing is known of it.
    pub fn fit(&self, p: &crate::similarity::Profile, i: usize, by: &Weights) -> Option<f64> {
        let signals = p.to_track(self.lib(), i, self.track(i));
        signals.known().then(|| signals.score(by))
    }

    /// Whether AudioMuse heard the file at a place.
    pub fn heard(&self, i: usize) -> bool {
        self.lib().sound(i).is_some()
    }

    /// Every file as its core has it, by place: no playlists (`track` has a file's with this account's).
    pub fn tracks(&self) -> &[Track] {
        &self.core.base_tracks
    }
}

/// The files among `among` most like the seeds (found in `alike`, `Alike::seed_places`), by the one similarity weighed
/// `by` (the listener's Similar by), closest first, at most `LIKE_MOST`, each with how alike (0 to 100). Each seed counts
/// by its weight (`weights`, by `of`'s order; missing ones 1; none: left out of the seed). Files nothing is known of in
/// common with the seeds are left out; none when no seed is known. Several seeds are read by `mode` (0.13, decision
/// 0088: `closest_fit`).
pub fn closest_weighted<'a>(of: &[String], weights: &[f32], mode: LikeMode, alike: &Alike, among: &[&'a Facts], by: &Weights) -> Vec<(&'a Facts, f64)> {
    closest_fit(of, weights, mode, &Avoid::default(), alike, among, by)
}

/// `closest_weighted` as a fit model (the owner, 2026-10-23: "playlist fit models"): each candidate's closeness to the
/// seeds less the share of what it should not be like that it is (`avoid`), as much as there was turned down.
/// Blended (`LikeMode::Blend`): closeness to the seeds together (`blended`). Either (0.13, decision 0088): each seed on
/// its own, as a Sounds like of that seed alone ranks the files (the same 0 to 100); a file as alike as it is to the
/// seed it is most like, closest first, at most `LIKE_MOST`. A seed weighing nothing is left out, as in a blend; the
/// other weights count for nothing here (each seed is its own sound).
pub fn closest_fit<'a>(of: &[String], weights: &[f32], mode: LikeMode, avoid: &Avoid, alike: &Alike, among: &[&'a Facts], by: &Weights) -> Vec<(&'a Facts, f64)> {
    if mode == LikeMode::Blend {
        return blended(of, weights, avoid, alike, among, by);
    }
    let mut best: HashMap<&'a str, (&'a Facts, f64)> = HashMap::new();
    for (k, id) in of.iter().enumerate() {
        if weights.get(k).is_some_and(|w| *w <= 0.0) {
            continue;
        }
        for (f, x) in blended(std::slice::from_ref(id), &[], avoid, alike, among, by) {
            let b = best.entry(f.rel.as_str()).or_insert((f, x));
            if x > b.1 {
                b.1 = x;
            }
        }
    }
    let mut picked: Vec<(&'a Facts, f64)> = best.into_values().collect();
    picked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.rel.cmp(&b.0.rel)));
    picked.truncate(LIKE_MOST);
    picked
}

/// The files among `among` most like the seeds together, by one profile of them all (`closest_fit`'s blend).
fn blended<'a>(of: &[String], weights: &[f32], avoid: &Avoid, alike: &Alike, among: &[&'a Facts], by: &Weights) -> Vec<(&'a Facts, f64)> {
    let mut seed: Vec<usize> = Vec::new();
    for (k, id) in of.iter().enumerate() {
        // A weight as how often the track counts: half a listen or more, once; at most ten times. An album's or an
        // artist's songs each as often.
        let w = weights.get(k).copied().unwrap_or(1.0);
        let times = if w <= 0.0 { 0 } else { ((w * 2.0).round() as usize).clamp(1, 10) };
        for i in alike.seed_places(id) {
            seed.extend(std::iter::repeat_n(i, times));
        }
    }
    if seed.is_empty() {
        return Vec::new();
    }
    // A varied seed is several sounds (the owner, 2026-10-23: a week's styles kept apart, not averaged into what lies
    // between): each group its own profile, and the picks taken from the groups by their share of the seed, the
    // closest of each first. One group: closest first, as one profile.
    let groups = sound_groups(&seed, alike.lib());
    let profiles: Vec<crate::similarity::Profile> = groups.iter().map(|group| crate::similarity::Profile::of_counted(alike.lib(), group, |i| alike.track(i))).collect();
    // One pass over the library, however many sounds the seed holds: what is the file's own is read once, and each group adds its side.
    let mut together = crate::similarity::Together::of(alike.lib(), &profiles);
    let mut scores: Vec<Vec<(usize, f64)>> = vec![Vec::new(); groups.len()];
    for (k, f) in among.iter().enumerate() {
        let Some(i) = alike.place_of(f) else { continue };
        let against = avoid.against(f);
        together.to_track(i, alike.track(i), |group, signals| {
            if signals.known() {
                scores[group].push((k, signals.score(by) - against));
            }
        });
    }
    let mut best: HashMap<usize, (f64, f64)> = HashMap::new();
    // Closest first, a file before another as alike by its line, and by its place as the files came, as a sort that keeps them would.
    let order = |a: &(usize, f64), b: &(usize, f64)| b.1.total_cmp(&a.1).then_with(|| among[a.0].rel.cmp(&among[b.0].rel)).then(a.0.cmp(&b.0));
    for (group, mut scored) in groups.iter().zip(scores) {
        let share = group.len() as f64 / seed.len() as f64;
        // A group's first `LIKE_MOST` alone can be picked: they are as many files, and come round before any after them of theirs.
        if scored.len() > LIKE_MOST {
            scored.select_nth_unstable_by(LIKE_MOST, order);
            scored.truncate(LIKE_MOST);
        }
        scored.sort_unstable_by(order);
        for (rank, (k, x)) in scored.into_iter().enumerate() {
            // Its turn among the picks: its place in the group's order, a large group's coming round more often.
            let turn = (rank + 1) as f64 / share;
            let e = best.entry(k).or_insert((f64::INFINITY, 0.0));
            if turn < e.0 {
                *e = (turn, x);
            }
        }
    }
    let mut picked: Vec<(usize, f64, f64)> = best.into_iter().map(|(k, (turn, x))| (k, turn, x)).collect();
    picked.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| among[a.0].rel.cmp(&among[b.0].rel)));
    picked.truncate(LIKE_MOST);
    // How alike, as the curve draws it: the n-th pick at least this alike to its group (never rising down the list).
    let mut floor = f64::INFINITY;
    picked
        .into_iter()
        .map(|(k, _, x)| {
            floor = floor.min(x);
            (among[k], (floor * 1000.0).round() / 10.0)
        })
        .collect()
}

/// A seed of fewer tracks AudioMuse heard than this is one sound (a track, an album).
const GROUP_FROM: usize = 12;
/// The most groups a seed's sounds fall into.
const GROUPS: usize = 6;
/// Groups whose middles sound at least this alike (cosine) are one: a week of one style stays one group.
const SAME_GROUP: f32 = 0.85;

/// The seed's places (a place as often as it counts) in groups by sound: spherical k-means over the heard ones, started
/// from the heaviest and then the farthest, groups that sound alike joined. The places AudioMuse has not heard go with
/// the largest group.
fn sound_groups(seed: &[usize], lib: &Library) -> Vec<Vec<usize>> {
    let mut weight: HashMap<usize, f32> = HashMap::new();
    for &i in seed {
        *weight.entry(i).or_default() += 1.0;
    }
    let mut heard: Vec<(usize, &[f32], f32)> = weight.iter().filter_map(|(&i, &w)| Some((i, lib.sound(i)?, w))).collect();
    heard.sort_by_key(|h| h.0);
    if heard.len() < GROUP_FROM {
        return vec![seed.to_vec()];
    }
    let dims = heard[0].1.len();
    let cos = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
    let heaviest = (0..heard.len()).max_by(|&a, &b| heard[a].2.total_cmp(&heard[b].2).then(heard[b].0.cmp(&heard[a].0))).unwrap_or(0);
    let mut centres: Vec<Vec<f32>> = vec![heard[heaviest].1.to_vec()];
    while centres.len() < GROUPS {
        let far = (0..heard.len())
            .map(|k| (k, centres.iter().map(|c| cos(heard[k].1, c)).fold(f32::MIN, f32::max)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|(_, near)| *near < SAME_GROUP);
        let Some((k, _)) = far else { break };
        centres.push(heard[k].1.to_vec());
    }
    let mut of = vec![0usize; heard.len()];
    for _ in 0..10 {
        for (k, h) in heard.iter().enumerate() {
            of[k] = (0..centres.len()).max_by(|&a, &b| cos(h.1, &centres[a]).total_cmp(&cos(h.1, &centres[b]))).unwrap_or(0);
        }
        let mut sums = vec![vec![0.0f32; dims]; centres.len()];
        for (k, h) in heard.iter().enumerate() {
            for (s, x) in sums[of[k]].iter_mut().zip(h.1) {
                *s += h.2 * x;
            }
        }
        for (c, s) in centres.iter_mut().zip(sums) {
            let len = s.iter().map(|x| x * x).sum::<f32>().sqrt();
            if len > 0.0 {
                *c = s.into_iter().map(|x| x / len).collect();
            }
        }
        // Groups that came to sound alike are one.
        if let Some((a, b)) = (0..centres.len()).flat_map(|a| (a + 1..centres.len()).map(move |b| (a, b))).find(|&(a, b)| cos(&centres[a], &centres[b]) >= SAME_GROUP) {
            centres.remove(b);
            for g in of.iter_mut() {
                if *g == b {
                    *g = a;
                } else if *g > b {
                    *g -= 1;
                }
            }
        }
    }
    let mut groups: Vec<Vec<usize>> = vec![Vec::new(); centres.len()];
    let group_of: HashMap<usize, usize> = heard.iter().zip(&of).map(|(h, &g)| (h.0, g)).collect();
    let mut unheard = Vec::new();
    for &i in seed {
        match group_of.get(&i) {
            Some(&g) => groups[g].push(i),
            None => unheard.push(i),
        }
    }
    groups.retain(|g| !g.is_empty());
    if let Some(largest) = groups.iter_mut().max_by_key(|g| g.len()) {
        largest.extend(unheard);
    }
    groups
}

/// A Sounds like crate's own order, closest first (the owner, 2026-10-23; it was newest first, as every crate's):
/// `lines` (selected) in the order of its first Sounds like that is on, as `resolved` ranked it. Others as they were.
pub fn closest_first(lines: &mut [String], resolved: &[Condition]) {
    let ranked = resolved.iter().find_map(|c| match &c.value {
        Value::Within { ranked, .. } if c.enabled && !c.not => Some(ranked),
        _ => None,
    });
    let Some(ranked) = ranked else { return };
    let rank: HashMap<&str, usize> = ranked.iter().enumerate().map(|(i, l)| (l.as_str(), i)).collect();
    lines.sort_by_key(|l| rank.get(l.as_str()).copied().unwrap_or(usize::MAX));
}

/// A crate's files, in the order given (newest first): those all its conditions that are on hold for.
pub fn select<'a>(files: impl IntoIterator<Item = &'a Facts>, conditions: &[Condition], w: &World) -> Vec<&'a str> {
    let on: Vec<&Condition> = conditions.iter().filter(|c| c.enabled).collect();
    files.into_iter().filter(|f| on.iter().all(|c| holds(c, f, w))).map(|f| f.rel.as_str()).collect()
}

/// Why a list's answer left things out (decision 0095: reasons are data): each a cause the page shows as a chip whose
/// ✕ lifts it. One per cause that keeps something out, even when lifting it alone brings nothing back (it keeps out
/// with another); none where nothing would come back with every cause lifted: the list is truly empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "ListReason"))]
pub struct Reason {
    pub kind: Why,
    /// Which one, where it matters: a condition's axis, a switch, the library switched off (`source/library`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub key: Option<String>,
    /// The chip's word ("Favourites only", "2 libraries off", "Energy").
    pub label: String,
    /// How many would come back with this cause alone lifted, the others kept.
    pub back: usize,
}

impl Reason {
    pub fn new(kind: Why, key: Option<String>, label: impl Into<String>, back: usize) -> Self {
        Self { kind, key, label: label.into(), back }
    }

    /// The libraries switched off (`without`, their keys): one chip for them all, its key the library's when one.
    pub fn libraries_off(without: &[String], back: usize) -> Self {
        let key = match without {
            [one] => Some(one.clone()),
            _ => None,
        };
        let label = if without.len() == 1 { "1 library off".to_string() } else { format!("{} libraries off", without.len()) };
        Self::new(Why::LibrariesOff, key, label, back)
    }
}

/// What keeps each thing out (decision 0095, amended 2026-11-02, the owner: "the real true attribution", so the page
/// points at the filter or at its search, whichever truly empties the list): the causes that are on, as reasons name
/// them, and every thing one of them at least keeps out, grouped by the exact set that does. What none keeps out is
/// not listed. Asked for (`explain`) only when what the page shows is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "ListBlocked"))]
pub struct Blocked {
    pub causes: Vec<BlockCause>,
    pub groups: Vec<BlockGroup>,
}

/// A cause that is on: a reason's kind, key and word.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "ListBlockCause"))]
pub struct BlockCause {
    pub kind: Why,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub key: Option<String>,
    pub label: String,
}

impl From<Reason> for BlockCause {
    fn from(r: Reason) -> Self {
        Self { kind: r.kind, key: r.key, label: r.label }
    }
}

/// The things one set of causes keeps out (`causes`: indices into `Blocked::causes`): their keys, as the answer's
/// `keys` name them (a crate's rows: their `entry`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "ListBlockGroup"))]
pub struct BlockGroup {
    pub causes: Vec<usize>,
    pub keys: Vec<String>,
}

/// The most causes a list weighs at once: one bit each in a verdict's set.
pub const MAX_CAUSES: usize = 64;

/// The bit of the `i`th cause in a verdict's set (`i` below `MAX_CAUSES`).
pub fn cause_bit(i: usize) -> u64 {
    debug_assert!(i < MAX_CAUSES);
    1 << i
}

/// A list judged once (decision 0095, amended 2026-11-02): how many of its things pass, and the others by the exact
/// set of causes failing each (a bit a cause, `cause_bit`), in the order first met, with their keys when asked for.
/// Everything said of why a list is empty is read from it, so no two of them disagree: the reasons and what lifting
/// each alone brings back (`per_cause`), all there would be with every cause lifted (`all`), and what keeps each thing
/// out (`blocked`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verdicts {
    pub passed: usize,
    sets: Vec<(u64, usize, Vec<String>)>,
    at: HashMap<u64, usize>,
    keys: bool,
}

impl Verdicts {
    /// None judged yet; with `keys`, each thing kept out keeps its key (`blocked` lists them).
    pub fn new(keys: bool) -> Self {
        Self { keys, ..Self::default() }
    }

    /// A thing judged: `set` the causes failing it (none: it passes), `key` its key (asked for only when kept).
    pub fn judge(&mut self, set: u64, key: impl FnOnce() -> String) {
        if set == 0 {
            self.passed += 1;
            return;
        }
        let i = *self.at.entry(set).or_insert_with(|| {
            self.sets.push((set, 0, Vec::new()));
            self.sets.len() - 1
        });
        self.sets[i].1 += 1;
        if self.keys {
            self.sets[i].2.push(key());
        }
    }

    /// The keys of what is kept out (`new`'s `keys`), set by set.
    pub fn kept_keys(&self) -> impl Iterator<Item = &str> {
        self.sets.iter().flat_map(|(_, _, keys)| keys.iter().map(String::as_str))
    }

    /// How many there would be with every cause lifted.
    pub fn all(&self) -> usize {
        self.passed + self.sets.iter().map(|(_, n, _)| n).sum::<usize>()
    }

    /// For each of the first `n` causes: whether it keeps anything out, and how many lifting it alone brings back
    /// (those it alone keeps out).
    pub fn per_cause(&self, n: usize) -> Vec<(bool, usize)> {
        (0..n)
            .map(|i| {
                let bit = cause_bit(i);
                (self.sets.iter().any(|(s, ..)| s & bit != 0), self.sets.iter().filter(|(s, ..)| *s == bit).map(|(_, n, _)| n).sum())
            })
            .collect()
    }

    /// The reasons (`causes` as the bits number them): one a cause that keeps anything out, its `back` from
    /// `per_cause`. None where nothing would come back with every cause lifted: the list is truly empty.
    pub fn reasons(&self, causes: &[BlockCause]) -> Vec<Reason> {
        if self.all() == 0 {
            return Vec::new();
        }
        causes.iter().zip(self.per_cause(causes.len())).filter(|(_, (any, _))| *any).map(|(c, (_, back))| Reason::new(c.kind, c.key.clone(), c.label.clone(), back)).collect()
    }

    /// The libraries switched off judged as one more cause (`bit`), from `every`: the same list judged from every
    /// library (its keys kept, `every_passing` those passing there); `passing`, those passing here (these verdicts'
    /// keys kept too). A thing only there is kept out by the libraries and whatever keeps it out there; one in both by
    /// what keeps it out here, unless the libraries and fewer others would bring it back (an artist with an album in
    /// a library switched off).
    pub fn add_off(&mut self, passing: &[String], every: &Verdicts, every_passing: &[String], bit: u64) {
        debug_assert!(self.keys && every.keys);
        let here: HashMap<&str, u64> =
            passing.iter().map(|k| (k.as_str(), 0)).chain(self.sets.iter().flat_map(|(set, _, keys)| keys.iter().map(move |k| (k.as_str(), *set)))).collect();
        let there = every_passing.iter().map(|k| (k, 0)).chain(every.sets.iter().flat_map(|(set, _, keys)| keys.iter().map(move |k| (k, *set))));
        let mut judged = Verdicts::new(true);
        let mut seen: HashSet<&str> = HashSet::new();
        for (key, set) in there {
            seen.insert(key.as_str());
            let set = match here.get(key.as_str()) {
                Some(&own) if (set | bit).count_ones() < own.count_ones() => set | bit,
                Some(&own) => own,
                None => set | bit,
            };
            judged.judge(set, || key.clone());
        }
        for (key, set) in here.iter().filter(|(k, _)| !seen.contains(*k)) {
            judged.judge(*set, || key.to_string());
        }
        *self = judged;
    }

    /// One more cause judged on what was judged (`passing`, the keys passing; these verdicts' keys kept): `fails`, the
    /// things it keeps out, with `bit` (the page's search words on a crate's tracks).
    pub fn add_cause(&mut self, passing: &[String], bit: u64, fails: impl Fn(&str) -> bool) {
        debug_assert!(self.keys);
        let mut judged = Verdicts::new(true);
        let kept = self.sets.iter().flat_map(|(set, _, keys)| keys.iter().map(move |k| (*set, k)));
        for (set, key) in kept.chain(passing.iter().map(|k| (0, k))) {
            judged.judge(set | if fails(key) { bit } else { 0 }, || key.clone());
        }
        *self = judged;
    }

    /// What keeps each thing out, `causes` as the bits number them (the keys kept: `new`'s `keys`).
    pub fn blocked(&self, causes: Vec<BlockCause>) -> Blocked {
        let groups = self.sets.iter().map(|(set, _, keys)| BlockGroup { causes: (0..MAX_CAUSES).filter(|&i| set & cause_bit(i) != 0).collect(), keys: keys.clone() }).collect();
        Blocked { causes, groups }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "ListReasonKind"))]
pub enum Why {
    /// A condition of the filter, or one of its switches (decision 0061).
    Filter,
    /// A crate's favourites toggle (the heart), on only or none.
    Favourites,
    /// A crate's favourite albums toggle (the disc), on only or none.
    FavouriteAlbums,
    /// Libraries switched off on the page (decision 0024, amended 2026-10-23).
    LibrariesOff,
    /// Tracks or artists excluded everywhere (decision 0024, amended 2026-10-19; decision 0083).
    Excluded,
    /// The page's search words on a crate's tracks (decision 0095, amended 2026-11-02): only in what keeps each out.
    Search,
}

/// An axis's name as the builder shows it.
pub fn axis_label(key: &str) -> Option<&'static str> {
    AXES.iter().find(|(k, _, _)| *k == key).map(|(_, l, _)| *l)
}

/// What `select` keeps, and the verdict on every other file its own conditions take (decision 0095), in the one pass:
/// `causes` are ranges of `conditions` (a crate's toggles, what is excluded everywhere, each condition of the filter on
/// it; the rest are its own), and a file `off` (its library switched off) is kept out by one more, the last
/// (`cause_bit(causes.len())`); each file's key is its line. `ranked` marks the conditions that picked their closest
/// (resolved: `resolved_in`): a file only they leave out is not judged, as the closest were picked among what every
/// cause let through, so lifting a cause picks again (`CrateLibrary::select_saying` selects again for the counts).
pub fn select_saying<'a>(
    files: impl IntoIterator<Item = &'a Facts>,
    off: impl Fn(&Facts) -> bool,
    conditions: &[Condition],
    ranked: &[bool],
    causes: &[std::ops::Range<usize>],
    keys: bool,
    w: &World,
) -> (Vec<&'a str>, Verdicts) {
    let own: Vec<(&Condition, bool)> =
        conditions.iter().enumerate().filter(|(i, c)| c.enabled && !causes.iter().any(|r| r.contains(i))).map(|(i, c)| (c, ranked.get(i).copied().unwrap_or(false))).collect();
    let mut verdicts = Verdicts::new(keys);
    let mut lines = Vec::new();
    'files: for f in files {
        let mut close = true;
        for (c, ranks) in &own {
            if !holds(c, f, w) {
                if !ranks {
                    continue 'files;
                }
                close = false;
            }
        }
        let mut set = if off(f) { cause_bit(causes.len()) } else { 0 };
        for (k, r) in causes.iter().enumerate() {
            if conditions[r.clone()].iter().any(|c| c.enabled && !holds(c, f, w)) {
                set |= cause_bit(k);
            }
        }
        match (set, close) {
            (0, true) => lines.push(f.rel.as_str()),
            (0, false) => continue,
            _ => {}
        }
        verdicts.judge(set, || f.rel.clone());
    }
    (lines, verdicts)
}

/// A cause among a crate's conditions as it is looked at (decision 0095): its chip's kind, key and word, and the
/// conditions it added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cause {
    pub kind: Why,
    pub key: Option<String>,
    pub label: String,
    pub at: std::ops::Range<usize>,
}

/// A crate's verdicts as `explain` asks for them (decision 0095, amended 2026-11-02), with the causes their bits name:
/// the page's search words still to be judged with them (`searched`).
#[derive(Debug, PartialEq, Eq)]
pub struct Judged {
    pub verdicts: Verdicts,
    pub causes: Vec<BlockCause>,
}

impl Judged {
    /// The page's search words as one more cause: `fails`, the lines they keep out; `passing`, the lines the crate shows.
    pub fn searched(mut self, passing: &[String], fails: impl Fn(&str) -> bool) -> Self {
        let bit = cause_bit(self.causes.len());
        self.causes.push(BlockCause { kind: Why::Search, key: None, label: "Search".into() });
        self.verdicts.add_cause(passing, bit, fails);
        self
    }

    /// What keeps each track out.
    pub fn blocked(self) -> Blocked {
        self.verdicts.blocked(self.causes)
    }
}

/// Whether what lies in these catalogue folders is on, the libraries in `off` switched off: a track or a record is on while
/// any copy is. An Incoming copy counts though it does not play by itself: with the kept library off, that is where the
/// page finds the record (its `recordOn`). What lies nowhere has nothing to switch off.
pub fn on_for(folders: &[i64], off: &HashSet<i64>) -> bool {
    crate::lists::record_on((!folders.is_empty()).then_some(folders), |f| !off.contains(f))
}

/// Whether a track or a record with copies in these folders is in a crate that leaves out the folders in `crate_off`, the libraries
/// in `switched_off` switched off (CU19, CR1): a copy in one of the crate's libraries that is switched on. The crate draws from its
/// own rows, then the switch narrows it; the switch never widens it (R8).
pub fn on_in(folders: &[i64], crate_off: &HashSet<i64>, switched_off: &HashSet<i64>) -> bool {
    crate::lists::record_on((!folders.is_empty()).then_some(folders), |f| !crate_off.contains(f) && !switched_off.contains(f))
}

/// LI10's own version (the device's one upgrade step: the libraries switched off taken once from the server, by ids): a device did
/// the step once it marked it done at this, whatever the index's version since (TP15: the step was due again at every index bump,
/// TP12's and TP14's). Raised only by a step that must run again.
pub const LIBRARY_KEYS_STEP: u32 = 1;

/// The catalogue folder a library key of Cratarr's own names (`cratarr/<n>`; CU17: a library is its folder's id for life): n. None for
/// another server's key, or a 0.17 path. A library's id goes in, its folder comes out, never the reverse (until 0.19's `LibraryId`).
/// Vectors: `tests/vectors/library_keys.json`, the device's Kotlin reads them too.
pub fn own_folder(key: &str) -> Option<i64> {
    let n = key.strip_prefix("cratarr/")?;
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    n.parse().ok()
}

/// A crate with no rows of its own (R8): it draws from every library. Every fixed crate is so.
pub fn no_rows() -> &'static HashSet<i64> {
    static NONE: std::sync::LazyLock<HashSet<i64>> = std::sync::LazyLock::new(HashSet::new);
    &NONE
}

/// The library as one viewer looks at it, and the last step of working a crate out over it (point 17: one engine, so a
/// player that plays on its own answers as the server does). Conditions come in with their words already spelled as
/// the library spells them, as that store is the caller's: one for one, so a cause's place among them holds.
pub struct View<'a, A> {
    /// Every file of every library, newest first.
    pub files: &'a [Facts],
    /// The catalogue folders of the libraries switched off (decision 0024, amended 2026-10-23).
    pub switched_off: &'a HashSet<i64>,
    /// The catalogue folders of the libraries the crate leaves out (`CrateDef.off`; CU19, R8): never in it, whatever is switched on,
    /// and never a cause (R10: "libraries off" names the switch's alone). `no_rows()`: every library.
    pub crate_off: &'a HashSet<i64>,
    pub world: World<'a>,
    /// What makes music alike to the viewer.
    pub by: &'a Weights,
    /// The library as the one similarity sees it: asked for only when a Sounds like needs it, as it costs a pass over
    /// every file to make and most crates have none.
    pub alike: A,
}

impl<'a, A: Fn() -> &'a Alike> View<'a, A> {
    /// The crate's files (of its own libraries, `crate_off`) in the libraries switched on, or in every one (`every`: what switching
    /// them all on would show).
    fn files_of(&self, every: bool) -> impl Iterator<Item = &'a Facts> {
        self.files.iter().filter(move |f| if every { on_for(&f.folders, self.crate_off) } else { on_in(&f.folders, self.crate_off, self.switched_off) })
    }

    /// The conditions with their Sounds like worked out (`resolved_in`), once for all the files.
    pub fn resolved(&self, conditions: &[Condition], every: bool) -> Vec<Condition> {
        if !conditions.iter().any(|c| c.value.ranks()) {
            return conditions.to_vec();
        }
        // The closest among what the crate may show: its libraries switched on, its other conditions held.
        let among: Vec<&Facts> = self.files_of(every).filter(|f| holds_besides_like(conditions, f, &self.world)).collect();
        resolved_in(conditions, (self.alike)(), &among, self.by, self.world.membership)
    }

    /// The crate's lines, newest first; a Sounds like crate's closest first (`closest_first`).
    pub fn select(&self, conditions: &[Condition], every: bool) -> Vec<String> {
        self.select_in(&self.resolved(conditions, every), every)
    }

    /// `select` of conditions already worked out (`resolved`), for an order that reads them too (`most_alike`).
    pub fn select_in(&self, resolved: &[Condition], every: bool) -> Vec<String> {
        let mut lines: Vec<String> = select(self.files_of(every), resolved, &self.world).into_iter().map(str::to_string).collect();
        closest_first(&mut lines, resolved);
        lines
    }

    /// The crate's lines as `select` gives them, why it left out what it did (decision 0095), how many it would hold
    /// with every cause lifted, and with `explain` what keeps each track out, all read from the one judgement
    /// (`Verdicts`): `causes` among the conditions, and `off`, the libraries switched off that hold these files.
    pub fn select_saying(&self, conditions: &[Condition], causes: &[Cause], off: &[String], explain: bool) -> (Vec<String>, Vec<Reason>, usize, Option<Judged>) {
        self.select_saying_in(&self.resolved(conditions, false), conditions, causes, off, explain)
    }

    /// `select_saying` with `conditions` already worked out (`resolved`), for an order that reads them too (`most_alike`).
    pub fn select_saying_in(&self, resolved: &[Condition], conditions: &[Condition], causes: &[Cause], off: &[String], explain: bool) -> (Vec<String>, Vec<Reason>, usize, Option<Judged>) {
        let ranked: Vec<bool> = conditions.iter().map(|c| c.value.ranks()).collect();
        let at: Vec<std::ops::Range<usize>> = causes.iter().map(|c| c.at.clone()).collect();
        // What the crate leaves out by its own rows is no part of it, so no cause (R10); the switch's libraries are one.
        let mine = self.files.iter().filter(|f| on_for(&f.folders, self.crate_off));
        let (lines, verdicts) = select_saying(mine, |f| !on_in(&f.folders, self.crate_off, self.switched_off), resolved, &ranked, &at, explain, &self.world);
        let mut lines: Vec<String> = lines.into_iter().map(str::to_string).collect();
        closest_first(&mut lines, resolved);
        // The causes as the verdicts' bits number them: the libraries switched off last, when any of this source's is.
        let mut named: Vec<BlockCause> = causes.iter().map(|c| BlockCause { kind: c.kind, key: c.key.clone(), label: c.label.clone() }).collect();
        if !off.is_empty() {
            named.push(Reason::libraries_off(off, 0).into());
        }
        let blocked = explain.then(|| Judged { verdicts: verdicts.clone(), causes: named.clone() });
        if !ranked.contains(&true) {
            return (lines, verdicts.reasons(&named), verdicts.all(), blocked);
        }
        // A Sounds like picks its closest among what every cause lets through: with one lifted it picks again, so the
        // crate is selected again for the counts, once a cause, and only when nothing shows.
        if !lines.is_empty() {
            let n = lines.len();
            return (lines, Vec::new(), n, blocked);
        }
        let lifting = |out: &[std::ops::Range<usize>]| -> Vec<Condition> {
            conditions.iter().enumerate().filter(|(i, _)| !out.iter().any(|r| r.contains(i))).map(|(_, c)| c.clone()).collect()
        };
        let all = self.select(&lifting(&at), true).len();
        if all == 0 {
            return (lines, Vec::new(), 0, blocked);
        }
        let mut backs: Vec<usize> = at.iter().map(|r| self.select(&lifting(std::slice::from_ref(r)), false).len()).collect();
        backs.push(self.select(conditions, true).len());
        let reasons = named
            .iter()
            .zip(verdicts.per_cause(named.len()))
            .zip(backs)
            .filter(|((_, (any, _)), _)| *any)
            .map(|((c, _), back)| Reason::new(c.kind, c.key.clone(), c.label.clone(), back))
            .collect();
        (lines, reasons, all, blocked)
    }
}

/// A crate's conditions as they show (`own`, what it leaves out by hand in `left`), and which of them each cause added (decision 0095):
/// what the crate is first, then its toggles, what is excluded everywhere and each condition of the filter.
pub fn shown_saying(own: &[Condition], left: &[String], tracks: Favourites, albums: Favourites, excluded: &[String], artists: &HashSet<String>, filter: &[Condition]) -> (Vec<Condition>, Vec<Cause>) {
    let mut shown = leaving_out(left, own);
    let mut causes = Vec::new();
    let mut add = |kind: Why, key: Option<String>, label: &str, more: Vec<Condition>| {
        let at = shown.len()..shown.len() + more.len();
        shown.extend(more);
        if !at.is_empty() {
            causes.push(Cause { kind, key, label: label.to_string(), at });
        }
    };
    let only = |f: Favourites| f == Favourites::Only;
    add(Why::Favourites, None, if only(tracks) { "Favourites only" } else { "No favourites" }, tracks.with(&[]));
    add(Why::FavouriteAlbums, None, if only(albums) { "Favourite albums only" } else { "No favourite albums" }, albums.with_albums(&[]));
    add(Why::Excluded, None, "Excluded", leaving_out_artists(artists, &leaving_out(excluded, &[])));
    for c in filter {
        add(Why::Filter, Some(c.axis.clone()), axis_label(&c.axis).unwrap_or(c.axis.as_str()), vec![c.clone()]);
    }
    (shown, causes)
}

/// Whether a crate's conditions have a Sounds like that ranks what it holds (its on, not left out): its Best match is Most alike.
pub fn ranks_alike(conditions: &[Condition]) -> bool {
    conditions.iter().any(|c| c.enabled && !c.not && matches!(c.value, Value::Like { .. }))
}

/// Most alike (0.17; the owner, 2026-11-08: "the user would expect matching here to mean matching the similarity condition"): a
/// crate with a Sounds like, its lines closest to that sound first, by the whole percent its curve shows; the taste (`fit`, as
/// `by_fit` reads it) only among lines as alike. `resolved`: the crate's conditions worked out (`View::resolved`); none ranked
/// there, Best match as it was, by the taste alone. `down` turns it all round.
pub fn most_alike(mut lines: Vec<String>, resolved: &[Condition], fit: impl Fn(&str) -> Option<f64>, down: bool) -> Vec<String> {
    let alike = resolved.iter().find_map(|c| match &c.value {
        Value::Within { ranked, alike, .. } if c.enabled && !c.not && alike.len() == ranked.len() && !alike.is_empty() => Some((ranked, alike)),
        _ => None,
    });
    let Some((ranked, alike)) = alike else { return by_fit(lines, fit, down) };
    let band: HashMap<&str, i32> = ranked.iter().zip(alike.iter()).map(|(l, x)| (l.as_str(), x.floor() as i32)).collect();
    let fits: HashMap<String, f64> = lines.iter().filter_map(|l| Some((l.clone(), fit(l)?))).collect();
    let key = |l: &String| (band.get(l.as_str()).copied().unwrap_or(i32::MIN), fits.get(l).copied().unwrap_or(f64::NEG_INFINITY));
    lines.sort_by(|a, b| {
        let (ka, kb) = (key(a), key(b));
        kb.0.cmp(&ka.0).then(kb.1.total_cmp(&ka.1))
    });
    if down {
        lines.reverse();
    }
    lines
}

/// Lines by how well each fits the taste (Best match, decision 0094), the best first; those it knows nothing of after, in their own
/// order (all of them, while there is no taste: the list's own order); `down` turns it all round.
pub fn by_fit(mut lines: Vec<String>, fit: impl Fn(&str) -> Option<f64>, down: bool) -> Vec<String> {
    let fits: HashMap<String, f64> = lines.iter().filter_map(|l| Some((l.clone(), fit(l)?))).collect();
    let of = |l: &String| fits.get(l).copied().unwrap_or(f64::NEG_INFINITY);
    lines.sort_by(|a, b| of(b).total_cmp(&of(a)));
    if down {
        lines.reverse();
    }
    lines
}

/// Whether working the conditions out needs the media server's favourites.
pub fn needs_favourites(conditions: &[Condition]) -> bool {
    conditions.iter().any(|c| c.enabled && c.axis == "favourite")
}

/// A crate's conditions with its tracks left out by hand (decision 0024, amended 2026-10-19: a crate's left-out list,
/// over its conditions and both toggles, so a favourite left out stays out). Not an axis one builds with: the crate
/// carries it unseen. `tracks`: their song ids, which hold on whichever copy plays (0101: lines to tracks).
pub fn leaving_out(tracks: &[String], conditions: &[Condition]) -> Vec<Condition> {
    let mut all = conditions.to_vec();
    if !tracks.is_empty() {
        all.push(Condition::new(LEFT_OUT, true, Value::AnyOf { values: tracks.to_vec() }));
    }
    all
}

/// Song ids as they are to be matched now (SCENARIOS-S3.1, the move followed at once): the crates' facts are a version built by
/// their job, and a take (`moved`: each track id that went, to the one that took it, as the catalogue's `track_moved` keeps it,
/// one step) leaves that version naming the id that went while a list names the one that stays, or the other way. Each song is
/// kept, with every id that is the same track now, so what is left out or excluded stays out whichever id the facts read.
pub fn following(songs: &[String], moved: &HashMap<i64, i64>) -> Vec<String> {
    if moved.is_empty() {
        return songs.to_vec();
    }
    let now = |track: i64| moved.get(&track).copied().unwrap_or(track);
    let tracks: HashSet<i64> = songs.iter().filter_map(|s| crate::ids::track_of(s)).map(now).collect();
    let mut out = songs.to_vec();
    let mut had: HashSet<String> = songs.iter().cloned().collect();
    let same = tracks.iter().copied().chain(moved.iter().filter(|(_, id)| tracks.contains(id)).map(|(old, _)| *old));
    for track in same {
        let song = crate::ids::song(track);
        if had.insert(song.clone()) {
            out.push(song);
        }
    }
    out
}

/// The tracks the crates' facts read twice after a take (SCENARIOS-S3.1, the move followed at once): each id that went into another
/// (`moved`, one step) while the facts' version has a file of both, by its song id, in order. They are one track now, read from
/// the one that took it: a crate holds it once, and its counts with it. One that took a track the version has no file of yet
/// is not here: the track is read from the file that went, and its line followed (`Catalogue::lines_now`).
pub fn superseded(files: &[Facts], moved: &HashMap<i64, i64>) -> Vec<String> {
    if moved.is_empty() {
        return Vec::new();
    }
    let read: HashSet<i64> = files.iter().filter_map(|f| f.track).collect();
    let mut went: Vec<i64> = moved.iter().filter(|(old, id)| old != id && read.contains(old) && read.contains(id)).map(|(old, _)| *old).collect();
    went.sort_unstable();
    went.into_iter().map(crate::ids::song).collect()
}

/// The left-out list's condition: a track that is one of these, by its song id.
const LEFT_OUT: &str = "track";

/// A crate's conditions with the artists excluded everywhere left out (decision 0083): a file crediting one of these
/// (their keys, `Facts::credits`), or of a record tied to a label among them (`la-<n>`, `Facts::label_ids`: LBL.7), is not in it,
/// whatever else holds. Not an axis one builds with: every crate carries
/// it unseen, as its left-out list.
pub fn leaving_out_artists(keys: &HashSet<String>, conditions: &[Condition]) -> Vec<Condition> {
    let mut all = conditions.to_vec();
    if !keys.is_empty() {
        let mut values: Vec<String> = keys.iter().cloned().collect();
        values.sort();
        all.push(Condition::new(CREDITED, true, Value::AnyOf { values }));
    }
    all
}

/// The artists excluded everywhere's condition: a file crediting one of these entries (`excluded_artists::out_of`).
const CREDITED: &str = "credited";

/// Whether a file credits one of the artists excluded everywhere (their entries: ids, the names of none here, a list's records), or
/// its record is tied to a label put out everywhere (`la-<n>`, by any of its labels: LBL.7, T-DC3-23): what a pick that is not a
/// crate leaves out (decision 0083; NAMES.17). The server's and the device's one rule.
pub fn credits_out(f: &Facts, keys: &HashSet<String>) -> bool {
    crate::excluded_artists::out_of(&f.credits, &f.credit_names, f.album.as_deref(), keys)
        || (!keys.is_empty() && f.song().is_some_and(|s| keys.contains(&s)))
        || crate::excluded_labels::out_of(&f.label_ids, keys)
}

/// Not in this crate (decision 0083, the owner 2026-10-30): the crate's conditions with "Artist is not `entry`", as one
/// would set it by hand: the entry (an artist's id, kept by artist, UPG.4; else a name no artist here has) added to an "Artist is
/// not" row that is on (of any track), else a row of its own. `None` when the artist is left out so already (by its id, or any
/// spelling of a name's key).
pub fn with_not_artist(conditions: &[Condition], entry: &str) -> Option<Vec<Condition>> {
    let entry = entry.trim();
    let key = crate::excluded_artists::entry_key(entry);
    if key.is_empty() || not_artists(conditions).iter().any(|(k, _)| *k == key) {
        return None;
    }
    let mut all = conditions.to_vec();
    match all.iter().position(|c| is_not_artist(c) && c.enabled && c.quantifier == Quantifier::Any) {
        Some(i) => {
            if let Value::AnyOf { values } = &mut all[i].value {
                values.push(entry.to_string());
            }
        }
        None => all.push(Condition::new("artist", true, Value::AnyOf { values: vec![entry.to_string()] })),
    }
    Some(all)
}

/// The conditions without the entry of this key (`excluded_artists::entry_key`: an id, or a name's key) in their "Artist is not"
/// rows (a row left empty goes); `None` when no row names it.
pub fn without_not_artist(conditions: &[Condition], key: &str) -> Option<Vec<Condition>> {
    let mut all = conditions.to_vec();
    let mut found = false;
    for c in all.iter_mut().filter(|c| is_not_artist(c)) {
        if let Value::AnyOf { values } = &mut c.value {
            let before = values.len();
            values.retain(|v| crate::excluded_artists::entry_key(v) != key);
            found |= values.len() != before;
        }
    }
    all.retain(|c| !is_not_artist(c) || matches!(&c.value, Value::AnyOf { values } if !values.is_empty()));
    found.then_some(all)
}

/// The artists a crate's "Artist is not" rows that are on leave out: each one's key (an id as it is, a name's key) and its value
/// (the id the server names, or the name), as the crate lists them.
pub fn not_artists(conditions: &[Condition]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for c in conditions.iter().filter(|c| is_not_artist(c) && c.enabled) {
        if let Value::AnyOf { values } = &c.value {
            for v in values {
                let k = crate::excluded_artists::entry_key(v);
                if !k.is_empty() && !out.iter().any(|(x, _)| *x == k) {
                    out.push((k, v.clone()));
                }
            }
        }
    }
    out
}

/// An "Artist is not" row: the artist axis, negated, by its values.
fn is_not_artist(c: &Condition) -> bool {
    c.axis == "artist" && c.not && matches!(c.value, Value::AnyOf { .. })
}

/// A crate's tracks left out by hand (decision 0024, amended 2026-10-19): single tracks by their song ids, and whole albums
/// by their ids, each album a rule (its tracks now and later).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftOut {
    #[serde(default)]
    pub tracks: Vec<String>,
    #[serde(default)]
    pub albums: Vec<String>,
}

impl LeftOut {
    /// How many it holds: its tracks and its albums.
    pub fn len(&self) -> usize {
        self.tracks.len() + self.albums.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty() && self.albums.is_empty()
    }
}

/// Whether working the conditions out needs the favourite albums (the Library's hearts).
pub fn needs_favourite_albums(conditions: &[Condition]) -> bool {
    conditions.iter().any(|c| c.enabled && c.axis == "favourite_album")
}

/// The years and BPM a file's tags give: the original date's year before the date's, each as a fact reads it
/// (`hygiene::year`); a BPM above zero.
pub fn year_of(tags: &BTreeMap<&str, &str>) -> Option<f64> {
    let year = |s: &str| crate::hygiene::year(s).map(f64::from);
    tags.get("originaldate").and_then(|d| year(d)).or_else(|| tags.get("date").and_then(|d| year(d)))
}

/// The words most of these tracks have (each track's own list of one kind: genres, styles), most first, at most `n`: what
/// a page's header shows of an album or a crate (0.18.5: its styles too). Spelled as first seen; "rock" and "Rock" are one.
pub fn top_words<'a, S: AsRef<str> + 'a>(tracks: impl IntoIterator<Item = &'a [S]>, n: usize) -> Vec<String> {
    let mut count: HashMap<String, (usize, String)> = HashMap::new();
    for genres in tracks {
        let mut seen = HashSet::new();
        for g in genres {
            let g = g.as_ref();
            let key = g.trim().to_lowercase();
            if !key.is_empty() && seen.insert(key.clone()) {
                count.entry(key).or_insert_with(|| (0, g.trim().to_string())).0 += 1;
            }
        }
    }
    let mut out: Vec<(usize, String)> = count.into_values().collect();
    out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    out.into_iter().take(n).map(|(_, g)| g).collect()
}

/// A label tag's labels (0.11, quick crates): one value may hold several ("Warp; Bleep", "Warp / Bleep"); never split
/// at a bare "/" ("AV/V" is one name).
pub fn labels_of(raw: &str) -> Vec<String> {
    raw.split(';').flat_map(|p| p.split(" / ")).map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
}

pub fn bpm_of(raw: &str) -> Option<f64> {
    raw.trim().replace(',', ".").parse::<f64>().ok().filter(|b| *b > 0.0 && *b < 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #5 (the owner): a title matched by text, one rule for both title axes: starts with, contains, ends with, is exactly;
    /// case and accents ignored, nothing else (punctuation and spacing as written, no article skipped). Red first.
    #[test]
    fn a_title_matches_text_four_ways_case_and_accents_aside() {
        use TextHow::{Contains, Ends, Is, Starts};
        for (how, text, value, want) in [
            (Starts, "Live", "Live at Leeds", true),
            (Starts, "live", "LIVE in Tokyo", true),
            (Starts, "Live", "Lively Up Yourself", true),
            (Starts, "Live", "Alive", false),
            (Starts, "Beatles", "The Beatles", false),
            (Starts, "The", "The Beatles", true),
            (Contains, "remix", "The Remixes", true),
            (Contains, "electrique", "Musique Électrique", true),
            (Contains, "Électrique", "musique electrique", true),
            (Contains, "dub", "Burial", false),
            (Ends, "Vol. 2", "Pop Ambient Vol. 2", true),
            (Ends, "Vol. 2", "Pop Ambient Vol. 2 (Remastered)", false),
            (Is, "Selected Ambient Works 85-92", "selected ambient works 85-92", true),
            (Is, "Selected Ambient Works 85-92", "Selected Ambient Works Volume II", false),
            (Is, "85-92", "85\u{2013}92", false),
            (Is, "85-92", "85 92", false),
        ] {
            assert_eq!(text_matches(how, text, value), want, "{how:?} {text:?} / {value:?}");
        }
    }

    /// Issue #5: "Record title" tests a track's record's title, "Track title" its own, by the one rule; the same text can match one
    /// and not the other. A track with no title there matches neither way, Not included. Never an artist's name or a label. Empty
    /// text asks nothing. Kept as `{"axis":"title"|"track_title", "value":{"kind":"text","how":…,"text":…}}`. Red first.
    #[test]
    fn the_title_axes_test_the_record_and_the_track() {
        let membership = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let track = |record: Option<&str>, title: Option<&str>| Facts {
            rel: "a".into(),
            record_title: record.map(Arc::from),
            title: title.map(Arc::from),
            artists: word_list(["Live"]),
            labels: word_list(["Live Records"]),
            ..Facts::default()
        };
        let on = |axis: &str, not: bool, how: TextHow, text: &str| Condition::new(axis, not, Value::Text { how, text: text.into() });
        let holds = |f: &Facts, c: Condition| passes(&[f], &[c], &w);
        let leeds = track(Some("Live at Leeds"), Some("Summertime Blues"));
        assert!(holds(&leeds, on("title", false, TextHow::Starts, "live")), "the record's title");
        assert!(!holds(&leeds, on("track_title", false, TextHow::Starts, "live")), "not the track's");
        assert!(holds(&leeds, on("track_title", false, TextHow::Contains, "summertime")), "the track's title");
        assert!(!holds(&leeds, on("title", false, TextHow::Contains, "summertime")), "not the record's");
        assert!(holds(&leeds, on("title", true, TextHow::Contains, "Tokyo")), "Not: a record not called so");
        let no_record = track(None, Some("Live Wire"));
        assert!(!holds(&no_record, on("title", false, TextHow::Starts, "Live")), "no record: no match");
        assert!(!holds(&no_record, on("title", true, TextHow::Starts, "Live")), "no record: Not matches it neither");
        let no_title = track(Some("Live at Leeds"), None);
        assert!(!holds(&no_title, on("track_title", true, TextHow::Starts, "x")), "no title: Not matches it neither");
        let bare = track(Some("Burial"), Some("Archangel"));
        assert!(!holds(&bare, on("title", false, TextHow::Starts, "Live")), "never the artist's name or the label");
        assert!(!on("title", false, TextHow::Is, "  ").complete(), "empty text asks nothing");
        let kept: Condition = serde_json::from_str(r#"{"axis":"track_title","not":false,"value":{"kind":"text","how":"starts","text":"Live"}}"#).unwrap();
        assert_eq!(kept, on("track_title", false, TextHow::Starts, "Live"));
        assert!(serde_json::from_str::<Condition>(r#"{"axis":"title","not":false,"value":{"kind":"text","how":"regex","text":"L.*"}}"#).is_err(), "an unknown way is refused");
    }

    /// Disjunctive facets (the owner, 2026-12-08): Hip Hop on, Style counts only hip-hop tracks, its values at 0 last and still
    /// there; Genre's own counts leave Genre's condition out but take Style's; a muted condition, a Not and a Sounds like each as
    /// they judge.
    #[test]
    fn each_axis_is_counted_over_what_the_other_conditions_hold() {
        let file = |rel: &str, genre: &str, style: &str| Facts { rel: rel.into(), genres: word_list([genre]), styles: word_list([style]), ..Facts::default() };
        let files = [
            file("a", "Electronic", "Downtempo"),
            file("b", "Electronic", "Downtempo"),
            file("c", "Electronic", "Downtempo"),
            file("d", "Hip Hop", "Boom Bap"),
            file("e", "Hip Hop", "Boom Bap"),
            file("f", "Hip Hop", "Downtempo"),
            file("g", "Electronic", "Boom Bap"),
        ];
        let all: Vec<&Facts> = files.iter().collect();
        let membership = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let count = |some: &[&Facts]| axes(some.iter().copied(), &[]);
        let of = |axes: &[AxisView], key: &str| {
            let a = axes.iter().find(|a| a.key == key).unwrap();
            a.values.iter().cloned().zip(a.counts.iter().copied()).collect::<Vec<_>>()
        };
        let pair = |v: &str, n: usize| (v.to_string(), n);
        let any = |axis: &str, v: &str| Condition::new(axis, false, Value::AnyOf { values: vec![v.into()] });

        let hip_hop = [any("genre", "Hip Hop")];
        let got = disjunctive(count(&all), &all, &hip_hop, &w, count);
        assert_eq!(of(&got, "style"), vec![pair("Boom Bap", 2), pair("Downtempo", 1)], "over the hip-hop tracks only");
        assert_eq!(of(&got, "genre"), vec![pair("Electronic", 4), pair("Hip Hop", 3)], "its own condition left out");

        let both = [any("genre", "Hip Hop"), any("style", "Downtempo")];
        let got = disjunctive(count(&all), &all, &both, &w, count);
        assert_eq!(of(&got, "genre"), vec![pair("Electronic", 3), pair("Hip Hop", 1)], "Style's condition taken");
        assert_eq!(of(&got, "style"), vec![pair("Boom Bap", 2), pair("Downtempo", 1)]);

        let jazz = [any("genre", "Jazz")];
        let got = disjunctive(count(&all), &all, &jazz, &w, count);
        assert_eq!(of(&got, "style"), vec![pair("Downtempo", 0), pair("Boom Bap", 0)], "nothing held: every value at 0, still there");

        let mut muted = any("genre", "Hip Hop");
        muted.enabled = false;
        assert_eq!(of(&disjunctive(count(&all), &all, &[muted], &w, count), "style"), vec![pair("Downtempo", 4), pair("Boom Bap", 3)], "a muted one counts for nothing");
        let not = [Condition::new("genre", true, Value::AnyOf { values: vec!["Hip Hop".into()] })];
        assert_eq!(of(&disjunctive(count(&all), &all, &not, &w, count), "style"), vec![pair("Downtempo", 3), pair("Boom Bap", 1)], "Not Hip Hop");
    }

    /// 0.19 memory (stage C): the same words copied per file, ~60 MB of 277 live. Measured: the copies of words the facts hold
    /// against the words they say. Red: 18 copies for 5 words (three files saying six each, one word in two fields).
    #[test]
    fn a_build_holds_one_copy_of_each_word() {
        let file = |rel: &str| Facts {
            rel: rel.into(),
            genres: word_list(["Jazz"]),
            styles: word_list(["Bebop", "Jazz"]),
            artists: word_list(["Miles Davis"]),
            credits: word_list(["ar-7"]),
            labels: word_list(["Blue Note"]),
            ..Facts::default()
        };
        let mut facts = vec![file("a.flac"), file("b.flac"), file("c.flac")];
        let words = share_words(&mut facts);
        let copies: HashSet<*const u8> = facts
            .iter()
            .flat_map(|f| f.genres.iter().chain(&f.styles).chain(&f.artists).chain(&f.credits).chain(&f.labels))
            .map(|w| w.as_ptr())
            .collect();
        assert_eq!((copies.len(), words), (5, 5), "{} copies for 5 words", copies.len());
        assert_eq!(facts[2].styles, word_list(["Bebop", "Jazz"]), "each file's words as they were");
    }

    /// F54.1 (n) and (n3), OQ-DC3-5 (a), and CRED.24 (p16): a placeholder is a short fixed list, case and spaces aside: "Friends"
    /// is on it (Going Home's "Carlos Niño & Friends"; a title's "(feat. Friends)"), "Others" and "Guests" too; a name is not
    /// ("Nicola Conte", "Rosalia De Souza", "Carlos Niño"), nor Various Artists (`various()`'s). Red first: no list.
    #[test]
    fn a_placeholder_is_a_short_fixed_list() {
        for p in ["Friends", " friends ", "FRIENDS", "Others", "Guests"] {
            assert!(placeholder(p), "{p:?} is a placeholder");
        }
        for name in ["Nicola Conte", "Rosalia De Souza", "Carlos Niño", "Carlos Niño & Friends", "Various Artists", "Friendship", ""] {
            assert!(!placeholder(name), "{name:?} is no placeholder");
        }
    }

    #[test]
    fn most_alike_goes_by_the_whole_percent_and_the_taste_only_among_those_as_alike() {
        let ranked: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
        let alike = vec![90.4, 63.9, 63.2, 40.0];
        let like = Condition::new("like", false, Value::Within { lines: Arc::new(ranked.iter().cloned().collect()), ranked: Arc::new(ranked), alike: Arc::new(alike) });
        let fit = |l: &str| match l {
            "a" => Some(0.1),
            "b" => Some(0.2),
            "c" => Some(0.9),
            "d" => Some(1.0),
            _ => None,
        };
        let lines: Vec<String> = ["d", "c", "b", "a"].map(String::from).to_vec();
        assert_eq!(most_alike(lines.clone(), std::slice::from_ref(&like), fit, false), ["a", "c", "b", "d"], "b and c both 63 %: the taste between them");
        assert_eq!(most_alike(lines.clone(), std::slice::from_ref(&like), fit, true), ["d", "b", "c", "a"]);
        assert_eq!(most_alike(lines.clone(), &[], fit, false), ["d", "c", "b", "a"], "no Sounds like: Best match, the taste alone");
        assert_eq!(most_alike(lines, &[Condition { enabled: false, ..like }], fit, false), ["d", "c", "b", "a"], "one switched off ranks nothing");
    }

    #[test]
    fn a_sounds_like_crate_is_closest_first_as_made() {
        let ranked: Vec<String> = ["b", "c", "a"].map(String::from).to_vec();
        let like = Condition::new("like", false, Value::Within { lines: Arc::new(ranked.iter().cloned().collect()), ranked: Arc::new(ranked), alike: Arc::default() });
        let mut lines: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        closest_first(&mut lines, std::slice::from_ref(&like));
        assert_eq!(lines, ["b", "c", "a"]);
        // Without one (or with it muted): newest first, as given.
        let mut lines: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        closest_first(&mut lines, &[Condition { enabled: false, ..like }]);
        assert_eq!(lines, ["a", "b", "c"]);
    }

    #[test]
    fn a_genre_is_a_crate_of_its_one_condition() {
        let c = genre_crate("genre:Trip Hop").unwrap();
        assert_eq!(c.name, "Trip Hop");
        assert_eq!(c.conditions, vec![Condition::new("genre", false, Value::AnyOf { values: vec!["Trip Hop".into()] })]);
        assert!(genre_crate("genre: ").is_none());
        // Home's shelves: exactly their lines, in their order (the owner, 2026-10-24).
        assert!(home_crate("home:new") && home_crate("home:graves") && !home_crate("home:") && !home_crate("like:week"));
        let shelf = lines_crate(HOME_NEW, "New for you", vec!["b/1.flac".into(), "a/1.flac".into()]);
        assert_eq!(shelf.name, "New for you");
        assert!(matches!(&shelf.conditions[0].value, Value::Within { ranked, .. } if **ranked == ["b/1.flac", "a/1.flac"]));
        assert!(genre_crate("unlisted").is_none());
        let style = genre_crate("style:Shoegaze").unwrap();
        assert_eq!((style.name.as_str(), style.conditions[0].axis.as_str()), ("Shoegaze", "style"), "a word's crate, by its kind");
        assert!(genre_crate("tempo:fast").is_none(), "no other kind");
    }

    #[test]
    fn keys_and_qualities_read_as_one_spelling() {
        assert_eq!(key_name("Dm").as_deref(), Some("D minor"));
        assert_eq!(key_name("Bb major").as_deref(), Some("Bb major"));
        assert_eq!(key_name("f#").as_deref(), Some("F# major"));
        assert_eq!(key_name("E♭ min").as_deref(), Some("Eb minor"));
        assert_eq!(key_name("8A"), None, "Camelot is no key name");
        assert_eq!(quality_of(Some("FLAC"), Some(900)).as_deref(), Some("Lossless"));
        assert_eq!(quality_of(Some("MP3"), Some(320)).as_deref(), Some("320 kbps"));
        assert_eq!(quality_of(Some("MP3"), Some(128)).as_deref(), Some("Under 192 kbps"));
        assert_eq!(quality_of(Some("MP3"), None), None);
    }

    #[test]
    fn the_listeners_conditions_test_plays_last_play_added_rating_and_the_tracks_facts() {
        let day = 86_400;
        let now = 1000 * day;
        let f = |rel: &str, born: i64, artist: &str, secs: f64| Facts { born: Some(born), length: Some(secs), ..by(rel, &[artist]) };
        let files = vec![f("old.flac", now - 400 * day, "Ana", 180.0), f("new.flac", now - 3 * day, "Bo", 420.0), f("never.flac", now - 50 * day, "Ana", 240.0)];
        let uses = HashMap::from([
            ("old.flac".to_string(), Use { plays: 12, last: Some(now - 200 * day), rating: Some(5), skips: 0 }),
            ("new.flac".to_string(), Use { plays: 1, last: Some(now - day), rating: None, skips: 0 }),
        ]);
        let membership = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: Some(&uses), now, fits: None };
        let pick = |axis: &str, value: Value| {
            let c = vec![Condition::new(axis, false, value)];
            files.iter().filter(|x| holds_besides_like(&c, x, &w)).map(|x| x.rel.as_str()).collect::<Vec<_>>()
        };
        let range = |min: Option<f64>, max: Option<f64>| Value::Range { min, max };
        assert_eq!(pick("plays", range(Some(10.0), None)), ["old.flac"]);
        assert_eq!(pick("plays", range(None, Some(0.0))), ["never.flac"], "never played: none");
        assert_eq!(pick("played", range(Some(180.0), None)), ["old.flac", "never.flac"], "not in half a year: never played too");
        assert_eq!(pick("played", range(None, Some(7.0))), ["new.flac"]);
        assert_eq!(pick("added", range(None, Some(30.0))), ["new.flac"]);
        assert_eq!(pick("rating", range(Some(4.0), None)), ["old.flac"]);
        assert_eq!(pick("artist", Value::AnyOf { values: vec!["ana".into()] }), ["old.flac", "never.flac"]);
        assert_eq!(pick("length", range(Some(5.0), None)), ["new.flac"], "minutes");
        let unknown = World { uses: None, ..w };
        let c = vec![Condition::new("plays", false, range(None, Some(0.0)))];
        assert!(files.iter().all(|x| !holds_besides_like(&c, x, &unknown)), "not known: none");
        let one: Vec<[&Facts; 1]> = files.iter().map(|f| [f]).collect();
        let items: Vec<&[&Facts]> = one.iter().map(|f| f.as_slice()).collect();
        let axes = list_axes(&items, &[], None, Some(&uses), now);
        let plays = axes.iter().find(|a| a.key == "plays").unwrap();
        assert_eq!((plays.min, plays.max), (Some(0.0), Some(12.0)));
        assert_eq!(axes.iter().find(|a| a.key == "artist").unwrap().values, ["Ana", "Bo"]);
    }

    #[test]
    fn an_artist_seeds_a_sounds_like_with_their_songs_their_own_left_out_unless_kept() {
        // 0.11, quick crates: an artist by their library id, their songs by any credit; a floor by how alike.
        let heard = |rel: &str, track: i64, v: [f32; 2], credit: &str| {
            // The catalogue's credits: "Bo feat. Ana" is Bo's, Ana featured.
            let (credits, credit_names) = credited_as(&credit.split(" feat. ").collect::<Vec<_>>());
            Facts { rel: rel.into(), track: Some(track), sound: Some(Arc::from(v.as_slice())), artists: vec![credit.into()], credits, credit_names, ..Facts::default() }
        };
        let files = vec![
            heard("ana-1.flac", 1, [1.0, 0.0], "Ana"),
            heard("ana-2.flac", 2, [0.999, 0.045], "Ana"),
            heard("bo-feat-ana.flac", 3, [0.99, 0.14], "Bo feat. Ana"),
            heard("near.flac", 4, [0.98, 0.2], "Cy"),
            heard("far.flac", 5, [0.0, 1.0], "Di"),
        ];
        let ana = "ar-ana".to_string();
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::from([("Ana".to_string(), ana.clone())]));
        assert_eq!(alike.seed_places(&ana), [0, 1, 2], "their songs, featured ones too");
        assert!(alike.seed_places("ar-nobody").is_empty());
        let every: Vec<&Facts> = files.iter().collect();
        let like = |count: usize, min: Option<u8>, own: Option<bool>| {
            vec![Condition::new("like", false, Value::Like { of: vec![ana.clone()], count, min, own, mode: None, fresh: false, weights: Vec::new(), unlisted: false, records: false, avoid: Avoid::default() })]
        };
        let picked = |conditions: Vec<Condition>| -> Vec<String> {
            match &resolved(&conditions, &alike, &every, &Weights::EQUAL)[0].value {
                Value::Within { ranked, .. } => ranked.to_vec(),
                _ => Vec::new(),
            }
        };
        assert_eq!(picked(like(10, None, None)), ["near.flac", "far.flac"], "their own left out, by any credit");
        assert_eq!(picked(like(1, None, None)), ["near.flac"], "the count caps");
        let kept = picked(like(10, None, Some(true)));
        assert_eq!(kept.len(), 5, "kept: {kept:?}");
        assert!(kept.contains(&"bo-feat-ana.flac".to_string()));
        // The floor, on the curve's scale (0 to 100): what is less alike is left out.
        let curve = closest_weighted(std::slice::from_ref(&ana), &[], LikeMode::Blend, &alike, &every[3..], &Weights::EQUAL);
        let (near, far) = (curve[0].1, curve[1].1);
        assert!(near - far > 2.0 && (0.0..=100.0).contains(&near), "{near} {far}");
        let floor = ((near + far) / 2.0).round() as u8;
        assert_eq!(picked(like(10, Some(floor), None)), ["near.flac"], "below the floor: out");
        assert_eq!(picked(like(10, Some(0), None)), ["near.flac", "far.flac"]);
        // The curve leaves out what the crate does.
        let out = SeedsOut::of(std::slice::from_ref(&ana), false, None, false, &alike);
        assert!(out.holds(&files[2]) && !out.holds(&files[3]));
        assert!(!SeedsOut::of(std::slice::from_ref(&ana), false, Some(true), false, &alike).holds(&files[0]), "kept");
    }

    #[test]
    fn an_album_is_a_seed_by_its_id_and_an_axis_by_its_id_named() {
        let f = |rel: &str, track: i64, album: &str, v: [f32; 2]| Facts {
            rel: rel.into(),
            track: Some(track),
            album: Some(album.into()),
            sound: Some(Arc::from(v.as_slice())),
            ..Facts::default()
        };
        // Two albums of one name ("Greatest Hits"), apart by their ids.
        let files = vec![
            f("a/1.flac", 1, "al-a", [1.0, 0.0]),
            f("a/2.flac", 2, "al-a", [0.999, 0.045]),
            f("b/1.flac", 3, "al-b", [0.99, 0.14]),
            f("c/1.flac", 4, "al-c", [0.0, 1.0]),
        ];
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        assert_eq!(alike.seed_places("al-a"), [0, 1]);
        // Fresh: an album seed's own tracks left out, as a track seed's; not fresh, kept.
        let a = ["al-a".to_string()];
        assert!(SeedsOut::of(&a, true, None, false, &alike).holds(&files[1]) && !SeedsOut::of(&a, true, None, false, &alike).holds(&files[2]));
        assert!(!SeedsOut::of(&a, false, None, false, &alike).holds(&files[0]));
        // The Album axis: by id; no albums listed (its chips come from search).
        let all = axes(&files, &[]);
        let album = all.iter().find(|x| x.key == "album").unwrap();
        assert!(album.values.is_empty() && album.counts.is_empty());
        assert_eq!(album.known, 4);
        let membership = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let by_album = [Condition::new("album", false, Value::AnyOf { values: vec!["al-b".into()] })];
        assert_eq!(select(&files, &by_album, &w), ["b/1.flac"]);
    }

    #[test]
    fn a_label_is_an_axis_and_a_crate_its_tags_several_in_one_value() {
        assert_eq!(labels_of("Warp; Bleep"), ["Warp", "Bleep"]);
        assert_eq!(labels_of("Ninja Tune / Big Dada"), ["Ninja Tune", "Big Dada"]);
        assert_eq!(labels_of("AV/V"), ["AV/V"], "a bare slash is part of a name");
        let f = |rel: &str, labels: &[&str]| Facts { rel: rel.into(), labels: labels.iter().map(|l| l.to_string().into()).collect(), ..Facts::default() };
        let files = vec![f("1.flac", &["Warp"]), f("2.flac", &["warp", "Bleep"]), f("3.flac", &[])];
        let all = axes(&files, &[]);
        let label = all.iter().find(|x| x.key == "label").unwrap();
        assert_eq!(label.values, ["Warp", "Bleep"]);
        assert_eq!(label.counts, [2, 1]);
        assert_eq!(label.known, 2);
        let membership = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let warp = genre_crate("label:Warp").unwrap();
        assert_eq!(select(&files, &warp.conditions, &w), ["1.flac", "2.flac"], "search's label opens its crate");
    }

    #[test]
    fn a_sounds_like_saved_before_reads_with_no_floor_and_writes_none() {
        let old: Value = serde_json::from_str(r#"{"kind":"like","of":["tr-1"],"count":50}"#).unwrap();
        assert!(matches!(&old, Value::Like { min: None, own: None, .. }));
        let text = serde_json::to_string(&old).unwrap();
        assert!(!text.contains("min") && !text.contains("own"), "{text}");
        let new: Value = serde_json::from_str(r#"{"kind":"like","of":["ar-x"],"count":50,"min":40,"own":true}"#).unwrap();
        assert!(matches!(new, Value::Like { min: Some(40), own: Some(true), .. }));
    }

    #[test]
    fn a_varied_seed_keeps_its_sounds_apart_and_does_not_pick_what_lies_between() {
        let heard = |rel: &str, track: i64, v: [f32; 2]| Facts { rel: rel.into(), track: Some(track), sound: Some(Arc::from(v.as_slice())), ..Facts::default() };
        // A week of two sounds: eight tracks of one, six of the other.
        let mut files: Vec<Facts> = (1..=8).map(|t| heard(&format!("a{t}.flac"), t, [1.0, 0.0])).collect();
        files.extend((9..=14).map(|t| heard(&format!("b{t}.flac"), t, [0.0, 1.0])));
        files.extend([heard("near-a.flac", 20, [0.99, 0.141]), heard("near-b.flac", 21, [0.141, 0.99]), heard("between.flac", 22, [0.707, 0.707])]);
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        let among: Vec<&Facts> = files.iter().filter(|f| f.track.is_some_and(|t| t >= 20)).collect();
        let of: Vec<String> = (1..=14).map(|t| format!("tr-{t}")).collect();
        let found: Vec<&str> = closest_weighted(&of, &[], LikeMode::Blend, &alike, &among, &Weights::EQUAL).into_iter().map(|(f, _)| f.rel.as_str()).collect();
        assert_eq!(found, ["near-a.flac", "near-b.flac", "between.flac"], "each sound's closest first, the larger's first; the middle last");
        // One sound (an album's tracks): one group, closest first as before.
        let one: Vec<String> = (1..=8).map(|t| format!("tr-{t}")).collect();
        let found: Vec<&str> = closest_weighted(&one, &[], LikeMode::Blend, &alike, &among, &Weights::EQUAL).into_iter().map(|(f, _)| f.rel.as_str()).collect();
        assert_eq!(found, ["near-a.flac", "between.flac", "near-b.flac"]);
    }

    /// The picks go by each sound's own order and its share of the seed, the larger's coming round more often, in however many passes:
    /// closest first, whichever the sound, would put b1 second.
    #[test]
    fn a_varied_seeds_picks_go_by_each_sounds_own_order_and_share() {
        let heard = |rel: &str, track: i64, v: [f32; 2]| Facts { rel: rel.into(), track: Some(track), sound: Some(Arc::from(v.as_slice())), ..Facts::default() };
        // Ten tracks of one sound, four of the other.
        let mut files: Vec<Facts> = (1..=10).map(|t| heard(&format!("seed-a{t}.flac"), t, [1.0, 0.0])).collect();
        files.extend((11..=14).map(|t| heard(&format!("seed-b{t}.flac"), t, [0.0, 1.0])));
        files.extend([heard("a1.flac", 20, [0.990, 0.139]), heard("a2.flac", 21, [0.970, 0.242]), heard("a3.flac", 22, [0.961, 0.276]), heard("b1.flac", 23, [0.199, 0.980]), heard("b2.flac", 24, [0.309, 0.951])]);
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        let among: Vec<&Facts> = files.iter().filter(|f| f.track.is_some_and(|t| t >= 20)).collect();
        let of: Vec<String> = (1..=14).map(|t| format!("tr-{t}")).collect();
        let found: Vec<&str> = closest_weighted(&of, &[], LikeMode::Blend, &alike, &among, &Weights::EQUAL).into_iter().map(|(f, _)| f.rel.as_str()).collect();
        assert_eq!(found, ["a1.flac", "a2.flac", "b1.flac", "a3.flac", "b2.flac"]);
    }

    /// `blended` as it was before a group's order was cut at `LIKE_MOST`: each file scored by each group's profile alone, every group
    /// sorted whole, the picks taken by their turn.
    fn blended_sorting_all<'a>(of: &[String], alike: &Alike, among: &[&'a Facts], by: &Weights) -> Vec<(&'a Facts, f64)> {
        let seed: Vec<usize> = of.iter().flat_map(|id| alike.seed_places(id)).flat_map(|i| [i, i]).collect();
        let groups = sound_groups(&seed, alike.lib());
        let mut best: HashMap<usize, (f64, f64)> = HashMap::new();
        for group in &groups {
            let p = crate::similarity::Profile::of_counted(alike.lib(), group, |i| alike.track(i));
            let mut scored: Vec<(usize, f64)> = among
                .iter()
                .enumerate()
                .filter_map(|(k, f)| {
                    let i = *alike.place.get(&f.rel)?;
                    let signals = p.to_track(alike.lib(), i, alike.track(i));
                    signals.known().then(|| (k, signals.score(by)))
                })
                .collect();
            let share = group.len() as f64 / seed.len() as f64;
            scored.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| among[a.0].rel.cmp(&among[b.0].rel)));
            for (rank, (k, x)) in scored.into_iter().enumerate() {
                let turn = (rank + 1) as f64 / share;
                let e = best.entry(k).or_insert((f64::INFINITY, 0.0));
                if turn < e.0 {
                    *e = (turn, x);
                }
            }
        }
        let mut picked: Vec<(usize, f64, f64)> = best.into_iter().map(|(k, (turn, x))| (k, turn, x)).collect();
        picked.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| among[a.0].rel.cmp(&among[b.0].rel)));
        picked.truncate(LIKE_MOST);
        let mut floor = f64::INFINITY;
        picked
            .into_iter()
            .map(|(k, _, x)| {
                floor = floor.min(x);
                (among[k], (floor * 1000.0).round() / 10.0)
            })
            .collect()
    }

    /// A file is found where it lies among the files the similarity was made of, and is the place its line names: one of another list,
    /// or whose line another file holds too, by its line, as before.
    #[test]
    fn a_files_place_is_where_it_lies_or_what_its_line_says() {
        let file = |rel: &str, t: i64, lines: &[&str]| Facts { rel: rel.into(), track: Some(t), lines: lines.iter().map(|l| l.to_string()).collect(), ..Facts::default() };
        let files = vec![file("a.flac", 1, &[]), file("b.flac", 2, &[]), file("c.flac", 3, &["a.flac"])];
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        let read = |list: &[Facts]| -> Vec<Option<usize>> { list.iter().map(|f| alike.place_of(f)).collect() };
        let by_line = |list: &[Facts]| -> Vec<Option<usize>> { list.iter().map(|f| alike.place.get(&f.rel).copied()).collect() };
        assert_eq!(read(&files), by_line(&files));
        assert_eq!(read(&files), [Some(2), Some(1), Some(2)], "a.flac is a copy's line of the third");
        let elsewhere = vec![file("c.flac", 3, &[]), file("b.flac", 2, &[]), file("x.flac", 9, &[])];
        assert_eq!(read(&elsewhere), [Some(2), Some(1), None]);
        // Where a file lay, another line now: by its line, which none has.
        let mut moved = files.clone();
        moved[1].rel = "z.flac".into();
        let alike = Alike::of(&moved, &HashMap::new(), &HashMap::new());
        moved[1].rel = "y.flac".into();
        assert_eq!(alike.place_of(&moved[1]), None);
    }

    /// A varied seed over a library of thousands: its groups' orders cut at `LIKE_MOST` pick what they picked sorted whole, to the bit.
    #[test]
    fn a_varied_seeds_picks_are_those_of_every_group_sorted_whole() {
        let mut r = crate::Rng::seeded(5);
        // Four sounds, thousands of tracks around them, and words and numbers that make near ties.
        let centres: Vec<Vec<f32>> = (0..4).map(|_| (0..16).map(|_| r.unit() as f32 - 0.5).collect()).collect();
        let files: Vec<Facts> = (0..3_200i64)
            .map(|t| {
                let c = &centres[(t % 4) as usize];
                let v: Vec<f32> = c.iter().map(|x| x + (r.unit() as f32 - 0.5) * 0.4).collect();
                Facts {
                    rel: format!("f{t:05}.flac"),
                    track: Some(t),
                    sound: (t % 13 != 0).then(|| Arc::from(v.as_slice())),
                    genres: vec![["Dub", "Jazz", "House"][(t % 3) as usize].into()],
                    year: Some(1980.0 + (t % 30) as f64),
                    energy: Some((t % 10) as f64 / 10.0),
                    ..Facts::default()
                }
            })
            .collect();
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        let among: Vec<&Facts> = files.iter().collect();
        let of: Vec<String> = (0..16).map(|k| format!("tr-{}", 1 + k * 197)).collect();
        let seed: Vec<usize> = of.iter().flat_map(|id| alike.seed_places(id)).collect();
        assert!(sound_groups(&seed, alike.lib()).len() > 1, "a varied seed");
        let by = Weights::EQUAL;
        let now = blended(&of, &[], &Avoid::default(), &alike, &among, &by);
        let whole = blended_sorting_all(&of, &alike, &among, &by);
        assert_eq!(now.len(), LIKE_MOST);
        let read = |picks: &[(&Facts, f64)]| -> Vec<(String, u64)> { picks.iter().map(|(f, x)| (f.rel.clone(), x.to_bits())).collect() };
        assert_eq!(read(&now), read(&whole));
    }

    #[test]
    fn your_week_sounds_like_what_was_played_but_offers_none_of_it_again() {
        let heard = |rel: &str, track: i64, v: [f32; 2]| Facts { rel: rel.into(), track: Some(track), sound: Some(Arc::from(v.as_slice())), ..Facts::default() };
        let files = vec![heard("played.flac", 1, [1.0, 0.0]), heard("near.flac", 2, [0.999, 0.045]), heard("far.flac", 3, [0.0, 1.0])];
        let week = week_crate("like:week@10", vec![("tr-1".into(), 1.0)], 10);
        assert_eq!(week.name, "Sounds like your week");
        let membership = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let every: Vec<&Facts> = files.iter().collect();
        let mut lines: Vec<String> = select(&files, &resolved(&week.conditions, &Alike::of(&files, &HashMap::new(), &HashMap::new()), &every, &Weights::EQUAL), &w).into_iter().map(String::from).collect();
        closest_first(&mut lines, &resolved(&week.conditions, &Alike::of(&files, &HashMap::new(), &HashMap::new()), &every, &Weights::EQUAL));
        assert_eq!(lines, ["near.flac", "far.flac"], "closest first, the played one left out");
        assert_eq!(like_of("like:week@10"), Some((WEEK, 10)));
    }

    #[test]
    fn what_was_turned_down_teaches_traits_that_sink_what_has_them() {
        let heard = |rel: &str, track: i64, v: [f32; 2], artist: &str, bpm: f64| Facts {
            rel: rel.into(),
            track: Some(track),
            sound: Some(Arc::from(v.as_slice())),
            artists: vec![artist.into()],
            // The catalogue's credit by id (UPG.4: the trait is the artist's id).
            credits: vec![format!("ar-{}", artist.to_lowercase()).into()],
            credit_names: vec![artist.into()],
            bpm: Some(bpm),
            ..Facts::default()
        };
        let files = vec![
            heard("seed.flac", 1, [1.0, 0.0], "Ana", 90.0),
            heard("a-by-the-turned-down.flac", 2, [0.99, 0.14], "Bo", 124.0),
            heard("b-other.flac", 3, [0.99, -0.14], "Cy", 56.0),
            heard("down-1.flac", 4, [0.0, 1.0], "Bo", 122.0),
            heard("down-2.flac", 5, [0.0, 1.0], "Bo", 126.0),
            heard("down-3.flac", 6, [0.0, 1.0], "Di", 125.0),
        ];
        let every: Vec<&Facts> = files.iter().collect();
        let down: Vec<&Facts> = files[3..].iter().collect();
        let traits = learned(&down, &every);
        assert!(traits.contains(&Trait::Artist { id: "ar-bo".into(), name: "Bo".into() }), "an artist on two of them, by id: {traits:?}");
        assert!(traits.iter().any(|t| matches!(t, Trait::Tempo { lo, hi } if *lo <= 124.0 && *hi >= 124.0)), "a narrow tempo band: {traits:?}");
        assert!(learned(&down[..1], &every).is_empty(), "one turned down teaches nothing");
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        let among: Vec<&Facts> = files[1..3].iter().collect();
        let order = |avoid: &Avoid| closest_fit(&["tr-1".into()], &[], LikeMode::Blend, avoid, &alike, &among, &Weights::EQUAL).into_iter().map(|(f, _)| f.rel.clone()).collect::<Vec<_>>();
        assert_eq!(order(&Avoid::default()), ["a-by-the-turned-down.flac", "b-other.flac"], "alike, by name");
        assert_eq!(order(&Avoid::of(traits.clone(), 3)), ["b-other.flac", "a-by-the-turned-down.flac"], "what has their traits sinks");
        // Dismissed by their keys as Fit keeps them: the artist's by its id (UPG.4), the engine's own key.
        let bo = Trait::Artist { id: "ar-bo".into(), name: "Bo".into() }.key();
        let kept: Vec<Trait> = traits.into_iter().filter(|t| t.key() != bo && t.key() != "tempo").collect();
        assert_eq!(order(&Avoid::of(kept, 3)), ["a-by-the-turned-down.flac", "b-other.flac"], "dismissed, they no longer count");
    }

    #[test]
    fn a_playlists_suggestions_lean_towards_tracks_in_no_playlist() {
        let mut ranked: Vec<String> = ["a", "b", "c", "d", "u1", "e", "u2"].map(String::from).to_vec();
        lean_unlisted(&mut ranked, |l| !l.starts_with('u'));
        assert_eq!(ranked, ["a", "u1", "b", "u2", "c", "d", "e"], "each unlisted passes at most three listed");
        let list = playlist_crate("like:list:Chill", "Chill", vec!["tr-1".into()], 10);
        assert_eq!(list.name, "Sounds like Chill");
        assert!(matches!(&list.conditions[0].value, Value::Like { fresh: true, unlisted: true, .. }), "its own left out, leaning");
        assert_eq!(like_of("like:list:Chill"), Some(("list:Chill", LIKE_COUNT)));
    }

    #[test]
    fn a_moment_holds_the_tracks_nearest_its_energy_and_moods() {
        // Energy 0 to 100; CLAP's happy, sad, relaxed (aggressive, party unused).
        let heard = |rel: &str, energy: f64, happy: f32, sad: f32| Facts {
            rel: rel.into(),
            energy: Some(energy),
            clap_moods: Some([happy, sad, 0.3, 0.1, 0.1]),
            ..Facts::default()
        };
        let mut files: Vec<Facts> = (0..10).map(|n| heard(&format!("mid{n}.flac"), 50.0, 0.4, 0.4)).collect();
        files.extend([
            heard("calm-sad.flac", 10.0, 0.1, 0.8),
            heard("calm-happy.flac", 10.0, 0.8, 0.1),
            heard("lively-happy.flac", 90.0, 0.8, 0.1),
            Facts { rel: "unheard.flac".into(), ..Facts::default() },
        ]);
        let every: Vec<&Facts> = files.iter().collect();
        let membership = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let pick = |target: Target| {
            let c = moment_crate("like:now@1", "Now", target, 1);
            select(&files, &resolved(&c.conditions, &Alike::of(&files, &HashMap::new(), &HashMap::new()), &every, &Weights::EQUAL), &w)
        };
        assert_eq!(pick(Target { energy: 0.0, mood: Some([-0.8, 0.7, 0.6]) }), ["calm-sad.flac"], "a rainy night");
        assert_eq!(pick(Target { energy: 0.0, mood: Some([0.8, -0.7, 0.0]) }), ["calm-happy.flac"], "a clear night");
        assert_eq!(pick(Target { energy: 1.0, mood: Some([0.8, -0.7, 0.0]) }), ["lively-happy.flac"], "a sunny noon");
        assert_eq!(pick(Target { energy: 1.0, mood: None }), ["lively-happy.flac"], "no weather: energy alone");
        let c = moment_crate("like:now", "Now", Target { energy: 0.5, mood: None }, 100);
        assert_eq!(select(&files, &resolved(&c.conditions, &Alike::of(&files, &HashMap::new(), &HashMap::new()), &every, &Weights::EQUAL), &w).len(), 13, "never the unheard");
    }

    #[test]
    fn sounds_like_holds_for_what_sounds_like_the_seeds() {
        let heard = |rel: &str, track: i64, v: [f32; 2]| Facts { rel: rel.into(), track: Some(track), sound: Some(Arc::from(v.as_slice())), ..Facts::default() };
        let files = vec![
            heard("seed.flac", 1, [1.0, 0.0]),
            heard("near.flac", 2, [0.999, 0.045]),
            heard("far.flac", 3, [0.0, 1.0]),
            Facts { rel: "unheard.flac".into(), ..Facts::default() },
        ];
        let like = like_crate("like:tr-1@2", "Seed", vec!["tr-1".into()], 2);
        let membership = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let every: Vec<&Facts> = files.iter().collect();
        // SL1: the seed itself left out (no record built: the track is its own).
        assert_eq!(select(&files, &resolved(&like.conditions, &Alike::of(&files, &HashMap::new(), &HashMap::new()), &every, &Weights::EQUAL), &w), ["near.flac", "far.flac"], "the closest two");
        let all = like_crate("like:tr-1", "Seed", vec!["tr-1".into()], 10);
        assert_eq!(select(&files, &resolved(&all.conditions, &Alike::of(&files, &HashMap::new(), &HashMap::new()), &every, &Weights::EQUAL), &w), ["near.flac", "far.flac"], "every heard one");
        // The seed left out of what the crate may show: the closest two are then the next two, still two.
        let shown: Vec<&Facts> = files.iter().filter(|f| f.rel != "seed.flac").collect();
        assert_eq!(select(&files, &resolved(&like.conditions, &Alike::of(&files, &HashMap::new(), &HashMap::new()), &shown, &Weights::EQUAL), &w), ["near.flac", "far.flac"]);
        assert_eq!(like_of("like:tr-1@2"), Some(("tr-1", LIKE_FEWEST)));
        let steps = like_steps(1000);
        assert_eq!((steps[0], steps[1], steps.iter().rev().nth(1).copied(), steps.last().copied()), (10, 15, Some(950), Some(1000)));
        assert!(steps.contains(&95) && steps.contains(&100) && steps.contains(&390) && steps.contains(&400) && !steps.contains(&405));
        assert_eq!(like_steps(23), [10, 15, 20], "no further than there are tracks");
        assert_eq!(like_of("like:al-x"), Some(("al-x", LIKE_COUNT)));
        assert_eq!(like_of("like:al-x@5000"), Some(("al-x", LIKE_MOST)));
        // Unworked out, or seeds never heard: nothing.
        assert!(select(&files, &like.conditions, &w).is_empty());
        let unheard = like_crate("like:tr-9", "Unheard", vec!["tr-9".into()], 10);
        assert!(select(&files, &resolved(&unheard.conditions, &Alike::of(&files, &HashMap::new(), &HashMap::new()), &every, &Weights::EQUAL), &w).is_empty());
    }

    /// SL1: a Sounds like of a record, or of one of its tracks, is not that record's. Dots and Loops (12 tracks, and two more
    /// of it in another library, the same record) sounds like itself first; three other records sound alike to it, each a
    /// little further. Its crate holds only their tracks, most alike first, up to its count; a playlist's suggestions keep
    /// their own rule (its own tracks left out, its records' others not).
    #[test]
    fn a_sounds_like_leaves_out_its_own_record() {
        let heard = |rel: String, track: i64, album: &str, folder: i64, v: [f32; 3]| {
            let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            Facts {
                rel,
                track: Some(track),
                folders: vec![folder],
                album: Some(Arc::from(album)),
                sound: Some(v.iter().map(|x| x / length).collect()),
                ..Facts::default()
            }
        };
        let mut files = Vec::new();
        for t in 1..=12i64 {
            let name = if t == 3 { "Lo Boob Oscillator".to_string() } else { format!("{t:02}") };
            files.push(heard(format!("dots/{name}.flac"), t, "al-dots", 0, [1.0, 0.01 * t as f32, 0.0]));
        }
        // Another library's copy of the same record.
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
        let membership = HashMap::new();
        let alike = Alike::of(&files, &membership, &HashMap::new());
        let every: Vec<&Facts> = files.iter().collect();
        let ranked = |c: &CrateDef| -> Vec<String> {
            match &resolved(&c.conditions, &alike, &every, &Weights::EQUAL)[0].value {
                Value::Within { ranked, .. } => ranked.to_vec(),
                v => panic!("not worked out: {v:?}"),
            }
        };
        let its_own = |l: &str| l.starts_with("dots/") || l.starts_with("other/dots/");
        let others: Vec<&Facts> = files.iter().filter(|f| !its_own(&f.rel)).collect();
        let closest = |seeds: &[String], count: usize| -> Vec<String> {
            closest_weighted(seeds, &[], LikeMode::default(), &alike, &others, &Weights::EQUAL).into_iter().take(count).map(|(f, _)| f.rel.clone()).collect()
        };
        // A record seed: the caller turns it into its songs, the other library's copy's among them.
        let record: Vec<String> = (1..=14).map(|t| format!("tr-{t}")).collect();
        let like_record = ranked(&like_crate("like:al-dots@8", "Sounds like Dots and Loops", record.clone(), 8));
        assert!(!like_record.iter().any(|l| its_own(l)), "the record's own tracks left out, every copy: {like_record:?}");
        assert_eq!(like_record, closest(&record, 8), "only other records' tracks, most alike first, its count full");
        // A track seed: its record left out too, not just the track.
        let seed = vec!["tr-3".to_string()];
        let like_track = ranked(&like_crate("like:tr-3@8", "Sounds like Lo Boob Oscillator", seed.clone(), 8));
        assert!(!like_track.iter().any(|l| its_own(l)), "the track's own record left out: {like_track:?}");
        assert_eq!(like_track, closest(&seed, 8), "only other records' tracks, most alike first, its count full");
        // A playlist's suggestions, unchanged: its own tracks left out, the other tracks of their records not.
        let tide: Vec<String> = ["tr-1", "tr-2", "tr-15", "tr-19", "tr-23"].iter().map(|s| s.to_string()).collect();
        let suggested = ranked(&playlist_crate("like:list:Tide", "Tide", tide, 20));
        let listed = ["dots/01.flac", "dots/02.flac", "near/01.flac", "mid/01.flac", "far/01.flac"];
        assert!(!suggested.iter().any(|l| listed.contains(&l.as_str())), "its own tracks left out: {suggested:?}");
        assert!(suggested.iter().any(|l| its_own(l)), "its records' other tracks still suggested: {suggested:?}");
        assert_eq!(suggested.len(), 20);
    }

    /// F-LISTS' P, Q, R and T as files (SCENARIOS-SIM): P and its kin Q heard near one sound, Ambient and drone, of the same years
    /// and tempo; R of P's years and nothing else; T heard far off, Metal, later and faster.
    fn p_q_r_t() -> Vec<Facts> {
        let near = |c: [f32; 4], j: usize| -> Arc<[f32]> { c.iter().zip([0.0, 0.03 * (j % 3) as f32, 0.03 * ((j + 1) % 3) as f32, 0.02 * (j % 2) as f32]).map(|(a, b)| a + b).collect() };
        let mut files = Vec::new();
        for j in 1..=8usize {
            let x = 30.0 + (j % 3) as f64;
            let heard = |rel: String, track: i64, artist: &str, c: [f32; 4], year: f64| Facts {
                rel,
                track: Some(track),
                artists: vec![artist.into()],
                genres: vec!["Ambient".into()],
                styles: vec!["drone".into()],
                year: Some(year),
                bpm: Some(90.0 + (j - 1) as f64 * 20.0 / 7.0),
                energy: Some(x),
                danceability: Some(x),
                clap_moods: Some([x as f32 / 100.0; 5]),
                sound: Some(near(c, j)),
                ..Facts::default()
            };
            files.push(heard(format!("p/{j}.flac"), j as i64, "a", [1.0, 0.0, 0.0, 0.0], 1994.0 + j as f64));
            files.push(heard(format!("q/{j}.flac"), 10 + j as i64, "b", [0.92, 0.39, 0.0, 0.0], 1995.0 + j as f64));
            files.push(Facts { rel: format!("r/{j}.flac"), track: Some(20 + j as i64), artists: vec!["c".into()], year: Some(1994.0 + j as f64), ..Facts::default() });
            files.push(Facts {
                genres: vec!["Metal".into()],
                styles: Vec::new(),
                year: Some(2015.0 + ((j - 1) % 5) as f64),
                bpm: Some(150.0 + (j - 1) as f64 * 10.0 / 7.0),
                energy: Some(95.0),
                danceability: Some(95.0),
                clap_moods: Some([0.95; 5]),
                sound: Some(near([0.0, 0.0, 1.0, 0.0], j)),
                ..heard(format!("t/{j}.flac"), 30 + j as i64, "d", [0.0; 4], 0.0)
            });
        }
        files
    }

    /// SIM.17 (a guard): a Sounds like keeps its own measure (T-SIM-9): rules 1 and 2 order it, its count is its own, and no floor,
    /// too little known or something telling cuts it.
    #[test]
    fn sounds_like_keeps_its_count_and_min() {
        let files = p_q_r_t();
        let membership = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let like = like_crate("like:p", "P", (1..=8).map(|j| format!("tr-{j}")).collect(), 30);
        let others: Vec<&Facts> = files.iter().filter(|f| !f.rel.starts_with("p/")).collect();
        let picked = select(&files, &resolved(&like.conditions, &Alike::of(&files, &HashMap::new(), &HashMap::new()), &others, &Weights::EQUAL), &w);
        assert_eq!(picked.len(), 24, "every file of Q, R and T, within its count of 30: {picked:?}");
        // Rules 1 and 2 order it: the rank its picks are taken by (`closest_fit`, as `resolved` takes them; `select` keeps the files'
        // order), every Q above every R.
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        let seeds: Vec<String> = (1..=8).map(|j| format!("tr-{j}")).collect();
        let ranked: Vec<&str> = closest_weighted(&seeds, &[], LikeMode::default(), &alike, &others, &Weights::EQUAL).iter().map(|(f, _)| f.rel.as_str()).collect();
        let (last_q, first_r) = (ranked.iter().rposition(|r| r.starts_with("q/")), ranked.iter().position(|r| r.starts_with("r/")));
        assert!(last_q.is_some() && first_r.is_some() && last_q < first_r, "R's after Q's: {ranked:?}");
        assert_eq!(picked.iter().filter(|r| r.starts_with("t/")).count(), 8, "T's, alike on nothing telling and under any floor, still listed");
    }

    /// SIM.17 (change by design, L8): Grave digging leaves out an album sharing none of the taste's signals; one sharing any is
    /// compared as before.
    #[test]
    fn grave_digging_leaves_out_an_album_sharing_nothing_with_the_taste() {
        let mut files = p_q_r_t();
        files.push(Facts { rel: "x/1.flac".into(), track: Some(99), length: Some(200.0), ..Facts::default() });
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        let places = |prefix: &str| -> Vec<(usize, f64)> { files.iter().enumerate().filter(|(_, f)| f.rel.starts_with(prefix)).map(|(i, _)| (i, 1.0)).collect() };
        let taste = alike.profile(&places("p/"));
        assert_eq!(alike.compare(&taste, &alike.profile(&places("x/")), &Weights::EQUAL), None, "nothing of the taste's to compare");
        assert!(alike.compare(&taste, &alike.profile(&places("r/")), &Weights::EQUAL).is_some(), "its years, at least");
    }

    #[test]
    fn a_profile_names_what_tells_and_leaves_out_one_value() {
        let t = |rel: &str, bpm: f64, styles: &[&str]| Facts {
            rel: rel.into(),
            year: Some(2003.0),
            bpm: Some(bpm),
            styles: styles.iter().map(|s| s.to_string().into()).collect(),
            ..Facts::default()
        };
        let album = [t("A/1.flac", 170.0, &["jungle", "electronic"]), t("A/2.flac", 172.0, &["jungle", "electronic"]), t("A/3.flac", 120.0, &["odd", "electronic"])];
        let mut library: Vec<Facts> = (0..40).map(|n| t(&format!("L/{n}.flac"), 100.0, &["electronic"])).collect();
        library.extend(album.iter().cloned());
        let (list, all): (Vec<&Facts>, Vec<&Facts>) = (album.iter().collect(), library.iter().collect());
        let p = profile(&list, &all);
        assert_eq!(p.styles, ["jungle"], "the rare one; electronic is everywhere, one track's odd tag not enough");
        assert_eq!(p.numbers.iter().map(|r| (r.key, r.one)).collect::<Vec<_>>(), [("tempo", None), ("year", Some(2003.0))], "the year is one value");
        assert_eq!(p.numbers[0].mid, 170.0);
    }

    #[test]
    fn energy_is_drawn_on_the_librarys_percentiles_tempo_in_bpm() {
        // The owner, 2026-11-02: a quiet playlist's energy sits where it is among the library, 0% to 100%.
        let t = |rel: &str, energy: f64, bpm: f64| Facts { rel: rel.into(), energy: Some(energy), bpm: Some(bpm), ..Facts::default() };
        let library: Vec<Facts> = (0..100).map(|n| t(&format!("L/{n}.flac"), f64::from(n) / 1000.0, 100.0 + f64::from(n))).collect();
        let quiet = [t("Q/1.flac", 0.010, 110.0), t("Q/2.flac", 0.020, 112.0), t("Q/3.flac", 0.030, 114.0)];
        let (list, all): (Vec<&Facts>, Vec<&Facts>) = (quiet.iter().collect(), library.iter().collect());
        let p = profile(&list, &all);
        let row = |k: &str| p.numbers.iter().find(|r| r.key == k).unwrap();
        let energy = row("energy");
        assert_eq!((energy.lo, energy.hi), (0.0, 100.0), "on the library's percentiles");
        assert!((energy.mid - 20.0).abs() < 1.5, "more energy than about a fifth of the library: {}", energy.mid);
        assert_eq!(energy.percentiles.as_ref().map(Vec::len), Some(101), "the value at each hundredth, for a filter's range");
        let tempo = row("tempo");
        assert!(tempo.percentiles.is_none() && tempo.mid == 112.0, "tempo stays in BPM");
        assert_eq!(super::percent_in(&[0.0; 101], 0.0), 100.0, "a library of one value: all of it at or below");
        assert_eq!(super::percent_in(&(0..=100).map(f64::from).collect::<Vec<_>>(), 42.5), 42.5);
    }

    #[test]
    fn any_or_all_is_offered_only_where_an_items_tracks_differ() {
        let t = |rel: &str, year: f64, bpm: f64| Facts { rel: rel.into(), year: Some(year), bpm: Some(bpm), ..Facts::default() };
        let album = [t("A/1.flac", 1998.0, 120.0), t("A/2.flac", 1998.0, 128.0)];
        let items: Vec<Vec<&Facts>> = vec![album.iter().collect()];
        let slices: Vec<&[&Facts]> = items.iter().map(Vec::as_slice).collect();
        let axes = list_axes(&slices, &[], None, None, 0);
        let varies = |k: &str| axes.iter().find(|a| a.key == k).unwrap().varies;
        assert!(!varies("year") && !varies("favourite_album"), "an album's tracks share its year and its heart");
        assert!(varies("bpm") && varies("favourite"));
    }

    fn f(rel: &str, genres: &[&str], year: Option<f64>, bpm: Option<f64>) -> Facts {
        Facts { rel: rel.into(), genres: genres.iter().map(|g| g.to_string().into()).collect(), year, bpm, ..Facts::default() }
    }

    #[test]
    fn four_on_the_floor_goes_by_the_measured_score_and_the_time_signature_by_its_name() {
        let membership = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let house = Facts { rel: "h".into(), four: Some(0.8), meter: Some("4/4".into()), ..Facts::default() };
        let breaks = Facts { rel: "b".into(), four: Some(0.2), meter: Some("4/4".into()), ..Facts::default() };
        let waltz = Facts { rel: "w".into(), four: Some(0.0), meter: Some("3/4".into()), ..Facts::default() };
        let unheard = Facts { rel: "u".into(), ..Facts::default() };
        let four = Condition::new("four", false, Value::Yes);
        let picked = |c: &Condition| [&house, &breaks, &waltz, &unheard].iter().filter(|f| matches(c, f, &w)).map(|f| f.rel.as_str()).collect::<Vec<_>>();
        assert_eq!(picked(&four), ["h"]);
        assert!(has_value(&four, &breaks, &w) && !has_value(&four, &unheard, &w), "not measured: no value, as All counts");
        let three = Condition::new("meter", false, Value::AnyOf { values: vec!["3/4".into()] });
        assert_eq!(picked(&three), ["w"]);
        let axes = axes([&house, &breaks, &waltz, &unheard], &[]);
        let meter = axes.iter().find(|a| a.key == "meter").unwrap();
        assert_eq!((meter.values.clone(), meter.counts.clone(), meter.known), (vec!["4/4".to_string(), "3/4".to_string()], vec![2, 1], 3));
        assert_eq!(axes.iter().find(|a| a.key == "four").unwrap().known, 3);
    }

    fn library() -> (Vec<Facts>, HashMap<String, Vec<String>>, HashSet<String>) {
        let files = vec![
            f("a", &["Rock"], Some(1994.0), Some(120.0)),
            f("b", &["Jazz"], Some(1972.0), None),
            f("c", &["rock", "Indie"], Some(2005.0), Some(90.0)),
            f("d", &[], None, Some(128.0)),
        ];
        let membership = HashMap::from([("a".to_string(), vec!["Chill".to_string()]), ("c".to_string(), vec!["Road".to_string()])]);
        let favourites = HashSet::from(["a".to_string(), "b".to_string()]);
        (files, membership, favourites)
    }

    #[test]
    fn the_permanent_crate_is_conditions_like_any_other_and_the_favourites_toggle_adds_one() {
        let (files, membership, favourites) = library();
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: None, uses: None, now: 0, fits: None };
        assert_eq!(permanent().iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["unlisted", SECOND_CHANCE]);
        let unlisted = &permanent()[0].conditions;
        assert_eq!(select(&files, unlisted, &w), vec!["b", "d"]);
        assert_eq!(select(&files, &Favourites::All.with(unlisted), &w), vec!["b", "d"]);
        assert_eq!(select(&files, &Favourites::Only.with(unlisted), &w), vec!["b"], "only its favourites");
        assert_eq!(select(&files, &Favourites::None.with(unlisted), &w), vec!["d"], "none of them");
        assert_eq!(select(&files, &Favourites::Only.with(&[]), &w), vec!["a", "b"], "the whole library's favourites");
        let unknown = World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        assert!(select(&files, &Favourites::Only.with(unlisted), &unknown).is_empty(), "favourites not known: nothing, not everything");
    }

    #[test]
    fn the_favourite_albums_toggle_adds_its_own_condition_beside_the_favourites_one() {
        let (files, membership, favourites) = library();
        // "a" and "c" are on a favourite album; "a" and "b" are favourite tracks.
        let albums = HashSet::from(["a".to_string(), "c".to_string()]);
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: Some(&albums), uses: None, now: 0, fits: None };
        let all = select(&files, &shown(&[], Favourites::All, Favourites::All), &w);
        let on: Vec<&str> = all.iter().copied().filter(|r| albums.contains(*r)).collect();
        let off: Vec<&str> = all.iter().copied().filter(|r| !albums.contains(*r)).collect();
        assert_eq!(select(&files, &shown(&[], Favourites::All, Favourites::Only), &w), on);
        assert_eq!(select(&files, &shown(&[], Favourites::All, Favourites::None), &w), off);
        assert_eq!(select(&files, &shown(&[], Favourites::Only, Favourites::None), &w), vec!["b"], "a favourite track not on a favourite album");
        assert!(needs_favourite_albums(&shown(&[], Favourites::All, Favourites::Only)));
        assert!(!needs_favourite_albums(&shown(&[], Favourites::Only, Favourites::All)));
        assert!(is_axis("favourite_album"));
        // Not known: nothing is shown on that ground.
        let unknown = World { membership: &membership, favourites: Some(&favourites), favourite_albums: None, uses: None, now: 0, fits: None };
        assert!(select(&files, &shown(&[], Favourites::All, Favourites::Only), &unknown).is_empty());
    }

    #[test]
    fn audiomuses_axes_select_on_mood_energy_danceability_and_style() {
        let mk = |rel: &str, energy, dance, moods: &[&str], styles: &[&str]| Facts {
            rel: rel.into(),
            energy,
            danceability: dance,
            moods: moods.iter().map(|s| s.to_string().into()).collect(),
            styles: styles.iter().map(|s| s.to_string().into()).collect(),
            ..Facts::default()
        };
        let files = vec![
            mk("a", Some(80.0), Some(70.0), &["happy", "party"], &["electronic"]),
            mk("b", Some(20.0), Some(10.0), &["relaxed"], &["ambient", "electronic"]),
            mk("c", None, None, &[], &[]),
        ];
        let (membership, favourites) = (HashMap::new(), HashSet::new());
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: None, uses: None, now: 0, fits: None };
        let c = |axis: &str, value: Value| Condition::new(axis, false, value);
        assert_eq!(select(&files, &[c("mood", Value::AnyOf { values: vec!["Happy".into()] })], &w), vec!["a"]);
        assert_eq!(select(&files, &[c("energy", Value::Range { min: Some(50.0), max: None })], &w), vec!["a"]);
        assert_eq!(select(&files, &[c("danceability", Value::Range { min: None, max: Some(50.0) })], &w), vec!["b"]);
        assert_eq!(select(&files, &[c("style", Value::AnyOf { values: vec!["electronic".into()] })], &w), vec!["a", "b"]);
        let ax = axes(&files, &[]);
        let get = |k: &str| ax.iter().find(|a| a.key == k).unwrap();
        assert_eq!(get("style").values, vec!["electronic", "ambient"], "the most common first");
        assert_eq!((get("energy").min, get("energy").max, get("energy").known), (Some(20.0), Some(80.0), 2));
        assert_eq!(get("mood").known, 2, "heard by CLAP");
    }

    #[test]
    fn tracks_left_out_by_hand_stay_out_over_conditions_and_both_toggles() {
        let (mut files, membership, favourites) = library();
        files[0].track = Some(1);
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: None, uses: None, now: 0, fits: None };
        let left = vec!["tr-1".to_string()];
        // "a" is a favourite: left out, it stays out with only favourites shown.
        assert_eq!(select(&files, &leaving_out(&left, &Favourites::Only.with(&[])), &w), vec!["b"]);
        assert_eq!(select(&files, &leaving_out(&left, &[]), &w), vec!["b", "c", "d"]);
        assert_eq!(leaving_out(&[], &[]), Vec::new(), "nothing left out, nothing added");
        assert!(!is_axis(LEFT_OUT), "not an axis one builds with");
    }

    #[test]
    fn second_chance_takes_the_often_skipped_that_fit_neither_hearted_nor_listed() {
        // The owner, 2026-11-02: "skipped often but fits your taste", not favourited, unlisted.
        let f = |rel: &str| Facts { rel: rel.into(), ..Facts::default() };
        let files = vec![f("a"), f("b"), f("c"), f("d"), f("e")];
        let uses: HashMap<String, Use> = [("a", 3), ("b", 5), ("c", 4), ("d", 1), ("e", 6)].map(|(r, n)| (r.to_string(), Use { skips: n, ..Use::default() })).into();
        let fits: HashSet<String> = ["a", "b", "d", "e"].map(String::from).into();
        let favourites: HashSet<String> = ["b"].map(String::from).into();
        let membership = HashMap::from([("e".to_string(), vec!["Road".to_string()])]);
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: None, uses: Some(&uses), now: 0, fits: Some(&fits) };
        let second = &permanent()[1];
        assert_eq!(second.id, SECOND_CHANCE);
        assert_eq!(select(&files, &second.conditions, &w), vec!["a"], "b hearted, c fits not, d skipped once, e in a playlist");
        assert!(needs_fits(&second.conditions));
        let unknown = World { fits: None, ..w };
        assert!(select(&files, &second.conditions, &unknown).is_empty(), "the taste not known: nothing fits");
    }

    #[test]
    fn a_selection_says_which_cause_kept_what_out() {
        let (mut files, membership, favourites) = library();
        files[2].folders = vec![1];
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: None, uses: None, now: 0, fits: None };
        let genre = |g: &str| Condition::new("genre", false, Value::AnyOf { values: vec![g.into()] });
        let saying = |conditions: &[Condition], causes: &[std::ops::Range<usize>], off: bool| {
            let (lines, verdicts) = select_saying(&files, |f| off && f.folders == [1], conditions, &[], causes, false, &w);
            (lines.into_iter().map(str::to_string).collect::<Vec<_>>(), verdicts.per_cause(causes.len() + 1), verdicts.all())
        };
        // Emptied by the library switched off: "c" alone is Indie, and would come back.
        assert_eq!(saying(&[genre("Indie")], &[], true), (vec![], vec![(true, 1)], 1));
        assert_eq!(saying(&[genre("Indie")], &[], false), (vec!["c".to_string()], vec![(false, 0)], 1));
        // Favourites only and a filter, each a cause: "c" is Indie but no favourite, "a" and "b" favourites but not
        // Indie; "d" is neither, so it comes back with neither alone, with both.
        let shown = [Favourites::Only.with(&[]), vec![genre("Indie")]].concat();
        assert_eq!(saying(&shown, &[0..1, 1..2], false), (vec![], vec![(true, 1), (true, 2), (false, 0)], 4));
        // What keeps each out, by the exact set: "a" and "b" the filter alone, "c" the heart alone, "d" both.
        let (_, verdicts) = select_saying(&files, |_| false, &shown, &[], &[0..1, 1..2], true, &w);
        let group = |causes: &[usize], keys: &[&str]| BlockGroup { causes: causes.to_vec(), keys: keys.iter().map(|k| k.to_string()).collect() };
        assert_eq!(verdicts.blocked(Vec::new()).groups, [group(&[1], &["a", "b"]), group(&[0], &["c"]), group(&[0, 1], &["d"])]);
        // What it keeps is what `select` keeps.
        let only = Favourites::Only.with(&[]);
        assert_eq!(saying(&only, &[0..1], false).0, select(&files, &only, &w));
        // Truly empty: nothing its own conditions take, no cause keeps anything out.
        assert_eq!(saying(&[genre("Polka")], &[], true), (vec![], vec![(false, 0)], 0));
        assert_eq!(axis_label("energy"), Some("Energy"));
    }

    #[test]
    fn one_judgement_says_the_reasons_their_counts_and_what_keeps_each_out() {
        // Decision 0095, amended 2026-11-02: the words keep "a" out with the heart, "b" alone, "c" with the libraries.
        let (words, heart, off) = (cause_bit(0), cause_bit(1), cause_bit(2));
        let mut verdicts = Verdicts::new(true);
        for (set, key) in [(words | heart, "a"), (words, "b"), (0, "p"), (words, "d")] {
            verdicts.judge(set, || key.to_string());
        }
        let cause = |label: &str| BlockCause { kind: Why::Filter, key: None, label: label.into() };
        let causes = [cause("Genre"), cause("Favourites only")];
        assert_eq!(verdicts.per_cause(2), [(true, 2), (true, 0)], "the heart keeps out only together with the words");
        assert_eq!(verdicts.reasons(&causes).iter().map(|r| (r.label.as_str(), r.back)).collect::<Vec<_>>(), [("Genre", 2), ("Favourites only", 0)]);
        assert_eq!(verdicts.all(), 4);
        // The libraries switched off: "c" only there; "p" passes here whatever it is there.
        let mut every = Verdicts::new(true);
        for (set, key) in [(words | heart, "a"), (words, "b"), (heart, "p"), (words, "d"), (0, "c")] {
            every.judge(set, || key.to_string());
        }
        verdicts.add_off(&["p".to_string()], &every, &["c".to_string()], off);
        let groups: Vec<(Vec<usize>, Vec<String>)> = verdicts.blocked(Vec::new()).groups.into_iter().map(|g| (g.causes, g.keys)).collect();
        let keys = |k: &[&str]| k.iter().map(|k| k.to_string()).collect::<Vec<_>>();
        assert_eq!(groups, [(vec![2], keys(&["c"])), (vec![0, 1], keys(&["a"])), (vec![0], keys(&["b", "d"]))]);
        assert_eq!((verdicts.passed, verdicts.all()), (1, 5));
        // One more cause, the search words: they keep out "p", which passed, and "d" besides the words.
        let mut searched = Verdicts::new(true);
        for (set, key) in [(words, "b"), (words, "d")] {
            searched.judge(set, || key.to_string());
        }
        searched.add_cause(&["p".to_string()], cause_bit(3), |k| k == "p" || k == "d");
        let groups: Vec<(Vec<usize>, Vec<String>)> = searched.blocked(Vec::new()).groups.into_iter().map(|g| (g.causes, g.keys)).collect();
        assert_eq!(groups, [(vec![0], keys(&["b"])), (vec![0, 3], keys(&["d"])), (vec![3], keys(&["p"]))]);
        assert_eq!(searched.passed, 0);
        // Truly empty: nothing judged, no reason.
        assert!(Verdicts::new(false).reasons(&causes).is_empty());
    }

    /// NAMES.17's and NAMES.11's rules half (SCENARIOS-NAMES; DC3a 3a-3): a file's credited artists are the catalogue's, by id
    /// (`credits`), each with its one name (`credit_names`), its featured artists among them (CRED.26). "Out everywhere" matches
    /// them by id, an entry naming no artist here by the one name's key (T-NAMES-8), and an entry kept as its own list by the
    /// record (OQ-DC3-6 (b)); the Artist filter offers each one name once and matches "Artist is X" by the one name's key (both
    /// namesakes of a name, until the UPG run keeps conditions by id). Never an Out of one artist hiding a namesake's tracks;
    /// never a credit cut by its text. Red first: the filter and the name and list entries read `credits` as name keys.
    #[test]
    fn out_and_the_artist_filter_read_a_tracks_artists_by_id() {
        let file = |rel: &str, album: &str, credited: &[(&str, &str)]| Facts {
            rel: rel.into(),
            album: Some(Arc::from(album)),
            artists: vec![credited.iter().map(|(_, n)| *n).collect::<Vec<_>>().join(" feat. ").into()],
            credits: credited.iter().map(|(id, _)| id.to_string().into()).collect(),
            credit_names: credited.iter().map(|(_, n)| n.to_string().into()).collect(),
            ..Facts::default()
        };
        let files = [
            file("rainbow.flac", "al-203", &[("ar-201", "Jimi Hendrix")]),
            file("experienced.flac", "al-201", &[("ar-202", "The Jimi Hendrix Experience")]),
            file("lair.flac", "al-221", &[("ar-221", "Salamanda")]),
            file("allez.flac", "al-222", &[("ar-222", "Salamanda")]),
            file("choir.flac", "al-271", &[("ar-271", "Low Tide Choir")]),
            file("andorra.flac", "al-325", &[("ar-321", "Caribou")]),
            file("flames.flac", "al-326", &[("ar-321", "Caribou")]),
            file("signals.flac", "al-491", &[("ar-480", "Rowan Fell"), ("ar-496", "Oda Brenn")]),
            file("bookends.flac", "al-311", &[("ar-311", "Simon & Garfunkel")]),
        ];
        let out = |entries: &[&str]| -> Vec<&str> {
            let set: HashSet<String> = entries.iter().map(|e| e.to_string()).collect();
            files.iter().filter(|f| credits_out(f, &set)).map(|f| f.rel.as_str()).collect()
        };
        assert_eq!(out(&["ar-201"]), ["rainbow.flac"], "Jimi Hendrix's own, never the group's");
        assert_eq!(out(&["ar-222"]), ["allez.flac"], "one Salamanda, never the namesake");
        assert_eq!(out(&["ar-496"]), ["signals.flac"], "a featured artist is a credited artist (CRED.26)");
        assert_eq!(out(&[crate::excluded_artists::key("Low Tide Choir").as_str()]), ["choir.flac"], "an entry by name matches the one name");
        assert_eq!(out(&["al-326"]), ["flames.flac"], "an entry kept as its own list hides exactly its records");
        assert!(out(&[crate::excluded_artists::key("Garfunkel").as_str()]).is_empty(), "no credit cut on a bare \"&\" (F54.4 (3))");
        let membership = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let artist = |name: &str| Condition::new("artist", false, Value::AnyOf { values: vec![name.to_string()] });
        assert_eq!(select(&files, &[artist("The Jimi Hendrix Experience")], &w), ["experienced.flac"], "by the one name");
        assert_eq!(select(&files, &[artist("jimi hendrix")], &w), ["rainbow.flac"], "the one name's key");
        assert_eq!(select(&files, &[artist("Salamanda")], &w), ["lair.flac", "allez.flac"], "both namesakes, by name, until conditions keep ids");
        assert_eq!(select(&files, &[artist("Oda Brenn")], &w), ["signals.flac"], "her featured track");
        assert_eq!(select(&files, &[artist("Simon & Garfunkel")], &w), ["bookends.flac"]);
        assert!(select(&files, &[artist("Simon")], &w).is_empty(), "no credit cut");
        let all: Vec<&Facts> = files.iter().collect();
        let items: Vec<&[&Facts]> = vec![&all];
        let axes = list_axes(&items, &[], None, None, 0);
        let offered = axes.iter().find(|a| a.key == "artist").map(|a| a.values.clone()).unwrap_or_default();
        for name in ["Jimi Hendrix", "The Jimi Hendrix Experience", "Oda Brenn", "Simon & Garfunkel"] {
            assert!(offered.iter().any(|v| v == name), "{name} offered: {offered:?}");
        }
        assert_eq!(offered.iter().filter(|v| *v == "Salamanda").count(), 1, "one name offered once: {offered:?}");
        assert!(!offered.iter().any(|v| v.starts_with("ar-")), "names, never ids: {offered:?}");
    }

    /// The credits of a file the catalogue credits these artists on (main or featured, each whole): each by its id (`ar-` and the
    /// name's key, standing for the catalogue's id) and its one name.
    fn credited_as(artists: &[&str]) -> (Vec<Arc<str>>, Vec<Arc<str>>) {
        artists.iter().map(|a| (format!("ar-{}", crate::excluded_artists::key(a)).into(), Arc::from(*a))).unzip()
    }

    /// A file the catalogue credits these artists on (main or featured, each whole: never a credit's text cut, F54.4 (3)).
    fn by(rel: &str, artists: &[&str]) -> Facts {
        let (credits, credit_names) = credited_as(artists);
        Facts { rel: rel.into(), genres: vec!["Electronic".into()], artists: artists.iter().map(|a| a.to_string().into()).collect(), credits, credit_names, ..Facts::default() }
    }

    #[test]
    fn not_in_this_crate_is_one_artist_is_not_row_added_once_and_leaves_them_out_of_that_crate_only() {
        // Decision 0083: the crate's own artist filter, as set by hand.
        let files = [by("a", &["Air"]), by("b", &["Bonobo"]), by("c", &["Caribou"])];
        let (membership, favourites) = (HashMap::new(), HashSet::new());
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: None, uses: None, now: 0, fits: None };
        let electronic = vec![Condition::new("genre", false, Value::AnyOf { values: vec!["Electronic".into()] })];
        let one = with_not_artist(&electronic, "Air").unwrap();
        assert_eq!(one[1], Condition::new("artist", true, Value::AnyOf { values: vec!["Air".into()] }));
        assert_eq!(with_not_artist(&one, "AIR"), None, "once, in any spelling of their key");
        assert_eq!(select(&files, &one, &w), vec!["b", "c"]);
        assert_eq!(select(&files, &electronic, &w), vec!["a", "b", "c"], "another crate keeps them");
        // A second artist joins the row; taking one back leaves the other, the last back drops the row.
        let two = with_not_artist(&one, "Bonobo").unwrap();
        assert_eq!((two.len(), not_artists(&two)), (2, vec![("air".to_string(), "Air".to_string()), ("bonobo".to_string(), "Bonobo".to_string())]));
        assert_eq!(select(&files, &two, &w), vec!["c"]);
        let back = without_not_artist(&two, "air").unwrap();
        assert_eq!(select(&files, &back, &w), vec!["a", "c"]);
        assert_eq!(without_not_artist(&back, "bonobo").unwrap(), electronic, "taken back, as it was");
        assert_eq!(without_not_artist(&electronic, "air"), None, "nothing to take back");
    }

    #[test]
    fn the_artist_filter_counts_every_credit_by_whole_names() {
        // The owner, 2026-10-30: featured and joint credits count, everywhere the Artist filter is used: each artist the catalogue
        // credits ("Air feat. Beck": Air, and Beck featured; a joint credit the files name each of), never a cut of the text (3a-3).
        let files = [
            by("feat", &["Air", "Beck"]),
            by("and", &["Beck", "Air"]),
            by("comma", &["Beck", "Air"]),
            by("becky", &["Becky Hill"]),
            by("acdc", &["AC/DC"]),
            by("air", &["Air"]),
        ];
        let (membership, favourites) = (HashMap::new(), HashSet::new());
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: None, uses: None, now: 0, fits: None };
        let artist = |not: bool, name: &str| vec![Condition::new("artist", not, Value::AnyOf { values: vec![name.to_string()] })];
        assert_eq!(select(&files, &artist(false, "Beck"), &w), vec!["feat", "and", "comma"], "a whole name, never Becky Hill");
        assert_eq!(select(&files, &artist(true, "Beck"), &w), vec!["becky", "acdc", "air"], "is not: featured and joint ones out");
        assert_eq!(select(&files, &artist(false, "AC/DC"), &w), vec!["acdc"]);
        assert!(select(&files, &artist(false, "DC"), &w).is_empty(), "a slash inside a name is the name");
        // Any and All over an album: a featured artist is a value its track has.
        let album = [&files[0], &files[5]];
        let all = Condition { quantifier: Quantifier::All, ..artist(false, "Air")[0].clone() };
        assert!(passes(&album, &[all], &w), "Air on both tracks, one featuring Beck");
        assert!(passes(&album, &artist(false, "Beck"), &w));
        // The values offered, each credited artist once as first written, counted where credited.
        let one: Vec<[&Facts; 1]> = files.iter().map(|f| [f]).collect();
        let items: Vec<&[&Facts]> = one.iter().map(|f| f.as_slice()).collect();
        let axes = list_axes(&items, &[], None, None, 0);
        let a = axes.iter().find(|a| a.key == "artist").unwrap();
        let count = |name: &str| a.values.iter().position(|v| v == name).map(|i| a.counts[i]);
        assert_eq!((count("Beck"), count("Air")), (Some(3), Some(4)), "Beck for his featured track too: {:?}", a.values);
        assert_eq!((count("AC/DC"), count("Becky Hill"), count("Air feat. Beck")), (Some(1), Some(1), None));
        assert!(count("AC").is_none() && count("DC").is_none());
        assert_eq!(a.known, 6);
    }

    /// UPG.4, F54.7's crate-condition half (T-DC3-36; crate conditions by id): "Artist is" keeps an artist by its id, an own list by
    /// its records' and tracks' ids, and a name no artist here has by the name (T-NAMES-8's way). An id matches the tracks crediting
    /// it (main or featured), never a namesake's; a record's id its tracks; a track's id that track; a name a credited artist's one
    /// name. "Not in this crate" keeps its entry the same way, taken back by it; the ids are named for the page (decision 0088).
    /// Red first: every value was read as a name.
    #[test]
    fn an_artist_condition_keeps_artists_by_id_and_lists_by_theirs() {
        let named = |rel: &str, track: i64, album: &str, artists: &[(&str, &str)]| Facts {
            rel: rel.into(),
            track: Some(track),
            album: Some(Arc::from(album)),
            credits: artists.iter().map(|(id, _)| id.to_string().into()).collect(),
            credit_names: artists.iter().map(|(_, n)| n.to_string().into()).collect(),
            ..Facts::default()
        };
        let files = [
            named("lair", 1, "al-21", &[("ar-221", "Salamanda")]),
            named("allez", 2, "al-22", &[("ar-222", "Salamanda")]),
            named("andorra", 3, "al-25", &[("ar-321", "Caribou")]),
            named("flames-1", 4, "al-26", &[("ar-321", "Caribou")]),
            named("flames-2", 5, "al-26", &[("ar-321", "Caribou")]),
            named("feat", 6, "al-34", &[("ar-347", "Air"), ("ar-348", "Beck")]),
            named("shoals", 7, "al-40", &[("ar-400", "Low Tide Choir")]),
        ];
        let (membership, favourites) = (HashMap::new(), HashSet::new());
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: None, uses: None, now: 0, fits: None };
        let artist = |not: bool, values: &[&str]| vec![Condition::new("artist", not, Value::AnyOf { values: values.iter().map(|v| v.to_string()).collect() })];
        assert_eq!(select(&files, &artist(false, &["ar-221"]), &w), vec!["lair"], "an artist by id, never its namesake");
        assert_eq!(select(&files, &artist(false, &["ar-221", "ar-222"]), &w), vec!["lair", "allez"]);
        assert_eq!(select(&files, &artist(false, &["al-26"]), &w), vec!["flames-1", "flames-2"], "an own list's record: its tracks, never Andorra");
        assert_eq!(select(&files, &artist(false, &["tr-6"]), &w), vec!["feat"], "an own list's track");
        assert_eq!(select(&files, &artist(false, &["ar-348"]), &w), vec!["feat"], "featured, by id");
        assert_eq!(select(&files, &artist(false, &["Low Tide Choir"]), &w), vec!["shoals"], "a name: a credited artist's one name (T-NAMES-8)");
        assert_eq!(select(&files, &artist(true, &["ar-321"]), &w), vec!["lair", "allez", "feat", "shoals"], "is not, by id");
        // Not in this crate by the entry: an artist's id, once, taken back by it.
        let one = with_not_artist(&[], "ar-283").unwrap();
        assert_eq!(not_artists(&one), vec![("ar-283".to_string(), "ar-283".to_string())], "kept by its id");
        assert_eq!(with_not_artist(&one, "ar-283"), None, "once");
        assert_eq!(without_not_artist(&one, "ar-283"), Some(Vec::new()), "taken back by it");
        // The ids its conditions name, the artist axis' among them, for their names.
        assert_eq!(named_ids(&artist(false, &["ar-221", "al-26", "tr-6", "Low Tide Choir"])), ["ar-221", "al-26", "tr-6"]);
    }

    /// UPG.4: Fit's artist trait is learned and held by the artist's id, named by its one name: a dismissal keeps `artist:ar-<n>`, and
    /// a namesake is never avoided with it. Red first: learned and held by the files' text.
    #[test]
    fn an_artist_trait_is_learned_and_held_by_id() {
        let down = |rel: &str, track: i64, id: &str| Facts {
            rel: rel.into(),
            track: Some(track),
            artists: vec!["Salamanda".into()],
            credits: vec![id.into()],
            credit_names: vec!["Salamanda".into()],
            ..Facts::default()
        };
        let files = [down("d1", 1, "ar-7"), down("d2", 2, "ar-7"), down("d3", 3, "ar-8"), down("other", 4, "ar-8")];
        let every: Vec<&Facts> = files.iter().collect();
        let traits = learned(&every[..3], &every);
        let artists: Vec<&Trait> = traits.iter().filter(|t| matches!(t, Trait::Artist { .. })).collect();
        assert_eq!(artists, [&Trait::Artist { id: "ar-7".into(), name: "Salamanda".into() }], "on two of them, by id");
        assert_eq!(artists[0].key(), "artist:ar-7");
        assert!(artists[0].holds(&files[0]) && !artists[0].holds(&files[3]), "never its namesake");
    }

    #[test]
    fn a_saved_whole_name_artist_row_keeps_its_tracks_where_no_credit_is_joint() {
        // The stored row is as it was; without featured or joint credits it picks what matching whole tags picked.
        let files = [by("a", &["Air"]), by("b", &["air", "Moon Safari Band"]), by("c", &["The Avalanches"]), by("d", &["Bonobo"]), by("e", &["Various Artists"])];
        let (membership, favourites) = (HashMap::new(), HashSet::new());
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: None, uses: None, now: 0, fits: None };
        for saved in [
            r#"{"axis":"artist","not":true,"value":{"kind":"any_of","values":["Air"]}}"#,
            r#"{"axis":"artist","not":false,"value":{"kind":"any_of","values":["AIR","The Avalanches"]}}"#,
            r#"{"axis":"artist","not":false,"value":{"kind":"any_of","values":["Bonobo"]}}"#,
        ] {
            let c: Condition = serde_json::from_str(saved).unwrap();
            let Value::AnyOf { values } = &c.value else { unreachable!() };
            let whole = |f: &Facts| values.iter().any(|v| f.artists.iter().any(|a| a.eq_ignore_ascii_case(v))) != c.not;
            let before: Vec<&str> = files.iter().filter(|&f| whole(f)).map(|f| f.rel.as_str()).collect();
            assert_eq!(select(&files, std::slice::from_ref(&c), &w), before, "{saved}");
        }
    }

    #[test]
    fn a_fixed_crate_is_kept_by_its_id_without_a_count() {
        assert!(is_fixed("unlisted") && is_fixed("genre:Jazz") && is_fixed("home:new") && is_fixed("like:week") && is_fixed("like:al-1@50"));
        assert!(!is_fixed("c18f0a") && !is_fixed("genre:"));
        assert_eq!((kept_id("like:al-1@50"), kept_id("like:al-1"), kept_id("home:graves")), ("like:al-1".to_string(), "like:al-1".to_string(), "home:graves".to_string()));
    }

    #[test]
    fn an_artist_excluded_everywhere_is_out_of_every_crate_by_any_credit() {
        // Decision 0083: featured, a collaboration, the album artist; a crate's own conditions, a fixed one's, both
        // toggles and a Sounds like's pool.
        let files = [by("a", &["Air", "Beck"]), by("b", &["Bonobo", "Beck"]), by("c", &["Caribou", "Beck"]), by("d", &["Daft Punk"]), by("e", &["Beckett"])];
        let (membership, favourites) = (HashMap::new(), HashSet::from(["a".to_string(), "d".to_string()]));
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: None, uses: None, now: 0, fits: None };
        let out = HashSet::from([crate::excluded_artists::key("Beck")]);
        let electronic = vec![Condition::new("genre", false, Value::AnyOf { values: vec!["Electronic".into()] })];
        assert_eq!(select(&files, &leaving_out_artists(&out, &electronic), &w), vec!["d", "e"], "a whole name, not a part of one");
        assert_eq!(select(&files, &leaving_out_artists(&out, &Favourites::Only.with(&electronic)), &w), vec!["d"]);
        assert_eq!(select(&files, &leaving_out_artists(&out, &permanent()[0].conditions), &w), vec!["d", "e"], "Unlisted, a fixed crate");
        assert!(files.iter().filter(|f| credits_out(f, &out)).map(|f| f.rel.as_str()).eq(["a", "b", "c"]));
        assert_eq!(leaving_out_artists(&HashSet::new(), &electronic), electronic, "none excluded, nothing added");
        assert!(!is_axis("credited"), "not an axis one builds with");
    }

    #[test]
    fn conditions_combine_with_and_take_several_values_or_a_range_and_can_be_negated() {
        let (files, membership, favourites) = library();
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: None, uses: None, now: 0, fits: None };
        let c = |axis: &str, not: bool, value: Value| Condition::new(axis, not, value);
        let rock_or_jazz = c("genre", false, Value::AnyOf { values: vec!["ROCK".into(), "jazz".into()] });
        assert_eq!(select(&files, &[rock_or_jazz.clone()], &w), vec!["a", "b", "c"], "any of, case ignored");
        let nineties = c("year", false, Value::Range { min: Some(1990.0), max: Some(1999.0) });
        assert_eq!(select(&files, &[rock_or_jazz.clone(), nineties], &w), vec!["a"]);
        let not_chill = c("playlist", true, Value::AnyOf { values: vec!["Chill".into()] });
        assert_eq!(select(&files, &[rock_or_jazz, not_chill], &w), vec!["b", "c"]);
        let fast = c("bpm", false, Value::Range { min: Some(110.0), max: None });
        assert_eq!(select(&files, &[fast], &w), vec!["a", "d"], "an open end; files without a BPM never match");
        let future = c("mood", false, Value::Yes);
        assert!(select(&files, &[future], &w).is_empty(), "an unknown axis narrows, never widens");
    }

    #[test]
    fn saved_conditions_load_on_of_any_track_and_save_as_they_were() {
        let saved = r#"{"axis":"genre","not":false,"value":{"kind":"any_of","values":["Dub"]}}"#;
        let c: Condition = serde_json::from_str(saved).unwrap();
        assert_eq!((c.enabled, c.quantifier), (true, Quantifier::Any));
        assert_eq!(serde_json::to_string(&c).unwrap(), saved, "crates.json unchanged");
        let muted: Condition = serde_json::from_str(r#"{"axis":"bpm","value":{"kind":"range","min":120,"max":null},"enabled":false,"quantifier":"all"}"#).unwrap();
        assert_eq!((muted.enabled, muted.quantifier), (false, Quantifier::All));
    }

    /// Albums of a list in view: "x" all rock and analysed; "y" one rock, one jazz, one without a genre or energy;
    /// "z" no genre and no energy at all.
    fn albums() -> Vec<Vec<Facts>> {
        let t = |rel: &str, genre: Option<&str>, energy: Option<f64>| Facts {
            rel: rel.into(),
            genres: genre.map(|g| vec![g.into()]).unwrap_or_default(),
            energy,
            ..Facts::default()
        };
        vec![
            vec![t("x1", Some("Rock"), Some(80.0)), t("x2", Some("rock"), Some(70.0))],
            vec![t("y1", Some("Rock"), Some(90.0)), t("y2", Some("Jazz"), Some(20.0)), t("y3", None, None)],
            vec![t("z1", None, None), t("z2", None, None)],
        ]
    }

    fn passing(items: &[Vec<Facts>], conditions: &[Condition]) -> Vec<usize> {
        let (membership, favourites) = (HashMap::new(), HashSet::new());
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: None, uses: None, now: 0, fits: None };
        items
            .iter()
            .enumerate()
            .filter(|(_, t)| passes(&t.iter().collect::<Vec<_>>(), conditions, &w))
            .map(|(i, _)| i)
            .collect()
    }

    #[test]
    fn any_is_one_of_an_items_tracks_and_all_every_one_with_a_value() {
        let items = albums();
        let rock = |q: Quantifier, not: bool| Condition { quantifier: q, ..Condition::new("genre", not, Value::AnyOf { values: vec!["rock".into()] }) };
        assert_eq!(passing(&items, &[rock(Quantifier::Any, false)]), [0, 1], "one rock track is enough");
        assert_eq!(passing(&items, &[rock(Quantifier::All, false)]), [0], "y's jazz track counts, its untagged one not; z has no value at all");
        // Negated: Any, a track that is not rock (an untagged one is not); All, no track with a value is rock.
        assert_eq!(passing(&items, &[rock(Quantifier::Any, true)]), [1, 2]);
        assert_eq!(passing(&items, &[rock(Quantifier::All, true)]), [2], "z: none of its tracks has a genre, so none is rock");
        let high = |q: Quantifier| Condition { quantifier: q, ..Condition::new("energy", false, Value::Range { min: Some(60.0), max: None }) };
        assert_eq!(passing(&items, &[high(Quantifier::All)]), [0]);
        // All conditions hold, each with its own quantifier.
        assert_eq!(passing(&items, &[rock(Quantifier::Any, false), high(Quantifier::Any)]), [0, 1]);
        assert_eq!(passing(&items, &[rock(Quantifier::Any, false), high(Quantifier::All)]), [0]);
        // A track alone: Any and All say the same.
        let one: Vec<Vec<Facts>> = items.iter().flatten().map(|f| vec![f.clone()]).collect();
        for not in [false, true] {
            assert_eq!(passing(&one, &[rock(Quantifier::Any, not)]), passing(&one, &[rock(Quantifier::All, not)]));
        }
    }

    #[test]
    fn every_axis_a_track_can_have_a_value_on_counts_for_all() {
        // A track with every fact: each axis says it has a value, so All goes by it (the audit, 2026-10-29: seven axes
        // said none, so All matched nothing and All negated everything).
        let full = Facts {
            rel: "a/1".into(),
            born: Some(1),
            genres: vec!["Rock".into()],
            year: Some(1985.0),
            bpm: Some(120.0),
            energy: Some(50.0),
            danceability: Some(50.0),
            moods: vec!["happy".into()],
            styles: vec!["Synth".into()],
            tags: vec!["tag".into()],
            sound: Some(Arc::from(vec![0.0_f32; 4].into_boxed_slice())),
            artists: vec!["X".into()],
            credits: vec!["x".into()],
            credit_names: vec!["X".into()],
            length: Some(240.0),
            quality: Some("lossless".into()),
            key: Some("C".into()),
            release_types: vec!["Album".into()],
            album: Some("al-1".into()),
            labels: vec!["Warp".into()],
            four: Some(0.9),
            meter: Some("4/4".into()),
            record_title: Some("Record".into()),
            title: Some("Track".into()),
            ..Facts::default()
        };
        let uses: HashMap<String, Use> = [("a/1".to_string(), Use { plays: 2, last: Some(1), rating: Some(4), skips: 0 })].into();
        let (membership, favourites, albums, fits) = (HashMap::new(), HashSet::new(), HashSet::new(), HashSet::new());
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: Some(&albums), uses: Some(&uses), now: 10, fits: Some(&fits) };
        for (axis, _, kind) in AXES {
            if matches!(kind, Kind::Like) {
                continue;
            }
            let c = Condition::new(axis.to_string(), false, Value::Yes);
            assert!(has_value(&c, &full, &w), "{axis}: a track with every fact has a value on it");
        }
        // And All by them: an album of such tracks is all of a range that holds them all, not none of it.
        let album = [&full, &full];
        for (axis, value) in [("plays", Value::Range { min: Some(1.0), max: None }), ("length", Value::Range { min: Some(1.0), max: None }), ("artist", Value::AnyOf { values: vec!["x".into()] }), ("quality", Value::AnyOf { values: vec!["lossless".into()] }), ("key", Value::AnyOf { values: vec!["c".into()] })] {
            let all = |not: bool| Condition { quantifier: Quantifier::All, ..Condition::new(axis, not, value.clone()) };
            assert!(passes(&album, &[all(false)], &w), "{axis}: all of its tracks");
            assert!(!passes(&album, &[all(true)], &w), "{axis}: negated, not");
        }
    }

    #[test]
    fn a_row_asks_something_as_the_page_reads_it() {
        // The one fixture both suites read (the page's lib/filterRow `complete`).
        let f: serde_json::Value = serde_json::from_str(include_str!("../../../web/tests/fixtures/conditions.json")).unwrap();
        let cases = f["complete"].as_array().unwrap();
        assert!(cases.len() >= 16);
        for case in cases {
            let c: Condition = serde_json::from_value(case["condition"].clone()).unwrap();
            assert_eq!(c.complete(), case["complete"].as_bool().unwrap(), "{case}");
        }
    }

    #[test]
    fn a_row_that_asks_nothing_filters_nothing() {
        let items = albums();
        let none = Condition::new("genre", false, Value::AnyOf { values: vec![] });
        let open = Condition::new("energy", true, Value::Range { min: None, max: None });
        assert_eq!(passing(&items, &[none.clone()]), [0, 1, 2], "any of none: not yet asked");
        assert_eq!(passing(&items, &[Condition { not: true, ..none }]), [0, 1, 2]);
        assert_eq!(passing(&items, &[open]), [0, 1, 2], "a range open at both ends: not yet asked");
    }

    #[test]
    fn a_muted_condition_is_ignored() {
        let items = albums();
        let jazz = Condition::new("genre", false, Value::AnyOf { values: vec!["jazz".into()] });
        assert_eq!(passing(&items, &[jazz.clone()]), [1]);
        let muted = Condition { enabled: false, ..jazz };
        assert_eq!(passing(&items, &[muted.clone()]), [0, 1, 2], "nothing on: everything passes");
        let files: Vec<Facts> = items.into_iter().flatten().collect();
        let (membership, favourites) = (HashMap::new(), HashSet::new());
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: None, uses: None, now: 0, fits: None };
        assert_eq!(select(&files, &[muted], &w).len(), files.len(), "in a crate too");
        let fav = Condition { enabled: false, ..Condition::new("favourite", false, Value::Yes) };
        assert!(!needs_favourites(&[fav]), "a muted favourite needs no favourites");
    }

    #[test]
    fn a_lists_axes_count_its_items() {
        let items = albums();
        let refs: Vec<Vec<&Facts>> = items.iter().map(|t| t.iter().collect()).collect();
        let slices: Vec<&[&Facts]> = refs.iter().map(Vec::as_slice).collect();
        let membership = HashMap::from([("x1".to_string(), vec!["Road".to_string()]), ("y2".to_string(), vec!["Road".to_string()])]);
        let ax = list_axes(&slices, &["Road".into(), "Chill".into()], Some(&membership), None, 0);
        let get = |k: &str| ax.iter().find(|a| a.key == k).unwrap();
        assert_eq!((get("genre").values.clone(), get("genre").counts.clone()), (vec!["Rock".to_string(), "Jazz".to_string()], vec![2, 1]), "albums, not tracks: x's two rock tracks count once");
        assert_eq!(get("genre").known, 2, "z has none");
        assert_eq!((get("energy").min, get("energy").max, get("energy").known), (Some(20.0), Some(90.0), 2));
        assert_eq!(get("playlist").counts, vec![2, 0]);
        assert!(axes(&items[0], &["Road".into()]).iter().find(|a| a.key == "playlist").unwrap().counts.is_empty(), "the builder's: not counted");
    }

    #[test]
    fn the_axes_know_their_domains() {
        let (files, _, _) = library();
        let axes = axes(&files, &["Chill".into(), "Road".into()]);
        let get = |k: &str| axes.iter().find(|a| a.key == k).unwrap();
        assert_eq!(get("genre").values, vec!["Rock", "Indie", "Jazz"], "most common first, rock and Rock as one");
        assert_eq!((get("year").min, get("year").max, get("year").known), (Some(1972.0), Some(2005.0), 3));
        assert_eq!((get("bpm").min, get("bpm").max, get("bpm").known), (Some(90.0), Some(128.0), 3));
        assert_eq!(get("playlist").values, vec!["Chill", "Road"]);
    }

    #[test]
    fn tags_give_years_and_bpms() {
        let tags = BTreeMap::from([("date", "2001-05-01"), ("originaldate", "1999")]);
        assert_eq!(year_of(&tags), Some(1999.0), "the original release first");
        assert_eq!(year_of(&BTreeMap::from([("date", "2001")])), Some(2001.0));
        assert_eq!((bpm_of("128"), bpm_of(" 92,5 "), bpm_of("0"), bpm_of("fast")), (Some(128.0), Some(92.5), None, None));
    }

    #[test]
    fn the_top_genres_are_the_most_shared_counted_once_per_track() {
        let t = |g: &[&str]| g.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let tracks = [t(&["Jazz", "jazz", "Soul"]), t(&["jazz"]), t(&["Funk", "Soul"]), t(&[])];
        assert_eq!(top_words(tracks.iter().map(|v| v.as_slice()), 5), vec!["Jazz", "Soul", "Funk"]);
        assert_eq!(top_words(tracks.iter().map(|v| v.as_slice()), 1), vec!["Jazz"]);
    }

    #[test]
    fn tempos_fall_in_five_bpm_bands_from_60_to_180() {
        let t = tempo_bands([Some(60.0), Some(64.9), Some(65.0), Some(119.5), Some(120.0), None, Some(0.0), Some(40.0), Some(181.0), Some(179.9)]);
        assert_eq!((t.total, t.with_tempo), (10, 8), "no tempo and 0 are not counted in a band");
        assert_eq!(t.bands.len(), TEMPO_BANDS);
        assert_eq!((t.bands[0], t.bands[1]), (3, 1), "60, 64.9 and the 40 below the scale; 65");
        assert_eq!((t.bands[11], t.bands[12]), (1, 1), "119.5; 120");
        assert_eq!(t.bands[23], 2, "179.9 and the 181 above the scale");
        assert_eq!(tempo_bands([]), TempoBands { bands: vec![0; TEMPO_BANDS], with_tempo: 0, total: 0 });
    }

    #[test]
    fn either_keeps_what_is_near_one_seed_where_a_blend_keeps_what_lies_between() {
        // 0.13, decision 0088: two seeds of two sounds; a track near each, one between them.
        let heard = |rel: &str, track: i64, v: [f32; 2]| Facts { rel: rel.into(), track: Some(track), sound: Some(Arc::from(v.as_slice())), ..Facts::default() };
        let files = vec![
            heard("a.flac", 1, [1.0, 0.0]),
            heard("b.flac", 2, [0.0, 1.0]),
            heard("near-a.flac", 3, [0.99, 0.141]),
            heard("near-b.flac", 4, [0.141, 0.99]),
            heard("between.flac", 5, [0.707, 0.707]),
        ];
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        let of = vec!["tr-1".to_string(), "tr-2".to_string()];
        let among: Vec<&Facts> = files[2..].iter().collect();
        let curve = |mode: LikeMode| closest_weighted(&of, &[], mode, &alike, &among, &Weights::EQUAL);
        let (blend, either) = (curve(LikeMode::Blend), curve(LikeMode::Either));
        let rels = |c: &[(&Facts, f64)]| c.iter().map(|(f, _)| f.rel.clone()).collect::<Vec<_>>();
        assert_eq!(rels(&blend)[0], "between.flac", "blended: like both together");
        assert_eq!(rels(&either), ["near-a.flac", "near-b.flac", "between.flac"], "either: like one or the other");
        // The curve under either: closest first, each as alike as to the seed it is most like (one seed's own scale).
        assert!(either.windows(2).all(|w| w[0].1 >= w[1].1), "{either:?}");
        let alone = closest_weighted(&of[..1], &[], LikeMode::Blend, &alike, &among, &Weights::EQUAL);
        assert_eq!((alone[0].0.rel.as_str(), alone[0].1), ("near-a.flac", either[0].1));
        let at = |c: &[(&Facts, f64)], rel: &str| c.iter().find(|(f, _)| f.rel == rel).unwrap().1;
        let (near_either, near_blend) = (at(&either, "near-a.flac"), at(&blend, "near-a.flac"));
        assert!(near_either - near_blend > 2.0 && (0.0..=100.0).contains(&near_either), "{near_either} {near_blend}");
        assert!(at(&blend, "between.flac") > at(&either, "between.flac"));
        // A high floor: what is near one seed only passes either, not a blend; the seeds themselves left out (fresh).
        let min = ((near_either + near_blend) / 2.0).round() as u8;
        let every: Vec<&Facts> = files.iter().collect();
        let picked = |mode: Option<LikeMode>, count: usize| -> Vec<String> {
            let like = Value::Like { of: of.clone(), count, min: Some(min), own: None, mode, fresh: true, weights: Vec::new(), unlisted: false, records: false, avoid: Avoid::default() };
            match &resolved(&[Condition::new("like", false, like)], &alike, &every, &Weights::EQUAL)[0].value {
                Value::Within { ranked, .. } => ranked.to_vec(),
                _ => Vec::new(),
            }
        };
        assert_eq!(picked(Some(LikeMode::Either), 10), ["near-a.flac", "near-b.flac"]);
        assert_eq!(picked(Some(LikeMode::Either), 1), ["near-a.flac"], "the count caps");
        assert!(!picked(None, 10).contains(&"near-a.flac".to_string()), "a blend leaves it out");
        assert_eq!(picked(None, 10), picked(Some(LikeMode::Blend), 10), "no mode: blended");
        // The curve counts what the crate keeps.
        assert_eq!(either.iter().filter(|(_, x)| *x >= f64::from(min)).count(), picked(Some(LikeMode::Either), 10).len());
        // A seed weighing nothing is left out.
        let one = closest_weighted(&of, &[1.0, 0.0], LikeMode::Either, &alike, &among, &Weights::EQUAL);
        assert_eq!(rels(&one)[0], "near-a.flac");
        assert!(at(&one, "near-b.flac") < near_either);
        // Kept as written; none written when blended by default.
        let written: Value = serde_json::from_str(r#"{"kind":"like","of":["tr-1","tr-2"],"count":50,"mode":"either"}"#).unwrap();
        assert!(matches!(written, Value::Like { mode: Some(LikeMode::Either), .. }));
        assert!(serde_json::to_string(&written).unwrap().contains(r#""mode":"either""#));
        let old: Value = serde_json::from_str(r#"{"kind":"like","of":["tr-1"],"count":50}"#).unwrap();
        assert!(matches!(old, Value::Like { mode: None, .. }));
        assert!(!serde_json::to_string(&old).unwrap().contains("mode"));
    }

    #[test]
    fn all_of_holds_where_a_track_has_every_value_and_only_on_the_axes_of_several() {
        // 0.13, decision 0088: "and" within an axis.
        let (files, membership, favourites) = library();
        let w = World { membership: &membership, favourites: Some(&favourites), favourite_albums: None, uses: None, now: 0, fits: None };
        let rock_and_indie = Condition::new("genre", false, Value::AllOf { values: vec!["ROCK".into(), "indie".into()] });
        assert_eq!(select(&files, std::slice::from_ref(&rock_and_indie), &w), vec!["c"], "every one of them, case ignored");
        assert_eq!(select(&files, &[Condition { not: true, ..rock_and_indie.clone() }], &w), vec!["a", "b", "d"], "negated: not all of them");
        let rock_or_indie = Condition::new("genre", false, Value::AnyOf { values: vec!["ROCK".into(), "indie".into()] });
        assert_eq!(select(&files, &[rock_or_indie], &w), vec!["a", "c"]);
        let none = Condition::new("genre", false, Value::AllOf { values: vec![] });
        assert!(!none.complete() && rock_and_indie.complete());
        assert!(select(&files, &[none], &w).is_empty(), "all of none matches nothing, as any of none");
        let t = Facts {
            rel: "t".into(),
            styles: vec!["Dub".into(), "Techno".into()],
            moods: vec!["dark".into(), "calm".into()],
            tags: vec!["night".into()],
            ..Facts::default()
        };
        let all = |axis: &str, values: [&str; 2]| vec![Condition::new(axis, false, Value::AllOf { values: values.iter().map(|v| v.to_string()).collect() })];
        for (axis, yes, no) in [("style", ["dub", "TECHNO"], ["dub", "house"]), ("mood", ["Dark", "calm"], ["dark", "happy"]), ("tag", ["night", "NIGHT"], ["night", "day"])] {
            assert_eq!(select(std::slice::from_ref(&t), &all(axis, yes), &w), ["t"], "{axis}");
            assert!(select(std::slice::from_ref(&t), &all(axis, no), &w).is_empty(), "{axis}: one missing");
        }
        // An item's tracks, All: every one with a genre has both.
        let album = [f("1", &["Rock", "Indie"], None, None), f("2", &["indie", "rock", "Pop"], None, None), f("3", &[], None, None)];
        let tracks: Vec<&Facts> = album.iter().collect();
        assert!(passes(&tracks, &[Condition { quantifier: Quantifier::All, ..rock_and_indie.clone() }], &w));
        // Kept as written, tagged as any of is.
        assert_eq!(serde_json::to_string(&rock_and_indie.value).unwrap(), r#"{"kind":"all_of","values":["ROCK","indie"]}"#);
        let back: Value = serde_json::from_str(r#"{"kind":"all_of","values":["Jazz","Funk"]}"#).unwrap();
        assert_eq!(back, Value::AllOf { values: vec!["Jazz".into(), "Funk".into()] });
        // Only where a track has several values: elsewhere refused, naming the axis, and never holds.
        let years = Condition::new("year", false, Value::AllOf { values: vec!["1994".into(), "2005".into()] });
        let said = not_taken(&[rock_and_indie.clone(), years.clone()]).unwrap();
        assert!(said.contains("Year"), "{said}");
        assert_eq!(not_taken(&[rock_and_indie]), None);
        for axis in ALL_OF_AXES {
            assert_eq!(not_taken(&all(axis, ["x", "y"])), None, "{axis}");
        }
        assert!(not_taken(&all("album", ["al-1", "al-2"])).unwrap().contains("Record"));
        assert!(select(&files, &[years], &w).is_empty());
    }

    #[test]
    fn the_ids_a_crate_names_are_its_seeds_and_albums_each_once() {
        // 0.13, decision 0088: what the page shows names for.
        let like = Value::Like {
            of: vec!["ar-1".into(), "tr-2".into(), "bc-x".into(), "al-3".into()],
            count: 50,
            min: None,
            own: None,
            mode: None,
            fresh: false,
            weights: Vec::new(),
            unlisted: false,
            records: false,
            avoid: Avoid::default(),
        };
        let conditions = [
            Condition::new("like", false, like),
            Condition::new("album", true, Value::AnyOf { values: vec!["al-3".into(), "al-4".into()] }),
            Condition::new("genre", false, Value::AnyOf { values: vec!["al-rock".into()] }),
        ];
        assert_eq!(named_ids(&conditions), ["ar-1", "tr-2", "al-3", "al-4"], "no preview, no genre, each once");
        assert_eq!(
            (NameKind::of("ar-1"), NameKind::of("al-3"), NameKind::of("tr-2"), NameKind::of("bc-x")),
            (Some(NameKind::Artist), Some(NameKind::Album), Some(NameKind::Track), None)
        );
        let named = Named { name: "Air".into(), kind: NameKind::Artist };
        assert_eq!(serde_json::to_string(&named).unwrap(), r#"{"name":"Air","kind":"artist"}"#);
    }

    #[test]
    fn an_own_crate_s_toggles_are_its_conditions() {
        let jazz = Condition::new("genre", false, Value::AnyOf { values: vec!["Jazz".into()] });
        let (rest, t, a) = toggles_apart(&[jazz.clone()]);
        assert_eq!((rest.len(), t, a), (1, Favourites::All, Favourites::All));
        let not_fav = with_toggle(&[jazz.clone()], "favourite", Favourites::None);
        assert_eq!(toggles_apart(&not_fav).1, Favourites::None);
        let both = with_toggle(&not_fav, "favourite_album", Favourites::Only);
        assert_eq!(toggles_apart(&both), (vec![jazz.clone()], Favourites::None, Favourites::Only));
        // Set again: replaced, never twice.
        let only = with_toggle(&both, "favourite", Favourites::Only);
        assert_eq!(only.iter().filter(|c| c.axis == "favourite").count(), 1);
        assert_eq!(toggles_apart(&with_toggle(&only, "favourite", Favourites::All)), (vec![jazz], Favourites::All, Favourites::Only));
    }

    #[test]
    fn the_axes_count_added_and_last_played_back_from_the_now_they_are_given() {
        let day = 86_400;
        let files = [Facts { rel: "a.flac".into(), born: Some(10 * day), ..Facts::default() }];
        let uses = HashMap::from([("a.flac".to_string(), Use { plays: 1, last: Some(12 * day), ..Use::default() })]);
        let one = [&files[0]];
        let items: Vec<&[&Facts]> = vec![&one];
        let span = |key: &str, now: i64| {
            let axes = list_axes(&items, &[], None, Some(&uses), now);
            axes.iter().find(|a| a.key == key).map(|a| (a.min, a.max)).unwrap()
        };
        assert_eq!(span("added", 20 * day), (Some(10.0), Some(10.0)));
        assert_eq!(span("played", 20 * day), (Some(8.0), Some(8.0)));
        assert_eq!(span("added", 30 * day), (Some(20.0), Some(20.0)), "ten days on, ten days more");
    }

    #[test]
    fn an_artist_is_a_seed_by_the_id_handed_in_and_by_no_other() {
        // A library whose credits are its names' keys (the shared vectors' shape), its ids handed in by name.
        let (credits, credit_names) = (word_list(["air", "beck"]), word_list(["Air", "Beck"]));
        let files = vec![Facts { rel: "a.flac".into(), artists: vec!["Air feat. Beck".into()], credits, credit_names, ..Facts::default() }];
        let mut names: Vec<(&str, String)> = credited_names(&files).into_iter().collect();
        names.sort();
        assert_eq!(names, [("Air", "air".to_string()), ("Air feat. Beck", "air".to_string()), ("Beck", "beck".to_string())], "each credit, and the credit as the tags write it");
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::from([("Beck".to_string(), "ar-7".to_string())]));
        assert_eq!(alike.seed_places("ar-7"), [0]);
        assert_eq!(alike.artist_key("ar-7"), Some("beck"));
        assert!(alike.seed_places("ar-8").is_empty(), "a name without an id is no seed");
        // The catalogue's credits by id (3a-3): an artist's seed is its own tracks, never a namesake's (T-DC3-15).
        let name = vec![Arc::<str>::from("Salamanda")];
        let files = vec![
            Facts { rel: "lair.flac".into(), credits: vec!["ar-221".into()], credit_names: name.clone(), ..Facts::default() },
            Facts { rel: "allez.flac".into(), credits: vec!["ar-222".into()], credit_names: name, ..Facts::default() },
        ];
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        assert_eq!((alike.seed_places("ar-221"), alike.seed_places("ar-222")), (vec![0], vec![1]), "each Salamanda its own");
    }

    #[test]
    fn what_is_kept_by_line_holds_a_track_by_any_of_its_lines() {
        let other = "../own/A/1.flac".to_string();
        let f = Facts { rel: "A/1.flac".into(), lines: vec![other.clone()], track: Some(1), ..Facts::default() };
        let membership = HashMap::from([(other.clone(), vec!["Road".to_string()])]);
        let said = HashSet::from([other.clone()]);
        let w = World { membership: &membership, favourites: Some(&said), favourite_albums: Some(&said), uses: None, now: 0, fits: Some(&said) };
        for axis in ["favourite", "favourite_album", "fit"] {
            assert!(matches(&Condition::new(axis, false, Value::Yes), &f, &w), "{axis}");
        }
        for values in [vec![], vec!["Road".to_string()]] {
            assert!(matches(&Condition::new("playlist", false, Value::AnyOf { values }), &f, &w));
        }
        let files = [f];
        assert_eq!(by_line(&files).len(), 2);
        let alike = Alike::of(&files, &membership, &HashMap::new());
        assert_eq!((alike.place_of_line("A/1.flac"), alike.place_of_line(&other)), (Some(0), Some(0)));
        assert_eq!(alike.track(0).playlists.len(), 1, "its playlist counts in what it is like");
    }

    /// A track left out or excluded is the track, on every copy of it (0101: lines to tracks): the file a crate reads it from
    /// can change, and a line would have to be every line it ever went by.
    #[test]
    fn moving_named_ids_moves_what_named_ids_reads_and_nothing_else() {
        let like = |of: &[&str], weights: &[f32]| {
            Value::Like { of: of.iter().map(|s| s.to_string()).collect(), count: 5, min: None, own: None, mode: None, fresh: false, weights: weights.to_vec(), unlisted: false, records: false, avoid: Avoid::default() }
        };
        let values = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mut conditions = vec![
            Condition::new("like", false, like(&["al-old", "bandcamp:x", "tr-1"], &[])),
            Condition::new("album", true, Value::AnyOf { values: values(&["al-old", "al-2"]) }),
            Condition::new("album", false, Value::AllOf { values: values(&["al-old"]) }),
            Condition::new("genre", false, Value::AnyOf { values: values(&["al-old"]) }),
        ];
        let before = named_ids(&conditions);
        let mut asked = Vec::new();
        move_named(&mut conditions, &mut |id| {
            asked.push(id.to_string());
            (id == "al-old").then(|| "al-1".to_string())
        });
        let mut once: Vec<String> = Vec::new();
        asked.into_iter().for_each(|a| if !once.contains(&a) { once.push(a) });
        assert_eq!(once, before, "the same places, each read");
        assert_eq!(named_ids(&conditions), ["al-1", "tr-1", "al-2"]);
        assert!(matches!(&conditions[0].value, Value::Like { of, .. } if of[1] == "bandcamp:x"), "a preview's is no library id");
        assert!(matches!(&conditions[3].value, Value::AnyOf { values } if values[0] == "al-old"), "a genre is a name");
    }

    /// Two copies' ids were two seeds of one crate. They are one record now: one seed, and its weight, or the seeds and their
    /// weights no longer line up and every seed after it counts as the one before.
    #[test]
    fn two_seeds_of_one_record_are_one_with_both_their_weights() {
        let like = Value::Like { of: vec!["al-a".into(), "al-b".into(), "tr-1".into()], count: 5, min: None, own: None, mode: None, fresh: false, weights: vec![1.0, 2.0, 4.0], unlisted: false, records: false, avoid: Avoid::default() };
        let mut conditions = vec![Condition::new("like", false, like)];
        move_named(&mut conditions, &mut |id| id.starts_with("al-").then(|| "al-7".to_string()));
        assert!(matches!(&conditions[0].value, Value::Like { of, weights, .. } if *of == ["al-7", "tr-1"] && *weights == [3.0, 4.0]), "{:?}", conditions[0].value);
    }

    #[test]
    fn what_is_left_out_is_a_track_whichever_file_it_is_read_from() {
        let membership = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let left = |values: &[&str]| Condition::new(LEFT_OUT, false, Value::AnyOf { values: values.iter().map(|v| v.to_string()).collect() });
        let row_copy = Facts { rel: "A/1.flac".into(), track: Some(1), ..Facts::default() };
        let other_copy = Facts { rel: "../own/A/1.mp3".into(), lines: vec!["A/1.flac".into()], track: Some(1), ..Facts::default() };
        for f in [&row_copy, &other_copy] {
            assert!(matches(&left(&["tr-1"]), f, &w), "{}", f.rel);
            assert!(!matches(&left(&["tr-2"]), f, &w), "another track");
            assert!(!matches(&left(&["A/1.flac"]), f, &w), "a line names no track here");
        }
        assert!(!matches(&left(&["tr-1"]), &Facts { rel: "B/1.flac".into(), ..Facts::default() }, &w), "a file no track holds yet");
        assert_eq!(leaving_out(&["tr-1".to_string()], &[])[0].axis, LEFT_OUT);
        assert!(leaving_out(&[], &[]).is_empty(), "nothing left out asks nothing");
    }

    /// SCENARIOS-S3.1, the move followed at once: a song left out is left out by every id that is its track now, whichever the
    /// facts' version reads; anything else as it is.
    #[test]
    fn a_left_out_song_follows_a_take_either_way() {
        let moved = HashMap::from([(1, 2), (3, 2), (7, 8)]);
        let mut both = following(&["tr-2".to_string()], &moved);
        both.sort();
        assert_eq!(both, ["tr-1", "tr-2", "tr-3"], "the facts still naming the ids that went");
        let mut old = following(&["tr-1".to_string()], &moved);
        old.sort();
        assert_eq!(old, ["tr-1", "tr-2", "tr-3"], "a list still naming one that went");
        assert_eq!(following(&["tr-5".to_string(), "al-1".to_string()], &moved), ["tr-5", "al-1"], "nothing taken: as it is");
        assert!(following(&[], &moved).is_empty());
        let membership = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let stale = Facts { rel: "A/1.flac".into(), track: Some(1), ..Facts::default() };
        let out = &leaving_out(&following(&["tr-2".to_string()], &moved), &[])[0];
        assert!(matches(out, &stale, &w), "the row the facts read by the id that went is the left-out track");
    }

    /// SCENARIOS-S3.1, the move followed at once: after a take the facts' version reads the track that went and the one that took it,
    /// one track now: the one that went is superseded, and a crate leaving it out holds the track once.
    #[test]
    fn a_track_taken_is_read_once_from_the_one_that_took_it() {
        let f = |rel: &str, track: i64| Facts { rel: rel.into(), track: Some(track), ..Facts::default() };
        let files = [f("A/1.flac", 1), f("B/1.flac", 2), f("C/1.flac", 3)];
        assert_eq!(superseded(&files, &HashMap::from([(1, 2), (5, 3)])), ["tr-1"], "a take of a track the version has no file of: none");
        assert!(superseded(&files, &HashMap::from([(1, 9)])).is_empty(), "the one that took it not in the version yet: the one that went read");
        assert!(superseded(&files, &HashMap::new()).is_empty());
        let membership = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let once = leaving_out(&superseded(&files, &HashMap::from([(1, 2)])), &[]);
        assert_eq!(select(files.iter(), &once, &w), ["B/1.flac", "C/1.flac"]);
    }

    /// `tests/vectors/library_keys.json`: each key names the folder written, or none.
    #[test]
    fn a_key_of_cratarrs_own_names_its_folder() {
        let v: serde_json::Value = serde_json::from_str(include_str!("../tests/vectors/library_keys.json")).expect("library_keys.json");
        let cases = v["cases"].as_array().expect("cases");
        assert!(cases.len() >= 12, "the table's rows");
        for c in cases {
            let key = c["key"].as_str().expect("key");
            assert_eq!(own_folder(key), c["folder"].as_i64(), "{key:?}");
        }
    }

    #[test]
    fn on_is_any_copy_outside_the_libraries_off() {
        let off = HashSet::from([0, 2]);
        assert!(on_for(&[0, 1], &off) && on_for(&[1], &off) && on_for(&[], &off));
        assert!(!on_for(&[0, 2], &off) && !on_for(&[0], &off));
    }

    /// Two libraries: folder 0 holds the seed and a track far from it, folder 1 a track near it.
    fn two_libraries() -> Vec<Facts> {
        let heard = |rel: &str, track: i64, folder: i64, v: [f32; 2]| Facts { rel: rel.into(), track: Some(track), folders: vec![folder], sound: Some(Arc::from(v.as_slice())), ..Facts::default() };
        vec![heard("seed.flac", 1, 0, [1.0, 0.0]), heard("near.flac", 2, 1, [0.999, 0.045]), heard("far.flac", 3, 0, [0.0, 1.0])]
    }

    fn nobodys(membership: &HashMap<String, Vec<String>>) -> World<'_> {
        World { membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None }
    }

    #[test]
    fn a_view_picks_its_closest_among_the_libraries_switched_on_or_every_one_when_told() {
        let files = two_libraries();
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        let (membership, off) = (HashMap::new(), HashSet::from([1]));
        let view = View { files: &files, switched_off: &off, crate_off: no_rows(), world: nobodys(&membership), by: &Weights::EQUAL, alike: || &alike };
        // SL1: the seed itself is left out (no record built), so one place shows which library's near one counts.
        let like = like_crate("like:tr-1", "Seed", vec!["tr-1".into()], 1).conditions;
        assert_eq!(view.select(&like, false), ["far.flac"], "the near one's library is off, so the one is this");
        assert_eq!(view.select(&like, true), ["near.flac"], "with every library the near one takes the place");
    }

    #[test]
    fn a_view_makes_no_alike_for_a_crate_with_no_sounds_like() {
        let files = two_libraries();
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        let (membership, off) = (HashMap::new(), HashSet::new());
        let asked = std::cell::Cell::new(0);
        let view = View {
            files: &files,
            switched_off: &off,
            crate_off: no_rows(),
            world: nobodys(&membership),
            by: &Weights::EQUAL,
            alike: || {
                asked.set(asked.get() + 1);
                &alike
            },
        };
        view.select(&[Condition::new("genre", false, Value::AnyOf { values: vec!["Rock".into()] })], false);
        assert_eq!(asked.get(), 0, "it costs a pass over every file");
        view.select(&like_crate("like:tr-1", "Seed", vec!["tr-1".into()], 2).conditions, false);
        assert_eq!(asked.get(), 1);
    }

    #[test]
    fn a_sound_is_one_vector_in_the_facts_and_in_both_libraries_made_of_them() {
        use crate::radio::{Index, Song};
        let sound: Arc<[f32]> = Arc::from([0.6, 0.8]);
        let files = vec![Facts { rel: "a/1.flac".into(), track: Some(1), sound: Some(sound.clone()), ..Facts::default() }];
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        let index = Index::new(vec![Song { id: crate::ids::song(1), ..Song::default() }]).with_facts(&files);
        let is_it = |held: Option<&[f32]>| held.is_some_and(|h| std::ptr::eq(h, &*sound));
        assert!(is_it(alike.lib().sound(0)), "the crates' library");
        assert!(is_it(index.like.sound(0)), "the radio's library");
        assert_eq!(Arc::strong_count(&sound), 4, "here, the facts and the two libraries: nothing else holds it");
    }

    #[test]
    fn a_sounds_like_that_shows_nothing_says_what_lifting_each_cause_brings_back() {
        let files = two_libraries();
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        let (membership, off) = (HashMap::new(), HashSet::from([1]));
        let view = View { files: &files, switched_off: &off, crate_off: no_rows(), world: nobodys(&membership), by: &Weights::EQUAL, alike: || &alike };
        let like = like_crate("like:tr-1", "Seed", vec!["tr-1".into()], 2).conditions;
        let rock = Condition::new("genre", false, Value::AnyOf { values: vec!["Rock".into()] });
        let causes = [Cause { kind: Why::Filter, key: Some("genre".into()), label: "Genre".into(), at: 1..2 }];
        let keys = ["cratarr/Incoming".to_string()];
        let (lines, reasons, all, judged) = view.select_saying(&[like.clone(), vec![rock]].concat(), &causes, &keys, false);
        assert!(lines.is_empty() && judged.is_none());
        // SL1: the seed itself is left out (no record built), so lifting the genre brings back the one other switched on.
        let genre = Reason::new(Why::Filter, Some("genre".into()), "Genre", 1);
        assert_eq!((reasons, all), (vec![genre, Reason::libraries_off(&keys, 0)], 2), "the closest picked again each time: no rock anywhere, so the library alone brings nothing");
        let (lines, reasons, all, _) = view.select_saying(&like, &[], &keys, false);
        assert_eq!((lines.as_slice(), reasons, all), (["far.flac".to_string()].as_slice(), Vec::new(), 1), "what shows needs no reason");
    }

    const MUSIC: i64 = 0;
    const IN: i64 = 1;
    const ARCHIVE: i64 = 2;

    /// Dub tracks, each with copies in these folders.
    fn dub(copies: &[&[i64]]) -> Vec<Facts> {
        copies.iter().enumerate().map(|(i, folders)| Facts { rel: format!("dub/{i:02}.flac"), track: Some(i as i64 + 1), folders: folders.to_vec(), genres: vec!["Dub".into()], ..Facts::default() }).collect()
    }

    fn is_dub() -> Vec<Condition> {
        vec![Condition::new("genre", false, Value::AnyOf { values: vec!["Dub".into()] })]
    }

    /// CR1 (R8): a crate draws from its own rows (`CrateDef.off`, the libraries it leaves out), then the account's switch narrows it.
    /// Which copy plays stays the switch's (R9): no rule here is handed the crate's rows to pick a copy by.
    #[test]
    fn a_crate_draws_from_its_own_libraries() {
        // (the track's copies, the crate's `off`, the switch's off, in the crate)
        let table: [(&[i64], &[i64], &[i64], bool); 7] = [
            (&[MUSIC, IN], &[], &[], true),
            (&[MUSIC, IN], &[IN], &[IN], true),
            (&[IN], &[MUSIC], &[], true),
            (&[MUSIC, IN], &[MUSIC], &[], true),
            (&[MUSIC, IN], &[MUSIC], &[IN], false),
            (&[ARCHIVE], &[MUSIC, IN], &[ARCHIVE], false),
            (&[MUSIC], &[MUSIC, IN, ARCHIVE], &[], false),
        ];
        let membership = HashMap::new();
        for (copies, rows, switch, held) in table {
            let (rows, switch): (HashSet<i64>, HashSet<i64>) = (rows.iter().copied().collect(), switch.iter().copied().collect());
            assert_eq!(on_in(copies, &rows, &switch), held, "{copies:?}, the crate's off {rows:?}, switched off {switch:?}");
            let files = dub(&[copies]);
            let alike = Alike::of(&files, &membership, &HashMap::new());
            let view = View { files: &files, switched_off: &switch, crate_off: &rows, world: nobodys(&membership), by: &Weights::EQUAL, alike: || &alike };
            assert_eq!(view.select(&is_dub(), false).len(), usize::from(held), "{copies:?}, {rows:?}, {switch:?}: its lines");
            // With every library switched on, the crate's own rows still hold.
            let in_rows = copies.iter().any(|f| !rows.contains(f));
            assert_eq!(view.select(&is_dub(), true).len(), usize::from(in_rows), "{copies:?}, {rows:?}: every library switched on");
        }
        let def: CrateDef = serde_json::from_str(r#"{"id":"c-1","name":"Night","conditions":[]}"#).unwrap();
        assert!(def.off.is_empty(), "none: every library");
        assert!(!serde_json::to_string(&def).unwrap().contains("off"), "and none is not written");
    }

    /// CR2's rule (R10): alice's Night leaves out IN, and her switch has MUSIC off. Night holds nothing, and what keeps it empty is
    /// the switch alone, naming MUSIC: switching MUSIC on brings back MUSIC's 8, never IN's 3, which Night never holds. Her Dub,
    /// with no rows, plays IN's alone meanwhile, and every match with MUSIC on.
    #[test]
    fn the_account_switch_narrows_a_crate() {
        let mut copies: Vec<&[i64]> = vec![&[MUSIC][..]; 8];
        copies.extend([&[IN][..]; 3]);
        let files = dub(&copies);
        let alike = Alike::of(&files, &HashMap::new(), &HashMap::new());
        let membership = HashMap::new();
        let (night, music_off, none) = (HashSet::from([IN]), HashSet::from([MUSIC]), HashSet::new());
        let view = View { files: &files, switched_off: &music_off, crate_off: &night, world: nobodys(&membership), by: &Weights::EQUAL, alike: || &alike };
        let keys = ["cratarr/0".to_string()];
        let (lines, reasons, all, _) = view.select_saying(&is_dub(), &[], &keys, false);
        assert!(lines.is_empty(), "MUSIC off: Night holds nothing, {lines:?}");
        assert_eq!((reasons, all), (vec![Reason::libraries_off(&keys, 8)], 8), "the switch names MUSIC and brings back its 8");
        let dub_crate = View { crate_off: no_rows(), ..view };
        assert_eq!(dub_crate.select(&is_dub(), false).len(), 3, "Dub plays IN's alone");
        let view = View { switched_off: &none, crate_off: &night, ..dub_crate };
        assert_eq!(view.select(&is_dub(), false).len(), 8, "MUSIC on: Night's 8");
        let dub_crate = View { crate_off: no_rows(), ..view };
        assert_eq!(dub_crate.select(&is_dub(), false).len(), 11, "and Dub's every match");
    }

    /// SCENARIOS-S3.1, a2 (red first; Visuals' condition 1): an Alike split into its account-free core and an account's playlists
    /// over it ranks and fits exactly as today's, made of the files and that account's playlists at once: two accounts whose
    /// playlists differ (and one with none), the same order and the same scores to the bit, the same playlists' names.
    #[test]
    fn a_split_alike_ranks_and_fits_as_todays_for_each_account() {
        let styles = ["dub", "techno", "house", "ambient"];
        let files: Vec<Facts> = (0..12)
            .map(|i: usize| Facts {
                rel: format!("r{}/{i:02}.flac", i / 3),
                lines: if i == 7 { vec!["copy/07.flac".into()] } else { Vec::new() },
                track: Some(i as i64 + 1),
                genres: vec![["Electronic", "Reggae", "1990s"][i % 3].into()],
                styles: vec![styles[i % 4].into(), styles[(i / 2) % 4].into()],
                year: Some(1990.0 + (i * 3 % 17) as f64),
                bpm: Some(90.0 + (i * 7 % 50) as f64),
                energy: Some((i * 13 % 100) as f64),
                credits: vec![format!("k{}", i % 5).into()],
                credit_names: vec![format!("Artist {}", i % 5).into()],
                sound: (i % 6 != 5).then(|| Arc::from([((i as f32) * 0.7).cos(), ((i as f32) * 0.7).sin(), 0.3].as_slice())),
                ..Facts::default()
            })
            .collect();
        let listed = |pairs: &[(&str, &[&str])]| -> HashMap<String, Vec<String>> {
            pairs.iter().map(|(line, lists)| (line.to_string(), lists.iter().map(|l| l.to_string()).collect())).collect()
        };
        let a = listed(&[("r0/00.flac", &["Late", "Dub"]), ("r0/01.flac", &["Late"]), ("r1/04.flac", &["Late"]), ("copy/07.flac", &["Dub"]), ("r3/10.flac", &["late "])]);
        let b = listed(&[("r1/03.flac", &["Morning"]), ("r1/05.flac", &["Morning", "Run"]), ("r2/07.flac", &["Run"]), ("r2/08.flac", &["Run"]), ("r0/00.flac", &["Run"])]);
        let none = HashMap::new();
        let every: Vec<&Facts> = files.iter().collect();
        let by = [Weights::EQUAL, Weights::ranked(&[crate::similarity::Signal::Playlists, crate::similarity::Signal::Sound])];
        for (who, membership) in [("A", &a), ("B", &b), ("none", &none)] {
            let (today, split) = (Alike::of_whole(&files, membership, &HashMap::new()), Alike::of(&files, membership, &HashMap::new()));
            for seed in [&[0usize, 1][..], &[3], &[7, 10], &[5]] {
                let set: Vec<(usize, f64)> = seed.iter().map(|&i| (i, 1.0)).collect();
                let (pt, ps) = (today.profile(&set), split.profile(&set));
                for w in &by {
                    let fits = |x: &Alike, p: &crate::similarity::Profile| (0..files.len()).map(|i| x.fit(p, i, w).map(f64::to_bits)).collect::<Vec<_>>();
                    assert_eq!(fits(&today, &pt), fits(&split, &ps), "{who}: the fits of {seed:?}");
                    let other = today.profile(&[(2, 1.0), (9, 1.0)]);
                    let other_split = split.profile(&[(2, 1.0), (9, 1.0)]);
                    assert_eq!(today.compare(&pt, &other, w).map(f64::to_bits), split.compare(&ps, &other_split, w).map(f64::to_bits), "{who}: {seed:?} against another");
                }
            }
            for seed in ["tr-1", "tr-4", "tr-8"] {
                for w in &by {
                    let ranked = |x: &Alike| closest_weighted(&[seed.to_string()], &[], LikeMode::Blend, x, &every, w).into_iter().map(|(f, s)| (f.rel.clone(), s.to_bits())).collect::<Vec<_>>();
                    assert_eq!(ranked(&today), ranked(&split), "{who}: the ranking like {seed}");
                }
            }
            let names = |x: &Alike| (0..8).map(|n| x.name(crate::similarity::Signal::Playlists, n).map(str::to_string)).collect::<Vec<_>>();
            assert_eq!(names(&today), names(&split), "{who}: the playlists' names");
            assert!((0..files.len()).all(|i| today.track(i).playlists == split.track(i).playlists), "{who}: each file's playlists");
        }
        // The two accounts differ: what makes the test tell anything.
        let (ta, tb) = (Alike::of(&files, &a, &HashMap::new()), Alike::of(&files, &b, &HashMap::new()));
        let p = ta.profile(&[(0, 1.0)]);
        let q = tb.profile(&[(0, 1.0)]);
        assert_ne!((0..12).map(|i| ta.fit(&p, i, &by[1]).map(f64::to_bits)).collect::<Vec<_>>(), (0..12).map(|i| tb.fit(&q, i, &by[1]).map(f64::to_bits)).collect::<Vec<_>>());
    }

    /// SCENARIOS-S3.1, a2 (Visuals' condition 4): an account's layer joins the core it was made over and no other, another facts
    /// version's core refused.
    #[test]
    #[should_panic(expected = "an account's layer joined to a core it was not made over")]
    fn a_layer_never_joins_another_versions_core() {
        let files = vec![Facts { rel: "a.flac".into(), ..Facts::default() }];
        let again = files.clone();
        let (one, two) = (Arc::new(AlikeCore::of(&files, &HashMap::new())), Arc::new(AlikeCore::of(&again, &HashMap::new())));
        let layer = Arc::new(AlikeLayer::of(&one, &files, &HashMap::new()));
        let _ = Alike::join(two, layer);
    }

    /// 0.19.2 (the Filter's North Star (3), the owner 2026-12-07): a record of a list of records (a label's had and not had) is
    /// judged one way: its own facts (its row's types, year, credit, labels) where it has no files, else its files', each with
    /// what its own says that the file does not. A record without files answers a file condition truly: no FLAC of it is had,
    /// it was never played. Red: judged on its files alone, a record without any passed nothing, its negations neither.
    fn a_not_had_record() -> Facts {
        Facts { year: Some(1994.0), release_types: word_list(["EP"]), labels: word_list(["Warp"]), label_ids: word_list(["la-3"]), credit_names: word_list(["Autechre"]), ..Facts::default() }
    }

    #[test]
    fn a_record_without_files_answers_from_its_own_facts() {
        let membership = HashMap::new();
        let uses: HashMap<String, Use> = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: Some(&uses), now: 0, fits: None };
        let own = a_not_had_record();
        let facts = record_facts(&own, &[]);
        let item: Vec<&Facts> = facts.iter().collect();
        let holds = |c: Condition| passes(&item, &[c], &w);
        let flac = |not: bool| Condition::new("quality", not, Value::AnyOf { values: vec!["lossless".into()] });
        assert!(!holds(flac(false)), "no lossless copy of it is had");
        assert!(holds(flac(true)), "so it is not lossless: the negation holds");
        assert!(holds(Condition { quantifier: Quantifier::All, ..flac(true) }), "all of it not lossless, of none had");
        assert!(holds(Condition::new("year", false, Value::Range { min: Some(1990.0), max: Some(1999.0) })), "its own year");
        assert!(holds(Condition::new("type", false, Value::AnyOf { values: vec!["EP".into()] })), "its own type");
        assert!(!holds(Condition::new("type", false, Value::AnyOf { values: vec!["Album".into()] })), "an EP is no album");
        assert!(holds(Condition::new("label", false, Value::AnyOf { values: vec!["la-3".into()] })), "its own label");
        assert!(!holds(Condition::new("plays", false, Value::Range { min: Some(1.0), max: None })), "never played");
    }

    #[test]
    fn a_records_files_are_judged_with_what_its_own_says_they_lack() {
        let membership = HashMap::new();
        let w = World { membership: &membership, favourites: None, favourite_albums: None, uses: None, now: 0, fits: None };
        let own = a_not_had_record();
        let file = |rel: &str, quality: &str| Facts { rel: rel.into(), quality: Some(quality.into()), ..Facts::default() };
        let (a, b) = (file("w/1.flac", "lossless"), file("w/2.mp3", "320"));
        let facts = record_facts(&own, &[&a, &b]);
        let item: Vec<&Facts> = facts.iter().collect();
        assert_eq!(item.len(), 2, "its files, not its own beside them");
        let lossless = Condition::new("quality", false, Value::AnyOf { values: vec!["lossless".into()] });
        assert!(passes(&item, &[lossless.clone()], &w), "any of its files lossless");
        assert!(!passes(&item, &[Condition { quantifier: Quantifier::All, ..lossless }], &w), "not all of them");
        assert!(passes(&item, &[Condition::new("year", false, Value::Range { min: Some(1994.0), max: Some(1994.0) })], &w), "the year its own says, its files read without one");
        assert!(passes(&item, &[Condition::new("type", false, Value::AnyOf { values: vec!["EP".into()] })], &w), "its own type on its files");
    }
}
