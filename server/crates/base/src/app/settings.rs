//! Settings (decision 0011): the page's view of everything configurable, checking a draft, and saving: the servers go
//! to the library, Lidarr and the trash days to Incoming.

use cratarr_domain::ids::FolderKey;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use serde::Serialize;

use super::incoming_base::{LidarrView, lidarr_pair, lidarr_view};
use super::library::{Active, Library, derive_folders, epoch_now, label_of};
use super::settings_base::{SettingsIncoming, SettingsPlaylists};
use cratarr_store::app::error::ToggleError;
use super::VERSION;
use cratarr_store::placement;
use cratarr_gate::ports::Files;
use cratarr_store::{
    settings, settings::ChangeError, settings::FETCHERS, settings::LibraryKind, settings::NAME_MOST, settings::Origin,
    settings::OWN_MUSIC, settings::OWN_MUSIC_OFF, settings::SourceConfig, settings::valid_colour,
};
use crate::source;
use cratarr_store::{source::Choice, source::Field, source::FieldKind, source::Source, source::Status, source::Values};

/// Set by the container, so shown but not editable.
#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct FixedSettings {
    pub bind: String,
}

#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct KindView {
    pub id: &'static str,
    pub label: &'static str,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct SourceView {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub enabled: bool,
    /// Secrets left out; see `secrets_set`.
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "Record<string, string | Array<string>>"))]
    pub values: cratarr_store::source::Values,
    pub secrets_set: Vec<String>,
    pub status: Status,
    pub choices: BTreeMap<String, Vec<Choice>>,
    /// Its libraries in use, in order, as saved (0101 point 1).
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Vec<cratarr_store::settings::LibrarySetting>"))]
    pub libraries: settings::Libraries,
    /// Its music libraries and where Cratarr sees their files (decision 0009).
    pub server_libraries: Vec<placement::PlacedLibrary>,
    /// Each used library's quality limit and colour as they apply (its own, else its use's and the palette's;
    /// decision 0034).
    pub policies: BTreeMap<String, EffectivePolicy>,
    /// Each used library's issues (IS.10: the same as Health's items naming it, words and fix alike), by its id: a held walk
    /// (CU17, LS13).
    pub issues: BTreeMap<String, Vec<cratarr_domain::issues::Issue>>,
    /// Why the source could not be connected or its choices not filled, if so.
    pub error: Option<String>,
}

/// A used library's settings as they apply (decision 0034).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct EffectivePolicy {
    pub quality: settings::Quality,
    /// Its dot (every library has one, 0101 point 1).
    pub colour: Option<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct SettingsView {
    pub sources: Vec<SourceView>,
    pub kinds: Vec<KindView>,
    /// Whether the sources come from the settings file or (first run) the environment.
    pub origin: Origin,
    pub fixed: FixedSettings,
    /// `None` when CRATARR_DATA_DIR is unset: nothing can be saved.
    pub settings_file: Option<String>,
    pub playlists: usize,
    pub version: &'static str,
    /// Epoch seconds.
    pub started: i64,
    /// Where the Music libraries' files are, as Cratarr sees them: the playlists live there.
    pub music_folder: Option<String>,
    /// `None` when no Lidarr is set.
    pub lidarr: Option<LidarrView>,
    pub tag_rules: cratarr_domain::list_values::Rules,
    /// How long albums deleted from Incoming stay in the trash.
    pub trash_days: u32,
    pub catalogue: Option<cratarr_store::catalogue::Status>,
    /// The saved naming template of Music; `None`: the one the library follows (see `NamingView`).
    pub naming: Option<String>,
    /// The libraries' colours to choose from (decision 0034), as a new one gets them.
    pub palette: &'static [&'static str],
}

/// A naming template measured against the Music library (decision 0013), for the Settings page.
#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct NamingView {
    /// The one measured: the one asked about, else the saved one, else the one the library follows.
    pub template: String,
    pub folders: cratarr_core::naming::Share,
    pub files: cratarr_core::naming::Share,
    /// An album of the library named by it: `folder/first file`.
    pub example: Option<String>,
}

/// How long the library's names stay in memory for checking templates.
const NAMES_SECS: i64 = 600;

pub struct SettingsService {
    lib: Arc<Library>,
    files: Arc<dyn Files>,
    playlists: Arc<dyn SettingsPlaylists>,
    incoming: Arc<dyn SettingsIncoming>,
    origin: std::sync::RwLock<Origin>,
    bind: String,
    settings_path: Option<PathBuf>,
    started: i64,
    /// The Music library's albums as naming sees them, and when they were read (epoch seconds).
    names: tokio::sync::Mutex<Option<(i64, Arc<Vec<cratarr_core::naming::Album>>)>>,
    /// What each server and Lidarr said, by what was asked (their settings, the folders), for [ASKED_FOR] (decided
    /// 2026-10-23: a page that asked for the settings over and over asked Jellyfin as often).
    asked: std::sync::Mutex<HashMap<String, (std::time::Instant, Asked)>>,
}

/// How long a server's answers for the Settings page are used again.
const ASKED_FOR: std::time::Duration = std::time::Duration::from_secs(10);

#[derive(Clone)]
enum Asked {
    Source(SourceView),
    Lidarr(Option<LidarrView>),
}

impl SettingsService {
    pub fn new(
        lib: Arc<Library>,
        files: Arc<dyn Files>,
        playlists: Arc<dyn SettingsPlaylists>,
        incoming: Arc<dyn SettingsIncoming>,
        bind: String,
        data_dir: Option<&str>,
        origin: Origin,
    ) -> Self {
        Self {
            lib,
            files,
            playlists,
            incoming,
            origin: std::sync::RwLock::new(origin),
            bind,
            settings_path: data_dir.map(|d| PathBuf::from(d).join("settings.json")),
            started: epoch_now(),
            names: tokio::sync::Mutex::new(None),
            asked: std::sync::Mutex::default(),
        }
    }

    /// Music's albums with the tags naming reads, from the catalogue, kept for `NAMES_SECS`.
    #[allow(clippy::await_holding_invalid_type, reason = "Music's names: one key, so waiting is sharing")]
    async fn music_names(&self) -> Result<Arc<Vec<cratarr_core::naming::Album>>> {
        let mut kept = self.names.lock().await;
        if let Some((at, albums)) = kept.as_ref().filter(|(at, _)| epoch_now() - at < NAMES_SECS) {
            let _ = at;
            return Ok(albums.clone());
        }
        let albums = Arc::new(self.names_in(FolderKey::of_row(0)).await?);
        *kept = Some((epoch_now(), albums.clone()));
        Ok(albums)
    }

