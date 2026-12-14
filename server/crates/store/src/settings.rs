//! Sources saved from the Settings page, in `CRATARR_DATA_DIR/settings.json`. Once the file holds sources it is the
//! whole truth; until then one Jellyfin source is made from the `JELLYFIN_*` environment variables (first run).
//! Secrets are never sent to the page, and a saved secret is only reused while the fields it is bound to stay the
//! same. See decisions 0004, 0005 and 0009.

use cratarr_domain::ids::AccountId;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::source::{self, Values};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct SourceConfig {
    /// Stable within this install; short, lowercase.
    pub id: String,
    /// Which plugin (`source::KINDS`).
    pub kind: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Its libraries in use, in order (0101 point 1; their roles before, decision 0009).
    #[serde(default)]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Vec<LibrarySetting>"))]
    pub libraries: Libraries,
    #[serde(default)]
    // Each a string or a list of them: what the plugin's fields declare, the rest dropped (`merge`).
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "Record<string, string | Array<string>>"))]
    pub values: Values,
}

fn yes() -> bool {
    true
}

/// Cratarr's own source's value for the own-music folder (0101 point 9): one administrator's setting, a subfolder per
/// account in it.
pub const OWN_MUSIC: &str = "own_music";

/// Cratarr's own source's value for the accounts own music is switched off for (0.17, the owner: "own music per account, on or
/// off"), by name: none of it is theirs, so no Your music and nothing added to it. Absent: on for everyone.
pub const OWN_MUSIC_OFF: &str = "own_music_off";

/// The viewer's own music, as it is named (the owner, 2026-11-04); anyone else's is "<account>'s music".
pub const YOUR_MUSIC: &str = "Your music";

impl SourceConfig {
    /// The own-music folder: Cratarr's own source's, where one is set.
    pub fn own_music(&self) -> Option<std::path::PathBuf> {
        (self.kind == crate::source::CRATARR).then(|| source::text(&self.values, OWN_MUSIC).map(std::path::PathBuf::from)).flatten()
    }

    /// Whether `account` has own music: an own-music folder set, and not switched off for it (`OWN_MUSIC_OFF`).
    pub fn own_music_on(&self, account: &AccountId) -> bool {
        self.own_music().is_some() && !source::list(&self.values, OWN_MUSIC_OFF).iter().any(|a| a == account.as_str())
    }
}

/// A library of a server as Cratarr uses it (0101 point 1: no roles), with its own settings (decision 0034). The list's
/// order is the default: the first main library takes every fallback. A library not in the list is not used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct LibrarySetting {
    /// The server's id of it. For Cratarr's own, its folder's id for life (`folders.home`) as decimal text, "3" (CU17, R2: a path
    /// until 0.17); its key `cratarr/3`.
    pub id: String,
    /// Where a library of Cratarr's own lies (CU17): its folder's path, which Change folder sets; none for another server's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The path the page opened it with (CU17, LI12): a save moves a library only where `path` is not this. From the page only,
    /// never saved.
    #[serde(default, skip_serializing)]
    pub was: Option<String>,
    pub kind: LibraryKind,
    /// An Incoming library's fetcher, whose records come into it (decision 0096: one library per fetcher; [`FETCHERS`]):
    /// "soulseek", Cratarr fetching from Soulseek itself (0.15; the owner, 2026-11-03: its own Incoming library, not
    /// Lidarr's), or "lidarr", where Lidarr's imports land.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "\"lidarr\" | \"soulseek\" | null"))]
    pub fetcher: Option<String>,
    /// An Incoming library's Keep by default (0101 point 2: Incoming's setting), a main library of the list; none: the
    /// first main library. A user's request goes into the requester's own music whatever this says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_to: Option<String>,
    /// Its name as Cratarr shows it (the owner, 2026-11-02: a name of one's own, the folder's until then); none: the
    /// server's (a folder of Cratarr's own: the folder's name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its albums' dot, "#rrggbb"; none: the palette's, in turn (`colour_among`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    /// Its quality limit on the way in (decision 0096's amendment); none: its kind's (`LibraryKind::quality`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<Quality>,
    /// How its files write several values in one tag (GEN-DESIGN §4, OQ-GEN-22: its tag rules, its own since 0.18). Every
    /// library in a saved file holds one: the upgrade gave each a copy of the install's (`load`), and a save gives a new
    /// library the default as it stands then (`fill_tag_rules`). None only on the way in, from a page or a 0.17 file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_rules: Option<cratarr_domain::list_values::Encoding>,
}

impl LibrarySetting {
    /// A library of `kind` with nothing of its own set.
    pub fn new(id: impl Into<String>, kind: LibraryKind) -> Self {
        Self { id: id.into(), path: None, was: None, kind, fetcher: None, keep_to: None, name: None, colour: None, quality: None, tag_rules: None }
    }
}

