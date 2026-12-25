//! Wiring (decision 0011): builds the feature services, answers the navigation header, and runs the background pass.
//! The HTTP handlers call the services directly; nothing here decides anything.
//!
//! - `library`: the servers in use, the folders behind their libraries, the playlist store, the catalogue;
//! - `playing`: what plays, the controls, adding it to a playlist;
//! - `playlists`: playlist files, edits, repairs, Play;
//! - `crates`: crates, Sounds like, the fits and the taste, Home's crates, what is excluded everywhere;
//! - `incoming`: new music, verdicts, Delete and Undo, Lidarr;
//! - `collection`: the albums of the Music library;
//! - `shelf`: reading album lists, shared by Incoming and Collection;
//! - `insights`: figures about the library and the playlists;
//! - `sync`: the user's own server playlists, kept in step with the files;
//! - `settings`: the Settings page.

use cratarr_base::{app::collection::CollectionService, app::commands, app::library, app::library::Library, app::library::SourceTab, app::settings::SettingsService, app::settings_base, app::shelf, app::sync, app::VERSION};
use cratarr_crates::{app::crates, app::crates::CrateService};
use cratarr_incoming::{app::beat_this, app::covers, app::incoming::IncomingService, app::track_intake};
use cratarr_listening::app::plays::Plays;
use cratarr_playing::{app::playing::PlayingService, app::playon::PlayOn, app::visuals};
use cratarr_playlists::app::playlists::PlaylistService;
use cratarr_records::{app::artists, app::discogs, app::insights::InsightsService};
use cratarr_requests::{app::soulseek, app::spotify, app::step_017};
use cratarr_store::app::audiomuse;

mod app_albums;
pub mod capabilities;
// The record as one object, read for its views (DC1a: OBJECT-MAP-2 §2.1).
pub mod core;
mod app_served;
mod app_base;
mod app_records;
mod events;
pub mod filter;
mod app_health;
mod app_incoming;
pub mod kept;
mod app_playing;
mod app_playlists;
mod app_home;
pub mod import_files;
#[cfg(test)]
mod every_copy;
#[cfg(test)]
mod file_words_tests;
#[cfg(test)]
mod facts_build_tests;
// GEN's tests on the whole app (lane C's run 2): Bandcamp's tags from a record's own page.
#[cfg(test)]
mod gen_words_tests;
#[cfg(test)]
mod search_missing_tests;
#[cfg(test)]
mod hs01_issues_tests;
pub mod runtime;
// The server's start: every loop that asks an outside source, begun in one place (LK.S1).
pub mod start;
// LK.S1: every schedule a moved lookup hangs on, begun by the server's start (run by name, in a process of its own).
#[cfg(test)]
mod lookups_schedules;
mod app_search;
mod app_requests;
// Incoming's tests that run the one path on the whole app, moved up (the app split's phase 2).
#[cfg(test)]
mod incoming_tests_top;
// Playing's test that runs on the whole app, moved up (the app split's phase 2).
#[cfg(test)]
mod playing_tests_top;
// The proof that moving the rules changes no answer (decision 0101 point 27), above every area it reads.
#[cfg(test)]
mod radio_proof;
#[cfg(test)]
mod radio_index_tests;
#[cfg(test)]
mod library_ids_tests;
#[cfg(test)]
mod crate_rows_tests;
#[cfg(test)]
mod filter_builds_tests;
#[cfg(test)]
mod acting_guards_tests;
#[cfg(test)]
mod tag_rules_tests;
#[cfg(test)]
mod credit_rule_tests;
// A record's card (requests' intake card) on the whole app, its one host.
#[cfg(test)]
mod intake_card_tests;
pub mod tracks;

use std::sync::Arc;

use anyhow::Result;
use serde::Serialize;

pub use events::connect as events;

use cratarr_core::config::Config;
use cratarr_store::{settings::Origin, settings::Saved};

/// How often the background pass runs (see `App::sync`).
pub const SYNC_SECS: u64 = 30;

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct StatusView {
    pub connected: bool,
    /// A Music library is set and its folder found: playlists can be read and made.
    pub music: bool,
    /// Some enabled server has an Incoming library: the page shows incoming-music features.
    pub incoming: bool,
    /// Connected sources, for the source picker (`playing` is not checked here and always false).
    pub sources: Vec<SourceTab>,
    /// The server's name with one source; "n of m sources" with several.
    pub server_name: Option<String>,
    pub version: &'static str,
    /// What is wrong with the servers, one line each (a server that stopped processing changes).
    pub problems: Vec<String>,
}