    /// The albums of the library at catalogue folder `folder`, with the tags naming reads, from the catalogue.
    async fn names_in(&self, folder: FolderKey) -> Result<Vec<cratarr_core::naming::Album>> {
        let lib = self.lib.clone();
        cratarr_core::run::spawn_blocking(move || lib.names_in(folder)).await.map_err(|e| anyhow::anyhow!("{e}"))?
    }

    /// Work out how each main library names its albums (PL1), once a start, while Settings saves no template: what Keep and
    /// Replace place by (`Library::layout`). A library still being read stays pending; once the catalogue's pass is done, an empty
    /// library, one mostly untitled, or one whose folders no candidate fits by half has none to infer. A layout replaces the one
    /// kept from an earlier start, and the placings waiting for it are woken. About once a minute (the app's sync).
    pub async fn infer_naming(&self) {
        if self.lib.templates().0.is_some() {
            return;
        }
        let read_done = self.lib.catalogue().passed();
        let mut decided = false;
        for folder in self.lib.main_folders() {
            if self.lib.layout_decided(FolderKey::of_row(folder)) {
                continue;
            }
            let Ok(albums) = self.names_in(FolderKey::of_row(folder)).await else { continue };
            let Ok(Some(found)) = cratarr_core::run::spawn_blocking(move || cratarr_core::naming::layout_of(&albums, read_done)).await else { continue };
            match &found {
                Some(t) => tracing::info!("naming: library {folder} follows {t}"),
                None => tracing::info!("naming: library {folder} has no layout to infer"),
            }
            self.lib.set_layout(FolderKey::of_row(folder), found, epoch_now());
            decided = true;
        }
        if decided {
            self.incoming.layouts_known();
        }
    }

