//! The library (decision 0011): the servers in use and where their music lies, the folders behind the libraries in
//! use, the Music folder's playlist store and the catalogue. The other services read it; changes to the servers go
//! through `switch_to`, one at a time.

use cratarr_domain::ids::FolderKey;
use cratarr_domain::ids::AccountId;
use cratarr_core::run::Blocking;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};

use cratarr_core::naming::Template;
use serde::Serialize;
use tokio::sync::Mutex;

use cratarr_store::app::error::ToggleError;
use super::first_start::FirstStart;
use cratarr_store::catalogue::Catalogue;
use cratarr_store::{placement, placement::Placement};
use cratarr_store::playlists::Store;
use cratarr_store::{
    settings::Folders, settings::Libraries, settings::LibraryKind, settings::LibrarySetting, settings::Quality,
    settings::SourceConfig,
};
use crate::source;
use cratarr_store::source::Source;

/// One enabled source, for the page's source picker.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct SourceTab {
    pub id: String,
    pub label: String,
    pub playing: bool,
}

pub fn epoch_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn label_of(cfg: &SourceConfig) -> String {
    source::kind(&cfg.kind).map_or_else(|| cfg.kind.clone(), |k| k.label.to_string())
}

/// The catalogue's folders: the Music folder first (id 0), then the incoming ones.
fn catalogue_folders(folders: &Folders) -> Vec<PathBuf> {
    folders.all().into_iter().map(PathBuf::from).collect()
}

/// The folders mounted into the container, without the data folder.
fn mounted(data_dir: Option<&str>) -> Vec<String> {
    cratarr_core::mounts::list(&data_dir.into_iter().collect::<Vec<_>>())
}

/// Every folder a server's music is looked for in: the mounted ones, and the Music folder in use (which need not be a
/// mount point of its own).
fn place_folders(data_dir: Option<&str>, music: Option<&str>) -> Vec<String> {
    let mut out = mounted(data_dir);
    if let Some(m) = music {
        if !out.iter().any(|f| f == m) {
            out.push(m.to_string());
        }
    }
    out
}

/// Where the libraries in use keep their files, as Cratarr sees them (decision 0009). The Music folder is the first
/// one a Music library was found in; `last_music` stands in while no server has answered (or none has a Music
/// library yet).
pub(super) fn derive_folders(live: &[Arc<Active>], last_music: Option<&str>) -> Folders {
    let found = |a: &Active, ids: &[String]| -> Vec<String> {
        ids.iter()
            .filter_map(|id| a.placement.libraries.iter().find(|l| &l.id == id))
            .flat_map(|l| l.folders.clone())
            .collect()
    };
    let up: Vec<&Arc<Active>> = live.iter().filter(|a| a.source.is_some()).collect();
    let main = up.iter().flat_map(|a| found(a, &a.main())).collect();
    let own = up.iter().flat_map(|a| found(a, &a.of(LibraryKind::Own))).collect();
    let incoming = up.iter().flat_map(|a| found(a, &a.incoming())).collect();
    folders_of(main, own, incoming, last_music)
}

/// The catalogue's folders from the main and Incoming libraries' (0101 point 1: several main libraries, equal, the
/// first taking every fallback; `last_music` stands in while none has answered): each folder once, a main library's
/// never again as Incoming's.
fn folders_of(main: Vec<String>, own: Vec<String>, incoming: Vec<String>, last_music: Option<&str>) -> Folders {
    let mut seen = std::collections::HashSet::new();
    let main: Vec<String> = main.into_iter().filter(|f| seen.insert(f.clone())).collect();
    let music = main.first().cloned().or_else(|| last_music.map(str::to_string));
    let more_main: Vec<String> = main.into_iter().filter(|f| Some(f) != music.as_ref()).collect();
    let own: Vec<String> = own.into_iter().filter(|f| seen.insert(f.clone())).collect();
    let mut incoming: Vec<String> = incoming.into_iter().filter(|f| Some(f) != music.as_ref() && !more_main.contains(f) && !own.contains(f)).collect();
    incoming.sort();
    incoming.dedup();
    Folders { music, more_main, own, incoming }
}

/// The folders a server's libraries switched off leave out (decision 0024, amended 2026-10-23: a crate draws from
/// every library switched on). `without`: `source/library` keys, as the page's library switches keep them; only this
/// server's count. A folder is left out when every library of the server in use that keeps files there (as
/// `derive_folders` finds them) is switched off; a folder none of them keeps stays.
pub fn folders_switched_off(a: &Active, without: &[String]) -> Vec<String> {
    let off = |library: &str| without.iter().any(|k| k.strip_prefix(a.cfg.id.as_str()).and_then(|r| r.strip_prefix('/')) == Some(library));
    let (mut on, mut out) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    for l in a.libraries().iter().filter_map(|u| a.placement.libraries.iter().find(|l| l.id == u.id)) {
        let side = if off(&l.id) { &mut out } else { &mut on };
        side.extend(l.folders.iter().cloned());
    }
    out.into_iter().filter(|f| !on.contains(f)).collect()
}

/// Each catalogue folder's tag rules (GEN-DESIGN §4, OQ-GEN-22): `libraries` are the settings' libraries, each with its
/// encoding and its folders as its server places them (as `folders_switched_off` finds a library's folders), and a folder
/// one of them holds reads by its encoding, the first listed where two hold it. A folder none holds (own music, a library
/// since removed) reads by the install's default, and every folder by the install's aliases.
pub fn folder_rules_of<'a>(
    install: cratarr_domain::list_values::Rules,
    libraries: impl IntoIterator<Item = (&'a cratarr_domain::list_values::Encoding, &'a [String])>,
    in_use: &cratarr_store::catalogue::InUse,
) -> cratarr_store::catalogue::FolderRules {
    let mut folders = std::collections::BTreeMap::new();
    for (encoding, paths) in libraries {
        for id in paths.iter().filter_map(|p| in_use.id_of(Path::new(p))) {
            folders.entry(id.number()).or_insert_with(|| encoding.clone());
        }
    }
    cratarr_store::catalogue::FolderRules::new(install, folders)
}

/// A configured source and, when it is enabled and its settings work, the connection and where its music lies.
pub struct Active {
    pub cfg: SourceConfig,
    pub source: Option<Arc<dyn Source>>,
    pub placement: Placement,
    pub error: Option<String>,
}

/// A library in use (0101 point 1), as every reader takes it (`Active::libraries`). `owner`: own music's account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Used {
    pub id: String,
    pub kind: LibraryKind,
    pub owner: Option<String>,
}

impl Active {
    /// The libraries in use, in order: the settings' list, then (Cratarr's own source) each account's own music (0101
    /// point 9, from the own-music folder). What a library is, every reader asks here, never the list itself.
    pub fn libraries(&self) -> Vec<Used> {
        let mut used: Vec<Used> = self.cfg.libraries.0.iter().map(|l| Used { id: l.id.clone(), kind: l.kind, owner: None }).collect();
        if let Some(own) = self.cfg.own_music() {
            // By its folder's path, never its id (CU17): the folder's name is its account's.
            let at = |l: &cratarr_store::placement::PlacedLibrary| l.paths.first().or(l.folders.first()).map(|p| std::path::PathBuf::from(p.trim_end_matches('/')));
            for (l, p) in self.placement.libraries.iter().filter_map(|l| Some((l, at(l)?))).filter(|(_, p)| p.parent() == Some(own.as_path())) {
                // An account own music is switched off for owns none (0.17): no Your music anywhere.
                let owner = p.file_name().map(|n| n.to_string_lossy().into_owned()).filter(|a| self.cfg.own_music_on(&AccountId::from_raw(a) /* I2: base next */));
                match used.iter_mut().find(|u| u.id == l.id) {
                    // The settings list already has this library: it is the same library, so it stays one entry — and what
                    // its own-music folder says is what it is, because the readers of `Own` and of `owner` (`own_folder`,
                    // `own_music_seen`, `own_off`, `may_delete_in`) ask the folder's answer, never the settings' (measured
                    // 2026-12-27: ids 4 and 5, the two accounts' music, were listed twice and the page's keyed `{#each}`
                    // over them threw, so the More music sheet never opened).
                    Some(u) => {
                        u.kind = LibraryKind::Own;
                        u.owner = owner;
                    }
                    // A folder the list does not have yet: own music before its first use, there to add to.
                    None => used.push(Used { id: l.id.clone(), kind: LibraryKind::Own, owner }),
                }
            }
        }
        used
    }

    /// The ids of the libraries of `kind`, in order.
    pub(super) fn of(&self, kind: LibraryKind) -> Vec<String> {
        self.libraries().into_iter().filter(|u| u.kind == kind).map(|u| u.id).collect()
    }

    /// The main libraries' ids, in order: the first takes every fallback (0101 point 1).
    pub fn main(&self) -> Vec<String> {
        self.of(LibraryKind::Main)
    }

    /// The Incoming libraries' ids, in order.
    pub fn incoming(&self) -> Vec<String> {
        self.of(LibraryKind::Incoming)
    }

    /// The folder `account`'s own music is in, made or not, by its path: what a write into it is judged by (WR24), whatever
    /// `own_of` names it. None without an own-music folder, or with it off for `account`.
    pub fn own_folder_of(&self, account: &str) -> Option<std::path::PathBuf> {
        Some(self.cfg.own_music().filter(|_| self.cfg.own_music_on(&AccountId::from_raw(account) /* I2: base next */))?.join(account))
    }

    /// Where `account`'s own music lies, made or not, as a library's id: its folder's id for life once made and placed (CU17, LI11);
    /// until then its folder's path, which is no library (`used` says so: it is made first, `Library::own_library`). None without an
    /// own-music folder, or with it off for `account`.
    pub fn own_of(&self, account: &str) -> Option<String> {
        let folder = self.own_folder_of(account)?;
        let at = |l: &cratarr_store::placement::PlacedLibrary| l.paths.first().or(l.folders.first()).is_some_and(|p| Path::new(p.trim_end_matches('/')) == folder);
        Some(self.placement.libraries.iter().find(|l| at(l)).map_or_else(|| folder.display().to_string(), |l| l.id.clone()))
    }

    /// The libraries whose records are kept: the main ones and everyone's own music, out of a fetcher's reach.
    pub fn kept(&self) -> Vec<String> {
        self.libraries().into_iter().filter(|u| u.kind != LibraryKind::Incoming).map(|u| u.id).collect()
    }