/// Each library of `sources` without tag rules of its own gets them (OQ-GEN-22): the same library's in `saved` (a page
/// that sent none kept them), else a copy of `default` as it stands now, so a later change of the default leaves it as it
/// was (GEN.63).
pub fn fill_tag_rules(sources: &mut [SourceConfig], saved: &[SourceConfig], default: &cratarr_domain::list_values::Encoding) {
    for s in sources.iter_mut() {
        let before = saved.iter().find(|x| x.id == s.id && x.kind == s.kind);
        for l in s.libraries.0.iter_mut().filter(|l| l.tag_rules.is_none()) {
            let kept = before.and_then(|b| b.libraries.get(&l.id)).and_then(|b| b.tag_rules.clone());
            l.tag_rules = Some(kept.unwrap_or_else(|| default.clone()));
        }
    }
}

/// What a library is (0101 point 1). The settings' list holds main and Incoming libraries; each account's own music
/// comes from the own-music folder (0101 point 9), never from the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub enum LibraryKind {
    /// The household's music: every main library is equal, the first taking every fallback.
    Main,
    /// A fetcher's new music, waiting to be heard and kept.
    Incoming,
    /// An account's own music (0084).
    Own,
}

impl LibraryKind {
    /// The quality limit of a library of this kind without one of its own: a main library's and own music's CD
    /// format (decision 0013's Keep), Incoming's none.
    pub fn quality(self) -> Quality {
        match self {
            LibraryKind::Main | LibraryKind::Own => Quality::Cd,
            LibraryKind::Incoming => Quality::None,
        }
    }

    /// As the page says it.
    pub fn as_str(self) -> &'static str {
        match self {
            LibraryKind::Main => "main",
            LibraryKind::Incoming => "incoming",
            LibraryKind::Own => "own",
        }
    }
}

/// A server's libraries in use, in order (0101 point 1). A file from before 0.16 holds their roles instead (decision
/// 0009: Music's ids, Incoming's, and each library's settings by id), read as the list (`Roles::listed`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Libraries(pub Vec<LibrarySetting>);

impl<'de> Deserialize<'de> for Libraries {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Kept {
            List(Vec<LibrarySetting>),
            Roles(Roles),
        }
        Ok(match Kept::deserialize(d)? {
            Kept::List(list) => Libraries(list),
            Kept::Roles(roles) => roles.listed(),
        })
    }
}

/// A server's libraries as files before 0.16 kept them: their roles, and each one's settings by id.
#[derive(Debug, Default, Deserialize)]
struct Roles {
    #[serde(default)]
    music: Vec<String>,
    /// Version 2 files hold one id or none here.
    #[serde(default, deserialize_with = "one_or_many")]
    incoming: Vec<String>,
    #[serde(default)]
    policies: std::collections::BTreeMap<String, LibraryPolicy>,
}

/// A library's settings as files before 0.16 kept them ("format" before the quality limit, 0.14).
#[derive(Debug, Clone, Default, Deserialize)]
struct LibraryPolicy {
    #[serde(default, alias = "format")]
    quality: Option<Quality>,
    #[serde(default)]
    colour: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    fetcher: Option<String>,
}

impl Roles {
    /// As 0.16's list: Music's libraries first, in their order, then Incoming's, each with its settings (a fetcher only
    /// an Incoming library's). One in both is Music's; one in neither is not used, and its settings go.
    fn listed(&self) -> Libraries {
        let mut out: Vec<LibrarySetting> = Vec::new();
        for (ids, kind) in [(&self.music, LibraryKind::Main), (&self.incoming, LibraryKind::Incoming)] {
            for id in ids.iter().filter(|id| !id.trim().is_empty()) {
                if out.iter().any(|l| &l.id == id) {
                    continue;
                }
                let p = self.policies.get(id).cloned().unwrap_or_default();
                let fetcher = p.fetcher.filter(|_| kind == LibraryKind::Incoming);
                out.push(LibrarySetting { fetcher, name: p.name, colour: p.colour, quality: p.quality, ..LibrarySetting::new(id.clone(), kind) });
            }
        }
        Libraries(out)
    }

    /// The libraries with settings of their own but in no role: not used, so left out of the list.
    fn unused(&self) -> impl Iterator<Item = &str> {
        self.policies.keys().filter(|l| !self.music.contains(l) && !self.incoming.contains(l)).map(String::as_str)
    }
}

/// The fetchers a library may be fetched into by (decision 0099's amendment, the owner 2026-11-03: siblings).
pub const FETCHERS: [&str; 2] = ["lidarr", "soulseek"];

/// A library's quality limit (decision 0096's amendment, the owner, 2026-11-02: in place of the format): lossless files
/// above it become FLAC at it as they move in or are kept into it; lossy files and those within it move as they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub enum Quality {
    /// No limit: the files move as they are ("as_is", the format before the limit).
    #[serde(alias = "as_is")]
    None,
    /// Up to 24-bit/96 kHz.
    Hr96,
    /// Up to 24-bit/48 kHz.
    Hr48,
    /// CD format, 16-bit/44.1 kHz (decision 0013's Keep).
    Cd,
}