    /// Measure a naming template against Music: `draft` as typed on the page, else the one in use.
    pub async fn naming(&self, draft: Option<&str>) -> Result<NamingView, ToggleError> {
        let draft = draft
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(|d| d.parse::<cratarr_core::naming::Template>().map_err(|e| ToggleError::BadSettings(e.to_string())))
            .transpose()?;
        let albums = self.music_names().await?;
        if draft.is_none() && self.lib.templates() == (None, None) {
            self.infer_naming().await;
        }
        let template = draft.unwrap_or_else(|| self.lib.template());
        let view = cratarr_core::run::spawn_blocking(move || {
            let measured = cratarr_core::naming::check(&template, &albums);
            NamingView {
                template: template.to_string(),
                folders: measured.folders,
                files: measured.files,
                example: cratarr_core::naming::example(&template, &albums),
            }
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(view)
    }

    fn kinds() -> Vec<KindView> {
        source::KINDS.iter().map(|k| KindView { id: k.id, label: k.label, fields: (k.fields)() }).collect()
    }

    /// Status, choices and a fresh look at where its libraries lie. `source` is `None` when it could not be
    /// connected.
    /// What was asked as `key` within [ASKED_FOR], else asked now and kept.
    fn asked_before(&self, key: &str) -> Option<Asked> {
        let mut asked = self.asked.lock().unwrap_or_else(|p| p.into_inner());
        asked.retain(|_, (at, _)| at.elapsed() < ASKED_FOR);
        asked.get(key).map(|(_, a)| a.clone())
    }

    fn keep_asked(&self, key: String, a: Asked) {
        self.asked.lock().unwrap_or_else(|p| p.into_inner()).insert(key, (std::time::Instant::now(), a));
    }

    /// A server as the Settings page shows it: asked of it at most every [ASKED_FOR] for the same settings and folders.
    async fn view_of(&self, cfg: &SourceConfig, source: Option<&dyn Source>, error: Option<String>) -> SourceView {
        let key = format!("source {} {:?} {:?} {}", serde_json::to_string(cfg).unwrap_or_default(), error, self.lib.place_folders(), source.is_some());
        if let Some(Asked::Source(v)) = self.asked_before(&key) {
            return v;
        }
        let v = self.ask_view_of(cfg, source, error).await;
        self.keep_asked(key, Asked::Source(v.clone()));
        v
    }

    async fn ask_view_of(&self, cfg: &SourceConfig, source: Option<&dyn Source>, error: Option<String>) -> SourceView {
        let (values, secrets_set) = redact(cfg);
        let mut view = SourceView {
            id: cfg.id.clone(),
            kind: cfg.kind.clone(),
            label: label_of(cfg),
            enabled: cfg.enabled,
            values,
            secrets_set,
            status: Status::default(),
            choices: BTreeMap::new(),
            libraries: cfg.libraries.clone(),
            server_libraries: Vec::new(),
            policies: cfg
                .libraries
                .0
                .iter()
                .map(|l| (l.id.clone(), EffectivePolicy { quality: cfg.libraries.quality_of(&l.id), colour: cfg.libraries.colour_of(&l.id) }))
                .collect(),
            issues: BTreeMap::new(),
            error,
        };
        let Some(s) = source else { return view };
        let places = self.lib.place_folders();
        let (status, choices, placed) = tokio::join!(s.status(), s.options(), placement::place(s, &places, &cfg.libraries));
        view.status = status.unwrap_or_default();
        match choices {
            Ok(c) => view.choices = c,
            Err(e) => {
                view.error.get_or_insert(format!("{e:#}"));
            }
        }
        match placed {
            Ok(p) => {
                let (files, own) = (self.files.clone(), cfg.own_music());
                view.server_libraries = cratarr_core::run::spawn_blocking(move || {
                    let mut libs = p.libraries;
                    // Own music is no setting of a library: its folder's (0101 point 9).
                    // By its folder's path, never its id (CU17): own music is the own-music folder's subfolders.
                    let folder = |l: &cratarr_store::placement::PlacedLibrary| l.paths.first().or(l.folders.first()).map(|p| std::path::PathBuf::from(p.trim_end_matches('/')));
                    libs.retain(|l| own.is_none() || folder(l).as_deref().and_then(std::path::Path::parent) != own.as_deref());
                    for l in &mut libs {
                        l.read_only = !l.folders.is_empty() && !l.folders.iter().all(|f| files.can_write(std::path::Path::new(f)));
                    }
                    libs
                })
                .await
                .unwrap_or_default();
            }
            Err(e) => {
                view.error.get_or_insert(format!("cannot list the libraries: {e:#}"));
            }
        }
        view
    }

    pub async fn view(&self, acting: &cratarr_core::serve::who::Acting) -> Result<SettingsView> {
        let mut sources = Vec::new();
        for a in self.lib.live().iter() {
            // A disabled source is shown with its choices too, so it can be checked before switching it on.
            let probe;
            let s: Option<&dyn Source> = match (&a.source, a.cfg.enabled) {
                (Some(s), _) => Some(&**s),
                (None, false) => {
                    probe = source::kind(&a.cfg.kind).and_then(|k| source::connect_handed(k, &a.cfg.values, true, self.lib.served().as_ref()).ok());
                    probe.as_deref()
                }
                (None, true) => None,
            };
            sources.push(self.view_of(&a.cfg, s, a.error.clone()).await);
        }
        // Each library's issues now (IS.10, CU17 LS13): the server's view above is kept a while, what is wrong with a library not.
        let lib = self.lib.clone();
        let held = cratarr_core::run::spawn_blocking(move || lib.held_issues()).await.map_err(|e| anyhow::anyhow!("{e}"))?.unwrap_or_else(|e| {
            tracing::warn!("the libraries' held walks not read: {e:#}");
            Vec::new()
        });
        for v in &mut sources {
            v.issues = BTreeMap::new();
            for (_, library, issue) in held.iter().filter(|(s, _, _)| *s == v.id) {
                v.issues.entry(library.clone()).or_default().push(issue.clone());
            }
        }
        let origin = *self.origin.read().unwrap_or_else(|p| p.into_inner());
        // Read before the struct below: a lock guard must not live across its awaits.
        let tag_rules = self.lib.tag_rules();
        let music_folder = self.lib.music();
        let (lidarr_cfg, lidarr_client) = self.incoming.lidarr_state();
        let key = format!("lidarr {:?} {}", lidarr_cfg.as_ref().map(|c| (&c.url, &c.api_key)), lidarr_client.is_some());
        let lidarr = match self.asked_before(&key) {
            Some(Asked::Lidarr(v)) => v,
            _ => {
                let v = lidarr_view(lidarr_cfg.as_ref(), lidarr_client).await;
                self.keep_asked(key, Asked::Lidarr(v.clone()));
                v
            }
        };
        Ok(SettingsView {
            sources,
            kinds: Self::kinds(),
            origin,
            fixed: FixedSettings { bind: self.bind.clone() },
            settings_file: self.settings_path.as_ref().map(|p| p.display().to_string()),
            playlists: self.playlists.count(acting).await?,
            version: VERSION,
            started: self.started,
            music_folder,
            lidarr,
            tag_rules,
            trash_days: self.incoming.trash_days(),
            catalogue: {
                let c = self.lib.catalogue();
                cratarr_core::run::spawn_blocking(move || c.status()).await.ok().and_then(Result::ok)
            },
            naming: self.lib.templates().0.map(|t| t.to_string()),
            palette: &cratarr_store::settings::PALETTE,
        })
    }

    /// One source as the page is filling it in: connect with what is there (a blank secret means the saved one,
    /// under the same rules as saving) and show its status, choices and libraries. Nothing is saved.
    pub async fn preview(&self, draft: SourceConfig) -> Result<SourceView, ToggleError> {
        let saved: Vec<SourceConfig> = self.lib.live().iter().map(|a| a.cfg.clone()).collect();
        let cfg = merge(&saved, vec![draft])?.remove(0);
        let kind = source::kind(&cfg.kind).ok_or_else(|| ToggleError::BadSettings("unknown kind of source".into()))?;
        let s = source::connect_handed(kind, &cfg.values, true, self.lib.served().as_ref()).map_err(|e| ToggleError::BadSettings(format!("{e:#}")))?;
        Ok(self.view_of(&cfg, Some(&*s), None).await)
    }

    /// Check a Lidarr as the page fills it in (a blank key means the saved one, under the rules of saving). Nothing
    /// is saved.
    pub async fn preview_lidarr(&self, draft: settings::LidarrConfig) -> Result<Option<LidarrView>, ToggleError> {
        let saved = self.incoming.lidarr_state().0;
        let cfg = settings::merge_lidarr(saved.as_ref(), draft)?;
        let client = cfg.as_ref().and_then(|c| cratarr_fetchers::lidarr::Lidarr::new(&c.url, &c.api_key).ok());
        Ok(lidarr_view(cfg.as_ref(), client).await)
    }

    /// The tag rules alone saved (the Catalogue sheet's genre aliases, 0.15): every source as it is.
    pub async fn save_tag_rules(&self, rules: cratarr_domain::list_values::Rules, acting: &cratarr_core::serve::who::Acting) -> Result<SettingsView, ToggleError> {
        let sources: Vec<SourceConfig> = self.lib.live().iter().map(|a| a.cfg.clone()).collect();
        self.save(sources, Some(rules), None, None, None, acting).await
    }

    /// The tag rules as kept.
    pub fn tag_rules(&self) -> cratarr_domain::list_values::Rules {
        self.lib.tag_rules()
    }

    /// Check every enabled source against its server, then save the list and switch over. Nothing is saved if a
    /// check fails. The Music libraries' files hold the playlists, so Cratarr must see them, all in one folder.
    /// `tag_rules`: `None` keeps what is saved.
    /// `lidarr`: `None` keeps the saved one; a blank address removes it.
    /// `naming`: `None` keeps the saved template; a blank one goes back to the one the library follows.
    #[allow(clippy::await_holding_invalid_type, reason = "the library's `changing`: one change of it at a time")]
    pub async fn save(
        &self,
        drafts: Vec<SourceConfig>,
        tag_rules: Option<cratarr_domain::list_values::Rules>,
        lidarr: Option<settings::LidarrConfig>,
        trash_days: Option<u32>,
        naming: Option<String>,
        acting: &cratarr_core::serve::who::Acting,
    ) -> Result<SettingsView, ToggleError> {
        let Some(path) = self.settings_path.clone() else { return Err(ToggleError::SettingsReadOnly) };
        let _one_at_a_time = self.lib.changing.lock().await;
        let old_lidarr = self.incoming.lidarr_state().0;
        let lidarr = match lidarr {
            Some(draft) => settings::merge_lidarr(old_lidarr.as_ref(), draft)?,
            None => old_lidarr,
        };
        let lidarr = lidarr_pair(lidarr);
        if let Some(cfg) = lidarr.0.as_ref().filter(|c| c.enabled) {
            let client = lidarr.1.as_ref().ok_or_else(|| ToggleError::BadSettings("Lidarr: the API key is not usable".into()))?;
            client.version().await.map_err(|e| ToggleError::BadSettings(format!("Lidarr at {}: {e:#}", cfg.url)))?;
        }
        let old_rules = self.lib.tag_rules();
        let places = self.lib.place_folders();
        let tag_rules = tag_rules.unwrap_or(old_rules);
        // The default for new libraries and own music: "&" is no genre separator (OQ-GEN-21, GEN.63).
        tag_rules.encoding.check().map_err(|why| ToggleError::BadSettings(format!("For new libraries and own music: {why}")))?;
        let trash_days = trash_days.unwrap_or_else(|| self.incoming.trash_days());
        if !(1..=3650).contains(&trash_days) {
            return Err(ToggleError::BadSettings("keep deleted albums for 1 to 3650 days".into()));
        }
        let naming = match naming.as_deref().map(str::trim) {
            None => self.lib.templates().0,
            Some("") => None,
            Some(t) => Some(t.parse::<cratarr_core::naming::Template>().map_err(|e| ToggleError::BadSettings(format!("Naming: {e}")))?),
        };
        let saved: Vec<SourceConfig> = self.lib.live().iter().map(|a| a.cfg.clone()).collect();
        // Libraries of Cratarr's own by id before anything is checked (CU17): the moves this save asks for, a library added by its
        // path given its id (R7a, LI15 (a)).
        let (drafts, moves) = {
            let (cat, was) = (self.lib.catalogue(), saved.clone());
            cratarr_core::run::spawn_blocking(move || {
                let mut drafts = drafts;
                libraries_by_id(&was, &mut drafts, &cat).map(|moves| (drafts, moves))
            })
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))??
        };
        let mut merged = merge(&saved, drafts)?;
        // Each folder's id by its path as it will be after the moves (as one set: two exchanged), for the libraries placed below.
        let mut ids = self.lib.folder_ids();
        ids.retain(|_, v| !moves.iter().any(|(id, _)| id == v));
        ids.extend(moves.iter().map(|(id, to)| (to.clone(), *id)));
        // Each library its own tag rules (OQ-GEN-22): one sent without keeps its saved ones, a new one starts from the default
        // as it stands now.
        settings::fill_tag_rules(&mut merged, &saved, &tag_rules.encoding);
        let mut next = Vec::with_capacity(merged.len());
        // The folders chosen before this save: each stays as long as it lies where it was chosen (0044), so only one this save
        // adds or changes is checked against the mounts (a genre merge saves the tag rules, never a folder).
        let chosen_before: Vec<String> = saved
            .iter()
            .filter(|c| c.kind == crate::source::cratarr::KIND.id)
            .flat_map(|c| cratarr_store::source::list(&c.values, "folders"))
            .collect();
        for cfg in merged.iter().cloned() {
            if cfg.kind == crate::source::cratarr::KIND.id {
                chosen_folders_ok(&cfg, &chosen_before, self.lib.data_dir())?;
            }
            let a = Active::start(cfg, &places, &ids, self.lib.served().as_ref()).await;
            if a.cfg.enabled {
                let bad = |why: String| ToggleError::BadSettings(format!("{}: {why}", a.cfg.id));
                let s = a.source.as_ref().ok_or_else(|| bad(a.error.clone().unwrap_or_else(|| "cannot connect".into())))?;
                let st = s.status().await.map_err(|e| bad(format!("{e:#}")))?;
                if !st.connected {
                    return Err(bad(st.error.unwrap_or_else(|| "not connected".into())));
                }
                // Its main libraries checked when they or the source changed, not on every save: a main library's folder
                // out of reach for a while (unmounted) must not stop the trash days or the naming from being saved
                // (2026-11-02).
                let as_saved = saved.iter().any(|s| s.id == a.cfg.id && s.kind == a.cfg.kind && s.libraries == a.cfg.libraries && s.values == a.cfg.values);
                for id in a.main().iter().filter(|_| !as_saved) {
                    match a.placement.libraries.iter().find(|l| &l.id == id) {
                        None => return Err(bad("a main library is no longer on the server".into())),
                        Some(l) if l.folders.is_empty() => {
                            return Err(ToggleError::BadSettings(format!("Cratarr can't see the files of {}", l.name)));
                        }
                        Some(_) => {}
                    }
                }
            }
            next.push(Arc::new(a));
        }
        // Several main libraries in folders of their own are fine (0101 point 1: equal; playlists live in the database).
        let music_folder = derive_folders(&next, self.lib.music().as_deref()).music;
        let to_save = settings::Saved {
            sources: merged,
            music_folder,
            tag_rules: tag_rules.clone(),
            lidarr: lidarr.0.clone(),
            lidarr_removed: settings::lidarr_removed(lidarr.0.as_ref(), &|k: &str| std::env::var(k).ok()),
            trash_days,
            naming: naming.as_ref().map(|t| t.to_string()),
        };
        cratarr_core::run::spawn_blocking(move || settings::save(&path, &to_save))
            .await
            .map_err(|e| anyhow::anyhow!("saving settings: {e}"))??;
        // The folders follow their libraries (CU17, LI5), once the settings say so: a start replays what a stop cut off.
        let cat = self.lib.catalogue();
        cratarr_core::run::spawn_blocking(move || cat.move_folders(&moves)).await.map_err(|e| anyhow::anyhow!("moving folders: {e}"))??;
        self.lib.set_tag_rules(tag_rules);
        self.lib.set_saved_template(naming);
        self.incoming.apply_settings(lidarr, trash_days);
        self.lib.switch_to(next).await?;
        // Each folder's tag rules at once (OQ-GEN-22, GEN.7): the crates' next read and the served library's next check go by
        // them, a library's own and the default as just saved.
        let rules = self.lib.folder_rules();
        self.lib.catalogue().set_folder_rules(rules.clone());
        if let Some(serve) = self.lib.served() {
            serve.set_rules(rules);
        }
        // Servers may have changed: link their tracks again soon.
        self.lib.catalogue().poke();
        *self.origin.write().unwrap_or_else(|p| p.into_inner()) = Origin::File;
        self.incoming.forget_lists().await;
        tracing::info!("settings saved and applied");
        drop(_one_at_a_time);
        Ok(self.view(acting).await?)
    }
}