    /// What library `id` is; none for one not in use.
    pub fn kind_of(&self, id: &str) -> Option<LibraryKind> {
        self.libraries().into_iter().find(|u| u.id == id).map(|u| u.kind)
    }

    /// Whether library `id` is in use.
    pub fn used(&self, id: &str) -> bool {
        self.kind_of(id).is_some()
    }

    /// The quality limit a move into `library` follows: its own, else its kind's; none for one not in use.
    pub fn quality_of(&self, library: &str) -> Quality {
        self.cfg.libraries.get(library).and_then(|l| l.quality).or_else(|| self.kind_of(library).map(LibraryKind::quality)).unwrap_or(Quality::None)
    }

    /// The dot of `library`'s albums (`settings::colour_among`).
    pub fn colour_of(&self, library: &str) -> Option<String> {
        let used = self.libraries();
        cratarr_store::settings::colour_among(used.iter().map(|u| (u.id.as_str(), u.kind)), library, self.cfg.libraries.get(library).and_then(|l| l.colour.as_deref()))
    }

    /// `ids`: each folder's id for life by its path (`Catalogue::ids_by_path`), handed to Cratarr's own source, which names its
    /// libraries by them (CU17), never saved with its settings.
    pub(super) async fn start(
        cfg: SourceConfig,
        folders: &[String],
        ids: &std::collections::BTreeMap<String, i64>,
        served: Option<&Arc<cratarr_served::serve::Serve>>,
    ) -> Self {
        if !cfg.enabled {
            return Self { cfg, source: None, placement: Placement::default(), error: None };
        }
        let mut values = cfg.values.clone();
        if cfg.kind == source::cratarr::KIND.id {
            values.insert(source::cratarr::IDS.into(), serde_json::json!(ids));
        }
        let connected = source::kind(&cfg.kind)
            .ok_or_else(|| anyhow::anyhow!("unknown kind of source {:?}", cfg.kind))
            .and_then(|k| source::connect_handed(k, &values, false, served));
        let source: Arc<dyn Source> = match connected {
            Ok(s) => Arc::from(s),
            Err(e) => {
                tracing::warn!("source {}: {e:#}", cfg.id);
                return Self { cfg, source: None, placement: Placement::default(), error: Some(format!("{e:#}")) };
            }
        };
        let placement = placement::place(&*source, folders, &cfg.libraries).await.unwrap_or_else(|e| {
            tracing::warn!("source {}: cannot look at its libraries yet: {e:#}", cfg.id);
            Placement::default()
        });
        if placement.roots.is_empty() {
            tracing::warn!("source {}: none of its music found in Cratarr's folders (yet)", cfg.id);
        }
        Self { cfg, source: Some(source), placement, error: None }
    }

    /// The playlist line for a track: its path in the Music folder, if it lies there.
    pub fn entry(&self, music: Option<&str>, track: &cratarr_store::source::Track) -> Option<String> {
        self.placement.entry(music?, track.path.as_deref())
    }

    /// A track's playlist line, for any track Cratarr can see, in whichever library it lies: its path in the folder lines are
    /// made from (`InUse::first`), or for one elsewhere its path from there ("../lidarr-music/X/01.flac"). Keep and Replace move
    /// such a line along with the file, and Delete takes it out (decision 0011 §6).
    pub fn line(&self, folders: &cratarr_store::catalogue::InUse, track: &cratarr_store::source::Track) -> Option<String> {
        let (_, first) = folders.first()?;
        folders.iter().find_map(|(_, f)| {
            let rel = self.placement.entry(&f.to_string_lossy(), track.path.as_deref())?;
            cratarr_store::playlists::relative_to(first, &f.join(rel))
        })
    }
}

/// The user data's keys for the catalogue its track ids are of, and the highest id given out (0101).
/// A step a start runs once the first start is done (0.17's, `step_017::run`), with what the library knows by then: the
/// catalogue, the user data, each catalogue folder's kind and each folder's tag rules. Blocking.
pub type Upgrade = fn(&Catalogue, &cratarr_store::userdata::UserData, &[(i64, LibraryKind)], &cratarr_store::catalogue::FolderRules) -> Result<()>;

pub const CATALOGUE_KEY: &str = "catalogue";
const TOP_KEY: &str = "catalogue_top";

/// What the user data remembers of the catalogue, against the catalogue open now.
#[derive(Debug, PartialEq, Eq)]
enum Ids {
    /// Nothing yet (a first start, or 0.16's first): this one is remembered.
    Remember,
    Same,
    /// Another catalogue: the ids the user data holds are not this one's.
    Lost,
}

fn ids_state(remembered: Option<&str>, generation: &str) -> Ids {
    match remembered {
        None => Ids::Remember,
        Some(g) if g == generation => Ids::Same,
        Some(_) => Ids::Lost,
    }
}

/// The JSON stores in the data folder that name records and artists by their ids for life: crates, everyone's (their seeds,
/// conditions and what goes by a Sounds like's id), the players' queues and the jobs waiting. One may not be there.
pub(super) fn id_stores(data: &Path) -> Vec<PathBuf> {
    let mut stores: Vec<PathBuf> = ["crates.json", "queues.json", "convert-queue.json", "track-intake.json"].into_iter().map(|f| data.join(f)).collect();
    if let Ok(users) = std::fs::read_dir(data.join("users")) {
        stores.extend(users.flatten().map(|u| u.path()).filter(|account| account.is_dir()).map(|account| account.join("crates.json")));
    }
    stores
}

/// The highest record or artist id for life the JSON stores in the data folder name (`id_stores`). A store that cannot be
/// read names nothing.
fn top_in_stores(data: &Path) -> i64 {
    id_stores(data).iter().filter_map(|f| std::fs::read_to_string(f).ok()).map(|text| cratarr_library::ids::highest_named(&text)).max().unwrap_or(0)
}

/// A fresh start of lost track ids: where the new ids begin, and what still names an old track (rows per table). What
/// `POST /api/catalogue/fresh-ids` answers (SCENARIOS-S3 T2: generated for the page).
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct FreshIds {
    pub from: i64,
    pub references: Vec<(String, u64)>,
}

/// How a main library names its album folders (PL1, SCENARIOS-DC2 §11): saved, inferred, still being learnt, or none to infer.
/// Keep and Replace never guess it: a placing waits while it is pending, and with none to infer its plan names the default and
/// the administrator's yes saves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layout {
    /// Settings' template, or the library's own, saved by an administrator's yes to a plan naming it.
    Saved(Template),
    /// The one the library follows: half or more of its album folders by the best candidate, as last worked out.
    Inferred(Template),
    /// Not known yet: the catalogue's read of the library is still under way, and nothing was kept from before.
    Pending,
    /// Nothing to infer from: an empty library, no candidate half its folders follow, or most of its files untitled.
    NoneToInfer,
}

/// The layouts as this start knows them: Settings' template, and each main library's as its inference decided.
#[derive(Debug, Default)]
struct Naming {
    saved: Option<Template>,
    inferred: std::collections::HashMap<i64, Template>,
    none: std::collections::HashSet<i64>,
}

/// The catalogue's note of a library's layout (`saved`, `inferred`), by its catalogue folder.
fn layout_key(what: &str, folder: FolderKey) -> String {
    format!("naming:{what}:{}", folder.number())
}

/// What a placing waits for while its library's layout is pending (PL1).
pub fn learning_words(library: &str) -> String {
    format!("Learning how {library} names its folders")
}

pub struct Library {
    live: std::sync::RwLock<Arc<Vec<Arc<Active>>>>,
    data_dir: Option<String>,
    /// Where the libraries in use keep their files, and the playlists of the Music folder (swapped in whole when
    /// either changes).
    folders: std::sync::RwLock<(Folders, Option<Arc<Store>>)>,
    /// The other accounts' playlists (decision 0051), by account, as opened (each in the Music folder of its day).
    account_stores: std::sync::RwLock<std::collections::HashMap<String, Arc<Store>>>,
    /// Where the playlists are kept (decision 0101): the user data.
    playlists_db: Arc<cratarr_store::userdata::UserData>,
    /// Every audio file Cratarr can see, and the servers' ids for them (decision 0008).
    catalogue: Arc<Catalogue>,
    /// Cratarr's own server, where the start opened one (G2.2: handed when made, never looked up). `Weak`: the server holds services
    /// that hold this library.
    served: std::sync::Weak<cratarr_served::serve::Serve>,
    /// One change to the servers at a time, so two pages (or the background placement retry) cannot interleave.
    pub(super) changing: Mutex<()>,
    /// How tag values are split when read (decision 0008); saved with the sources.
    tag_rules: std::sync::RwLock<cratarr_domain::list_values::Rules>,
    /// How the main libraries name their albums (decision 0013, PL1): Settings' template, and each library's as this start worked
    /// it out.
    naming: std::sync::RwLock<Naming>,
    /// Servers that stopped processing changes, and their library scans as last seen (see `watch_servers`).
    watch: std::sync::Mutex<Watch>,
}

/// A server that stopped processing changes (Jellyfin, 2026-10-13: after a playing file vanished, its library work
/// hung until it was restarted; no new music appeared). Noticed from what Cratarr sees, never by putting load on it:
/// its library scan not moving for `STALL_SECS`, or moved files never showing up (`server_stuck`). Cleared once a
/// library scan finishes after it was noticed (a restart ends the stuck one; the next finishes), or after `STUCK_SECS`.
#[derive(Default)]
struct Watch {
    /// By source: (since, what was seen).
    stuck: std::collections::HashMap<String, (i64, String)>,
    /// By source: the running scan's progress and since when it is at that.
    scans: std::collections::HashMap<String, (f64, i64)>,
}

/// A library scan at the same progress this long has stopped.
const STALL_SECS: i64 = 10 * 60;
/// Where the playlists' `.m3u` copies are written (decision 0101): `playlists` in Cratarr's data folder.
fn playlist_copies(data_dir: Option<&str>) -> Option<PathBuf> {
    data_dir.map(|d| PathBuf::from(d).join("playlists"))
}

/// The folder playlist lines are made from, where there is a Music folder to keep playlists over at all: the lowest in use
/// (`InUse::first`), and not the first main library, which goes by the list's order: a main library put first moves no line.
fn lines_folder(catalogue: &Catalogue, folders: &Folders) -> Option<String> {
    folders.music.as_ref()?;
    catalogue.folders().first().map(|(_, path)| path.display().to_string())
}