impl Quality {
    /// The bits and rate files are converted down to; none for no limit.
    pub fn limit(self) -> Option<cratarr_media::convert::Limit> {
        use cratarr_media::convert::Limit;
        match self {
            Quality::None => None,
            Quality::Hr96 => Some(Limit { bits: 24, rate: 96_000 }),
            Quality::Hr48 => Some(Limit { bits: 24, rate: 48_000 }),
            Quality::Cd => Some(cratarr_media::convert::CD),
        }
    }
}

/// The colours a library other than the primary gets until one is chosen, in turn.
pub const PALETTE: [&str; 6] = ["#e0a23a", "#5b8def", "#d4567f", "#3fae9a", "#9a6fdc", "#c8743c"];

impl Libraries {
    /// One of the list.
    pub fn get(&self, id: &str) -> Option<&LibrarySetting> {
        self.0.iter().find(|l| l.id == id)
    }

    /// The ids of those of `kind`, in the list's order.
    pub fn of(&self, kind: LibraryKind) -> impl Iterator<Item = &str> {
        self.0.iter().filter(move |l| l.kind == kind).map(|l| l.id.as_str())
    }

    /// The quality limit a move into `library` follows: its own, else its kind's; none for a library not listed.
    pub fn quality_of(&self, library: &str) -> Quality {
        self.get(library).map_or(Quality::None, |l| l.quality.unwrap_or(l.kind.quality()))
    }

    /// The dot of `library`'s albums (`colour_among`).
    pub fn colour_of(&self, library: &str) -> Option<String> {
        colour_among(self.0.iter().map(|l| (l.id.as_str(), l.kind)), library, self.get(library).and_then(|l| l.colour.as_deref()))
    }

    /// `library`'s own name, if one was given (`placement::place` names it so wherever it shows).
    pub fn name_of(&self, library: &str) -> Option<String> {
        self.get(library).and_then(|l| l.name.clone())
    }

    /// The Incoming library `fetcher` fetches into.
    pub fn fetched_by(&self, fetcher: &str) -> Option<&str> {
        self.0.iter().find(|l| l.kind == LibraryKind::Incoming && l.fetcher.as_deref() == Some(fetcher)).map(|l| l.id.as_str())
    }
}

/// The dot of `library`'s albums among the libraries in use (`used`: in order, with their kinds; 0101 point 1: every
/// library has one, the page showing it while the viewer has two or more on): its own colour (`own`), else the
/// palette's in turn, Incoming's first (as before 0.16), then the main libraries', then own music's. None for a library
/// not in use.
pub fn colour_among<'a>(used: impl Iterator<Item = (&'a str, LibraryKind)>, library: &str, own: Option<&str>) -> Option<String> {
    let rank = |k: LibraryKind| match k {
        LibraryKind::Incoming => 0,
        LibraryKind::Main => 1,
        LibraryKind::Own => 2,
    };
    let mut order: Vec<(&str, LibraryKind)> = used.collect();
    order.sort_by_key(|(_, k)| rank(*k));
    let i = order.iter().position(|(id, _)| *id == library)?;
    Some(own.map_or_else(|| PALETTE[i % PALETTE.len()].to_string(), str::to_string))
}

/// The most a library's name holds.
pub const NAME_MOST: usize = 80;

/// "#rrggbb", lower case.
pub fn valid_colour(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

fn one_or_many<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    Ok(match Option::<OneOrMany>::deserialize(d)? {
        None => Vec::new(),
        Some(OneOrMany::One(id)) => vec![id],
        Some(OneOrMany::Many(ids)) => ids,
    })
}

/// The file as written since 0.18 (version 5: each library its own tag rules, OQ-GEN-22), 0.16's (version 4) before. Version
/// 2 files may still hold a `folders` list (before decision 0009), which is ignored; before version 4 a source's libraries
/// are their roles (`Libraries`).
#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    sources: Vec<SourceConfig>,
    #[serde(default)]
    music_folder: Option<String>,
    #[serde(default)]
    tag_rules: cratarr_domain::list_values::Rules,
    #[serde(default)]
    lidarr: Option<LidarrConfig>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    lidarr_removed: bool,
    #[serde(default = "default_trash_days")]
    trash_days: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    naming: Option<String>,
}

/// How long a deleted album can still be brought back, until Settings says otherwise.
pub const DEFAULT_KEEP_DAYS: u32 = 14;

fn default_trash_days() -> u32 {
    DEFAULT_KEEP_DAYS
}