/// CU17 (LI5, LI12, LI15 (a), R7a): each library of Cratarr's own named by its id before the save is checked; the moves it asks for
/// (a folder's id for life, its new path). A library moves only where the page changed its path (`path` ≠ `was`, the path the page
/// opened it with); any other path it sends is an older page's, so the library keeps the path it has, and the chosen folders' entry
/// for it is that path (LI12). A library added by its path is the folder whose files are there, its own place showing nothing (a
/// mount moved outside Cratarr), sampled here, before its Keep tos are checked (LI15 (a)); else its folder's id, one never given
/// where it has none. `was` is never saved. Blocking (the catalogue).
fn libraries_by_id(saved: &[SourceConfig], drafts: &mut [SourceConfig], cat: &cratarr_store::catalogue::Catalogue) -> Result<Vec<(i64, String)>, ToggleError> {
    use cratarr_store::catalogue::library_ids::is_id;
    let trim = |p: &str| p.trim_end_matches('/').to_string();
    let mut moves: Vec<(i64, String)> = Vec::new();
    for d in drafts.iter_mut().filter(|d| d.kind == cratarr_store::source::CRATARR) {
        let prev = saved.iter().find(|s| s.id == d.id && s.kind == d.kind);
        let saved_path = |id: &str| prev.and_then(|p| p.libraries.get(id)).and_then(|l| l.path.clone());
        let taken: Vec<i64> = d.libraries.0.iter().filter_map(|l| l.id.parse().ok()).collect();
        // Each library: (the path the page sent, the path it opened it with, its path now).
        let mut named: Vec<(String, Option<String>, String)> = Vec::new();
        // A library added by its path: (that path, its id).
        let mut added: Vec<(String, String)> = Vec::new();
        for l in d.libraries.0.iter_mut().filter(|l| l.kind != LibraryKind::Own) {
            let was = l.was.take();
            if is_id(&l.id) {
                let sent = l.path.clone();
                let to = match (&sent, &was) {
                    (Some(p), Some(w)) if trim(p) != trim(w) => {
                        let id: i64 = l.id.parse().map_err(|_| ToggleError::BadSettings(format!("{}: {} is no library id", d.id, l.id)))?;
                        moves.push((id, trim(p)));
                        Some(trim(p))
                    }
                    _ => saved_path(&l.id).or_else(|| sent.clone()),
                };
                if let Some(to) = to {
                    named.push((sent.unwrap_or_else(|| to.clone()), was, to.clone()));
                    l.path = Some(to);
                }
            } else {
                let sent = l.path.clone().unwrap_or_else(|| l.id.clone());
                let at = trim(&sent);
                let id = match cat.moved_here(&at, &taken)? {
                    Some(h) => h,
                    None => {
                        cat.give_ids(std::slice::from_ref(&at))?;
                        cat.ids_by_path()?.get(&at).copied().ok_or_else(|| ToggleError::BadSettings(format!("{}: {at} has no folder id", d.id)))?
                    }
                };
                moves.push((id, at.clone()));
                added.push((trim(&l.id), id.to_string()));
                named.push((sent, None, at.clone()));
                l.id = id.to_string();
                l.path = Some(at);
            }
        }
        // A Keep to naming a library added by its path names its id.
        for l in d.libraries.0.iter_mut() {
            if let Some((_, id)) = l.keep_to.as_deref().filter(|k| !is_id(k)).and_then(|k| added.iter().find(|(p, _)| *p == trim(k))) {
                l.keep_to = Some(id.clone());
            }
        }
        // The chosen folders by library: an entry the page sent as a library's path, else as the path it opened it with, is that
        // library's path now (one stale on an older page, LI12; an exchange's two, LI15 (b), by what each was sent as first).
        if d.values.contains_key("folders") {
            let mut folders: Vec<String> = Vec::new();
            for f in cratarr_store::source::list(&d.values, "folders") {
                let f = named
                    .iter()
                    .find(|(sent, _, _)| trim(sent) == trim(&f))
                    .or_else(|| named.iter().find(|(_, was, _)| was.as_deref().is_some_and(|w| trim(w) == trim(&f))))
                    .map_or(f, |(_, _, to)| to.clone());
                if !folders.contains(&f) {
                    folders.push(f);
                }
            }
            d.values.insert("folders".into(), serde_json::json!(folders));
        }
    }
    Ok(moves)
}