/// The first administrator's playlists over the Music folder (none without one), its `.m3u` files brought in first
/// (once). Ones that could not be brought in are tried again at the next start: the store opens meanwhile, so the rest
/// of Cratarr does.
async fn music_store(db: &Arc<cratarr_store::userdata::UserData>, cat: &Arc<Catalogue>, data_dir: Option<&str>, music: Option<&str>, hook: cratarr_store::playlists::Hook) -> Option<Arc<Store>> {
    let music = music?;
    let out = playlist_copies(data_dir);
    match Store::in_music(db.clone(), cat.clone(), music, out.clone(), hook.clone()).await {
        Ok(s) => Some(Arc::new(s)),
        Err(e) => {
            tracing::error!("the playlists in {music} could not be brought in: {e:#}");
            Some(Arc::new(Store::open(db.clone(), cat.clone(), None, music, out, hook)))
        }
    }
}

/// What the playlists' coming and going is told to (decision 0087): the change log of the server `served` (`Serve::playlist_named`),
/// after each write. A server gone (`served` upgrades to none) logs nothing, said once a call at debug; never a panic.
fn playlist_hook(served: std::sync::Weak<cratarr_served::serve::Serve>) -> cratarr_store::playlists::Hook {
    cratarr_store::playlists::Hook::of(Arc::new(move |key: &cratarr_domain::ids::PlaylistKey, there: bool, shared: bool| match served.upgrade() {
        Some(s) => s.playlist_named(key, there, shared),
        None => tracing::debug!(target: "library", playlist = key.as_str(), "a playlist's change not logged: its server is gone"),
    }))
}

/// A "stopped processing" notice that nothing confirmed again is dropped after this long.
const STUCK_SECS: i64 = 30 * 60;

/// `folder_rules_of` over the servers' libraries: each library of a source's list with its encoding (one with none yet,
/// before a save or the upgrade gave it one, reads by the default) and its folders as the server places them.
fn rules_of(install: cratarr_domain::list_values::Rules, live: &[Arc<Active>], in_use: &cratarr_store::catalogue::InUse) -> cratarr_store::catalogue::FolderRules {
    let libraries = live.iter().flat_map(|a| {
        a.cfg.libraries.0.iter().filter_map(move |l| Some((l.tag_rules.as_ref()?, a.placement.libraries.iter().find(|p| p.id == l.id)?.folders.as_slice())))
    });
    folder_rules_of(install, libraries, in_use)
}

/// `Library::folder_kinds`, of these folders.
fn kinds_of(f: &Folders, in_use: &cratarr_store::catalogue::InUse) -> Vec<(i64, LibraryKind)> {
    let main = f.music.iter().chain(&f.more_main).map(|p| (p, LibraryKind::Main));
    let listed = main.chain(f.own.iter().map(|p| (p, LibraryKind::Own))).chain(f.incoming.iter().map(|p| (p, LibraryKind::Incoming)));
    listed.filter_map(|(p, kind)| in_use.iter().find(|(_, q)| q.as_path() == Path::new(p)).map(|(id, _)| (id.number(), kind))).collect()
}

impl Library {
    /// `last_music`: where the Music libraries were last found (or CRATARR_PLAYLIST_DIR), used until a server answers.
    /// `playlists_db`: where the playlists are kept (the user data). `upgrade`: 0.17's step (`step_017::run`), as App::new
    /// hands it in; none, no step.
    pub async fn new(
        data_dir: Option<String>,
        last_music: Option<String>,
        sources: Vec<SourceConfig>,
        tag_rules: cratarr_domain::list_values::Rules,
        naming: Option<String>,
        playlists_db: Arc<cratarr_store::userdata::UserData>,
        upgrade: Option<Upgrade>,
        served: Option<&Arc<cratarr_served::serve::Serve>>,
    ) -> Result<Arc<Self>> {
        let naming = naming.and_then(|t| {
            t.parse::<Template>().inspect_err(|e| tracing::warn!("the saved naming template is not usable ({e}); using the library's")).ok()
        });
        let places = place_folders(data_dir.as_deref(), last_music.as_deref());
        // The catalogue first, its folders as kept: each folder a library of Cratarr's own names given its id for life before
        // anything places a library (CU17, R3), so placement and every reader after it name libraries by id.
        let db = data_dir.as_ref().map(|d| PathBuf::from(d).join("catalogue.sqlite"));
        // 0.18's step's part `signals` (SCENARIOS-AN2): the visuals' signals moved to their own file, then the catalogue compacted by
        // a copy and a swap, both before it opens (no connection open on either file). Too little room: compacted at a later start.
        // Never before the first start is done: its follow moves a library's rows to the place it has now (first_start.rs), and until
        // then a row whose file lies at the new place would read as one with no file and go (batch 8's e2e: 0.15's first start).
        // On the blocking pool, as every store read (ST1c2) and the step's own copying are.
        if let Some(file) = db.as_deref() {
            let (file, ud) = (std::path::PathBuf::from(file), playlists_db.clone());
            cratarr_core::run::spawn_blocking(move || -> anyhow::Result<()> {
                if ud.first_start_done()? {
                    cratarr_store::catalogue::signals::before_open(&file, cratarr_media::analysis::signals::FORMAT, &|d| crate::folders::free(d).unwrap_or(u64::MAX))
                        .context("cannot finish 0.18's step (signals)")?;
                }
                Ok(())
            })
            .await
            .context("0.18's step (signals) stopped")??;
        }
        let catalogue = Arc::new(Catalogue::open_as_is(db.as_deref())?);
        // The catalogue's work here runs off the async workers (SCENARIOS-ST1.6), each stretch in one blocking call.
        let own: Vec<(Vec<(i64, String)>, Vec<String>)> = sources
            .iter()
            .filter(|s| s.kind == crate::source::cratarr::KIND.id)
            .map(|s| (cratarr_store::catalogue::library_ids::placed_at(s), cratarr_store::catalogue::library_ids::named_folders(s)))
            .collect();
        let ids = catalogue
            .blocking(move |catalogue| {
                for (placed, named) in &own {
                    // Each folder where its library's settings place it: a Change folder's move cut off by a stop finishes here.
                    if let Err(e) = catalogue.move_folders(placed) {
                        tracing::warn!("a library's folder could not follow its settings: {e:#}");
                    }
                    catalogue.give_ids(named)?;
                }
                catalogue.ids_by_path()
            })
            .await?;
        let mut active = Vec::new();
        for s in sources {
            active.push(Active::start(s, &places, &ids, served).await);
        }
        // First run: no library chosen yet on any server, so every library each one has is a main library (0101 point
        // 1), in its order (shown so on the Settings page, kept once saved).
        if active.iter().all(|a| a.cfg.libraries.0.is_empty()) {
            for a in active.iter_mut().filter(|a| a.source.is_some()) {
                a.cfg.libraries = Libraries(a.placement.libraries.iter().map(|l| LibrarySetting::new(l.id.clone(), LibraryKind::Main)).collect());
            }
        }
        let active: Vec<Arc<Active>> = active.into_iter().map(Arc::new).collect();
        let folders = derive_folders(&active, last_music.as_deref());
        let set = catalogue_folders(&folders);
        let playlists = playlists_db.clone();
        catalogue
            .blocking(move |catalogue| {
                let playlists_db = playlists;
                catalogue.set_folders(set)?;
                // The catalogue's track ids are the truth (0101, the owner 2026-11-04): the user data remembers which catalogue
                // its ids are of, and the highest id given out. Another catalogue (a lost one made anew) gives no ids until it is
                // restored from the backup or an administrator starts afresh (`fresh_track_ids`).
                let state = match ids_state(playlists_db.meta(CATALOGUE_KEY)?.as_deref(), &catalogue.generation()) {
                    // 0.15 remembered none, so a catalogue lost there reads as a first start: one that never gave an id, beside user
                    // data that names them. Taken for new, the first start would write everything off as unmatched, for good.
                    Ids::Remember if catalogue.top_id()? == 0 && !playlists_db.track_references()?.0.is_empty() => Ids::Lost,
                    state => state,
                };
                match state {
                    Ids::Remember => playlists_db.set_meta(CATALOGUE_KEY, &catalogue.generation())?,
                    // One restored from a backup has not given what it gave since, and those ids are named: its next ones start above them.
                    Ids::Same => {
                        let top: i64 = playlists_db.meta(TOP_KEY)?.and_then(|v| v.parse().ok()).unwrap_or(0);
                        if catalogue.top_id()? < top {
                            tracing::warn!("catalogue: older than the user data, which remembers id {top}: its next ids start above it");
                            catalogue.number_above(top)?;
                        }
                    }
                    Ids::Lost => {
                        tracing::error!("catalogue: its track ids were lost (catalogue.sqlite made anew): no ids until it is restored or started afresh");
                        catalogue.set_ids_lost(true);
                    }
                }
                Ok(())
            })
            .await?;
        // Here, as nothing has read a store yet, and no list has been built: `playlists::import` below reads what it leaves.
        let kinds = kinds_of(&folders, &catalogue.folders());
        // What the walk's guard holds (CU17, R19a), before any pass walks.
        catalogue.set_folder_kinds(kinds.clone());
        // Each folder's tag rules (OQ-GEN-22), before anything reads a file's tags: the first start's albums and the crates' facts.
        let rules = rules_of(tag_rules.clone(), &active, &catalogue.folders());
        catalogue.set_folder_rules(rules.clone());
        let start = FirstStart { catalogue: catalogue.clone(), userdata: playlists_db.clone(), data: data_dir.as_deref().map(PathBuf::from), kinds: kinds.clone(), rules: rules.clone() };
        start.run().await.context("the first start of 0.16 did not finish")?;
        // 0.17's step, once (`step_017`): what 0.16 knew of each record's references, into the catalogue's tables, before
        // anything reads them. With the ids lost it waits, as the first start does. Failed, it stops the start as the first
        // start does: what it has not carried would be read as never known. The parts it did are done; the next start goes on
        // from the one that failed. Its credits part makes the albums as the library's builds will (the kinds, the tag rules).
        if let Some(upgrade) = upgrade
            && !catalogue.ids_lost()
        {
            let (cat, ud, rules) = (catalogue.clone(), playlists_db.clone(), rules.clone());
            cratarr_core::run::spawn_blocking(move || upgrade(&cat, &ud, &kinds, &rules)).await.context("0.17's step stopped")?.context("0.17's step did not finish")?;
        }
        if !catalogue.ids_lost() {
            let playlists = playlists_db.clone();
            catalogue.blocking(move |catalogue| playlists.set_meta(TOP_KEY, &catalogue.top_id()?.to_string())).await?;
        }
        let hook = playlist_hook(served.map(Arc::downgrade).unwrap_or_default());
        let store = music_store(&playlists_db, &catalogue, data_dir.as_deref(), lines_folder(&catalogue, &folders).as_deref(), hook).await;
        Ok(Arc::new(Self {
            live: std::sync::RwLock::new(Arc::new(active)),
            data_dir,
            folders: std::sync::RwLock::new((folders, store)),
            account_stores: std::sync::RwLock::default(),
            playlists_db,
            catalogue,
            served: served.map(Arc::downgrade).unwrap_or_default(),
            changing: Mutex::new(()),
            tag_rules: std::sync::RwLock::new(tag_rules),
            naming: std::sync::RwLock::new(Naming { saved: naming, ..Naming::default() }),
            watch: std::sync::Mutex::new(Watch::default()),
        }))
    }