/// Lidarr, which Incoming asks to stop fetching an album it deleted. Optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct LidarrConfig {
    pub url: String,
    /// Secret: never sent to the page; reused only while the address stays the same.
    #[serde(default)]
    pub api_key: String,
    /// Switched on (the owner, 2026-10-24: every connection has its switch); off, Cratarr does not use it.
    #[serde(default = "switched_on")]
    // A draft from the page may leave it out: switched on.
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<bool>", optional))]
    pub enabled: bool,
    /// What Discover's Want adds an album with, as Seerr asks of each server (the owner, 2026-10-24): Lidarr's
    /// quality and metadata profiles and its root folder (which decides where it lands: Incoming's). None: as the
    /// artists Lidarr has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality_profile: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_profile: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_folder: Option<String>,
}

fn switched_on() -> bool {
    true
}

/// Everything the Settings page saves.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub sources: Vec<SourceConfig>,
    /// Where the Music libraries were last found, as Cratarr sees it: used until the servers answer.
    pub music_folder: Option<String>,
    /// How tag values are split when read (decision 0008).
    pub tag_rules: cratarr_domain::list_values::Rules,
    pub lidarr: Option<LidarrConfig>,
    /// The environment holds a Lidarr, and Settings said none: it stays out at the next start (`lidarr_at_start`).
    pub lidarr_removed: bool,
    /// How long albums deleted from Incoming stay in the trash.
    pub trash_days: u32,
    /// How Keep and Replace name albums in Music (decision 0013), as a template string. `None`: the one the library
    /// already follows.
    pub naming: Option<String>,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            sources: Vec::new(),
            music_folder: None,
            tag_rules: Default::default(),
            lidarr: None,
            lidarr_removed: false,
            trash_days: default_trash_days(),
            naming: None,
        }
    }
}

/// Cratarr's folders, as found behind the libraries in use (decision 0009).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Folders {
    /// The first main library's folder (0101 point 1: the list's first takes every fallback): playlists' lines are made
    /// from it (the catalogue's folder 0).
    pub music: Option<String>,
    /// The other main libraries' folders, in the list's order (0101 point 1: main libraries are equal).
    pub more_main: Vec<String>,
    /// Each account's own music (0101 point 9).
    pub own: Vec<String>,
    /// Where the Incoming libraries' files are, when Cratarr can see them.
    pub incoming: Vec<String>,
}

impl Folders {
    /// The main libraries' first, in order, then own music's and Incoming's: the catalogue's folders.
    pub fn all(&self) -> Vec<String> {
        self.music.iter().chain(&self.more_main).chain(&self.own).chain(&self.incoming).cloned().collect()
    }
}

/// Where the sources came from, shown on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "SettingsOrigin"))]
#[cfg_attr(test, ts(export))]
pub enum Origin {
    File,
    Env,
}

/// What was saved; `None` when nothing was saved yet. The first format (a flat map of environment-variable names,
/// decision 0004) is read as the Jellyfin source it described.
pub fn load(path: &Path, env: &dyn Fn(&str) -> Option<String>) -> Result<Option<Saved>> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    let json: serde_json::Value = serde_json::from_str(&text).with_context(|| format!("{} is not JSON", path.display()))?;
    if json.get("version").is_some() {
        let mut f: File = serde_json::from_value(json).with_context(|| format!("{} has an unexpected shape", path.display()))?;
        // 0.18's step (GEN.62): each library a copy of the install's one set, which stays the default, the aliases with it.
        // Nothing reads differently by it; read again, there is nothing left to copy.
        fill_tag_rules(&mut f.sources, &[], &f.tag_rules.encoding);
        return Ok(Some(Saved {
            sources: f.sources,
            music_folder: f.music_folder,
            tag_rules: f.tag_rules,
            lidarr: f.lidarr,
            lidarr_removed: f.lidarr_removed,
            trash_days: f.trash_days,
            naming: f.naming,
        }));
    }
    let flat: std::collections::BTreeMap<String, String> =
        serde_json::from_value(json).with_context(|| format!("{} is neither a source list nor the older flat format", path.display()))?;
    Ok(Some(Saved { sources: from_env(&|k: &str| flat.get(k).cloned().or_else(|| env(k))), ..Saved::default() }))
}