/// Cratarr's chosen folders (decision 0044): each a plain absolute path inside its mounts (one gone since may stay, as
/// long as it lies there; its row says it is not found). One in `chosen_before`, unchanged by this save, is not checked again.
fn chosen_folders_ok(cfg: &SourceConfig, chosen_before: &[String], data_dir: Option<&str>) -> Result<(), ToggleError> {
    let Some(v) = cfg.values.get("folders") else { return Ok(()) };
    let list = v.as_array().ok_or_else(|| ToggleError::BadSettings("Folders: not a list of folders".into()))?;
    let roots = crate::folders::roots(data_dir);
    for f in list {
        let p = f.as_str().ok_or_else(|| ToggleError::BadSettings("Folders: not a list of folders".into()))?;
        if !chosen_before.iter().any(|b| b == p) && !folder_in(p, &roots) {
            return Err(ToggleError::BadSettings(format!("Cratarr cannot see {p}.")));
        }
    }
    Ok(())
}

/// A plain absolute path at or under one of `roots`.
fn folder_in(p: &str, roots: &[String]) -> bool {
    let plain = p.starts_with('/') && !p.split('/').any(|s| s == ".." || s == ".");
    plain && roots.iter().map(|r| r.trim_end_matches('/')).any(|r| p == r || p.starts_with(&format!("{r}/")))
}