    /// A server stopped processing changes: moved files never showed up in it, say. The page says so (`problems`).
    pub fn server_stuck(&self, source: &str, what: &str) {
        tracing::warn!("{source} has stopped processing changes: {what}");
        let mut w = self.watch.lock().unwrap_or_else(|p| p.into_inner());
        w.stuck.entry(source.to_string()).or_insert((epoch_now(), what.to_string()));
    }

    /// What the page should say about the servers, one line each.
    pub fn problems(&self) -> Vec<String> {
        let w = self.watch.lock().unwrap_or_else(|p| p.into_inner());
        let label = |id: &str| self.live().iter().find(|a| a.cfg.id == id).map(|a| label_of(&a.cfg)).unwrap_or_else(|| id.to_string());
        w.stuck.keys().map(|id| format!("{} has stopped processing changes. Restarting it fixes this.", label(id))).collect()
    }

    /// Look at each server's library scan (one cheap request each): one at the same progress for `STALL_SECS` has
    /// stopped; a scan that finished after a notice clears it.
    pub async fn watch_servers(&self) {
        let now = epoch_now();
        for (id, s) in self.connected_sources() {
            let Ok(scan) = s.library_scan().await else { continue };
            let mut w = self.watch.lock().unwrap_or_else(|p| p.into_inner());
            let stalled = match scan.running {
                Some(p) => {
                    let (at, since) = *w.scans.entry(id.clone()).and_modify(|e| if e.0 != p { *e = (p, now) }).or_insert((p, now));
                    let _ = at;
                    now - since >= STALL_SECS
                }
                None => {
                    w.scans.remove(&id);
                    false
                }
            };
            if stalled {
                if !w.stuck.contains_key(&id) {
                    tracing::warn!("{id} has stopped processing changes: its library scan has not moved for {} min", STALL_SECS / 60);
                    w.stuck.insert(id.clone(), (now, "its library scan stopped moving".into()));
                }
            } else if let Some(&(since, _)) = w.stuck.get(&id)
                && (scan.last_end.is_some_and(|end| end > since) || now - since > STUCK_SECS)
            {
                tracing::info!("{id} processes changes again");
                w.stuck.remove(&id);
            }
        }
    }

    /// The template the Settings page measures and shows: the saved one, else the one Music follows (its first main library's
    /// layout), else the default.
    pub fn template(&self) -> Template {
        match self.main_folders().first().map(|f| self.layout(FolderKey::of_row(*f))) {
            Some(Layout::Saved(t) | Layout::Inferred(t)) => t,
            _ => self.templates().0.unwrap_or_default(),
        }
    }

    /// (saved, the one Music follows once worked out).
    pub(super) fn templates(&self) -> (Option<Template>, Option<Template>) {
        let saved = self.naming.read().unwrap_or_else(|p| p.into_inner()).saved.clone();
        let inferred = self.main_folders().first().and_then(|f| match self.layout(FolderKey::of_row(*f)) {
            Layout::Inferred(t) => Some(t),
            _ => None,
        });
        (saved, inferred)
    }

    pub fn set_saved_template(&self, t: Option<Template>) {
        self.naming.write().unwrap_or_else(|p| p.into_inner()).saved = t;
    }

    /// How Keep and Replace name an album in the main library at catalogue folder `folder` (PL1): Settings' template, else the
    /// library's own saved by an administrator's yes, else the one it follows (worked out this start, else the last one kept,
    /// until this start's inference decides), else none to infer, else still being learnt. Never a guess: a placing waits while
    /// it is pending, and with none to infer its plan names the default and asks.
    pub fn layout(&self, folder: FolderKey) -> Layout {
        let n = self.naming.read().unwrap_or_else(|p| p.into_inner());
        if let Some(t) = &n.saved {
            return Layout::Saved(t.clone());
        }
        if let Some(t) = self.catalogue.meta(&layout_key("saved", folder)).and_then(|t| t.parse().ok()) {
            return Layout::Saved(t);
        }
        if let Some(t) = n.inferred.get(&folder.number()) {
            return Layout::Inferred(t.clone());
        }
        if n.none.contains(&folder.number()) {
            return Layout::NoneToInfer;
        }
        // The last one inferred, kept with its time (`<epoch s> <template>`): a restart places by it at once.
        let kept = self.catalogue.meta(&layout_key("inferred", folder));
        match kept.as_deref().and_then(|k| k.split_once(' ')).and_then(|(_, t)| t.parse().ok()) {
            Some(t) => Layout::Inferred(t),
            None => Layout::Pending,
        }
    }

    /// What this start's inference decided for the library at `folder` (`SettingsService::infer_naming`): the template it follows,
    /// kept with its time so the next start places by it at once; or none to infer. Whether it was decided before.
    pub fn set_layout(&self, folder: FolderKey, found: Option<Template>, now: i64) -> bool {
        let mut n = self.naming.write().unwrap_or_else(|p| p.into_inner());
        let before = n.inferred.contains_key(&folder.number()) || n.none.contains(&folder.number());
        match found {
            Some(t) => {
                self.catalogue.set_meta(&layout_key("inferred", folder), &format!("{now} {t}"));
                n.none.remove(&folder.number());
                n.inferred.insert(folder.number(), t);
            }
            None => {
                n.inferred.remove(&folder.number());
                n.none.insert(folder.number());
            }
        }
        before
    }

    /// The albums of the library at catalogue folder `folder`, with the tags naming reads, from the catalogue. Blocking.
    pub fn names_in(&self, folder: FolderKey) -> Result<Vec<cratarr_core::naming::Album>> {
        use cratarr_core::{naming::Album, naming::Tags, naming::Track};
        let mut albums: Vec<Album> = Vec::new();
        for (rel, tags) in self.catalogue.folder_tags(folder, &cratarr_core::naming::TAGS)? {
            let (folder, file) = rel.rsplit_once('/').unwrap_or(("", &rel));
            if albums.last().is_none_or(|a| a.folder != folder) {
                albums.push(Album { folder: folder.to_string(), tracks: Vec::new() });
            }
            if let Some(a) = albums.last_mut() {
                a.tracks.push(Track { file: file.to_string(), tags: Tags(tags) });
            }
        }
        albums.retain(|a| !a.folder.is_empty());
        Ok(albums)
    }

    /// [`layout`], worked out now where it is still pending though the catalogue's pass has read the library (PL1): a placing asked
    /// after the first pass never waits for the next minute's inference. Blocking (a library's names read once a start).
    pub fn layout_now(&self, folder: FolderKey) -> Layout {
        let layout = self.layout(folder);
        if layout != Layout::Pending || !self.catalogue.passed() {
            return layout;
        }
        if let Ok(albums) = self.names_in(folder)
            && let Some(found) = cratarr_core::naming::layout_of(&albums, true)
        {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
            self.set_layout(folder, found, now);
        }
        self.layout(folder)
    }

    /// Whether this start's inference decided the library at `folder` already.
    pub fn layout_decided(&self, folder: FolderKey) -> bool {
        let n = self.naming.read().unwrap_or_else(|p| p.into_inner());
        n.inferred.contains_key(&folder.number()) || n.none.contains(&folder.number())
    }

    /// The administrator's yes to a plan naming `t` for a library with none to infer (PL1): saved as the library's own.
    pub fn save_layout(&self, folder: FolderKey, t: &Template) {
        self.catalogue.set_meta(&layout_key("saved", folder), &t.to_string());
    }