/// A file from before 0.16 (version 4), its sources' library roles as 0.16's list: the migration report's "libraries"
/// part (decision 0101, rehearsed on staging, compared with production's copy), what the roles held and the list they
/// become, and the settings of libraries in no role (left out). None when the file holds the list already, or none of
/// the roles (the flat format).
pub fn libraries_migration(path: &Path) -> Result<Option<serde_json::Value>> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    let json: serde_json::Value = serde_json::from_str(&text).with_context(|| format!("{} is not JSON", path.display()))?;
    if json.get("version").and_then(serde_json::Value::as_u64).is_none_or(|v| v >= 4) {
        return Ok(None);
    }
    let (mut roles, mut settings, mut listed) = (0usize, 0usize, 0usize);
    let mut left_out: Vec<String> = Vec::new();
    let mut sources = serde_json::Map::new();
    for s in json.get("sources").and_then(serde_json::Value::as_array).into_iter().flatten() {
        let id = s.get("id").and_then(serde_json::Value::as_str).unwrap_or_default();
        let r: Roles = match s.get("libraries") {
            Some(l) if !l.is_null() => serde_json::from_value(l.clone()).with_context(|| format!("{id}: its libraries have an unexpected shape"))?,
            _ => Roles::default(),
        };
        roles += r.music.len() + r.incoming.len();
        settings += r.policies.len();
        left_out.extend(r.unused().map(|l| format!("{id}/{l}")));
        let list = r.listed();
        listed += list.0.len();
        sources.insert(id.to_string(), serde_json::json!({ "main": list.of(LibraryKind::Main).count(), "incoming": list.of(LibraryKind::Incoming).count() }));
    }
    Ok(Some(serde_json::json!({
        "tables": [
            { "name": "settings: library roles (Music and Incoming ids)", "before": roles, "after": 0 },
            { "name": "settings: library settings by id", "before": settings, "after": 0 },
            { "name": "settings: libraries (the list)", "before": 0, "after": listed },
        ],
        "unmatched": [{ "what": "settings of libraries in no role (left out)", "count": left_out.len(), "sample": left_out.iter().take(10).collect::<Vec<_>>() }],
        "sources": sources,
    })))
}

/// The file's version as written now (`File`): 6, each library of Cratarr's own by its folder's id for life with its path (CU17,
/// R1); 5 was lane C's dev data alone (each library its own tag rules), 4 is 0.17's.
pub const VERSION: u32 = 6;

/// The first version whose libraries each hold their own tag rules (GEN.62's copy is for a file older than this, R1).
pub const OWN_TAG_RULES: u32 = 5;

/// A file from before 0.18 (version 4 and older), its libraries each given a copy of the install's tag rules (OQ-GEN-22,
/// GEN.62): the migration report's "tag rules" part, how many libraries got one, and the encoding they and the default hold.
/// None when the file holds them already (version 5 and later, R1: pinned to 5, not to `VERSION`), or no list (the flat format).
pub fn tag_rules_migration(path: &Path) -> Result<Option<serde_json::Value>> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    let json: serde_json::Value = serde_json::from_str(&text).with_context(|| format!("{} is not JSON", path.display()))?;
    if json.get("version").and_then(serde_json::Value::as_u64).is_none_or(|v| v >= u64::from(OWN_TAG_RULES)) {
        return Ok(None);
    }
    let f: File = serde_json::from_value(json).with_context(|| format!("{} has an unexpected shape", path.display()))?;
    let libraries: usize = f.sources.iter().map(|s| s.libraries.0.iter().filter(|l| l.tag_rules.is_none()).count()).sum();
    Ok(Some(serde_json::json!({
        "tables": [{ "name": "settings: libraries with tag rules of their own", "before": 0, "after": libraries }],
        "unmatched": [],
        "copied": f.tag_rules.encoding,
    })))
}

/// Write atomically (temporary file, then rename), readable by the owner only: it holds secrets.
pub fn save(path: &Path, saved: &Saved) -> Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("json.tmp");
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp).with_context(|| format!("cannot write {}", tmp.display()))?;
    let body = File {
        version: VERSION,
        sources: saved.sources.clone(),
        music_folder: saved.music_folder.clone(),
        tag_rules: saved.tag_rules.clone(),
        lidarr: saved.lidarr.clone(),
        lidarr_removed: saved.lidarr_removed,
        trash_days: saved.trash_days,
        naming: saved.naming.clone(),
    };
    f.write_all(serde_json::to_string_pretty(&body)?.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path).with_context(|| format!("cannot replace {}", path.display()))
}

/// First run: one Jellyfin source from `JELLYFIN_URL`, `JELLYFIN_API_KEY` and the optional `CRATARR_PLAYER_CLIENT`;
/// nothing when `JELLYFIN_URL` is unset.
pub fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Vec<SourceConfig> {
    let get = |k: &str| env(k).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let Some(url) = get("JELLYFIN_URL") else { return Vec::new() };
    let mut values = Values::new();
    values.insert("url".into(), url.into());
    for (key, var) in [("api_key", "JELLYFIN_API_KEY"), ("player", "CRATARR_PLAYER_CLIENT")] {
        if let Some(v) = get(var) {
            values.insert(key.into(), v.into());
        }
    }
    vec![SourceConfig { id: "jellyfin".into(), kind: "jellyfin".into(), enabled: true, libraries: Libraries::default(), values }]
}

/// Lidarr from `LIDARR_URL` and `LIDARR_API_KEY` (until one is saved); nothing unless both are set.
pub fn lidarr_from_env(env: &dyn Fn(&str) -> Option<String>) -> Option<LidarrConfig> {
    let get = |k: &str| env(k).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    Some(LidarrConfig { url: get("LIDARR_URL")?, api_key: get("LIDARR_API_KEY")?, enabled: true, ..Default::default() })
}