/// Sources' settings checked against their plugins (SPLIT-PLAN P2: here, above the stores, where the plugins are).
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Check a list from the page, keep only fields the plugin declares (with the right shape), and fill blank secrets
/// from the saved source with the same id, unless a field the secret is bound to has changed.
pub fn merge(saved: &[SourceConfig], draft: Vec<SourceConfig>) -> Result<Vec<SourceConfig>, ChangeError> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(draft.len());
    for mut d in draft {
        if !valid_id(&d.id) {
            return Err(ChangeError::Invalid(format!("{:?} is not a usable source id (a–z, 0–9 and -, at most 32)", d.id)));
        }
        if !seen.insert(d.id.clone()) {
            return Err(ChangeError::Invalid(format!("two sources are called {:?}", d.id)));
        }
        let Some(kind) = source::kind(&d.kind) else {
            return Err(ChangeError::Invalid(format!("{}: unknown kind of source {:?}", d.id, d.kind)));
        };
        let fields = (kind.fields)();
        // Cratarr's own folders (decision 0044) are its values though no field of its form shows them (they are chosen in
        // the folder browser): kept, or every save dropped them and the source then had no library (2026-11-02, found
        // on the development instance: "a Music library is no longer on the server" for any change).
        let own_folders = d.kind == cratarr_store::source::CRATARR;
        d.values.retain(|k, v| {
            (own_folders && k == "folders" && v.is_array())
                || (own_folders && k == OWN_MUSIC && v.is_string())
                || (own_folders && k == OWN_MUSIC_OFF && v.is_array())
                || fields.iter().any(|f| {
                    f.key == k
                        && match f.kind {
                            FieldKind::MultiChoice => v.is_array() || v.is_string(),
                            _ => v.is_string(),
                        }
                })
        });
        // The own-music folder holds a subfolder per account: never inside a library's folder, nor around one (two libraries
        // over the same files).
        if let Some(own) = d.own_music() {
            if !own.is_absolute() {
                return Err(ChangeError::Invalid(format!("{}: the own-music folder must be a whole path", d.id)));
            }
            if cratarr_store::source::list(&d.values, "folders").iter().any(|c| own.starts_with(c) || Path::new(c).starts_with(&own)) {
                return Err(ChangeError::Invalid(format!("{}: the own-music folder can't lie in a library's folder or hold one", d.id)));
            }
        }
        // No library lies inside another (two libraries over the same files): an Incoming folder inside a main one is read
        // twice, once as its own album and once as the main library's copy of it.
        let folders = cratarr_store::source::list(&d.values, "folders");
        let plain = |p: &String| Path::new(p.trim_end_matches('/')).to_path_buf();
        if let Some((a, b)) = folders.iter().map(|a| (a, plain(a))).find_map(|(a, p)| {
            let outer = folders.iter().filter(|b| *b != a).map(|b| (b, plain(b))).find(|(_, q)| q != &p && (p.starts_with(q) || q.starts_with(&p)));
            outer.map(|(b, _)| (a, b))
        }) {
            return Err(ChangeError::Invalid(format!("{}: {a} lies inside {b}: a library can't lie inside another", d.id)));
        }
        let prev = saved.iter().find(|s| s.id == d.id && s.kind == d.kind);
        // The libraries in use, in order (0101 point 1): each once, one kind each; own music is no setting (its folder's,
        // 0101 point 9).
        d.libraries.0.retain(|l| !l.id.trim().is_empty());
        let mut listed = std::collections::HashSet::new();
        for l in &d.libraries.0 {
            if !listed.insert(l.id.as_str()) {
                return Err(ChangeError::Invalid(format!("{}: {} is listed twice: a library has one kind", d.id, l.id)));
            }
            if l.kind == LibraryKind::Own {
                return Err(ChangeError::Invalid(format!("{}: {} is own music, which comes from the own-music folder, not the list", d.id, l.id)));
            }
        }
        let mains: Vec<String> = d.libraries.of(LibraryKind::Main).map(str::to_string).collect();
        let mut fetched_by: Vec<String> = Vec::new();
        for l in d.libraries.0.iter_mut() {
            let lib = l.id.clone();
            if let Some(c) = &l.colour {
                if !valid_colour(c) {
                    return Err(ChangeError::Invalid(format!("{}: {lib}'s colour {c:?} is not #rrggbb", d.id)));
                }
                l.colour = Some(c.to_ascii_lowercase());
            }
            // Its tag rules (OQ-GEN-22): "&" is no genre separator (OQ-GEN-21, GEN.63).
            if let Some(why) = l.tag_rules.as_ref().and_then(|r| r.check().err()) {
                return Err(ChangeError::Invalid(format!("{}: {lib}'s tag splitting: {why}", d.id)));
            }
            // A name kept trimmed; blank is none (the folder's name again).
            l.name = l.name.as_deref().map(str::trim).filter(|n| !n.is_empty()).map(str::to_string);
            if let Some(n) = &l.name
                && (n.chars().count() > NAME_MOST || n.chars().any(char::is_control))
            {
                return Err(ChangeError::Invalid(format!("{}: {lib}'s name is longer than {NAME_MOST} characters or holds control characters", d.id)));
            }
            // Its fetcher (decision 0099's amendment: Lidarr and Soulseek siblings): one of them, an Incoming library's, one
            // library each.
            l.fetcher = l.fetcher.as_deref().map(str::trim).filter(|f| !f.is_empty()).map(str::to_string);
            if let Some(f) = l.fetcher.as_deref() {
                if !FETCHERS.contains(&f) {
                    return Err(ChangeError::Invalid(format!("{}: {lib}'s fetcher {f:?} is not one of {}", d.id, FETCHERS.join(", "))));
                }
                if l.kind != LibraryKind::Incoming {
                    return Err(ChangeError::Invalid(format!("{}: {lib} is not an Incoming library: only an Incoming library is fetched into", d.id)));
                }
                if fetched_by.iter().any(|x| x == f) {
                    return Err(ChangeError::Invalid(format!("{}: {f} fetches into one Incoming library only", d.id)));
                }
                fetched_by.push(f.to_string());
            }
            // Where its records are kept by default (0101 point 2): one of the server's main libraries, an Incoming
            // library's only.
            l.keep_to = l.keep_to.as_deref().map(str::trim).filter(|k| !k.is_empty()).map(str::to_string);
            if let Some(k) = l.keep_to.as_deref() {
                if l.kind != LibraryKind::Incoming {
                    return Err(ChangeError::Invalid(format!("{}: {lib} is not an Incoming library: only an Incoming library's records are kept", d.id)));
                }
                if !mains.iter().any(|m| m == k) {
                    return Err(ChangeError::Invalid(format!("{}: {lib} keeps into {k}, which is not one of its main libraries", d.id)));
                }
            }
        }
        for secret in fields.iter().filter(|f| f.kind == FieldKind::Secret) {
            if cratarr_store::source::text(&d.values, secret.key).is_some() {
                continue;
            }
            d.values.remove(secret.key);
            let Some(prev) = prev else { continue };
            let Some(old) = cratarr_store::source::text(&prev.values, secret.key) else { continue };
            if let Some(changed) = secret.bound_to.iter().find(|b| cratarr_store::source::text(&prev.values, b) != cratarr_store::source::text(&d.values, b)) {
                let field = fields.iter().find(|f| f.key == *changed).map_or(*changed, |f| f.label);
                return Err(ChangeError::SecretNeeded {
                    name: d.id.clone(),
                    field: field.to_lowercase(),
                    secret: secret.label.to_lowercase(),
                });
            }
            d.values.insert(secret.key.into(), old.into());
        }
        out.push(d);
    }
    Ok(out)
}