pub struct App {
    pub library: Arc<Library>,
    /// The user's own server playlists, in step with the files (decision 0012).
    pub sync: Arc<sync::SyncService>,
    pub playing: PlayingService,
    pub playlists: Arc<PlaylistService>,
    /// Crates over the playlists (decision 0024).
    pub crates: Arc<CrateService>,
    pub incoming: Arc<IncomingService>,
    pub collection: Arc<CollectionService>,
    pub insights: InsightsService,
    /// Artists' descriptions and photos from TheAudioDB, built slowly (Home's Artists to explore); none without a data
    /// folder.
    pub artists: Option<Arc<artists::ArtistInfo>>,
    /// Spotify's lists (0073), this Cratarr's own (G3 (d) brought forward: never another App's): set where it has a data folder,
    /// none without; a test sets one in its own folder.
    pub spotify: std::sync::OnceLock<Arc<spotify::Spotify>>,
    pub settings: SettingsService,
    /// What happened to albums (decision 0011); the live channel tells the pages.
    pub journal: Arc<cratarr_store::journal::Journal>,
    /// The one command path and its one Undo (GF): its kinds registered here, its Changes in the journal's file.
    pub commands: Arc<commands::Commands>,
    /// Notices when a player changes, for the live channel.
    pub events: events::PlayerWatch,
    /// The players Cratarr commands itself: the Android app (decision 0031).
    pub play_on: Arc<PlayOn>,
    /// Plays the players tell, late too, each counted once (decision 0033, step 4).
    pub plays: Plays,
    /// The visuals each sync group shares (decision 0046, amended).
    pub visuals: Arc<visuals::GroupVisuals>,
    /// The Opus copies kept for the app's streams on mobile data and smaller downloads; none without a data folder.
    pub opus_copies: Option<Arc<cratarr_playing::opus_copies::OpusCopies>>,
    /// Cratarr's own library (decision 0030), opened before the app: `main` always hands it; a test may not.
    pub served: Option<Arc<cratarr_served::serve::Serve>>,
    /// Soulseek's fetching for this App's server (G2.3: one a server, never a locator): its round, its downloads, single-track fetch.
    pub soulseek: Arc<soulseek::Soulseek>,
    /// The bulk queue of this App's server (G2.3), Soulseek's handle in it; its worker's schedule holds it (`start::loops`).
    pub bulk_queue: Arc<track_intake::BulkQueue>,
    /// The sync play server, once it listens (`main`, decision 0037).
    pub snapcast: std::sync::OnceLock<Arc<cratarr_playing::snapcast::Snapcast>>,
    /// The filter's builds: an account's one at a time, a newer ask from a place stopping its older (FB1-FB3).
    pub builds: cratarr_core::run::builds::Builds,
}

impl App {
    /// Its outside services (G4's seam): its server's, which every question its work asks goes by; with no server, its own.
    pub fn outside(&self) -> Arc<cratarr_outside::app::outside::Outside> {
        self.soulseek.outside().clone()
    }