/// The Lidarr a start goes by: the one saved, else the environment's, unless Settings took that out. A blank address saves as none,
/// so without this word the environment would undo it at every start.
pub fn lidarr_at_start(saved: &Saved, env: &dyn Fn(&str) -> Option<String>) -> Option<LidarrConfig> {
    saved.lidarr.clone().or_else(|| if saved.lidarr_removed { None } else { lidarr_from_env(env) })
}

/// Whether what a save leaves of Lidarr is the environment's taken out: none, where the environment holds one.
pub fn lidarr_removed(saved: Option<&LidarrConfig>, env: &dyn Fn(&str) -> Option<String>) -> bool {
    saved.is_none() && lidarr_from_env(env).is_some()
}

/// Check the Lidarr from the page against the saved one: a blank address removes it; a blank key keeps the saved
/// key while the address stays the same (the rule of `merge`).
pub fn merge_lidarr(saved: Option<&LidarrConfig>, draft: LidarrConfig) -> Result<Option<LidarrConfig>, ChangeError> {
    let url = draft.url.trim().trim_end_matches('/').to_string();
    if url.is_empty() {
        return Ok(None);
    }
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err(ChangeError::Invalid("Lidarr: the address must start with http:// or https://".into()));
    }
    let key = draft.api_key.trim().to_string();
    let with = LidarrConfig { enabled: draft.enabled, quality_profile: draft.quality_profile, metadata_profile: draft.metadata_profile, root_folder: draft.root_folder.clone(), ..Default::default() };
    if !key.is_empty() {
        return Ok(Some(LidarrConfig { url, api_key: key, ..with }));
    }
    match saved.filter(|s| !s.api_key.is_empty()) {
        Some(s) if s.url == url => Ok(Some(LidarrConfig { url, api_key: s.api_key.clone(), ..with })),
        Some(_) => Err(ChangeError::SecretNeeded { name: "Lidarr".into(), field: "address".into(), secret: "API key".into() }),
        None => Err(ChangeError::Invalid("Lidarr: the API key is required".into())),
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ChangeError {
    /// Otherwise anyone who can open the page could point a source somewhere new and receive the stored secret.
    #[error("{name}: a new {field} needs the {secret} entered again")]
    SecretNeeded { name: String, field: String, secret: String },
    #[error("{0}")]
    Invalid(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |k| m.get(k).cloned()
    }

    fn list(entries: &[(&str, LibraryKind)]) -> Libraries {
        Libraries(entries.iter().map(|(id, k)| LibrarySetting::new(*id, *k)).collect())
    }

    /// As a file read holds them: each library with tag rules of its own (here the default's, as the step copies them).
    fn read_list(entries: &[(&str, LibraryKind)]) -> Libraries {
        Libraries(list(entries).0.into_iter().map(|l| LibrarySetting { tag_rules: Some(Default::default()), ..l }).collect())
    }

    #[test]
    fn a_library_follows_its_kind_until_it_has_its_own_settings() {
        let mut r = list(&[("m", LibraryKind::Main), ("i1", LibraryKind::Incoming), ("i2", LibraryKind::Incoming)]);
        assert_eq!(r.quality_of("m"), Quality::Cd);
        assert_eq!(r.quality_of("i1"), Quality::None);
        assert_eq!(r.quality_of("unused"), Quality::None);
        assert_eq!(r.colour_of("m").as_deref(), Some(PALETTE[2]), "a main library has one too, after Incoming's");
        assert_eq!(r.colour_of("i1").as_deref(), Some(PALETTE[0]));
        assert_eq!(r.colour_of("i2").as_deref(), Some(PALETTE[1]));
        assert_eq!(r.colour_of("unused"), None);
        r.0[1].quality = Some(Quality::Hr48);
        r.0[1].colour = Some("#112233".into());
        assert_eq!(r.quality_of("i1"), Quality::Hr48);
        assert_eq!(r.colour_of("i1").as_deref(), Some("#112233"));
        // As saved: only what was set, in the list's order.
        assert_eq!(
            serde_json::to_value(&r).unwrap(),
            serde_json::json!([{ "id": "m", "kind": "main" }, { "id": "i1", "kind": "incoming", "colour": "#112233", "quality": "hr48" }, { "id": "i2", "kind": "incoming" }])
        );
        // Own music after the main libraries, in the palette's turn.
        let used = [("m", LibraryKind::Main), ("o", LibraryKind::Own), ("i", LibraryKind::Incoming)];
        assert_eq!(colour_among(used.into_iter(), "o", None).as_deref(), Some(PALETTE[2]));
        assert_eq!(LibraryKind::Own.quality(), Quality::Cd);
    }

    #[test]
    fn a_format_saved_before_the_quality_limit_reads_as_its_limit() {
        let read = |v: serde_json::Value| serde_json::from_value::<LibraryPolicy>(v).unwrap().quality;
        assert_eq!(read(serde_json::json!({ "format": "cd" })), Some(Quality::Cd));
        assert_eq!(read(serde_json::json!({ "format": "as_is" })), Some(Quality::None));
        assert_eq!(read(serde_json::json!({ "quality": "hr96" })), Some(Quality::Hr96));
        assert_eq!(read(serde_json::json!({ "quality": "none" })), Some(Quality::None));
        // Written only as the limit.
        let l = LibrarySetting { quality: Some(Quality::None), ..LibrarySetting::new("m", LibraryKind::Main) };
        assert_eq!(serde_json::to_value(&l).unwrap(), serde_json::json!({ "id": "m", "kind": "main", "quality": "none" }));
        assert_eq!(Quality::None.limit(), None);
        assert_eq!(Quality::Hr96.limit().map(|l| (l.bits, l.rate)), Some((24, 96_000)));
        assert_eq!(Quality::Cd.limit(), Some(cratarr_media::convert::CD));
    }

    fn jf(id: &str, url: &str, key: Option<&str>) -> SourceConfig {
        let mut values = Values::new();
        values.insert("url".into(), url.into());
        values.insert("player".into(), "Finamp".into());
        if let Some(k) = key {
            values.insert("api_key".into(), k.into());
        }
        SourceConfig { id: id.into(), kind: "jellyfin".into(), enabled: true, libraries: Libraries::default(), values }
    }

    #[test]
    fn the_environment_gives_one_jellyfin_source() {
        let env = env_of(&[("JELLYFIN_URL", "http://jf:8096"), ("JELLYFIN_API_KEY", "k"), ("JELLYFIN_USER_ID", "u"), ("CRATARR_PLAYER_CLIENT", "Finamp")]);
        let s = from_env(&env);
        assert_eq!(s.len(), 1);
        assert_eq!(source::text(&s[0].values, "api_key"), Some("k"));
        assert_eq!(source::text(&s[0].values, "player"), Some("Finamp"));
        assert_eq!(source::text(&s[0].values, "user"), None, "JELLYFIN_USER_ID is no longer read");
        assert!(from_env(&env_of(&[])).is_empty());
    }

    /// Settings' word stands: a Lidarr removed there stays removed at every start, however the environment reads, and one saved
    /// afterwards counts as any other. The environment holding none says nothing of a later one.
    #[test]
    fn a_lidarr_removed_in_settings_stays_removed_whatever_the_environment_says() {
        let env = env_of(&[("LIDARR_URL", "http://lidarr:8686"), ("LIDARR_API_KEY", "k")]);
        let none = env_of(&[]);
        let d = std::env::temp_dir().join(format!("cratarr-lidarr-removed-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("settings.json");
        assert!(lidarr_at_start(&Saved::default(), &env).is_some(), "the environment's, until Settings says");
        let removed = Saved { lidarr_removed: lidarr_removed(None, &env), ..Saved::default() };
        save(&file, &removed).unwrap();
        let read = load(&file, &env).unwrap().unwrap();
        assert!(read.lidarr_removed && lidarr_at_start(&read, &env).is_none(), "taken out, across a restart");
        let saved = LidarrConfig { url: "http://other:8686".into(), api_key: "k2".into(), enabled: true, ..Default::default() };
        assert!(!lidarr_removed(Some(&saved), &env), "one saved takes the mark away");
        assert!(!lidarr_removed(None, &none), "a save with nothing to take out marks nothing");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn lidarr_keeps_its_key_only_for_the_same_address() {
        let saved = LidarrConfig { url: "http://lidarr:8686".into(), api_key: "k".into(), enabled: true, ..Default::default() };
        let draft = |url: &str, key: &str| LidarrConfig { url: url.into(), api_key: key.into(), enabled: true, ..Default::default() };
        assert_eq!(merge_lidarr(Some(&saved), draft("http://lidarr:8686/", "")).unwrap(), Some(saved.clone()));
        assert!(matches!(merge_lidarr(Some(&saved), draft("http://evil:8686", "")), Err(ChangeError::SecretNeeded { .. })));
        assert_eq!(merge_lidarr(Some(&saved), draft("http://new:8686", "k2")).unwrap().unwrap().api_key, "k2");
        assert_eq!(merge_lidarr(Some(&saved), draft(" ", "")).unwrap(), None, "a blank address removes it");
        assert!(merge_lidarr(None, draft("http://lidarr:8686", "")).is_err(), "a new one needs its key");
        assert!(merge_lidarr(None, draft("lidarr:8686", "k")).is_err());
        let env = env_of(&[("LIDARR_URL", "http://lidarr:8686"), ("LIDARR_API_KEY", "k")]);
        assert_eq!(lidarr_from_env(&env), Some(saved));
        assert_eq!(lidarr_from_env(&env_of(&[("LIDARR_URL", "http://lidarr:8686")])), None);
    }

    fn dir() -> std::path::PathBuf {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let d = std::env::temp_dir().join(format!("cratarr-settings-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_file_round_trips_owner_only() {
        let d = dir();
        let path = d.join("settings.json");
        let none = env_of(&[]);
        assert_eq!(load(&path, &none).unwrap(), None);
        let s = vec![jf("jellyfin", "http://jf:8096", Some("k"))];
        let mut s = s;
        s[0].libraries = read_list(&[("m", LibraryKind::Main), ("i1", LibraryKind::Incoming), ("i2", LibraryKind::Incoming)]);
        let lidarr = Some(LidarrConfig { url: "http://lidarr:8686".into(), api_key: "k".into(), enabled: true, ..Default::default() });
        let saved = Saved {
            sources: s,
            music_folder: Some("/music".into()),
            tag_rules: Default::default(),
            lidarr,
            lidarr_removed: false,
            trash_days: 30,
            naming: Some(cratarr_core::naming::DEFAULT.into()),
        };
        save(&path, &saved).unwrap();
        assert_eq!(load(&path, &none).unwrap(), Some(saved));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert!(!d.join("settings.json.tmp").exists());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_file_before_0_16_reads_its_roles_as_the_list_and_says_so() {
        let d = dir();
        let path = d.join("settings.json");
        std::fs::write(
            &path,
            r##"{"version":3,"sources":[{"id":"cratarr","kind":"cratarr","libraries":{"music":["/b","/a"],"incoming":["/in","/a"],"policies":{"/in":{"format":"cd","fetcher":"lidarr","colour":"#112233"},"/a":{"name":"Vinyl","fetcher":"soulseek"},"/gone":{"name":"Old"}}},"values":{"folders":["/a","/b","/in"]}}]}"##,
        )
        .unwrap();
        let report = libraries_migration(&path).unwrap().expect("a file before 0.16");
        let s = load(&path, &env_of(&[])).unwrap().unwrap();
        // Each with the install's tag rules too, read as 0.18's step copies them (GEN.62).
        let main = |id: &str| LibrarySetting { tag_rules: Some(Default::default()), ..LibrarySetting::new(id, LibraryKind::Main) };
        assert_eq!(
            s.sources[0].libraries.0,
            [
                main("/b"),
                // In both: Music's, and a fetcher only an Incoming library's.
                LibrarySetting { name: Some("Vinyl".into()), ..main("/a") },
                LibrarySetting { kind: LibraryKind::Incoming, fetcher: Some("lidarr".into()), colour: Some("#112233".into()), quality: Some(Quality::Cd), ..main("/in") },
            ],
            "Music's first in their order, then Incoming's"
        );
        assert_eq!((report["tables"][0]["before"].as_u64(), report["tables"][1]["before"].as_u64(), report["tables"][2]["after"].as_u64()), (Some(4), Some(3), Some(3)));
        assert_eq!(report["unmatched"][0]["sample"], serde_json::json!(["cratarr//gone"]), "the settings of a library in no role");
        assert_eq!(report["sources"]["cratarr"], serde_json::json!({ "main": 2, "incoming": 1 }));
        // Saved again it is 0.16's: nothing more to report, and it reads back the same.
        save(&path, &s).unwrap();
        assert_eq!(libraries_migration(&path).unwrap(), None);
        assert_eq!(load(&path, &env_of(&[])).unwrap().unwrap(), s);
        // A version 2 file: one Incoming id or none.
        std::fs::write(
            &path,
            r#"{"version":2,"sources":[{"id":"jellyfin","kind":"jellyfin","libraries":{"music":["a"],"incoming":"b"},"values":{"url":"http://jf"}},{"id":"other","kind":"jellyfin","libraries":{"music":[],"incoming":null}}],"folders":["/x"]}"#,
        )
        .unwrap();
        let s = load(&path, &env_of(&[])).unwrap().unwrap();
        assert_eq!(s.sources[0].libraries, read_list(&[("a", LibraryKind::Main), ("b", LibraryKind::Incoming)]));
        assert_eq!(s.sources[1].libraries, Libraries::default());
        assert_eq!(s.music_folder, None);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn the_older_flat_file_still_loads() {
        let d = dir();
        let path = d.join("settings.json");
        std::fs::write(&path, r#"{"CRATARR_PLAYER_CLIENT":"Kodi","CRATARR_MUSIC_PREFIXES":"/x"}"#).unwrap();
        let env = env_of(&[("JELLYFIN_URL", "http://jf:8096"), ("JELLYFIN_API_KEY", "k")]);
        let s = load(&path, &env).unwrap().unwrap().sources;
        assert_eq!(s.len(), 1);
        assert_eq!(source::text(&s[0].values, "player"), Some("Kodi"));
        assert_eq!(source::text(&s[0].values, "api_key"), Some("k"));
        std::fs::remove_dir_all(&d).ok();
    }
}