/// The values the page may see: secrets left out, plus which secrets are set.
pub fn redact(cfg: &SourceConfig) -> (Values, Vec<String>) {
    let secrets: Vec<&str> = source::kind(&cfg.kind)
        .map(|k| (k.fields)().into_iter().filter(|f| f.kind == FieldKind::Secret).map(|f| f.key).collect())
        .unwrap_or_default();
    let mut values = cfg.values.clone();
    let mut set = Vec::new();
    for s in secrets {
        if cratarr_store::source::text(&values, s).is_some() {
            set.push(s.to_string());
        }
        values.remove(s);
    }
    (values, set)
}

#[cfg(test)]
mod chosen_folders_tests {
    use super::folder_in;

    #[test]
    fn a_chosen_folder_lies_inside_the_mounts() {
        let roots = ["/media".to_string(), "/music/".to_string()];
        assert!(folder_in("/media/Music", &roots));
        assert!(folder_in("/media", &roots));
        assert!(folder_in("/music/A", &roots));
        assert!(!folder_in("/mediax/A", &roots), "a sibling with the same start");
        assert!(!folder_in("/media/../etc", &roots));
        assert!(!folder_in("media/Music", &roots), "relative");
        assert!(!folder_in("/data", &roots));
    }
}

#[cfg(test)]
mod merge_tests {
    //! `merge` and `redact`'s tests, moved up with them from `settings` (SPLIT-PLAN P2).
    use cratarr_domain::ids::AccountId;
    use super::*;
    use cratarr_store::{settings::Libraries, settings::LibrarySetting};

    fn list(entries: &[(&str, LibraryKind)]) -> Libraries {
        Libraries(entries.iter().map(|(id, k)| LibrarySetting::new(*id, *k)).collect())
    }

    #[test]
    fn cratarrs_own_folders_are_kept_through_a_save() {
        let own = |folders: serde_json::Value| SourceConfig {
            id: "cratarr".into(),
            kind: cratarr_store::source::CRATARR.into(),
            enabled: true,
            libraries: list(&[("/music", LibraryKind::Main), ("/incoming", LibraryKind::Incoming)]),
            values: [("folders".to_string(), folders)].into_iter().collect(),
        };
        let out = merge(&[], vec![own(serde_json::json!(["/music", "/incoming"]))]).unwrap();
        assert_eq!(out[0].values.get("folders"), Some(&serde_json::json!(["/music", "/incoming"])));
        // Only as a list, and only Cratarr's own: another kind's undeclared values still go.
        let out = merge(&[], vec![own(serde_json::json!("/music"))]).unwrap();
        assert!(out[0].values.get("folders").is_none());
    }

    #[test]
    fn the_own_music_folder_is_kept_and_checked() {
        let own = |folder: &str| SourceConfig {
            id: "cratarr".into(),
            kind: cratarr_store::source::CRATARR.into(),
            enabled: true,
            libraries: Libraries::default(),
            values: [("folders".to_string(), serde_json::json!(["/music", "/media/x"])), (OWN_MUSIC.to_string(), serde_json::json!(folder))].into_iter().collect(),
        };
        let out = merge(&[], vec![own("/own")]).unwrap();
        assert_eq!(out[0].own_music(), Some(std::path::PathBuf::from("/own")));
        assert_eq!(merge(&[], vec![own(" ")]).unwrap()[0].own_music(), None, "blank: none");
        assert!(merge(&[], vec![own("own")]).is_err(), "a whole path");
        assert!(merge(&[], vec![own("/music/own")]).is_err(), "not inside a library");
        assert!(merge(&[], vec![own("/media")]).is_err(), "not around one");
        let mut other = jf("jf", "http://a", Some("k"));
        other.values.insert(OWN_MUSIC.into(), "/own".into());
        assert_eq!(merge(&[], vec![other]).unwrap()[0].own_music(), None, "Cratarr's own source's only");
        // 0.17: switched off for some accounts, kept as saved.
        let mut off = own("/own");
        off.values.insert(OWN_MUSIC_OFF.into(), serde_json::json!(["bo"]));
        let kept = merge(&[], vec![off]).unwrap();
        assert!(kept[0].own_music_on(&AccountId::from_raw("ann")));
        assert!(!kept[0].own_music_on(&AccountId::from_raw("bo")));
    }

    /// One library's folders never lie inside another's (two libraries over the same files): an Incoming folder inside a main
    /// library's folder is read twice, once as its own album and once as the main library's copy of it. Red first: nothing
    /// refused the nesting, and music/Incoming-soulseek/<release> was catalogued beside music/<release>.
    #[test]
    fn a_library_never_lies_inside_another() {
        let at = |folders: serde_json::Value| SourceConfig {
            id: "cratarr".into(),
            kind: cratarr_store::source::CRATARR.into(),
            enabled: true,
            libraries: list(&[("/srv/storage/music", LibraryKind::Main), ("/srv/storage/music/Incoming-soulseek", LibraryKind::Incoming)]),
            values: [("folders".to_string(), folders)].into_iter().collect(),
        };
        let nested = serde_json::json!(["/srv/storage/music", "/srv/storage/music/Incoming-soulseek"]);
        let e = merge(&[], vec![at(nested)]).unwrap_err();
        assert!(e.to_string().contains("Incoming-soulseek") && e.to_string().contains("/srv/storage/music"), "names both: {e}");
        assert!(merge(&[], vec![at(serde_json::json!(["/srv/storage/music/Incoming-soulseek", "/srv/storage/music"]))]).is_err(), "in the list's other order too");
        assert!(merge(&[], vec![at(serde_json::json!(["/srv/storage/music", "/srv/storage/incoming"]))]).is_ok(), "siblings are two libraries");
        assert!(merge(&[], vec![at(serde_json::json!(["/srv/storage/Music", "/srv/storage/music"]))]).is_ok(), "another capitals is another folder, not one inside it");
        assert!(merge(&[], vec![at(serde_json::json!(["/srv/storage/music", "/srv/storage/mus"]))]).is_ok(), "a name that starts alike is no folder of its own");
    }