    /// The install's tag rules: the default encoding (new libraries, own music) and the aliases.
    pub fn tag_rules(&self) -> cratarr_domain::list_values::Rules {
        self.tag_rules.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Each catalogue folder's tag rules (OQ-GEN-22): its library's encoding, else the default, with the install's aliases
    /// (`folder_rules_of`). What every reader of a file's tags picks its rules from.
    pub fn folder_rules(&self) -> cratarr_store::catalogue::FolderRules {
        rules_of(self.tag_rules(), &self.live(), &self.catalogue.folders())
    }

    pub(super) fn set_tag_rules(&self, rules: cratarr_domain::list_values::Rules) {
        *self.tag_rules.write().unwrap_or_else(|p| p.into_inner()) = rules;
    }

    /// Starts the ids afresh after they were lost (the owner's choice for a lost catalogue.sqlite, 0101): the new
    /// catalogue's tracks and records become the truth, numbered from the next million above every old id the user data
    /// remembers or names, in its tables and its JSON stores (an old id then names something missing, never something
    /// else). The maps of ids that moved went with the lost file, so nothing leads an old id to its new one. What names an
    /// old track is counted. Blocking; the administrators' (the API's guard).
    pub fn fresh_track_ids(&self) -> Result<FreshIds> {
        let ud = &self.playlists_db;
        let (references, named) = ud.track_references()?;
        let remembered: i64 = ud.meta(TOP_KEY)?.and_then(|v| v.parse().ok()).unwrap_or(0);
        let stores = self.data_dir.as_deref().map_or(0, |d| top_in_stores(Path::new(d)));
        let floor = (remembered.max(named).max(ud.top_named()?).max(stores) / 1_000_000 + 1) * 1_000_000;
        self.catalogue.number_above(floor)?;
        // Before the first start its records are still to come, and a catalogue saying they were given would leave every row unmatched.
        if ud.first_start_done()? {
            self.catalogue.first_records_over()?;
        }
        ud.set_meta(CATALOGUE_KEY, &self.catalogue.generation())?;
        ud.set_meta(TOP_KEY, &floor.to_string())?;
        self.catalogue.set_ids_lost(false);
        self.catalogue.poke();
        tracing::warn!("catalogue: track ids started afresh from {}", floor + 1);
        Ok(FreshIds { from: floor + 1, references: references.into_iter().map(|(table, rows)| (table.to_string(), rows)).collect() })
    }

    pub fn catalogue(&self) -> Arc<Catalogue> {
        self.catalogue.clone()
    }

    /// Cratarr's own server, as the start handed it: none in a test that opened none, and once it has stopped.
    pub fn served(&self) -> Option<Arc<cratarr_served::serve::Serve>> {
        self.served.upgrade()
    }

    /// The connected servers by id, for the catalogue's background pass.
    pub fn connected_sources(&self) -> Vec<(String, Arc<dyn Source>)> {
        self.connected().into_iter().map(|(a, s)| (a.cfg.id.clone(), s)).collect()
    }

    /// Whether a server of this kind (`source::*::KIND.id`) is set up and switched on, answering or not (0.11, decision
    /// 0085: the capability list).
    pub fn kind_on(&self, kind: &str) -> bool {
        self.live().iter().any(|a| a.cfg.enabled && a.cfg.kind == kind)
    }

    /// The libraries of the settings' list that their server, answering, does not list (`source/library`): the
    /// migration report's (decision 0101).
    pub fn unlisted_libraries(&self) -> Vec<String> {
        let mut out = Vec::new();
        for a in self.live().iter().filter(|a| a.source.is_some() && !a.placement.libraries.is_empty()) {
            out.extend(a.libraries().into_iter().filter(|u| !a.placement.libraries.iter().any(|p| p.id == u.id)).map(|u| format!("{}/{}", a.cfg.id, u.id)));
        }
        out
    }

    /// Some enabled server has an Incoming library: the header's `incoming` and the capability list's.
    pub fn incoming_on(&self) -> bool {
        self.live().iter().any(|a| a.cfg.enabled && !a.incoming().is_empty())
    }

    /// The ids of Cratarr's own libraries (sources of its own kind): where its favourites are.
    pub fn own_sources(&self) -> Vec<String> {
        self.live().iter().filter(|a| a.cfg.kind == crate::source::cratarr::KIND.id).map(|a| a.cfg.id.clone()).collect()
    }

    /// Cratarr's own chosen folders (decision 0044), as saved.
    pub fn chosen_folders(&self) -> Vec<String> {
        self.live()
            .iter()
            .filter(|a| a.cfg.kind == crate::source::cratarr::KIND.id)
            .flat_map(|a| a.cfg.values.get("folders").and_then(|v| v.as_array()).cloned().unwrap_or_default())
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect()
    }

    /// `account`'s libraries switched off, as the preference PUT sends them (CU17, LI9): each key `source/library`. A source the
    /// server doesn't have, or a library of Cratarr's own that is no folder's id for life (in use or parked), is unknown: one the PUT
    /// adds refuses it whole, naming the first; one the account had stored before is dropped, never refused (R6: a source removed or
    /// a parked folder forgotten keeps no switch from changing). Another server's library part isn't checked: its server may be away.
    /// Blocking.
    pub fn set_hidden_libraries(&self, account: &str, sent: &[String], changed: i64) -> Result<cratarr_store::userdata::preferences::Preference, ToggleError> {
        let live = self.live();
        let ids: std::collections::BTreeSet<i64> = self.catalogue.ids_by_path()?.into_values().collect();
        let known = |key: &str| -> bool {
            let Some((source, library)) = key.split_once('/') else { return false };
            match live.iter().find(|a| a.cfg.id == source) {
                None => false,
                Some(a) if a.cfg.kind == source::cratarr::KIND.id => {
                    cratarr_store::catalogue::library_ids::is_id(library) && library.parse().is_ok_and(|id: i64| ids.contains(&id))
                }
                Some(_) => !library.is_empty(),
            }
        };
        let stored = self.playlists_db.hidden_libraries(&AccountId::from_raw(account) /* I2: base next */)?;
        if let Some(first) = sent.iter().find(|k| !known(k) && !stored.contains(k)) {
            return Err(ToggleError::BadSettings(format!("{first} names no library on this server")));
        }
        let mut kept: Vec<&String> = Vec::new();
        for k in sent {
            if !known(k) {
                tracing::info!("{account}'s switch on {k} dropped: it names no library on this server now");
            } else if !kept.contains(&k) {
                kept.push(k);
            }
        }
        Ok(self.playlists_db.set_preference(&AccountId::from_raw(account) /* I2: base next */, cratarr_store::userdata::preferences::HIDDEN_LIBRARIES, &serde_json::json!(kept), changed)?)
    }

    /// Each folder's id for life by its path (CU17), as a source of Cratarr's own is handed it at its start.
    pub fn folder_ids(&self) -> std::collections::BTreeMap<String, i64> {
        self.catalogue().ids_by_path().unwrap_or_else(|e| {
            tracing::warn!("cannot read the folders' ids: {e:#}");
            Default::default()
        })
    }

    pub fn live(&self) -> Arc<Vec<Arc<Active>>> {
        self.live.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// The catalogue folders of the libraries switched off (`without`, `<source>/<library>` keys as the pages keep them),
    /// by their place in it: what a list from Cratarr's own library leaves out.
    pub fn folders_off(&self, without: &[String]) -> Vec<i64> {
        if without.is_empty() {
            return Vec::new();
        }
        let off: Vec<std::path::PathBuf> = self.connected().into_iter().flat_map(|(a, _)| folders_switched_off(&a, without)).map(std::path::PathBuf::from).collect();
        self.catalogue().folders().iter().filter(|(_, f)| off.contains(f)).map(|(i, _)| i.number()).collect()
    }

    pub fn connected(&self) -> Vec<(Arc<Active>, Arc<dyn Source>)> {
        self.live().iter().filter_map(|a| a.source.clone().map(|s| (a.clone(), s))).collect()
    }

    pub fn folders(&self) -> Folders {
        self.folders.read().unwrap_or_else(|p| p.into_inner()).0.clone()
    }

    pub fn music(&self) -> Option<String> {
        self.folders.read().unwrap_or_else(|p| p.into_inner()).0.music.clone()
    }

    /// The catalogue's folders that are the main libraries', by their ids (0101 point 1: main libraries are equal; a
    /// folder's id says nothing of its kind).
    pub fn main_folders(&self) -> Vec<i64> {
        let f = self.folders();
        let main: Vec<&std::path::Path> = f.music.iter().chain(&f.more_main).map(std::path::Path::new).collect();
        self.catalogue.folders().iter().filter(|(_, p)| main.contains(&p.as_path())).map(|(id, _)| id.number()).collect()
    }

    /// Whether the catalogue's folder `folder` is a main library's: Keep's target, Replace's, out of Lidarr's reach. What
    /// decides that reads `main_folders`; only the tests ask it of one folder.
    #[cfg(test)]
    pub(super) fn is_main(&self, folder: FolderKey) -> bool {
        self.main_folders().contains(&folder.number())
    }

    /// The catalogue folders whose records are kept (`Active::kept`): the main libraries' and own music's.
    pub(super) fn kept_folders(&self) -> Vec<i64> {
        let f = self.folders();
        let kept: Vec<&std::path::Path> = f.music.iter().chain(&f.more_main).chain(&f.own).map(std::path::Path::new).collect();
        self.catalogue.folders().iter().filter(|(_, p)| kept.contains(&p.as_path())).map(|(id, _)| id.number()).collect()
    }

    /// Whether a catalogue folder's records are kept: not an Incoming library's.
    pub fn is_kept(&self, folder: FolderKey) -> bool {
        self.kept_folders().contains(&folder.number())
    }

    /// `account`'s own music's catalogue folder, while it is in use. Read only, and on every stream: `own_library` takes the
    /// lock of those who change the libraries, and makes the folder.
    pub fn own_folder(&self, account: &str) -> Option<i64> {
        self.live().iter().find_map(|a| {
            let used = a.libraries().into_iter().find(|u| u.kind == LibraryKind::Own && u.owner.as_deref() == Some(account))?;
            let place = a.placement.libraries.iter().find(|l| l.id == used.id)?.folders.first()?.clone();
            self.catalogue.folders().iter().find(|(_, p)| p.as_path() == std::path::Path::new(&place)).map(|(id, _)| id.number())
        })
    }

    /// Each held walk's issue (CU17, LS13; IS.10: decided by `issues::library_held` alone), with the library it names: (source id,
    /// library id, issue), one per held folder in use. Named by its library, with the folder's own name added where the library
    /// has several (R19); a folder no library places, by its own name. A parked folder's hold waits for it (LS10). Blocking.
    pub fn held_issues(&self) -> Result<Vec<(String, String, cratarr_domain::issues::Issue)>> {
        let holds = self.catalogue.holds()?;
        if holds.is_empty() {
            return Ok(Vec::new());
        }
        let live = self.live();
        let mut out = Vec::new();
        for (id, path) in self.catalogue.folders().iter() {
            let Some(hold) = holds.get(&id.number()) else { continue };
            let own = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
            let placed = live.iter().find_map(|a| {
                // Cratarr's own library is its folder's id (CU17); another server's is found where its tracks were.
                let at = |l: &&placement::PlacedLibrary| {
                    (a.cfg.kind == source::cratarr::KIND.id && l.id == id.number().to_string()) || l.folders.iter().any(|f| Path::new(f.trim_end_matches('/')) == path.as_path())
                };
                let l = a.placement.libraries.iter().find(at)?;
                let name = a.cfg.libraries.get(&l.id).and_then(|s| s.name.clone()).unwrap_or_else(|| l.name.clone());
                Some((a.cfg.id.clone(), l.id.clone(), if l.folders.len() > 1 { format!("{name} · {own}") } else { name }))
            });
            let (source, library, name) = placed.unwrap_or_else(|| (String::new(), String::new(), own.clone()));
            out.push((source, library, cratarr_domain::issues::library_held(&name, cratarr_domain::ids::FolderId::from_raw(id.number()), hold)));
        }
        Ok(out)
    }

    /// What each catalogue folder's library is, in the libraries' order: the main ones, own music, Incoming. What the
    /// served library judges a copy by.
    pub fn folder_kinds(&self) -> Vec<(i64, LibraryKind)> {
        kinds_of(&self.folders(), &self.catalogue.folders())
    }

    /// `account`'s own music as a library, its id (0101 point 9): its subfolder of the own-music folder, made at its first
    /// use, when it starts off for everyone else (0101 point 6). None while no own-music folder is set.
    #[allow(clippy::await_holding_invalid_type, reason = "the library's `changing`: one change of it at a time")]
    pub async fn own_library(&self, account: &str) -> Result<Option<String>> {
        let _one_at_a_time = self.changing.lock().await;
        let live = self.live();
        let Some(at) = live.iter().position(|a| a.cfg.own_music().is_some()) else { return Ok(None) };
        let a = &live[at];
        if !a.cfg.own_music_on(&AccountId::from_raw(account) /* I2: base next */) {
            return Ok(None);
        }
        let own = a.cfg.own_music().unwrap_or_default();
        anyhow::ensure!(placement::safe_relative(account) && !account.contains(['/', '\\']) && !account.starts_with('.'), "{account:?} can't name a folder");
        let folder = own.join(account);
        if let Some(id) = a.own_of(account).filter(|id| a.used(id)) {
            return Ok(Some(id));
        }
        anyhow::ensure!(a.source.is_some(), "Cratarr's own library isn't connected");
        tokio::fs::create_dir_all(&folder).await?;
        // Its folder's id for life first (CU17, LI11: above `folder_top`, in use at its `switch_to`), so it is placed, and named, by it.
        let (cat, path) = (self.catalogue.clone(), folder.display().to_string());
        let ids = cratarr_core::run::spawn_blocking(move || {
            cat.give_ids(std::slice::from_ref(&path))?;
            cat.ids_by_path()
        })
        .await??;
        let started = Active::start(a.cfg.clone(), &self.place_folders(), &ids, self.served().as_ref()).await;
        let id = started.own_of(account).filter(|id| started.used(id)).context("its own music was made but not placed")?;
        let key = format!("{}/{id}", a.cfg.id);
        let mut next: Vec<Arc<Active>> = live.iter().cloned().collect();
        next[at] = Arc::new(started);
        self.switch_to(next).await?;
        if let Some(serve) = self.served() {
            let others: Vec<String> = serve.users.names().into_iter().filter(|n| n != account).collect();
            let db = self.playlists_db.clone();
            cratarr_core::run::spawn_blocking(move || db.switch_library_off(&others.iter().map(AccountId::from_raw).collect::<Vec<_>>() /* I2: base next */, std::slice::from_ref(&key))).await??;
        }
        Ok(Some(id))
    }

    /// The name of the library the Music folder belongs to, as its server calls it: what Keep and Replace say they
    /// put albums in. None while no server says (or Cratarr does not see its files).
    pub fn music_name(&self) -> Option<String> {
        let music = self.music()?;
        self.connected().iter().find_map(|(a, _)| {
            a.placement.libraries.iter().find(|l| a.kind_of(&l.id) == Some(LibraryKind::Main) && l.folders.contains(&music)).map(|l| l.name.clone())
        })
    }

    /// The name of the library `folder` is, as its server calls it, of any kind (SCENARIOS-WR N25: "Cratarr can't write in
    /// {library}"); else the folder's own name.
    pub fn library_name(&self, folder: &std::path::Path) -> String {
        let f = folder.to_string_lossy();
        let same = |x: &String| x.trim_end_matches('/') == f.trim_end_matches('/');
        self.connected()
            .iter()
            .find_map(|(a, _)| a.placement.libraries.iter().find(|l| l.folders.iter().any(same)).map(|l| l.name.clone()))
            .unwrap_or_else(|| folder.file_name().map_or_else(|| f.to_string(), |n| n.to_string_lossy().into_owned()))
    }

    /// Where the playlists are kept (the user data): a playlist by its id.
    pub fn playlists_db(&self) -> &Arc<cratarr_store::userdata::UserData> {
        &self.playlists_db
    }

    /// The Music folder's playlists, if one is set.
    pub(super) fn store_opt(&self) -> Option<Arc<Store>> {
        self.folders.read().unwrap_or_else(|p| p.into_inner()).1.clone()
    }

    pub fn store(&self) -> Result<Arc<Store>, ToggleError> {
        self.store_opt().ok_or(ToggleError::NoMusicFolder)
    }

    /// One account's playlists (decision 0051): the first administrator's (`None`) are the ones kept before accounts;
    /// another's are its own, their copies in a folder of their own.
    pub fn store_for(&self, account: Option<&str>) -> Result<Arc<Store>, ToggleError> {
        let top = self.store()?;
        let Some(account) = account else { return Ok(top) };
        if !cratarr_store::playlists::account_folder_ok(account) {
            return Err(ToggleError::Refused(format!("{account} cannot name a folder for its playlists.")));
        }
        if let Some(s) = self.account_stores.read().unwrap_or_else(|p| p.into_inner()).get(account).filter(|s| s.base() == top.base()) {
            return Ok(s.clone());
        }
        let s = Arc::new(Store::open(self.playlists_db.clone(), self.catalogue.clone(), Some(&AccountId::from_raw(account) /* I2: base next */), top.base(), playlist_copies(self.data_dir.as_deref()), playlist_hook(self.served.clone())));
        self.account_stores.write().unwrap_or_else(|p| p.into_inner()).insert(account.to_string(), s.clone());
        Ok(s)
    }

    /// Every account's playlists, for Cratarr's own work over all of them (albums that move, dead entries): the first
    /// administrator's, and each other account's that has any.
    pub fn all_stores(&self) -> Vec<Arc<Store>> {
        let Some(top) = self.store_opt() else { return Vec::new() };
        let mut out = vec![top.clone()];
        let first = self.served().and_then(|s| s.users.owner());
        let accounts = self.playlists_db.playlist_owners().inspect_err(|e| tracing::warn!("the playlists' owners not read: {e:#}")).unwrap_or_default();
        out.extend(
            accounts
                .iter()
                .filter(|a| !a.as_str().is_empty() /* I2: '' = the first administrator: `top` above */ && Some(a.as_str()) != first.as_deref() /* I2: served next */)
                .filter_map(|a| self.store_for(Some(a.as_str())).ok()),
        );
        out
    }

    /// Where Cratarr keeps its own files (none: in memory only).
    pub fn data_dir(&self) -> Option<&str> {
        self.data_dir.as_deref()
    }

    /// The folders a server's libraries are looked for in now.
    pub(super) fn place_folders(&self) -> Vec<String> {
        place_folders(self.data_dir.as_deref(), self.music().as_deref())
    }

    /// Put new sources in use, and follow where their libraries' files are: a new Music folder gets its own playlist
    /// store, and the catalogue follows the folders.
    pub async fn switch_to(&self, next: Vec<Arc<Active>>) -> Result<()> {
        let old = self.folders();
        let folders = derive_folders(&next, old.music.as_deref());
        *self.live.write().unwrap_or_else(|p| p.into_inner()) = Arc::new(next);
        if folders != old {
            tracing::info!("music folder {:?}, incoming folders {:?}", folders.music, folders.incoming);
            let (c, dirs) = (self.catalogue.clone(), catalogue_folders(&folders));
            let lines_were = lines_folder(&self.catalogue, &old);
            cratarr_core::run::spawn_blocking(move || c.set_folders(dirs)).await.map_err(|e| anyhow::anyhow!("{e}"))??;
            let lines_from = lines_folder(&self.catalogue, &folders);
            let store = if lines_from != lines_were {
                Some(music_store(&self.playlists_db, &self.catalogue, self.data_dir.as_deref(), lines_from.as_deref(), playlist_hook(self.served.clone())).await)
            } else {
                None
            };
            let mut slot = self.folders.write().unwrap_or_else(|p| p.into_inner());
            if let Some(store) = store {
                slot.1 = store;
            }
            slot.0 = folders;
        }
        // The walk's guard by the libraries as they are now (CU17, R19a): a library's kind or folders may have changed.
        self.catalogue.set_folder_kinds(self.folder_kinds());
        Ok(())
    }

    /// Servers whose libraries could not be listed, or whose Music library's files were not found, get looked at
    /// again (called now and then): they may have been down, or still scanning. An Incoming library Cratarr cannot see
    /// is not retried: only a new mount (a restart) changes that.
    #[allow(clippy::await_holding_invalid_type, reason = "the library's `changing`: one change of it at a time")]
    pub async fn retry_placement(&self) {
        let _one_at_a_time = self.changing.lock().await;
        let live = self.live();
        let unplaced = |a: &Active| {
            a.source.is_some()
                && (a.placement.libraries.is_empty()
                    || a.main().iter().any(|id| {
                        a.placement.libraries.iter().find(|l| &l.id == id).is_none_or(|l| l.folders.is_empty())
                    }))
        };
        if !live.iter().any(|a| unplaced(a)) {
            return;
        }
        let places = self.place_folders();
        let mut next = Vec::with_capacity(live.len());
        for a in live.iter() {
            match &a.source {
                Some(s) if unplaced(a) => {
                    let placement = placement::place(&**s, &places, &a.cfg.libraries).await.unwrap_or_default();
                    if placement.roots.len() > a.placement.roots.len() {
                        tracing::info!("source {}: found its music in more folders", a.cfg.id);
                    }
                    next.push(Arc::new(Active { cfg: a.cfg.clone(), source: Some(s.clone()), placement, error: a.error.clone() }));
                }
                _ => next.push(a.clone()),
            }
        }
        if let Err(e) = self.switch_to(next).await {
            tracing::warn!("cannot follow the music folders: {e:#}");
        }
    }
}

#[cfg(any(test, feature = "test-utils"))]
pub mod switched_off_tests {
    // Shared with the tests of the crates above (test-utils): idle where no test calls it.
    #![cfg_attr(not(test), allow(dead_code, unused_imports))]
    use super::*;

    /// G3's end (decision 0087's hook, no locator): two servers in one process, each with an account of its own (ann on A, bob on
    /// B); the thread names B. A playlist made in A's library is logged in A's change log, and B's has nothing; once shared, its
    /// delete is told gone to A's ann, and B's bob hears nothing. RED before: the hook was the process's (`playlists::on_named`,
    /// set by `serve::set_instance`), logging in the server the thread named.
    #[tokio::test]
    async fn a_playlists_coming_and_going_is_logged_by_its_own_server() {
        use cratarr_library::change_log::{ChangeKind, Since};
        let server = |account: &str| {
            let s = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
            s.users.from_directory(account, false, None).unwrap();
            s
        };
        let (a, b) = (server("ann"), server("bob"));
        let d = std::env::temp_dir().join(format!("cratarr-g3-hook-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(d.join(cratarr_store::playlists::PLAYLIST_DIR)).unwrap();
        let lib = Library::new(None, Some(d.to_string_lossy().into_owned()), Vec::new(), Default::default(), None, a.userdata.clone(), None, Some(&a))
            .await
            .unwrap();
        let store = lib.store().unwrap();
        let rev = |s: &cratarr_served::serve::Serve| match s.userdata.changes_since(Some(0), &AccountId::from_raw(""), "", &[ChangeKind::Playlist], 1).unwrap() {
            Since::Changes { rev, .. } | Since::Reset { rev } => rev,
        };
        let heard = |s: &cratarr_served::serve::Serve, account: &str, since: i64| match s.userdata.changes_since(Some(since), &AccountId::from_raw(account) /* I2: base next */, "", &[ChangeKind::Playlist], 100).unwrap() {
            Since::Changes { changes, .. } => changes.len(),
            Since::Reset { .. } => 0,
        };
        let (a0, b0) = (rev(&a), rev(&b));
        store.create("Gym").await.unwrap();
        let (a1, b1) = (rev(&a), rev(&b));
        a.userdata.set_playlist_shared(&store.key("Gym"), true).unwrap();
        let a2 = rev(&a);
        store.delete("Gym").await.unwrap();
        let (ann, bob) = (heard(&a, "ann", a2), heard(&b, "bob", b1));
        std::fs::remove_dir_all(&d).ok();
        assert!(a1 > a0, "made: logged in A's change log ({a0} -> {a1})");
        assert_eq!(b1, b0, "made: nothing in B's");
        assert!(ann > 0, "deleted while shared: told gone to A's ann");
        assert_eq!(bob, 0, "deleted: B's bob hears nothing");
    }

    /// A data folder of a test's own, and its user data.
    pub fn data_folder(name: &str) -> (PathBuf, Arc<cratarr_store::userdata::UserData>) {
        let d = std::env::temp_dir().join(format!("cratarr-library-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        let db = Arc::new(cratarr_store::userdata::UserData::open(Some(&d.join("userdata.sqlite"))).unwrap());
        (d, db)
    }

    async fn started(d: &Path, db: &Arc<cratarr_store::userdata::UserData>) -> Result<Arc<Library>> {
        Library::new(Some(d.to_string_lossy().to_string()), None, Vec::new(), Default::default(), None, db.clone(), None, None).await
    }

    /// Before the first start the records are still to come, and a mark that they were given would leave every row unmatched.
    #[tokio::test]
    async fn a_lost_catalogue_started_afresh_before_the_first_start_still_gives_its_records() {
        let (d, db) = data_folder("afresh-before");
        db.set_starred(&AccountId::from_raw("ann"), cratarr_store::userdata::Kind::Song, &["tr-5".to_string()], true).unwrap();
        let lib = started(&d, &db).await.unwrap();
        assert!(lib.catalogue().ids_lost() && !db.first_start_done().unwrap());
        lib.fresh_track_ids().unwrap();
        assert_eq!(lib.catalogue().first_records_done().unwrap(), None);
        std::fs::remove_dir_all(&d).ok();
    }

    /// A catalogue restored from before its last ids were given has not given them, and something names them: its next ids start
    /// above, so an old id names something missing, never something else.
    #[tokio::test]
    async fn a_catalogue_older_than_the_user_data_gives_no_id_twice() {
        let (d, db) = data_folder("older");
        drop(started(&d, &db).await.unwrap());
        db.set_meta(TOP_KEY, "500").unwrap();
        assert_eq!(started(&d, &db).await.unwrap().catalogue().top_id().unwrap(), 500);
        std::fs::remove_dir_all(&d).ok();
    }

    /// 0.15 remembered no catalogue, so one lost there reads as a first start: every id in the user data would be written off as
    /// unmatched, and the once-guard would stand in the way of the restore. It waits, as a catalogue lost later does.
    #[tokio::test]
    async fn a_catalogue_lost_before_the_first_start_is_no_first_start() {
        let db = Arc::new(cratarr_store::userdata::UserData::open(None).unwrap());
        db.set_starred(&AccountId::from_raw("ann"), cratarr_store::userdata::Kind::Song, &["tr-5".to_string()], true).unwrap();
        let lib = Library::new(None, None, Vec::new(), Default::default(), None, db.clone(), None, None).await.unwrap();
        assert!(lib.catalogue().ids_lost());
        assert!(!db.first_start_done().unwrap());
        assert_eq!(db.meta(CATALOGUE_KEY).unwrap(), None, "the restored catalogue is the one remembered");

        // Nothing named: a new data folder, with its report.
        let db = Arc::new(cratarr_store::userdata::UserData::open(None).unwrap());
        let lib = Library::new(None, None, Vec::new(), Default::default(), None, db.clone(), None, None).await.unwrap();
        assert!(!lib.catalogue().ids_lost());
        assert!(db.first_start_done().unwrap());
    }

    /// CR3: crates, queues and waiting jobs name albums too, in a store no table scan sees.
    #[test]
    fn the_stores_in_the_data_folder_are_read_for_ids_in_use() {
        let d = std::env::temp_dir().join(format!("cratarr-top-stores-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(d.join("users/ann")).unwrap();
        assert_eq!(top_in_stores(&d), 0, "nothing there yet");
        std::fs::write(d.join("crates.json"), r#"{"crates":[{"conditions":[{"value":{"of":"al-12"}}]}]}"#).unwrap();
        assert_eq!(top_in_stores(&d), 12);
        std::fs::write(d.join("users/ann/crates.json"), r#"{"favourites":{"like:al-40":true}}"#).unwrap();
        assert_eq!(top_in_stores(&d), 40, "someone else's crates");
        std::fs::write(d.join("queues.json"), r#"[{"tracks":[{"album_id":"al-90","id":"tr-5000"}]}]"#).unwrap();
        assert_eq!(top_in_stores(&d), 90, "an album's, and no track's: those are `track_references`'");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn own_music_is_each_subfolder_with_its_account_on_cratarrs_own_source() {
        let placed = |id: &str| cratarr_store::placement::PlacedLibrary { id: id.into(), name: id.into(), folders: vec![id.into()], paths: Vec::new(), read_only: false };
        let values = [(cratarr_store::settings::OWN_MUSIC.to_string(), serde_json::json!("/own"))].into_iter().collect();
        let libraries = Libraries(vec![LibrarySetting::new("/music", LibraryKind::Main), LibrarySetting::new("/in", LibraryKind::Incoming)]);
        let cfg = SourceConfig { id: "cratarr".into(), kind: crate::source::cratarr::KIND.id.into(), enabled: true, libraries, values };
        let placement = Placement { roots: Vec::new(), libraries: vec![placed("/music"), placed("/in"), placed("/own/ann"), placed("/own/ann/deep"), placed("/elsewhere")] };
        let a = Active { cfg, source: None, placement, error: None };
        let own: Vec<(String, Option<String>)> = a.libraries().into_iter().filter(|u| u.kind == LibraryKind::Own).map(|u| (u.id, u.owner)).collect();
        assert_eq!(own, [("/own/ann".to_string(), Some("ann".to_string()))]);
        assert_eq!(a.kept(), ["/music", "/own/ann"]);
        assert_eq!(a.quality_of("/own/ann"), Quality::Cd, "as a main library, without a setting of its own");
        assert_eq!(a.colour_of("/own/ann").as_deref(), Some(cratarr_store::settings::PALETTE[2]), "after Incoming's and the main libraries'");
    }

    /// The owner's install, 2026-12-27: a library that is in the settings list **and** lies in the own-music folder was
    /// listed twice. `libraries()` appended every placement under that folder without asking whether the settings list
    /// already had it, so ids `4` and `5` (the two accounts' music) came out twice — and an id listed twice is a key
    /// listed twice: the page's `{#each}` over the libraries threw `each_key_duplicate` and Svelte discarded the whole
    /// update, which is why the More music sheet never opened (measured in the app: `0,4,5,4,5,6`).
    #[test]
    fn a_library_the_settings_list_already_has_is_in_use_once_in_its_own_music_folder() {
        let placed = |id: &str, path: &str| cratarr_store::placement::PlacedLibrary { id: id.into(), name: id.into(), folders: vec![path.into()], paths: Vec::new(), read_only: false };
        let values = [(cratarr_store::settings::OWN_MUSIC.to_string(), serde_json::json!("/own"))].into_iter().collect();
        let libraries = Libraries(vec![LibrarySetting::new("0", LibraryKind::Main), LibrarySetting::new("4", LibraryKind::Main)]);
        let cfg = SourceConfig { id: "cratarr".into(), kind: crate::source::cratarr::KIND.id.into(), enabled: true, libraries, values };
        let placement = Placement { roots: Vec::new(), libraries: vec![placed("0", "/music"), placed("4", "/own/ann")] };
        let a = Active { cfg, source: None, placement, error: None };
        let ids: Vec<String> = a.libraries().into_iter().map(|u| u.id).collect();
        assert_eq!(ids, ["0", "4"], "a library the settings list has is one library, wherever its folder lies");
        assert_eq!(a.kept(), ["0", "4"], "and no id may appear twice among the libraries a record is kept in");
        // One entry, and it is what its folder says it is: the own-music entry is the one every reader of `Own` or of
        // `owner` asks (`own_folder`, `own_music_seen`, `may_delete_in`), so folding the two together must keep it.
        let own = a.libraries().into_iter().find(|u| u.id == "4").expect("the library is in use");
        assert_eq!(own.kind, LibraryKind::Own, "the folder it lies in says what it is");
        assert_eq!(own.owner.as_deref(), Some("ann"), "and whose it is: the folder's name is its account's");
    }

    /// 0.17, the owner: own music per account, on or off. Off, the account owns none: no Your music, nothing to add to.
    #[test]
    fn own_music_switched_off_for_an_account_is_none_of_theirs() {
        let placed = |id: &str| cratarr_store::placement::PlacedLibrary { id: id.into(), name: id.into(), folders: vec![id.into()], paths: Vec::new(), read_only: false };
        let values = [(cratarr_store::settings::OWN_MUSIC.to_string(), serde_json::json!("/own")), (cratarr_store::settings::OWN_MUSIC_OFF.to_string(), serde_json::json!(["bo"]))].into_iter().collect();
        let cfg = SourceConfig { id: "cratarr".into(), kind: crate::source::cratarr::KIND.id.into(), enabled: true, libraries: Libraries(vec![LibrarySetting::new("/music", LibraryKind::Main)]), values };
        let placement = Placement { roots: Vec::new(), libraries: vec![placed("/music"), placed("/own/ann"), placed("/own/bo")] };
        let a = Active { cfg, source: None, placement, error: None };
        let own: Vec<(String, Option<String>)> = a.libraries().into_iter().filter(|u| u.kind == LibraryKind::Own).map(|u| (u.id, u.owner)).collect();
        assert_eq!(own, [("/own/ann".to_string(), Some("ann".to_string())), ("/own/bo".to_string(), None)], "the folder stays, no one's");
        assert_eq!(a.own_of("ann").as_deref(), Some("/own/ann"));
        assert_eq!(a.own_of("bo"), None, "nothing to add to");
        assert_eq!(a.own_of("cy").as_deref(), Some("/own/cy"), "on for everyone not named");
        assert_eq!(a.own_folder_of("bo"), None, "off: no folder of theirs");
    }

    /// WR24: own music once placed is named by its library's id, never a path; its folder is still its path, which is what a write
    /// into it is judged by (0.19.9's proof: a copy into own music in use was judged by its id, and refused as "folder not found").
    #[test]
    fn own_music_in_use_is_named_by_its_id_and_judged_by_its_folder() {
        let placed = |id: &str, path: &str| cratarr_store::placement::PlacedLibrary { id: id.into(), name: id.into(), folders: vec![path.into()], paths: Vec::new(), read_only: false };
        let values = [(cratarr_store::settings::OWN_MUSIC.to_string(), serde_json::json!("/own"))].into_iter().collect();
        let cfg = SourceConfig { id: "cratarr".into(), kind: crate::source::cratarr::KIND.id.into(), enabled: true, libraries: Libraries(vec![LibrarySetting::new("/music", LibraryKind::Main)]), values };
        let placement = Placement { roots: Vec::new(), libraries: vec![placed("1", "/music"), placed("7", "/own/ann")] };
        let a = Active { cfg, source: None, placement, error: None };
        assert_eq!(a.own_of("ann").as_deref(), Some("7"), "in use: its id");
        assert_eq!(a.own_folder_of("ann"), Some(std::path::PathBuf::from("/own/ann")), "its folder, by its path");
        assert_eq!(a.own_of("cy").as_deref(), Some("/own/cy"), "not made: its path");
        assert_eq!(a.own_folder_of("cy"), Some(std::path::PathBuf::from("/own/cy")));
    }

    /// A second main library's track was on no list of folders here, so it could not be added to a playlist, one by one or among
    /// others, and nothing said so. The lines start from the lowest folder in use, whichever library the list puts first.
    #[test]
    fn a_track_has_a_line_in_every_library() {
        let root = |folder: &str| placement::FolderRoot { folder: folder.into(), root: format!("{folder}/") };
        let placement = Placement { roots: vec![root("/annex"), root("/music"), root("/second"), root("/in")], libraries: Vec::new() };
        let cfg = SourceConfig { id: "cratarr".into(), kind: crate::source::cratarr::KIND.id.into(), enabled: true, libraries: Default::default(), values: Default::default() };
        let a = Active { cfg, source: None, placement, error: None };
        let folders: cratarr_store::catalogue::InUse = [(cratarr_domain::ids::FolderKey::of_row(0), "/music".into()), (cratarr_domain::ids::FolderKey::of_row(1), "/second".into()), (cratarr_domain::ids::FolderKey::of_row(2), "/in".into()), (cratarr_domain::ids::FolderKey::of_row(3), "/annex".into())].into_iter().collect();
        let line = |path: &str| {
            let track = cratarr_store::source::Track { id: "t".into(), title: "T".into(), artist: None, album: None, album_id: None, path: Some(path.into()), library_id: None };
            a.line(&folders, &track)
        };
        assert_eq!(line("/music/A/1.flac").as_deref(), Some("A/1.flac"));
        assert_eq!(line("/second/A/1.flac").as_deref(), Some("../second/A/1.flac"), "a second main library's");
        assert_eq!(line("/in/A/1.flac").as_deref(), Some("../in/A/1.flac"));
        assert_eq!(line("/annex/A/1.flac").as_deref(), Some("../annex/A/1.flac"), "one the list puts first, its id the highest");
        assert_eq!(line("/elsewhere/A/1.flac"), None);
    }

    /// CU17 (LI8's sweep): a source of Cratarr's own is handed its folders' ids at every start, whatever shape its settings are in
    /// (a 0.17 path here), so it never names a library by its folder's path.
    #[tokio::test]
    async fn cratarrs_own_source_names_its_libraries_by_id_at_every_start() {
        let d = std::env::temp_dir().join(format!("cratarr-by-id-{}", std::process::id()));
        std::fs::create_dir_all(d.join(cratarr_store::playlists::PLAYLIST_DIR)).unwrap();
        let music = d.join("music").to_string_lossy().into_owned();
        let values = [("folders".to_string(), serde_json::json!([music]))].into_iter().collect();
        let cfg = SourceConfig { id: "cratarr".into(), kind: crate::source::cratarr::KIND.id.into(), enabled: true, libraries: Libraries(vec![LibrarySetting::new(music.clone(), LibraryKind::Main)]), values };
        let db = Arc::new(cratarr_store::userdata::UserData::open(None).unwrap());
        let lib = Library::new(None, Some(d.to_string_lossy().into_owned()), vec![cfg], Default::default(), None, db, None, None).await.unwrap();
        let id = lib.catalogue().ids_by_path().unwrap().get(&music).copied().expect("the start gives its folder an id");
        let source = lib.live()[0].source.clone().expect("started");
        let named: Vec<String> = source.libraries().await.unwrap().into_iter().map(|l| l.id).collect();
        assert_eq!(named, [id.to_string()], "by its folder's id, never its path");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 0101 point 1: a main library's folder is one of the catalogue's first ones, the main libraries' (Keep's and
    /// Replace's targets, out of Lidarr's reach); while no server has answered, the last main folder stands in.
    #[tokio::test]
    async fn the_main_libraries_folders_are_the_catalogues_first() {
        let d = std::env::temp_dir().join(format!("cratarr-mains-{}", std::process::id()));
        std::fs::create_dir_all(d.join(cratarr_store::playlists::PLAYLIST_DIR)).unwrap();
        let db = Arc::new(cratarr_store::userdata::UserData::open(None).unwrap());
        let lib = Library::new(None, Some(d.to_string_lossy().into_owned()), Vec::new(), Default::default(), None, db, None, None).await.unwrap();
        assert_eq!(lib.main_folders(), [0]);
        assert!(lib.is_main(FolderKey::of_row(0)));
        assert!(!lib.is_main(FolderKey::of_row(1)) && !lib.is_main(FolderKey::of_row(-1)), "no folder there");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 0101 point 1: several main libraries, the first taking every fallback, each folder once, a main library's never
    /// again as Incoming's; the catalogue's folders the main ones' first, in order.
    #[test]
    fn several_main_libraries_come_first_each_folder_once() {
        let v = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let f = folders_of(v(&["/m1", "/m2", "/m1"]), v(&["/o1", "/m1", "/o1"]), v(&["/i2", "/m2", "/i1", "/o1"]), None);
        assert_eq!(f.music.as_deref(), Some("/m1"));
        assert_eq!(f.more_main, v(&["/m2"]));
        assert_eq!(f.own, v(&["/o1"]), "each folder once, a main library's never own music's");
        assert_eq!(f.incoming, v(&["/i1", "/i2"]));
        assert_eq!(f.all(), v(&["/m1", "/m2", "/o1", "/i1", "/i2"]));
        let f = folders_of(Vec::new(), Vec::new(), v(&["/i1"]), Some("/old"));
        assert_eq!(f.music.as_deref(), Some("/old"), "no main library has answered: the last one stands in");
    }

    /// 0101: the user data remembers which catalogue its ids are of; another one is lost ids.
    #[test]
    fn which_catalogue_the_ids_are_of() {
        assert_eq!(ids_state(None, "g1"), Ids::Remember);
        assert_eq!(ids_state(Some("g1"), "g1"), Ids::Same);
        assert_eq!(ids_state(Some("g1"), "g2"), Ids::Lost);
    }

    #[test]
    fn a_library_switched_off_leaves_out_the_folders_only_it_keeps() {
        let placed = |id: &str, folders: &[&str]| placement::PlacedLibrary {
            id: id.into(),
            name: id.into(),
            folders: folders.iter().map(|f| f.to_string()).collect(),
            paths: Vec::new(),
            read_only: false,
        };
        let mut cfg = SourceConfig { id: "jf".into(), kind: "jellyfin".into(), enabled: true, libraries: Default::default(), values: Default::default() };
        cfg.libraries = Libraries(vec![
            LibrarySetting::new("m", LibraryKind::Main),
            LibrarySetting::new("in", LibraryKind::Incoming),
            LibrarySetting::new("both", LibraryKind::Incoming),
        ]);
        let placement = Placement {
            roots: Vec::new(),
            libraries: vec![placed("m", &["/music"]), placed("in", &["/incoming"]), placed("both", &["/incoming", "/new"]), placed("unused", &["/films"])],
        };
        let a = Active { cfg, source: None, placement, error: None };
        assert_eq!(a.kept(), ["m"]);
        let off = |keys: &[&str]| folders_switched_off(&a, &keys.iter().map(|k| k.to_string()).collect::<Vec<_>>());
        assert!(off(&[]).is_empty(), "nothing switched off: every library");
        assert_eq!(off(&["jf/m"]), ["/music"]);
        assert_eq!(off(&["jf/in"]), Vec::<String>::new(), "another library on keeps /incoming");
        assert_eq!(off(&["jf/in", "jf/both"]), ["/incoming", "/new"]);
        assert!(off(&["other/m", "jf/unused", "jfx/m"]).is_empty(), "another server's, an unused library's: nothing");
    }
}