    pub async fn new(cfg: Config, saved: Saved, origin: Origin, served: Option<Arc<cratarr_served::serve::Serve>>) -> Result<Arc<Self>> {
        // Soulseek's fetching, this server's (G2.3); with no server, every read of it finds none. Made first: what keeps a record
        // reads its list, and Incoming's Delete changes it.
        let soulseek = Arc::new(match &served {
            Some(s) => soulseek::Soulseek::of(s),
            None => soulseek::Soulseek::without_server(),
        });
        // What the crates' facts take from the app, before anything can read them (`serve::services::FactsFrom`).
        if let Some(s) = &served {
            s.set_facts_from(Arc::new(app_served::AppFacts));
            s.set_protected(Arc::new(cratarr_requests::app::retention::Kept { soulseek: soulseek.clone() }));
        }
        let last_music = saved.music_folder.or_else(|| cfg.playlist_dir.clone());
        // The playlists are kept in Cratarr's own library's user data (decision 0101); a test without one keeps them in
        // memory.
        let playlists_db = match &served {
            Some(s) => s.userdata.clone(),
            None => Arc::new(cratarr_store::userdata::UserData::open(None)?),
        };
        let library = Library::new(cfg.data_dir.clone(), last_music, saved.sources, saved.tag_rules, saved.naming, playlists_db.clone(), Some(step_017::run), served.as_ref()).await?;
        let sync_file = cfg.data_dir.as_ref().map(|d| std::path::PathBuf::from(d).join("playlist-sync.sqlite"));
        let journal_file = cfg.data_dir.as_ref().map(|d| std::path::PathBuf::from(d).join("journal.sqlite"));
        // After the first start (`Library::new`), which moves 0.15's journal: the server's one journal (`main` makes it the instance).
        let journal = Arc::new(cratarr_store::journal::Journal::open(journal_file.as_deref())?);
        // Its server's journal (G2.3: what keeps its rows reaches it through its server, `Serve::journal`).
        if let Some(s) = &served {
            s.attach_journal(journal.clone());
        }
        let sync_state = cratarr_store::sync_state::SyncState::open(sync_file.as_deref())?;
        // Its rows kept by the first administrator's playlists' ids, each read by its name now (SCENARIOS-DC1b UG3, DC1b.6).
        sync_state.key_by(cratarr_store::playlists::OwnerKeys::root(playlists_db.clone()));
        let sync = Arc::new(sync::SyncService::new(library.clone(), sync_state, journal.clone()));
        sync.listen();
        // The one turn over the libraries' files (0092's one lock): made once, handed to every writer of them.
        let turns = cratarr_incoming::app::file_runs::turns(journal.clone());
        let playlists = Arc::new(PlaylistService::new(library.clone(), sync.clone(), journal.clone(), served.clone(), turns.clone()));
        let crates = Arc::new(CrateService::new(playlists.clone()));
        let files = cratarr_gate::ports::disk();
        let shelves = Arc::new(shelf::Shelves::new(library.clone(), cfg.data_dir.as_deref()));
        let collection = Arc::new(CollectionService::new(library.clone(), shelves.clone()));
        let incoming = Arc::new(IncomingService::new(
            library.clone(),
            files.clone(),
            journal.clone(),
            saved.lidarr,
            saved.trash_days,
            cfg.data_dir.as_deref(),
            shelves,
            soulseek.clone(),
            turns,
        ));
        incoming.listen();
        incoming.work();
        // The one path, the file kinds' window the trash's days as Settings has them now; each kind's Undo registered.
        let trash_days = {
            let incoming = incoming.clone();
            Arc::new(move || i64::from(settings_base::SettingsIncoming::trash_days(&*incoming)))
        };
        let commands = Arc::new(commands::Commands::new(journal.clone(), served.clone(), trash_days));
        if let Some(s) = &served {
            commands.register(Arc::new(crates::out::OutKind { serve: s.clone() }));
            // Change cover's Undo (COU.11): the cover shown before, from Cratarr's store.
            commands.register(Arc::new(covers::CoverKind { serve: s.clone() }));
            // An artist's name by hand, and its Reset (NAMES.6): the hand's name before it back.
            commands.register(Arc::new(core::artists::RenameKind { serve: s.clone() }));
            // Two artists joined by hand (MATCH.8): everything the join moved back.
            commands.register(Arc::new(core::artists::JoinKind { serve: s.clone() }));
            // Artists kept apart by hand (class 1's Keep apart): listed again as perhaps one.
            commands.register(Arc::new(core::artists::KeepApartKind { serve: s.clone() }));
            // A label's Out everywhere (LBL.7, LBL.8) and two labels joined by hand (MATCH.8 (e)): each back as it was.
            commands.register(Arc::new(core::labels::LabelOutKind { serve: s.clone() }));
            commands.register(Arc::new(core::labels::LabelJoinKind { serve: s.clone() }));
            // A record's hand credit (MATCH.11's split, MATCH.12's change and Reset): every record it moved back.
            for kind in [cratarr_domain::change::ChangeKind::ArtistSplit, cratarr_domain::change::ChangeKind::RecordArtist] {
                commands.register(Arc::new(core::credit_hand::HandKind { serve: s.clone(), kind }));
            }
        }
        // What a stop left between a Change's intent and its end, settled by what its store shows.
        if let Err(e) = commands.settle().await {
            tracing::warn!(reason = %format!("{e:#}"), "the changes a stop left were not settled");
        }
        let playing = PlayingService::new(library.clone(), playlists.clone());
        playing.set_file_facts(Arc::new(app_playing::AppFileFacts(served.clone())));
        let settings = SettingsService::new(
            library.clone(),
            files,
            playlists.clone(),
            incoming.clone(),
            cfg.bind,
            cfg.data_dir.as_deref(),
            origin,
        );
        let insights = InsightsService::new(library.clone(), crates.clone());
        let play_on = PlayOn::new(library.clone(), playlists.clone(), cfg.data_dir.as_deref());
        let plays = Plays::new(cfg.data_dir.as_deref(), served.as_ref().map(|s| s.userdata.clone()));
        // Its store opened: the loops that read the outside world (the artist builder, originals, Discogs' round, harvest, Spotify's
        // look) begin at the server's start (`start::loops`, LK.S1), never in the boot a test makes (LK.0's harness 3).
        // Discogs for its photos as App's server asks it (none: an App a test made with no server).
        let artist_discogs = match &served {
            Some(s) => discogs::Discogs::of(s),
            None => discogs::Discogs::anonymous(),
        };
        let artists = artists::ArtistInfo::open(cfg.data_dir.as_deref(), artist_discogs);
        // What a device's index carries of each artist's picture (PIC.2): the artist store's, as the pages read it.
        if let (Some(s), Some(a)) = (&served, &artists) {
            s.set_artist_pictures(Arc::new(app_served::AppPictures(a.clone())));
        }
        // Spotify's lists (0073): its store, and Discogs' `sources` provider: the boot's setups (R-N3).
        let its_spotify = std::sync::OnceLock::new();
        if let Some(s) = spotify::Spotify::open(cfg.data_dir.as_deref(), served.as_ref()) {
            let _ = its_spotify.set(s);
        }
        if let Some(s) = &served {
            discogs::provide(s.outside());
        }
        // Cratarr's own library (0032) built anew (a first start, a new layout): what was read from it while it was
        // empty is read again.
        if let Some(served) = &served {
            let mut built = served.subscribe_built();
            let (collection, incoming) = (collection.clone(), incoming.clone());
            cratarr_core::run::spawn(async move {
                while built.changed().await.is_ok() {
                    incoming.forget_lists().await;
                    collection.refresh().await;
                }
            });
        }
        // Shared visuals go with what they are shared by: a group's while a player is in it, a player's while it is
        // known.
        let visuals = Arc::new(visuals::GroupVisuals::new());
        {
            let (visuals, play_on) = (visuals.clone(), play_on.clone());
            let mut changed = play_on.subscribe();
            cratarr_core::run::spawn(async move {
                loop {
                    // Begun with the app: Cratarr's own work, every account's players (as its task had: no request).
                    let groups = play_on.list(&cratarr_core::serve::who::Acting::Cratarr).into_iter().flat_map(|p| [Some(p.name), p.group]).flatten().collect();
                    visuals.keep_only(&groups);
                    if let Err(tokio::sync::broadcast::error::RecvError::Closed) = changed.recv().await {
                        return;
                    }
                }
            });
        }
        let opus_copies = cratarr_playing::opus_copies::OpusCopies::open(cfg.data_dir.as_deref());
        // The bulk queue, this server's (G2.3), Soulseek's handle in it.
        let bulk_queue = Arc::new(track_intake::BulkQueue::of(soulseek.clone()));
        let app = Arc::new(Self {
            library,
            sync,
            playing,
            playlists,
            crates,
            incoming,
            collection,
            insights,
            artists,
            spotify: its_spotify,
            settings,
            journal,
            commands,
            events: Default::default(),
            play_on,
            plays,
            visuals,
            opus_copies,
            served,
            soulseek,
            bulk_queue,
            snapcast: Default::default(),
            builds: Default::default(),
        });
        // What a Play On play names is chosen through app::play, as every play.
        app.play_on.set_app(&app);
        Ok(app)
    }