    #[test]
    fn library_settings_are_checked() {
        let with = |entries: Vec<LibrarySetting>| {
            let mut s = jf("jf", "http://a", Some("k"));
            s.libraries = Libraries(entries);
            merge(&[], vec![s])
        };
        let main = |id: &str| LibrarySetting::new(id, LibraryKind::Main);
        let incoming = |id: &str| LibrarySetting::new(id, LibraryKind::Incoming);
        // A colour as #rrggbb, kept in lower case.
        assert!(with(vec![LibrarySetting { colour: Some("red".into()), ..main("m") }]).is_err());
        let out = with(vec![LibrarySetting { colour: Some("#AABBCC".into()), ..main("m") }]).unwrap();
        assert_eq!(out[0].libraries.0[0].colour.as_deref(), Some("#aabbcc"));
        // A name of its own, kept trimmed; blank is none again.
        let out = with(vec![LibrarySetting { name: Some("  Vinyl rips ".into()), ..incoming("i") }, LibrarySetting { name: Some("   ".into()), ..incoming("j") }]).unwrap();
        assert_eq!(out[0].libraries.name_of("i").as_deref(), Some("Vinyl rips"));
        assert_eq!(out[0].libraries.name_of("j"), None);
        assert!(with(vec![LibrarySetting { name: Some("x".repeat(81)), ..main("m") }]).is_err());
        // A fetcher: only one of the siblings, only an Incoming library's, one library each.
        let out = with(vec![main("m"), LibrarySetting { fetcher: Some("soulseek".into()), ..incoming("i") }, incoming("k")]).unwrap();
        assert_eq!(out[0].libraries.fetched_by("soulseek"), Some("i"));
        assert!(with(vec![LibrarySetting { fetcher: Some("soulseek".into()), ..incoming("i") }, LibrarySetting { fetcher: Some("soulseek".into()), ..incoming("k") }]).is_err());
        assert!(with(vec![LibrarySetting { fetcher: Some("usenet".into()), ..incoming("i") }]).is_err());
        assert!(with(vec![LibrarySetting { fetcher: Some("lidarr".into()), ..main("m") }]).is_err());
        // Keep's default: one of the server's main libraries, an Incoming library's only.
        let out = with(vec![main("m"), main("n"), LibrarySetting { keep_to: Some("n".into()), ..incoming("i") }]).unwrap();
        assert_eq!(out[0].libraries.get("i").and_then(|l| l.keep_to.as_deref()), Some("n"));
        assert!(with(vec![main("m"), LibrarySetting { keep_to: Some("elsewhere".into()), ..incoming("i") }]).is_err());
        assert!(with(vec![main("m"), LibrarySetting { keep_to: Some("m".into()), ..main("n") }]).is_err());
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
    fn a_blank_secret_keeps_the_saved_one_while_the_address_stays() {
        let saved = vec![jf("jellyfin", "http://jf:8096", Some("secret"))];
        let out = merge(&saved, vec![jf("jellyfin", "http://jf:8096", None)]).unwrap();
        assert_eq!(cratarr_store::source::text(&out[0].values, "api_key"), Some("secret"));
        let out = merge(&saved, vec![jf("jellyfin", "http://jf:8096", Some("  "))]).unwrap();
        assert_eq!(cratarr_store::source::text(&out[0].values, "api_key"), Some("secret"));
    }

    #[test]
    fn a_new_address_needs_the_secret_again() {
        let saved = vec![jf("jellyfin", "http://jf:8096", Some("secret"))];
        let e = merge(&saved, vec![jf("jellyfin", "http://evil:8096", None)]).unwrap_err();
        assert!(matches!(e, ChangeError::SecretNeeded { .. }), "{e}");
        assert!(e.to_string().contains("address"), "{e}");
        let out = merge(&saved, vec![jf("jellyfin", "http://new:8096", Some("k2"))]).unwrap();
        assert_eq!(cratarr_store::source::text(&out[0].values, "api_key"), Some("k2"));
    }

    #[test]
    fn a_secret_never_moves_to_another_source() {
        let saved = vec![jf("jellyfin", "http://jf:8096", Some("secret"))];
        let out = merge(&saved, vec![jf("other", "http://jf:8096", None)]).unwrap();
        assert_eq!(cratarr_store::source::text(&out[0].values, "api_key"), None);
    }

    #[test]
    fn ids_and_kinds_are_checked_and_unknown_fields_dropped() {
        assert!(merge(&[], vec![jf("Bad Id", "http://x", Some("k"))]).is_err());
        assert!(merge(&[], vec![jf("a", "http://x", Some("k")), jf("a", "http://y", Some("k"))]).is_err());
        let mut odd = jf("a", "http://x", Some("k"));
        odd.kind = "winamp".into();
        assert!(merge(&[], vec![odd]).is_err());
        let mut extra = jf("a", "http://x", Some("k"));
        extra.values.insert("smuggled".into(), "x".into());
        extra.values.insert("player".into(), serde_json::json!(["not", "a", "string"]));
        let out = merge(&[], vec![extra]).unwrap();
        assert!(!out[0].values.contains_key("smuggled"));
        assert!(!out[0].values.contains_key("player"), "wrong shape is dropped");
    }

    #[test]
    fn a_library_is_listed_once_with_one_kind() {
        let mut s = jf("a", "http://x", Some("k"));
        s.libraries = list(&[("l1", LibraryKind::Main), (" ", LibraryKind::Main), ("l2", LibraryKind::Incoming)]);
        let out = merge(&[], vec![s.clone()]).unwrap();
        assert_eq!(out[0].libraries, list(&[("l1", LibraryKind::Main), ("l2", LibraryKind::Incoming)]), "a blank one goes");
        s.libraries.0.push(LibrarySetting::new("l1", LibraryKind::Incoming));
        assert!(merge(&[], vec![s.clone()]).is_err(), "one library, one kind");
        s.libraries = list(&[("/own/ann", LibraryKind::Own)]);
        assert!(merge(&[], vec![s]).is_err(), "own music comes from its folder");
    }

    #[test]
    fn the_page_never_sees_secrets() {
        let (values, set) = redact(&jf("jellyfin", "http://jf:8096", Some("secret")));
        assert!(!values.contains_key("api_key"));
        assert_eq!(set, vec!["api_key"]);
        let (_, set) = redact(&jf("jellyfin", "http://jf:8096", None));
        assert!(set.is_empty());
    }
}