    /// For the navigation header.
    pub async fn status(&self) -> StatusView {
        let sources = self.library.connected();
        let mut statuses = Vec::new();
        for (_, s) in &sources {
            statuses.push(s.status().await.unwrap_or_default());
        }
        let up = statuses.iter().filter(|s| s.connected).count();
        let server_name = match statuses.as_slice() {
            [] => None,
            [one] => one.server_name.clone(),
            many => Some(format!("{up} of {} sources", many.len())),
        };
        let sources =
            sources.iter().map(|(a, _)| SourceTab { id: a.cfg.id.clone(), label: library::label_of(&a.cfg), playing: false }).collect();
        StatusView {
            connected: up > 0,
            music: self.library.music().is_some(),
            incoming: self.library.incoming_on(),
            sources,
            server_name,
            version: VERSION,
            problems: self.library.problems(),
        }
    }

    /// AudioMuse's file taken in when it changed (decision 0054); a note in the log of what it brought.
    async fn audiomuse(&self) {
        let Some(dir) = self.library.data_dir() else { return };
        let (cat, path) = (self.library.catalogue(), std::path::Path::new(&dir).join(audiomuse::FILE));
        match cratarr_core::run::spawn_blocking(move || audiomuse::import_if_changed(&cat, &path)).await {
            Ok(Ok(Some(c))) => tracing::info!("audiomuse: {} tracks taken in, {} not in the library, {} unreadable lines", c.kept, c.unknown, c.bad),
            Ok(Ok(None)) => {}
            Ok(Err(e)) => tracing::warn!("audiomuse: {e:#}"),
            Err(e) => tracing::warn!("audiomuse: {e}"),
        }
    }

    /// Beat this!'s beats from the PC taken in, and the list of files still without them written for it, when it
    /// changed (decision 0049, amended); a note in the log of what came.
    async fn beat_this(&self) {
        let Some(dir) = self.library.data_dir() else { return };
        let (cat, dir) = (self.library.catalogue(), std::path::Path::new(&dir).to_path_buf());
        let done = cratarr_core::run::spawn_blocking(move || {
            let counts = beat_this::import_waiting(&cat, &dir)?;
            let wanted = beat_this::write_wanted(&cat, &dir)?;
            anyhow::Ok((counts, wanted))
        })
        .await;
        match done {
            Ok(Ok((counts, wanted))) => {
                if let Some(c) = counts {
                    tracing::info!("beats: {} files from the PC: {} tracks taken in, {} changed since, {} not in the library, {} unreadable lines", c.files, c.stored, c.stale, c.unknown, c.bad);
                }
                if let Some(n) = wanted {
                    tracing::info!("beats: {n} files listed for the PC");
                }
            }
            Ok(Err(e)) => tracing::warn!("beats: {e:#}"),
            Err(e) => tracing::warn!("beats: {e}"),
        }
    }

    /// The one background pass that keeps Cratarr in step with its sources and the library, run every
    /// `SYNC_SECS`. Sources offer no reliable change notifications (webhooks are optional plugins), so it looks:
    /// incoming lists every pass; dead playlist entries and sources still missing their libraries every other pass;
    /// the Music library's albums every quarter of an hour (reading them takes the server half a minute); the Incoming
    /// trash every hour.
    pub async fn sync(&self, pass: u64) {
        self.incoming.refresh().await;
        self.sync.pass().await;
        if pass % 2 == 0 {
            self.incoming.catch_up().await;
            self.playlists.refresh_dead().await;
            self.library.retry_placement().await;
            self.settings.infer_naming().await;
            self.library.watch_servers().await;
        }
        if pass % 30 == 0 {
            // On its own: half a minute of reading must not hold up the pass.
            let collection = self.collection.clone();
            cratarr_core::run::spawn(async move { collection.refresh().await });
        }
        if pass % 120 == 0 {
            self.incoming.purge_trash().await;
        }
        // AudioMuse's analysis from the PC (decision 0054), when its file changed: every five minutes.
        if pass % 10 == 0 {
            self.audiomuse().await;
        }
        // Beat this!'s, from the PC and for it (decision 0049, amended): as often, a pass apart.
        if pass % 10 == 5 {
            self.beat_this().await;
        }
    }
}
