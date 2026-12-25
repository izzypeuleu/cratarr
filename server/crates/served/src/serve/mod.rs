//! Cratarr as an OpenSubsonic server (decision 0030): the library the API shows, its ids, who may log in, and the
//! `/rest` endpoints. Copied and translated code keeps a notice naming where it came from.

pub mod access;
use cratarr_domain::ids::{AccountId, ArtistId, FolderKey, PlaylistKey};
use cratarr_core::serve::who;
use cratarr_media::serve::art;
use cratarr_library::{ids, sessions};
use cratarr_store::{serve::copies, serve::library, serve::listener, serve::view};
pub mod backup_list_write;
pub mod classical_stamp;
pub mod classical_works;
pub mod device_index_settled;
pub mod error_body;
pub mod files;
pub mod import_job;
pub mod ldap;
pub mod opus_copy_crc;
pub mod playlists;
pub mod playlists_row;
pub mod protected;
pub mod queues_sessions;
pub mod requests_kept;
pub mod services;
pub mod signin;
pub mod users;
pub mod words_stamp;

use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::Result;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

use cratarr_store::{catalogue::Catalogue, catalogue::FolderRules};
use cratarr_domain::list_values::Rules;
use cratarr_store::userdata::UserData;

/// How often the library is checked against the catalogue (a cheap check; it is built again only when files changed).
const CHECK_EVERY: Duration = Duration::from_secs(60);
/// New analyses alone build the library again at most this often (s): the analyser works through new albums a few
/// tracks a minute, and each full build is seconds of work and a full pass of the catalogue's file (2026-10-17: six
/// builds for four albums). Changed songs build at the next check.
const ANALYSES_EVERY: i64 = 600;
/// The first check after Cratarr starts.
const FIRST_AFTER: Duration = Duration::from_secs(90);


/// A server's journal read before its app attached one (`Serve::journal`).
pub const JOURNAL_NOT_OPEN: &str = "the server's journal is not open yet: its app attaches it at its start";

pub struct Serve {
    /// Itself, weakly: what it attaches to its catalogue as its server (`attach_catalogue`), no cycle.
    me: std::sync::Weak<Serve>,
    /// Cratarr's data folder, left out of the folders offered as libraries.
    pub data_dir: Option<PathBuf>,
    pub library: Arc<library::Library>,
    pub userdata: Arc<UserData>,
    pub users: users::Users,
    /// Signed-in devices (decision 0039), and the sign-in page's failed tries.
    pub sessions: Arc<sessions::Sessions>,
    /// A directory (LDAP) asked first at sign-in (decision 0040).
    pub directory: ldap::Directory,
    pub throttle: signin::Throttle,
    /// Attached once the app has opened it (`attach_catalogue`); the server opens before the app, so the built-in
    /// Cratarr source can answer while the app starts (decision 0032).
    catalogue_cell: std::sync::OnceLock<Arc<Catalogue>>,
    /// Its journal (the saved queues' rows, the runner's, SE's ledger), attached once the app has opened it (`attach_journal`: the app
    /// opens it after the first start's step, which moves 0.15's journal).
    journal_cell: std::sync::OnceLock<Arc<cratarr_store::journal::Journal>>,
    /// Its App's outside services (G4's seam: each service's turn and kept client, and the transport its questions go out by), made
    /// at their first use unless a test attached its own first (`attach_outside`).
    outside_cell: std::sync::OnceLock<Arc<cratarr_outside::app::outside::Outside>>,
    /// Imports from media servers into the user data (decision 0030, amended 2026-10-15).
    pub import: import_job::Importer,
    /// Each catalogue folder's tag rules (OQ-GEN-22): its library's encoding, the install's default and aliases.
    rules: RwLock<FolderRules>,
    /// When the library was last built, epoch seconds (`getIndexes`' `lastModified`).
    built_at: RwLock<i64>,
    /// When a build last built something (a folder, or the whole library).
    changed_at: RwLock<i64>,
    /// The same, but for the builds for the words store's genres alone: what the crate facts and the words read, as neither those nor
    /// a build of no folder (issue #12) change anything of them.
    facts_changed_at: RwLock<i64>,
    /// Told each time the library is built (its time): views kept from the built-in source can read it again.
    built: tokio::sync::watch::Sender<i64>,
    /// What the last check was made from: (how many changes the catalogue had told, `Catalogue::told`; the rules and added
    /// dates). The same again: no need to look at the catalogue.
    checked: std::sync::Mutex<Option<(u64, String)>>,
    /// Resized covers on disk (`art`).
    art_cache: art::Cache,
    /// One cover resized at a time (`RESIZING`): a client asks for hundreds at once, and decoding one takes tens of megabytes.
    resizing: tokio::sync::Semaphore,
    /// Cratarr's crate service, over the playlist service, once the app is up (`set_playlists`): the Subsonic playlists
    /// are the playlists' files.
    playlists: std::sync::OnceLock<Arc<dyn services::Playlists>>,
    /// Playlists a client emptied, waiting briefly for the call that refills them (`playlists::Held`).
    pub held: playlists::Held,
    /// What the Subsonic apps report playing (`getNowPlaying`).
    pub now_playing: queues_sessions::Sessions,
    /// Cratarr's Incoming, once the app is up (`set_incoming`): promote and reject are its Keep and Delete.
    incoming: std::sync::OnceLock<Arc<dyn services::Incoming>>,
    /// Cratarr's players, once the app is up (`set_play_on`): an account's devices, and what plays for getNowPlaying.
    play_on: std::sync::OnceLock<Arc<dyn services::Players>>,
    /// Each album's cover stamp (0.9.7, `cover_stamps`), as of the last build; read from the library when first asked.
    stamps: RwLock<Option<Arc<std::collections::HashMap<String, String>>>>,
    /// The covers a build changed (`subscribe_covers`).
    covers: tokio::sync::broadcast::Sender<Arc<Vec<CoverChange>>>,
    /// Records a view shows, moved into the change log (`subscribe_records`, LV3).
    records: tokio::sync::broadcast::Sender<Arc<RecordsChanged>>,
    /// Artists a view shows, moved into the change log (`subscribe_artists`, LVA.2).
    artists: tokio::sync::broadcast::Sender<Arc<RecordsChanged>>,
    /// Labels a view shows, moved into the change log (`subscribe_labels`, LVA.3's label row).
    labels: tokio::sync::broadcast::Sender<Arc<RecordsChanged>>,
    /// One device's index made at a time, and what the library's log was last brought up to (`app::device_index`).
    device: std::sync::Mutex<device_index_settled::Settled>,
    /// Who asked for what, as last read (`app::requests::requesters`, R30).
    requesters: std::sync::Mutex<requests_kept::KeptRequesters>,
    /// What the crates' facts take from the app, once the app is made (`set_facts_from`).
    facts_from: std::sync::OnceLock<Arc<dyn services::FactsFrom>>,
    /// What keeps a record not had, as the app knows it, once the app is made (`set_protected`).
    protected: std::sync::OnceLock<Arc<dyn protected::Protected>>,
    /// Each artist's picture as the app's artist store keeps it, once the app is made (`set_artist_pictures`, PIC.2).
    pictures: std::sync::OnceLock<Arc<dyn services::ArtistPictures>>,
    /// What a crate above keeps of this server, one value a type, made at its first use (`kept`).
    kept: std::sync::Mutex<std::collections::HashMap<std::any::TypeId, Arc<dyn std::any::Any + Send + Sync>>>,
}

/// Records a view shows changed (LV3), as the change log has them now: the rev they were logged at, and each record's id with what
/// it is now (`changed`, `merged` with the record it went `into`, or `forgotten`). The live channel tells every page (app/events.rs
/// `changed`); what one account alone sees is no record row (its hearts are its favourites').
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RecordsChanged {
    pub rev: i64,
    pub ids: Vec<RecordChanged>,
}

/// One record in `RecordsChanged`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RecordChanged {
    pub id: String,
    pub op: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub into: Option<String>,
}

/// The most owed records moved at once: a burst goes in several, each its own rev (LV12).
const OWED_AT_ONCE: usize = 5_000;

/// Covers resized at a time (S4.17 made it two; speed-10 one again: each decode takes tens of MB, and speed-9's gate died with covers
/// resizing beside the reads on a 600 MB floor). The wait is said in the slow line.
const RESIZING: usize = 1;

/// An album's cover changed (0.9.7): its new stamp, none where it has no cover now. The live channel tells the pages
/// (app/events.rs `cover`), which ask for its cover again by the new stamp.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct CoverChange {
    pub album: String,
    pub v: Option<String>,
}

/// The albums whose stamp differs between two builds, by id (none where the cover went).
fn cover_changes(before: &std::collections::HashMap<String, String>, now: &std::collections::HashMap<String, String>) -> Vec<CoverChange> {
    let mut out: Vec<CoverChange> =
        now.iter().filter(|(id, v)| before.get(*id) != Some(*v)).map(|(id, v)| CoverChange { album: id.clone(), v: Some(v.clone()) }).collect();
    out.extend(before.keys().filter(|id| !now.contains_key(*id)).map(|id| CoverChange { album: id.clone(), v: None }));
    out.sort_by(|a, b| a.album.cmp(&b.album));
    out
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl Serve {
    /// The databases and logins in the data folder (`None`: in memory). Logins from `CRATARR_SUBSONIC_USER` and
    /// `CRATARR_SUBSONIC_PASSWORD` are added (or their password set) at start.
    pub fn open(data_dir: Option<&std::path::Path>, rules: Rules, env: &dyn Fn(&str) -> Option<String>) -> Result<Arc<Self>> {
        let library = Arc::new(library::Library::open(data_dir.map(|d| d.join("library.sqlite")).as_deref())?);
        let userdata = Arc::new(UserData::open(data_dir.map(|d| d.join("userdata.sqlite")).as_deref())?);
        let users = users::Users::open(data_dir)?;
        let sessions = Arc::new(sessions::Sessions::open(data_dir.map(|d| d.join("sessions.sqlite")).as_deref())?);
        // No word on the requirement: on, whatever else the folder holds (decision 0043, amended). Off is only what
        // Settings says with the password: a file lost from a restore, or deleted as corrupt, must not open the server to
        // anyone as its owner. With accounts here it is lost, not new, and its keys with it: say so, as every client is
        // refused from now on.
        if sessions.required().is_none() {
            sessions.set_required(true)?;
            if !users.names().is_empty() {
                tracing::warn!(target: "signin", "sessions.sqlite says nothing of the sign-in: required, and the keys it held are gone");
            }
        }
        // The environment makes the account. Its password from then on is what the account says: set here at every start, one changed
        // in Account came back.
        if let (Some(u), Some(p)) = (env("CRATARR_SUBSONIC_USER"), env("CRATARR_SUBSONIC_PASSWORD"))
            && !u.trim().is_empty()
            && !p.is_empty()
            && users.get(u.trim()).is_none_or(|u| u.password.is_empty())
        {
            users.set(u.trim(), &p)?;
        }
        // Its fallible parts opened first: what is made inside `new_cyclic` cannot fail.
        let directory = ldap::Directory::open(data_dir)?;
        Ok(Arc::new_cyclic(|me| Self {
            me: me.clone(),
            data_dir: data_dir.map(std::path::Path::to_path_buf),
            library,
            userdata,
            users,
            sessions,
            directory,
            throttle: Default::default(),
            catalogue_cell: Default::default(),
            journal_cell: Default::default(),
            outside_cell: Default::default(),
            import: import_job::Importer::default(),
            rules: RwLock::new(FolderRules::from(rules)),
            built_at: RwLock::new(now()),
            changed_at: RwLock::new(now()),
            facts_changed_at: RwLock::new(now()),
            built: tokio::sync::watch::channel(0).0,
            checked: Default::default(),
            art_cache: art::Cache::new(data_dir.map(|d| d.join("cover-cache")), art::CACHE_BYTES),
            resizing: tokio::sync::Semaphore::new(RESIZING),
            playlists: Default::default(),
            held: Default::default(),
            now_playing: Default::default(),
            incoming: Default::default(),
            play_on: Default::default(),
            stamps: Default::default(),
            covers: tokio::sync::broadcast::channel(16).0,
            records: tokio::sync::broadcast::channel(16).0,
            artists: tokio::sync::broadcast::channel(16).0,
            labels: tokio::sync::broadcast::channel(16).0,
            device: Default::default(),
            requesters: Default::default(),
            facts_from: Default::default(),
            pictures: Default::default(),
            protected: Default::default(),
            kept: Default::default(),
        }))
    }

    /// The account a user name and password sign in as on the sign-in page (decision 0039). The one place an account
    /// is checked: the directory (LDAP), when one is set, is asked first (decision 0040), Cratarr's own accounts staying
    /// the fallback.
    pub async fn sign_in(&self, name: &str, password: &str) -> Option<String> {
        // The directory's members are Cratarr's users (decision 0051): an account made at the first sign-in, brought back
        // if it had left, an administrator as the directory says, with the display name it gives; asked only of an active
        // one when the directory was unreachable. Cratarr's own account of the same name (not from the directory) is that
        // account.
        let account = |a: &str, said: Option<ldap::Said>| match said {
            Some(said) => {
                let new = self.users.get(a).is_none();
                match self.users.from_directory(a, said.admin, said.display_name.as_deref()) {
                    Ok(u) => {
                        if new {
                            self.others_own_off(&u.name);
                        }
                        u.active.then_some(u.name)
                    }
                    Err(e) => {
                        tracing::warn!(target: "signin", user = %a, "the account from the directory could not be kept: {e:#}");
                        None
                    }
                }
            }
            None => self.users.get(a).filter(|u| u.active).map(|u| u.name),
        };
        if let Some(account) = self.directory.sign_in(name, password, &account, now()).await {
            return Some(account);
        }
        // All a directory's account holds here is its app password, for OpenSubsonic apps: never a way past the directory
        // that just said no, or a password changed there goes on working, and one a third-party app leaked signs in as an
        // administrator. Refused after the check, so how long it takes tells nothing (`Users::sign_in`).
        let directory_on = self.directory.config().enabled;
        self.users.sign_in(name, password).filter(|u| !(directory_on && u.directory)).map(|u| u.name)
    }

    /// Whether `password` is `account`'s, for what asks for it again (`access::reauthenticate`): whether it signs in as that
    /// account by any name it goes by. A session knows the account, and the directory may know it by another name; and a
    /// name may sign in as another account than the one of its name, whose password this is not.
    pub async fn password_of(&self, account: &str, password: &str) -> bool {
        for name in self.directory.names_of(account) {
            if self.sign_in(&name, password).await.as_deref() == Some(account) {
                return true;
            }
        }
        false
    }

    /// Who acts for work an account asked for and Cratarr runs later (A4: a queued track's add): that account, as its store holds it
    /// now (its rights read now, from no home network), while it is kept and active; else Cratarr's own work. Its account named only
    /// by `account` (a queue's row keeps no more).
    pub fn acting_as_stored(&self, account: Option<&str>) -> who::Acting {
        match account.and_then(|a| self.users.get(a)) {
            Some(u) if u.active => who::Acting::Account { account: AccountId::from_raw(u.name), admin: u.admin, scope: who::Scope::Full, home: false },
            _ => who::Acting::Cratarr,
        }
    }

    /// The account whose own data `acting` reads (decision 0051): an account's own; Cratarr's own work none, whether signing in is
    /// on or off (A3, the owner 2026-11-29: its own identity, not the first administrator's). While signing in is off a request is
    /// the owner's account at the access check (`access::identify`), never here.
    pub fn account_for(&self, acting: &who::Acting) -> Option<AccountId> {
        acting.account().cloned()
    }

    /// The account `asking` acts for, as `account_for` says for who acts (a handler's `Ctx` hands its own).
    ///
    /// I2.2's red: the request's account is an id from here on, not a name to pass about as a String:
    ///
    /// ```compile_fail
    /// # fn f(s: &cratarr_served::serve::Serve, w: &cratarr_core::serve::who::Who) {
    /// let name: Option<String> = s.user_for(Some(w));
    /// # }
    /// ```
    ///
    /// and as an AccountId it is:
    ///
    /// ```
    /// # fn f(s: &cratarr_served::serve::Serve, w: &cratarr_core::serve::who::Who) {
    /// let account: Option<cratarr_domain::ids::AccountId> = s.user_for(Some(w));
    /// # }
    /// ```
    pub fn user_for(&self, asking: Option<&who::Who>) -> Option<AccountId> {
        match asking {
            Some(w) => who::Acting::of(w).account().cloned(),
            None if !self.sign_in_required() => self.users.owner().map(AccountId::from_raw),
            None => None,
        }
    }


    /// The own-music folder as Settings keeps it (0101 point 9).
    pub fn own_music(&self) -> Option<PathBuf> {
        let dir = self.data_dir.as_ref()?;
        let saved = cratarr_store::settings::load(&dir.join("settings.json"), &|k: &str| std::env::var(k).ok()).ok().flatten()?;
        saved.sources.iter().find_map(|s| s.own_music())
    }

    /// Everyone else's own music switched off for `account`, new here (0101 point 6: others' start off), all of it as one change
    /// (`UserData::switch_library_off`).
    pub fn others_own_off(&self, account: &str) {
        let Some(own) = self.own_music() else { return };
        let mut folders = Vec::new();
        for folder in std::fs::read_dir(own).map(|d| d.flatten().map(|e| e.path()).collect::<Vec<_>>()).unwrap_or_default() {
            let Some(name) = folder.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
            if !folder.is_dir() || name.starts_with('.') || name == account {
                continue;
            }
            folders.push(folder.display().to_string());
        }
        // Each by its folder's id for life (CU17, LI11), one made by hand on the disk given its id first.
        let Some(cat) = self.catalogue_cell.get() else {
            tracing::warn!("others' own music not switched off for {account}: the catalogue is not open yet");
            return;
        };
        let ids = match cat.give_ids(&folders).and_then(|()| cat.ids_by_path()) {
            Ok(ids) => ids,
            Err(e) => {
                tracing::warn!("others' own music not switched off for {account}: {e:#}");
                return;
            }
        };
        let others: Vec<String> = folders.iter().filter_map(|f| ids.get(f.trim_end_matches('/'))).map(|id| format!("{}/{id}", cratarr_store::source::CRATARR)).collect();
        if let Err(e) = self.userdata.switch_library_off(&[account.to_string()].iter().map(AccountId::from_raw).collect::<Vec<_>>() /* I2: served next */, &others) {
            tracing::warn!("others' own music not switched off for {account}: {e:#}");
        }
    }

    /// Whether every request needs a sign-in now (decision 0043): when switched on, and once there is an account to
    /// sign in with.
    pub fn sign_in_required(&self) -> bool {
        self.sessions.required().unwrap_or(false) && !self.users.names().is_empty()
    }

    /// Tests: a server of its own over `catalogue` (nothing on disk), as a start that opened it holds it: what is begun for it is
    /// told to its pages.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn with_catalogue_for_tests(catalogue: Arc<Catalogue>) -> Arc<Self> {
        let serve = Self::open(None, Rules::default(), &|_| None).expect("a server of its own");
        serve.attach_catalogue(catalogue);
        serve
    }

    pub fn attach_catalogue(&self, catalogue: Arc<Catalogue>) {
        // The crates' facts read its tracks' credits from this server's library (DC3a 3a-3), never another's, and the rest of what
        // they read of a server from this one (G3: `Catalogue::attach_server`).
        catalogue.attach_library(&self.library);
        let me: std::sync::Weak<dyn view::ServeView> = self.me.clone();
        catalogue.attach_server(me);
        // CN4: its Bandcamp reads keep each page's count here, its outside services made before it or after.
        if let Some(outside) = self.outside_cell.get() {
            outside.keep_pages(&catalogue);
        }
        let _ = self.catalogue_cell.set(catalogue);
    }

    /// Its App's outside services (G4's seam): every question to an outside source asked by this server's work goes by them, its
    /// own turns and clients, never another server's in the process. Made at their first use, asked over the network.
    pub fn outside(&self) -> Arc<cratarr_outside::app::outside::Outside> {
        let outside = self.outside_cell.get_or_init(cratarr_outside::app::outside::Outside::new).clone();
        if let Some(catalogue) = self.catalogue_cell.get() {
            outside.keep_pages(catalogue);
        }
        outside
    }

    /// Tests: its outside services `outside` (a fake's, `Outside::faked`), attached before their first use; false where they were
    /// made already.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn attach_outside(&self, outside: Arc<cratarr_outside::app::outside::Outside>) -> bool {
        if let Some(catalogue) = self.catalogue_cell.get() {
            outside.keep_pages(catalogue);
        }
        self.outside_cell.set(outside).is_ok()
    }

    /// Its journal, once (G2.3: what keeps its rows reaches it through its server, never a locator).
    pub fn attach_journal(&self, journal: Arc<cratarr_store::journal::Journal>) {
        let _ = self.journal_cell.set(journal);
    }

    /// Its journal, once the app attached it; refused before (`JOURNAL_NOT_OPEN`): a read ahead of the start's attach is said, never
    /// answered with a journal of no one's.
    pub fn journal(&self) -> Result<Arc<cratarr_store::journal::Journal>> {
        self.journal_cell.get().cloned().ok_or_else(|| anyhow::anyhow!(JOURNAL_NOT_OPEN))
    }

    /// Whether the server is short of space, as the last read of its disks kept it (SCENARIOS-ST1.3: health's, no store read).
    pub fn short_of_space(&self) -> bool {
        self.userdata.short_kept()
    }

    /// Whether a version of the crate facts is built (SCENARIOS-S3.1: health's `facts`, what the e2e suite waits for), from what is
    /// kept: no store read.
    pub fn facts_built(&self) -> bool {
        self.catalogue_cell.get().is_some_and(|c| c.facts_ready())
    }

    /// Whether the catalogue is attached yet (the built-in source asks before using it).
    pub fn has_catalogue(&self) -> bool {
        self.catalogue_cell.get().is_some()
    }

    /// The song an id stands for now: one a take retired names the track that took it, and a queue or an app's list can hold
    /// it long after (`Listener::song` plays it). Any other id is as given. Blocking.
    pub fn song_now(&self, id: &str) -> String {
        let taken = self.catalogue_cell.get().and_then(|c| c.track_of_source(cratarr_store::source::CRATARR, id));
        taken.map_or_else(|| id.to_string(), cratarr_domain::ids::TrackId::served)
    }

    /// The catalogue. `main` attaches it before anything that uses it runs: the API is served, and the library
    /// followed, only after.
    pub fn catalogue(&self) -> &Arc<Catalogue> {
        self.catalogue_cell.get().expect("the catalogue is attached before Cratarr serves")
    }

    /// Each record's type as the Library list serves it (GOTO.S1, S4), by album id: a had record's kept `release_type` and
    /// `secondary` (the build's rule with the hand's `set`), a record not had's kept `records.kind`; another server's or no record's
    /// left out. Read once for all of an answer's tracks, never worked out again here. Blocking.
    pub fn record_types(&self, ids: &[String]) -> std::collections::HashMap<String, (Option<String>, Vec<String>)> {
        let mut out = self.library.kept_types(ids).unwrap_or_else(|e| {
            tracing::debug!(reason = %format!("{e:#}"), "records' types not read");
            Default::default()
        });
        if let Some(cat) = self.catalogue_cell.get() {
            for id in ids {
                if out.contains_key(id) {
                    continue;
                }
                if let Some(row) = ids::record_number(id).and_then(|n| cat.record(n).ok().flatten()).filter(|r| !r.had) {
                    out.insert(id.clone(), (row.kind.clone(), Vec::new()));
                }
            }
        }
        out
    }

    /// Track rows with their record's type (GOTO.S1) and its year as the record's page shows it (S6, P4: `album_years`, where the
    /// library has the record), one read for them all (GOTO.S6). Blocking.
    pub fn with_types(&self, rows: &mut [playlists_row::PlaylistRow]) {
        let mut ids: Vec<String> = rows.iter().filter_map(|r| r.album_id.clone()).collect();
        ids.sort();
        ids.dedup();
        let types = self.record_types(&ids);
        let years = self.library.album_years_of(&ids).unwrap_or_default();
        // NAMES.23: each track's artists by their id, as the served library credits them.
        let songs: Vec<String> = rows.iter().filter_map(|r| r.id.clone()).collect();
        let credited: std::collections::HashMap<String, Vec<playlists_row::TrackArtist>> = self
            .library
            .songs_by_id(&songs)
            .unwrap_or_default()
            .into_iter()
            .map(|s| (s.id.clone(), s.artists.iter().map(|a| playlists_row::TrackArtist { id: a.id.clone(), name: a.name.clone() }).collect()))
            .collect();
        for r in rows {
            if let Some((kind, secondary)) = r.album_id.as_ref().and_then(|a| types.get(a)) {
                (r.album_type, r.album_secondary) = (kind.clone(), secondary.clone());
            }
            if let Some(year) = r.album_id.as_ref().and_then(|a| years.get(a)).and_then(|y| y.shown) {
                r.year = i32::try_from(year).ok();
            }
            // OBJ5: one picture field, the record's by the one resolver.
            if let Some(album) = r.album_id.as_deref().filter(|a| a.starts_with(cratarr_rules::ids::ALBUM)) {
                r.picture = Some(cratarr_rules::ids::record_picture(album, None));
            }
            if let Some(artists) = r.id.as_ref().and_then(|id| credited.get(id)).filter(|a| !a.is_empty()) {
                r.artists = artists.clone();
            }
        }
    }

    /// Every artist's id for life by `ids::artist_key`: none until the catalogue is attached. Blocking.
    pub fn artist_ids(&self) -> Result<std::collections::HashMap<String, i64>> {
        self.catalogue_cell.get().map_or_else(|| Ok(Default::default()), |c| c.artist_ids())
    }

    /// An artist's id as served, by their name as any file or service writes it: none for a name with no id. Blocking.
    pub fn artist_id(&self, name: &str) -> Result<Option<String>> {
        Ok(self.catalogue_cell.get().map(|c| c.artist_of(name)).transpose()?.flatten().map(ids::artist))
    }

    pub fn set_playlists(&self, service: Arc<dyn services::Playlists>) {
        let _ = self.playlists.set(service);
    }

    pub fn playlists(&self) -> Option<&Arc<dyn services::Playlists>> {
        self.playlists.get()
    }

    /// A playlist made, renamed, deleted or brought back (its key), as its store tells it after the write (decision 0087,
    /// the Library's hook): logged in this server's change log; one shared that goes (deleted, renamed away), told to the
    /// others as gone.
    pub fn playlist_named(&self, key: &PlaylistKey, there: bool, shared: bool) {
        if !there && shared {
            self.playlist_gone_for_others(key);
        }
        if let Err(e) = self.userdata.playlist_changed(key, cratarr_library::change_log::Op::of(there), shared) {
            tracing::warn!("playlist {}: its change not logged: {e:#}", key.as_str());
        }
    }

    /// A shared playlist (by its key) gone from the others' sight (unshared, deleted): every account but its owner is
    /// told it as deleted (decision 0087).
    pub fn playlist_gone_for_others(&self, key: &PlaylistKey) {
        // Its owner's account: another's by its name, '' the first administrator's.
        let owner = match self.userdata.playlist_owner(key).ok().flatten() {
            Some(account) if !account.as_str().is_empty() /* I2: '' = the first administrator */ => Some(account),
            _ => self.users.owner().map(AccountId::from_raw) /* I2: served next */,
        };
        let others: Vec<String> = self.users.names().into_iter().filter(|n| Some(n.as_str()) != owner.as_ref().map(AccountId::as_str) /* I2: served next */).collect();
        if let Err(e) = self.userdata.playlist_gone_for(key.as_str(), &others) {
            tracing::warn!("playlist {}: its going not logged for the others: {e:#}", key.as_str());
        }
    }

    pub fn set_incoming(&self, service: Arc<dyn services::Incoming>) {
        let _ = self.incoming.set(service);
    }

    pub fn incoming(&self) -> Option<&Arc<dyn services::Incoming>> {
        self.incoming.get()
    }

    pub fn set_play_on(&self, on: Arc<dyn services::Players>) {
        let _ = self.play_on.set(on);
    }

    pub fn play_on(&self) -> Option<&Arc<dyn services::Players>> {
        self.play_on.get()
    }

    /// Each artist's picture as the app's artist store keeps it (`services::ArtistPictures`, PIC.2), set as the app is made: until then
    /// (and with no artist store) every artist shows the stand-in.
    pub fn set_artist_pictures(&self, pictures: Arc<dyn services::ArtistPictures>) {
        let _ = self.pictures.set(pictures);
    }

    /// The versioned addresses of these artists' pictures (by `ar-<n>`), each that shows one; none shows the stand-in. Blocking.
    pub fn artist_pictures(&self, artists: &[String]) -> std::collections::HashMap<String, String> {
        self.pictures.get().map(|p| p.addresses(artists)).unwrap_or_default()
    }

    /// Where the artist store's pictures stand (`ArtistPictures::stamp`): 0 with none. Blocking.
    pub fn artist_pictures_stamp(&self) -> u64 {
        self.pictures.get().map_or(0, |p| p.stamp())
    }

    /// What the crates' facts take from the app (`services::FactsFrom`), set as the app is made: until then they have none of it.
    pub fn set_facts_from(&self, from: Arc<dyn services::FactsFrom>) {
        let _ = self.facts_from.set(from);
    }

    /// What keeps a record not had, as the app knows it (`protected::Protected`), set as the app is made.
    pub fn set_protected(&self, protected: Arc<dyn protected::Protected>) {
        let _ = self.protected.set(protected);
    }

    /// The app's word on what keeps a record not had, once it is made.
    pub fn protected(&self) -> Option<&Arc<dyn protected::Protected>> {
        self.protected.get()
    }

    /// Tests elsewhere: the covers' stamps as a build's end leaves them.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn covers_read_again_for_tests(&self) {
        self.covers_built();
    }

    /// Tests elsewhere: the time of the last build moved on, as a build's end moves it.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn build_passed_for_tests(&self) {
        *self.built_at.write().unwrap() += 1;
        *self.changed_at.write().unwrap() = self.built_at();
        *self.facts_changed_at.write().unwrap() = self.built_at();
    }

    /// Who asked for what, as last read (`app::requests::requesters`).
    pub fn requesters_kept(&self) -> std::sync::MutexGuard<'_, requests_kept::KeptRequesters> {
        self.requesters.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A device's index being made: until this goes, another waits, as two would hold twice what one does. Blocking.
    pub fn device_turn(&self) -> std::sync::MutexGuard<'_, device_index_settled::Settled> {
        self.device.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Changes each time the library is built (to the time it was): for views kept from the built-in source.
    #[allow(dead_code)] // for Collection and Incoming to read the built-in source again (decision 0032)
    pub fn subscribe_built(&self) -> tokio::sync::watch::Receiver<i64> {
        self.built.subscribe()
    }

    pub fn built_at(&self) -> i64 {
        *self.built_at.read().unwrap_or_else(|p| p.into_inner())
    }

    /// When a build last built something (`changed_at`): a build of no folder leaves it.
    pub fn changed_at(&self) -> i64 {
        *self.changed_at.read().unwrap_or_else(|p| p.into_inner())
    }

    /// `changed_at`, the builds for the words store's genres alone left out.
    pub fn facts_changed_at(&self) -> i64 {
        *self.facts_changed_at.read().unwrap_or_else(|p| p.into_inner())
    }

    /// Why a build of more than new analyses was made, for the log.
    fn why_built(genres_alone: bool) -> &'static str {
        if genres_alone { "the words' genres" } else { "files, tags or rules changed" }
    }

    /// A build at `at` moves `changed_at` only where it built something, the whole library or a folder (issue #12: empty passes
    /// rebuilt the crate facts back to back), and `facts_changed_at` only where more moved than the genres the facts' own build gave
    /// (2026-12-24: every new album's facts were built twice, the second time the same).
    fn changed_by(&self, at: i64, whole: bool, folders: usize, genres_alone: bool) {
        if genres_alone {
            self.library.built_for_genres();
        }
        if whole || folders > 0 {
            *self.changed_at.write().unwrap_or_else(|p| p.into_inner()) = at;
            if !genres_alone {
                *self.facts_changed_at.write().unwrap_or_else(|p| p.into_inner()) = at;
            }
        }
    }

    /// What a crate above keeps of this server, by its type, made at its first use: a server's own state (the files' count, F27),
    /// never a process static every server in the process would share.
    pub fn kept<T: Default + Send + Sync + 'static>(&self) -> Arc<T> {
        let mut kept = self.kept.lock().unwrap_or_else(|p| p.into_inner());
        let value = kept.entry(std::any::TypeId::of::<T>()).or_insert_with(|| Arc::new(T::default()) as Arc<dyn std::any::Any + Send + Sync>).clone();
        value.downcast::<T>().expect("kept by its own type")
    }

    /// Builds the library again when the catalogue's files changed; after a rebuilt catalogue, user data follows its
    /// songs to their new ids. Then what the catalogue owes the change log is moved into it, now that the library the views read
    /// has it (LV11): at a start, what a crash left owed too (LV10). Blocking.
    pub fn refresh(&self, by: cratarr_core::run::job::Builder) -> Result<bool> {
        let built = self.check(by);
        // Checked, built or not, failed or not: the crates' facts waited for it, and are looked at now.
        self.library.checked_now();
        self.catalogue().library_checked();
        let built = built?;
        self.records_logged();
        self.artists_logged();
        if built {
            self.out_resolved();
        }
        self.labels_logged();
        Ok(built)
    }

    /// What `user` left out everywhere, as every pick reads it once per pick (decision 0083; LBL.7, T-DC3-23): its artists' entries
    /// (`excluded_artists`), the labels it put out by their ids (`la-<n>`, matched against a file's record's labels by the rules'
    /// `excluded_labels::out_of`), and every record tied to one of those labels now (`al-<n>`, for a pick that reads a record and not a
    /// file's facts: Home's albums, Discover's cards), so a record tied later is out from the moment it is tied. Never by a name.
    /// Blocking.
    pub fn out_everywhere(&self, user: &str) -> Result<std::collections::HashSet<String>> {
        let mut out = self.userdata.excluded_artists(&AccountId::from_raw(user) /* I2: served next */)?;
        let labels = self.userdata.excluded_labels(&AccountId::from_raw(user) /* I2: served next */)?;
        if !labels.is_empty() && self.has_catalogue() {
            let numbers: Vec<i64> = labels.iter().filter_map(|l| ids::label_number(l)).collect();
            out.extend(self.catalogue().records_of_labels(&numbers)?.into_iter().map(ids::record));
        }
        out.extend(labels);
        Ok(out)
    }

    /// Every account's Out entries by a name (T-NAMES-8) resolved to the artists of the name a build has made: each such entry one
    /// entry an artist, kept by its id from then on (NAMES.17 (e)). A failure is logged; the entries stay by name until the next
    /// build. Blocking.
    fn out_resolved(&self) {
        let resolve = || -> Result<()> {
            // Not before 0.18's step has read what each 0.17 entry hid (its part `artists`): that decides them, not their names.
            if self.userdata.migration_part(cratarr_store::catalogue::step_018::ARTISTS)?.is_none() {
                return Ok(());
            }
            let named = self.userdata.excluded_by_name()?;
            if named.is_empty() {
                return Ok(());
            }
            let artists = self.catalogue().artists_shown()?;
            let keys: Vec<String> = named.iter().map(|(_, key, _)| key.clone()).collect();
            let found = cratarr_rules::excluded_artists::resolved(&keys, &artists);
            for (user, key, _) in &named {
                if let Some(of) = found.get(key) {
                    self.userdata.resolve_excluded(&AccountId::from_raw(user.clone()) /* I2: served next */, key, &of.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>())?;
                }
            }
            Ok(())
        };
        if let Err(e) = resolve() {
            tracing::warn!(target: "library", reason = %format!("{e:#}"), "the Out entries by name were not resolved: by name until the next build");
        }
    }

    /// Labels a view shows that changed (SCENARIOS-DC3 LVA.1, the label twin), moved from what the catalogue owes into the change log,
    /// as the artists' are: one row a label, its latest; one gone `deleted`. A failure is logged; what is owed stays owed. Blocking.
    fn labels_logged(&self) {
        loop {
            let owed = match self.catalogue().owed_labels(OWED_AT_ONCE) {
                Ok(owed) if !owed.is_empty() => owed,
                Ok(_) => return,
                Err(e) => {
                    tracing::warn!(target: "library", reason = %format!("{e:#}"), "the labels' changes were not read for the change log");
                    return;
                }
            };
            if let Err(e) = self.log_owed_labels(&owed) {
                tracing::warn!(target: "library", reason = %format!("{e:#}"), "the labels' changes were not logged: owed for the next check");
                return;
            }
            if owed.len() < OWED_AT_ONCE {
                return;
            }
        }
    }

    /// Owed labels into the change log at one rev, moved out of what the catalogue owes, and told to every page: that rev.
    fn log_owed_labels(&self, owed: &[(i64, i64, bool)]) -> Result<i64> {
        use cratarr_library::change_log::Op;
        // One joined into another is gone from its own place, its row naming where it went (MATCH.8 (e), LVA.3); one forgotten is
        // its tombstone.
        let merged = self.catalogue().merged_labels().unwrap_or_default();
        let told: Vec<RecordChanged> = owed
            .iter()
            .map(|(_, label, known)| match merged.get(label) {
                Some(into) => RecordChanged { id: ids::label(*label), op: "merged", into: Some(ids::label(*into)) },
                None if *known => RecordChanged { id: ids::label(*label), op: "changed", into: None },
                None => RecordChanged { id: ids::label(*label), op: "forgotten", into: None },
            })
            .collect();
        let rows: Vec<(String, Op, Option<String>)> =
            told.iter().map(|c| (c.id.clone(), if c.op == "changed" { Op::Changed } else { Op::Deleted }, c.into.clone())).collect();
        let rev = self.userdata.log_labels(&rows)?;
        self.catalogue().owed_labels_moved(owed)?;
        // Told to every page (LVA.3's label row): a label row is everyone's; a page re-keys a merged one's panel and history.
        let _ = self.labels.send(Arc::new(RecordsChanged { rev, ids: told }));
        Ok(rev)
    }

    /// A label's list read ended (SCENARIOS-DC3 LVA.4, F8), whatever it found or failed: its view changed (`looking` ends, with its
    /// rows or why there are none), so it is owed to the change log and told to every page now, not at the next check. A failure is
    /// logged; what is owed is told at the next check. Blocking.
    pub fn label_list_ended(&self, label: i64) {
        let cat = self.catalogue();
        if let Err(e) = cat.owe_labels(&[label]).and_then(|_| cat.owed_labels_of(&[label])).and_then(|owed| self.log_owed_labels(&owed)) {
            tracing::warn!(target: "library", label, reason = %format!("{e:#}"), "a label's list read's end was not told: at the next check");
        }
    }

    /// Artists a view shows that changed (SCENARIOS-DC3 LVA.1), moved from what the catalogue owes into the change log, as the
    /// records' are: one row an artist, its latest; one gone `deleted`. A failure is logged; what is owed stays owed. Blocking.
    fn artists_logged(&self) {
        loop {
            let owed = match self.catalogue().owed_artists(OWED_AT_ONCE) {
                Ok(owed) if !owed.is_empty() => owed,
                Ok(_) => return,
                Err(e) => {
                    tracing::warn!(target: "library", reason = %format!("{e:#}"), "the artists' changes were not read for the change log");
                    return;
                }
            };
            if let Err(e) = self.log_owed_artists(&owed) {
                tracing::warn!(target: "library", reason = %format!("{e:#}"), "the artists' changes were not logged: owed for the next check");
                return;
            }
            if owed.len() < OWED_AT_ONCE {
                return;
            }
        }
    }

    /// Owed artists into the change log at one rev, moved out of what the catalogue owes, and told to every page: that rev.
    fn log_owed_artists(&self, owed: &[(i64, i64, bool)]) -> Result<i64> {
        use cratarr_library::change_log::Op;
        // One joined into another is gone from its own place, its row naming where it went (MATCH.8, LVA.1, LVA.3); one forgotten
        // is its tombstone.
        let merged = self.catalogue().merged_artists().unwrap_or_default();
        let told: Vec<RecordChanged> = owed
            .iter()
            .map(|(_, artist, known)| match merged.get(artist) {
                Some(into) => RecordChanged { id: ids::artist(*artist), op: "merged", into: Some(ids::artist(*into)) },
                None if *known => RecordChanged { id: ids::artist(*artist), op: "changed", into: None },
                None => RecordChanged { id: ids::artist(*artist), op: "forgotten", into: None },
            })
            .collect();
        let rows: Vec<(String, Op, Option<String>)> =
            told.iter().map(|c| (c.id.clone(), if c.op == "changed" { Op::Changed } else { Op::Deleted }, c.into.clone())).collect();
        let rev = self.userdata.log_artists(&rows)?;
        self.catalogue().owed_artists_moved(owed)?;
        // Told to every page (LVA.2): an artist row is everyone's.
        let _ = self.artists.send(Arc::new(RecordsChanged { rev, ids: told }));
        Ok(rev)
    }

    /// An artist's list read ended (SCENARIOS-DC3 LVA.4, F8), whatever it found or failed: their view changed (`looking` ends, with
    /// its rows or why there are none), so they are owed to the change log and told to every page now, not at the next check. A
    /// failure is logged; what is owed is told at the next check. Blocking.
    pub fn artist_list_ended(&self, artist: ArtistId) {
        let cat = self.catalogue();
        if let Err(e) = cat.owe_artists(&[artist]).and_then(|_| cat.owed_artists_of(&[artist])).and_then(|owed| self.log_owed_artists(&owed)) {
            tracing::warn!(target: "library", artist = artist.number(), reason = %format!("{e:#}"), "an artist's list read's end was not told: at the next check");
        }
    }

    /// Records a view shows that changed, moved from what the catalogue owes into the change log and told (`subscribe_records`).
    /// A failure is logged; what is owed stays owed for the next check. Blocking.
    fn records_logged(&self) {
        loop {
            let owed = match self.catalogue().owed_records(OWED_AT_ONCE) {
                Ok(owed) if !owed.is_empty() => owed,
                Ok(_) => return,
                Err(e) => {
                    tracing::warn!(target: "library", reason = %format!("{e:#}"), "the records' changes were not read for the change log");
                    return;
                }
            };
            if let Err(e) = self.log_owed(&owed) {
                tracing::warn!(target: "library", reason = %format!("{e:#}"), "the records' changes were not logged: owed for the next check");
                return;
            }
            if owed.len() < OWED_AT_ONCE {
                return;
            }
        }
    }

    /// Owed rows into the change log at one rev, moved out of what the catalogue owes, and told: that rev.
    fn log_owed(&self, owed: &[cratarr_store::catalogue::record_log::Owed]) -> Result<i64> {
        use cratarr_store::catalogue::record_log::Now;
        use cratarr_library::change_log::Op;
        let ids: Vec<RecordChanged> = owed
            .iter()
            .map(|o| match o.now {
                Now::Changed => RecordChanged { id: ids::record(o.record), op: "changed", into: None },
                Now::Merged { into } => RecordChanged { id: ids::record(o.record), op: "merged", into: Some(ids::record(into)) },
                Now::Forgotten => RecordChanged { id: ids::record(o.record), op: "forgotten", into: None },
            })
            .collect();
        let rows: Vec<(String, Op, Option<String>)> =
            ids.iter().map(|c| (c.id.clone(), if c.op == "changed" { Op::Changed } else { Op::Deleted }, c.into.clone())).collect();
        // A record merged into another (MATCH.13, F15.5): what the user data names it by (a heart, a rating, its words) follows it, as
        // two copies joined follow (`follow_records`); one followed already moves nothing.
        let merged: Vec<(String, String)> = ids.iter().filter_map(|c| Some((c.id.clone(), c.into.clone()?))).collect();
        if !merged.is_empty() {
            self.userdata.follow_records(&merged)?;
        }
        let rev = self.userdata.log_records(&rows)?;
        self.catalogue().owed_moved(owed)?;
        let _ = self.records.send(Arc::new(RecordsChanged { rev, ids }));
        Ok(rev)
    }

    /// The records a command's Change just wrote, logged now, before its answer (SCENARIOS-GF CP9): their rows owed by the
    /// catalogue's triggers move into the change log at one rev and are told, so the refresh's owed-move never logs them twice.
    /// The rev; none where none was owed. Blocking.
    pub fn log_records_now(&self, records: &[i64]) -> Result<Option<i64>> {
        let owed = self.catalogue().owed_records_of(records)?;
        if owed.is_empty() {
            return Ok(None);
        }
        self.log_owed(&owed).map(Some)
    }

    /// Every record a view shows that changes from now on, as the change log has it (LV3).
    pub fn subscribe_records(&self) -> tokio::sync::broadcast::Receiver<Arc<RecordsChanged>> {
        self.records.subscribe()
    }

    /// Every artist a view shows that changes from now on, as the change log has it (LVA.2): `changed`, `merged` with the artist it
    /// went `into`, or `forgotten`.
    pub fn subscribe_artists(&self) -> tokio::sync::broadcast::Receiver<Arc<RecordsChanged>> {
        self.artists.subscribe()
    }

    /// Every label a view shows that changes from now on, as the change log has it (LVA.1's label twin, LVA.3's label row): `changed`,
    /// `merged` with the label it went `into` (MATCH.8 (e)), or `forgotten`.
    pub fn subscribe_labels(&self) -> tokio::sync::broadcast::Receiver<Arc<RecordsChanged>> {
        self.labels.subscribe()
    }

    /// `check`'s note put back after its build failed (S4.14), unless a later check noted its own. Its own function so `check`
    /// keeps to its complexity line (decision 0114).
    fn restore_checked(&self, inputs: &(u64, String), was: Option<(u64, String)>) {
        let mut checked = self.checked.lock().unwrap_or_else(|p| p.into_inner());
        if checked.as_ref() == Some(inputs) {
            *checked = was;
        }
    }

    /// `refresh`'s check and build. Blocking.
    fn check(&self, by: cratarr_core::run::job::Builder) -> Result<bool> {
        // The libraries as they are now, with each folder's tag rules (OQ-GEN-22): `main` set them before the first build, a
        // change in Settings arrives here.
        if let Some(incoming) = self.incoming() {
            self.library.set_kinds(incoming.folder_kinds());
            *self.rules.write().unwrap_or_else(|p| p.into_inner()) = incoming.folder_rules();
        } else if let Some(dir) = &self.data_dir
            && let Ok(Some(saved)) = cratarr_store::settings::load(&dir.join("settings.json"), &|k: &str| std::env::var(k).ok())
        {
            // Without the app (a test), the install's tag rules as saved in Settings, so a change there needs no restart.
            *self.rules.write().unwrap_or_else(|p| p.into_inner()) = FolderRules::from(saved.tag_rules);
        }
        // Left over from a build that could not finish it: with nothing changed there may be no other build to ask.
        if let Err(e) = self.follow_taken() {
            tracing::warn!(target: "library", reason = %format!("{e:#}"), "what names taken tracks has not followed them yet");
        }
        let rules = self.rules();
        // The crates' facts split each file's words by its library's rules too.
        if let Some(cat) = self.catalogue_cell.get() {
            cat.set_folder_rules(rules.clone());
        }
        // The types the library was last built with, at a start's first check (RF1): a library built before it may not be built
        // again for a while, and the had rule classes a had record by its album's type.
        if self.checked.lock().unwrap_or_else(|p| p.into_inner()).is_none() {
            self.types_built();
        }
        let added = self.userdata.added()?;
        let originals = self.userdata.original_years()?;
        let extra_genres = self.userdata.discogs_genres()?;
        let release_types = self.userdata.release_types()?;
        // A record's facts set by hand, and the albums found missing tracks (0.13: typed as their whole release).
        let overrides = self.userdata.overrides()?;
        let set = self.userdata.overrides_stamp(None)?;
        let mut incomplete: Vec<(String, String)> = self.userdata.albums_incomplete()?;
        incomplete.sort_unstable();
        // The tracks a work names (decision 0110): the work-titles job's, a kept fact as the others.
        let work_titles = self.userdata.work_titles()?;
        let titled = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            work_titles.iter().collect::<std::collections::BTreeMap<_, _>>().hash(&mut h);
            h.finish()
        };
        // The catalogue is only looked at after it finished a pass or told of a change (or the rules, added dates or original
        // years changed): reading its files' summary every minute kept its 200 MB file in memory for nothing. By how many it
        // told, never by the second of the last (RF8): one told in the second of a look was taken for one that look had seen.
        let inputs = (
            self.catalogue().told(),
            format!(
                "{:?}|{}|{}|{}|{}|{}|{}|{}|{:x}|{}",
                self.library.kinds(),
                serde_json::to_string(&rules)?,
                added.len() as i64 + added.values().sum::<i64>(),
                originals.len() as u64 + originals.values().map(|y| u64::from(*y)).sum::<u64>(),
                extra_genres.len() + extra_genres.values().map(Vec::len).sum::<usize>(),
                release_types.len() + release_types.values().map(|t| usize::from(t.0.is_some()) + t.1.len()).sum::<usize>(),
                incomplete.iter().map(|(a, f)| format!("{a}={f}")).collect::<Vec<_>>().join(","),
                set,
                titled,
                // The words store's genres (FINDINGS-SF): its build hands them, and the library is built with them.
                self.library.store_genres_print()
            ),
        );
        if self.checked.lock().unwrap_or_else(|p| p.into_inner()).as_ref() == Some(&inputs) {
            return Ok(false);
        }
        self.library.set_added(added);
        self.library.set_originals(originals);
        self.library.set_extra_genres(extra_genres);
        self.library.set_release_types(release_types);
        self.library.set_incomplete(incomplete.iter().filter_map(|(a, f)| Some((a.clone(), whole_of(f)?))).collect());
        self.library.set_overrides(overrides);
        self.library.set_work_titles(work_titles);
        let (change, print) = self.library.change(self.catalogue(), &rules)?;
        // New analyses alone wait for their gap: not noted as checked, so the next check looks again, and builds once
        // the gap has passed (with every analysis that came meanwhile).
        if change == library::Change::Analyses && now() - self.built_at() < ANALYSES_EVERY {
            return Ok(false);
        }
        // Noted as checked before the build, so a check meanwhile builds nothing again; put back if the build fails, so the next
        // check builds again (as new analyses waiting their gap are looked at again), a failed build never taken as done (S4.14).
        let was = self.checked.lock().unwrap_or_else(|p| p.into_inner()).replace(inputs.clone());
        if change == library::Change::None {
            return Ok(false);
        }
        // One big build at a time (SCENARIOS-S4 S4.6; the owner 2026-11-29): a job's build waits for the whole-library turn, so it
        // never runs beside the crate facts build or a whole-library read (speed-7p died with the two side by side). A hand edit's
        // does not (H2: `ByHand`): a whole-library read may hold the turn and wait on it.
        let _turn = match by {
            cratarr_core::run::job::Builder::Job(job) => cratarr_core::run::whole::turn_blocking(&job),
            cratarr_core::run::job::Builder::ByHand(_) => None,
        };
        // What moved, read before the build notes the new print: a build of no folder says it (0.19: Songs judged after an empty folder
        // pass, its cause unseen).
        let moved = self.library.print_differs(&print);
        let built = self.library.build_from(by, self.catalogue(), &rules, &print);
        let (whole, folders) = built.inspect_err(|_| self.restore_checked(&inputs, was))?;
        if folders == 0 {
            tracing::info!(target: "library", whole, change = ?change, moved = %moved.join(", "), "a build of no folder: what moved since the last");
        }
        // The words store's genres alone, and nothing that came while it built.
        let genres_alone = moved == [library::GENRES_PART] && self.library.change(self.catalogue(), &rules)?.0 == library::Change::None;
        let why = if change == library::Change::Analyses { "new analyses" } else { Self::why_built(genres_alone) };
        self.built_now(why, whole, folders, change == library::Change::Songs, genres_alone)?;
        // The backup's list of shared copies anew (C41): what a Delete, a move or an emptied trash changed of the copies' originals,
        // the build has read.
        if let Err(e) = backup_list_write::write_for(self) {
            tracing::warn!(target: "library", "the backup's list of shared copies was not written: {e:#}");
        }
        Ok(true)
    }

    /// What names a track the build's take retired follows the track that took it (N1: a retired id can come back with its
    /// plays, and then be taken). The one place for it: another store that names tracks joins here, before the mark. Marked
    /// once all have, so a stop before it goes over them again, and each must change nothing the second time. Blocking.
    fn follow_taken(&self) -> Result<()> {
        let moved = self.catalogue().tracks_to_follow()?;
        if !moved.is_empty() {
            let rows = self.userdata.move_tracks(&moved)?;
            let songs = cratarr_store::moved::Moved { ids: moved.iter().map(|(old, id)| (cratarr_rules::ids::song(*old), cratarr_rules::ids::song(*id))).collect(), ..Default::default() };
            self.userdata.move_filters(&songs)?;
            // `main` hands them over before the first build: only a test has none. A store's lock is a task's, and every way
            // here is a blocking thread, which can wait for one.
            if let Some(playlists) = self.playlists() {
                tokio::runtime::Handle::current().block_on(playlists.follow_tracks(&songs))?;
            }
            self.catalogue().tracks_followed(&moved)?;
            tracing::info!(target: "library", tracks = moved.len(), rows = ?rows, "what named taken tracks followed them");
        }
        Ok(())
    }

    /// When this build ended: past the build before even inside one second, as what was read between the two is kept by this, and
    /// would pass for read after both. A reading of the crates so kept stands for five minutes, and a device's rows with it.
    fn build_stamped(&self) -> i64 {
        let mut at = self.built_at.write().unwrap_or_else(|p| p.into_inner());
        *at = now().max(*at + 1);
        *at
    }

    /// After the library was built (whole, or `folders` of it): when, the plays and stars that follow songs to new ids, a
    /// line in the log; with changed songs, the catalogue links the built-in source's ids and those who keep its covers'
    /// stamps are told; and those who wait on a build. `genres_alone`: a build for the words store's genres and nothing else. Blocking.
    fn built_now(&self, why: &str, whole: bool, folders: usize, songs_changed: bool, genres_alone: bool) -> Result<()> {
        let at = self.build_stamped();
        self.changed_by(at, whole, folders, genres_alone);
        // Before the persistent ids: they would move what the merge means to add up. Failing, the next check goes over it.
        if let Err(e) = self.follow_taken() {
            tracing::warn!(target: "library", reason = %format!("{e:#}"), "what names taken tracks has not followed them yet");
        }
        // A track away with its library is still that track: no song holds it for now, and one tagged alike is another record's.
        let mut songs: std::collections::HashSet<String> = self.library.all_song_ids()?.into_iter().collect();
        songs.extend(self.catalogue().tracks_alive()?.into_iter().map(cratarr_rules::ids::song));
        // Everything keyed to a song follows its key (COU.9, T-COU-19), and the rows on each song carry its key now (T-COU-6).
        let keys = self.library.pids()?;
        let followed = self.userdata.follow_pids(&keys, &songs)?;
        if followed.moved > 0 || followed.apart > 0 {
            tracing::info!(target: "library", moved = followed.moved, apart = followed.apart, "plays and stars followed songs to new ids; a key two songs share moved none");
        }
        self.userdata.carry_pids(&keys)?;
        let (songs, albums, artists) = self.library.counts()?;
        if whole {
            tracing::info!(target: "library", why, songs, albums, artists, "library built");
        } else {
            tracing::info!(target: "library", why, folders, songs, albums, artists, "library built again where it changed");
        }
        // The built-in Cratarr source's ids are this library's: have the catalogue link them now (new analyses change no
        // id, and a poke is a full pass of the folders), and tell those who keep what it listed. Only where the build built
        // something: a look that judged the songs changed and then built no folder has no new ids to link, and its poke woke
        // the next pass, whose end looked again (the pass that chained itself on production, 2026-12-07).
        if songs_changed && (whole || folders > 0) {
            self.catalogue().poke();
            self.covers_built();
        }
        self.types_built();
        self.join_arrived_copies();
        self.built.send_replace(at);
        Ok(())
    }

    /// The types the library's albums were built with, kept on their records (RF1, `Catalogue::keep_types`): the had rule classes a
    /// had record by its album's type, set by hand or an incomplete album's whole release among what typed it. A failure is told,
    /// and the next build hands them again. Blocking.
    fn types_built(&self) {
        if let Err(e) = self.library.record_types().and_then(|types| self.catalogue().keep_types(&types)) {
            tracing::warn!(target: "library", reason = %format!("{e:#}"), "the albums' types not kept on their records: the next build hands them again");
        }
    }

    /// RF2 (RB2): Incoming copies of records kept nowhere else, each another record's copy all the same, split from it only by missing
    /// tags (production's five: Music's untagged MP3 against Lidarr's FLAC). Of the other live records of a copy's names with a copy in
    /// one of the main libraries `mains` (`Catalogue::editions_of`), the first such copy whose tracks pair with the copy's files one for
    /// one, as Replace pairs them (`incoming::pair`, as 0.16's Replace did): every track of each a pair, none left over. By album, the
    /// other record's album and that copy. A copy none pairs with whole is another edition (OQ1): left out. Blocking.
    pub fn paired_editions(&self, waiting: &[(String, copies::Copy)], mains: &[i64]) -> Result<std::collections::HashMap<String, (String, copies::Copy)>> {
        let mut out = std::collections::HashMap::new();
        let records: Vec<i64> = waiting.iter().filter_map(|(album, _)| ids::record_number(album)).collect();
        let editions = self.catalogue().editions_of(&records, &mains.iter().copied().map(FolderKey::of_row).collect::<Vec<_>>())?;
        if editions.is_empty() {
            return Ok(out);
        }
        let facts = |folder: FolderKey, dir: &str| -> Result<Vec<cratarr_store::incoming::TrackFacts>> {
            Ok(self.catalogue().copy_read(folder, dir)?.into_iter().map(|(rel, tags, ms)| cratarr_store::incoming::TrackFacts::of(&cratarr_core::naming::Tags(tags), &rel, ms)).collect())
        };
        for (album, waiting) in waiting {
            let Some(others) = ids::record_number(album).and_then(|r| editions.get(&r)) else { continue };
            let new = facts(waiting.folder, &waiting.dir)?;
            'others: for &other in others {
                let id = ids::record(other);
                for kept in self.library.copies_of(&id)?.into_iter().filter(|c| c.kind == copies::Kind::Main && mains.contains(&c.folder.number())) {
                    let old = facts(kept.folder, &kept.dir)?;
                    let paired = cratarr_store::incoming::pair(&old, &new);
                    if !old.is_empty() && paired.added.is_empty() && paired.retired.is_empty() {
                        out.insert(album.clone(), (id, kept));
                        break 'others;
                    }
                }
            }
        }
        Ok(out)
    }

    /// How each of these Incoming copies stands (C37a; RF2): against the copy that plays its record for most among its kept ones
    /// (`copies::against`); else, its record kept nowhere else, against another record's copy in a main library its tracks pair with
    /// one for one (`paired_editions`), as a copy of one record stands. Whether it is better, and that copy; none where neither: the
    /// badge, Health's better copies and records in two libraries, the intake card and Replace all read this. Blocking.
    pub fn stands_of(&self, waiting: &[(String, copies::Copy)], mains: &[i64]) -> Result<Vec<Option<(bool, copies::Copy)>>> {
        let mut out = Vec::with_capacity(waiting.len());
        let mut alone = Vec::new();
        for (album, c) in waiting {
            let held = self.library.copies_of(album)?;
            let stand = copies::against(&held, c).map(|(better, kept)| (better, kept.clone()));
            if stand.is_none() && c.kind == copies::Kind::Incoming && held.iter().all(|h| h.kind == copies::Kind::Incoming) {
                alone.push((album.clone(), c.clone()));
            }
            out.push(stand);
        }
        let paired = self.paired_editions(&alone, mains)?;
        for ((album, c), stand) in waiting.iter().zip(&mut out) {
            if stand.is_none()
                && let Some((_, kept)) = paired.get(album)
            {
                let both = [kept.clone(), c.clone()];
                *stand = copies::against(&both, c).map(|(better, kept)| (better, kept.clone()));
            }
        }
        Ok(out)
    }

    /// F11.1 (the owner: "One record, two copies"), as a copy arrives: what `join_paired_copies` joins, a failure told (the next build
    /// tries again). Blocking.
    fn join_arrived_copies(&self) {
        if let Err(e) = self.join_paired_copies() {
            tracing::warn!(target: "library", reason = %format!("{e:#}"), "copies arrived not joined to the records they are copies of: the next build tries again");
        }
    }

    /// Each Incoming copy of a record kept nowhere else whose tracks pair one for one with another record's copy in a main library
    /// (`paired_editions`, RF2's rule: production's untagged MP3 in Music against Lidarr's FLAC) is that record's copy: the catalogue
    /// joins the two where they are one artist's (by id) and nothing contradicts (`Catalogue::join_copies`: the newer's tracks taken by
    /// the older's, then merged into it), what the user data names by the one that went follows (`UserData::follow_records`; what names
    /// its tracks at the next build, `follow_taken`), and the library is told to build them again. Incoming's badge and Replace then read
    /// one record's two copies, as for any copy (C37a). How many were joined. Blocking.
    fn join_paired_copies(&self) -> Result<usize> {
        let kinds = self.library.kinds();
        let mains: Vec<i64> = kinds.iter().filter(|(_, kind)| *kind == copies::Kind::Main).map(|(folder, _)| *folder).collect();
        if mains.is_empty() {
            return Ok(0);
        }
        let mut alone = Vec::new();
        for album in self.library.waiting_copies()?.into_keys() {
            let held = self.library.copies_of(&album)?;
            if held.iter().all(|c| c.kind == copies::Kind::Incoming)
                && let Some(copy) = held.into_iter().next()
            {
                alone.push((album, copy));
            }
        }
        if alone.is_empty() {
            return Ok(0);
        }
        let mut merged = Vec::new();
        for (album, (other, _)) in self.paired_editions(&alone, &mains)? {
            let (Some(a), Some(b)) = (ids::record_number(&album), ids::record_number(&other)) else { continue };
            if let Some((from, into)) = self.catalogue().join_copies(a, b, &kinds)? {
                merged.push((ids::record(from), ids::record(into)));
            }
        }
        if merged.is_empty() {
            return Ok(0);
        }
        self.userdata.follow_records(&merged)?;
        tracing::info!(target: "library", joined = merged.len(), "copies arrived joined the records they are copies of");
        self.catalogue().changed_outside_pass();
        Ok(merged.len())
    }

    /// Files Cratarr wrote itself (0.9.7: Renumber, a cover, a tempo), read again now, and the library built from them
    /// at once: an album shows its change in seconds, not at the next pass. Where that fails, the next pass reads them.
    /// Blocking.
    pub fn reread(&self, by: cratarr_core::run::job::Builder, paths: &[PathBuf]) {
        if let Err(e) = self.catalogue().reread(paths) {
            tracing::warn!(target: "library", reason = %format!("{e:#}"), "written files not read again at once");
            self.catalogue().poke();
            return;
        }
        // Their albums built again at once (0.9.8): they show in a moment, not after a whole build.
        match self.library.update_files(by, self.catalogue(), &self.rules(), paths) {
            Ok(0) => {}
            Ok(folders) => {
                if let Err(e) = self.built_now("Cratarr wrote to them", false, folders, true, false) {
                    tracing::warn!(target: "library", reason = %format!("{e:#}"), "after building written albums again");
                }
            }
            Err(e) => tracing::warn!(target: "library", reason = %format!("{e:#}"), "written albums not built again at once: the next check builds them"),
        }
    }

    /// Each catalogue folder's tag rules as last read (Settings › Libraries, a library's own and the default; the install's
    /// aliases name the harvested words too, 0.9.7).
    pub fn rules(&self) -> FolderRules {
        self.rules.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Each folder's tag rules from now on, before the next check reads them again (a start, a test).
    pub fn set_rules(&self, rules: FolderRules) {
        if let Some(cat) = self.catalogue_cell.get() {
            cat.set_folder_rules(rules.clone());
        }
        *self.rules.write().unwrap_or_else(|p| p.into_inner()) = rules;
    }

    /// Every album's cover stamp (0.9.7): the page puts it on each cover's address, which may then be kept for good.
    pub fn cover_stamps(&self) -> Arc<std::collections::HashMap<String, String>> {
        if let Some(s) = self.stamps.read().unwrap_or_else(|p| p.into_inner()).as_ref() {
            return s.clone();
        }
        let read = Arc::new(self.library.cover_stamps().unwrap_or_else(|e| {
            tracing::warn!(target: "library", reason = %format!("{e:#}"), "cover stamps not read");
            Default::default()
        }));
        *self.stamps.write().unwrap_or_else(|p| p.into_inner()) = Some(read.clone());
        read
    }

    /// Every change of an album's cover from now on, a build's at once.
    pub fn subscribe_covers(&self) -> tokio::sync::broadcast::Receiver<Arc<Vec<CoverChange>>> {
        self.covers.subscribe()
    }

    /// After a build: the stamps read again, and the covers that changed told (none before any page asked for them).
    fn covers_built(&self) {
        let now = match self.library.cover_stamps() {
            Ok(s) => Arc::new(s),
            Err(e) => {
                tracing::warn!(target: "library", reason = %format!("{e:#}"), "cover stamps not read");
                return;
            }
        };
        let before = self.stamps.write().unwrap_or_else(|p| p.into_inner()).replace(now.clone());
        let Some(before) = before else { return };
        let changes = cover_changes(&before, &now);
        if !changes.is_empty() {
            let _ = self.covers.send(Arc::new(changes));
        }
    }

    /// Keeps the library in step with the catalogue, in the background. The first check waits a little, so it does not
    /// add to the work Cratarr does as it starts (the playlist sync reads every playlist then), unless the library is
    /// empty.
    pub fn follow(self: &Arc<Self>) {
        let me = self.clone();
        // Background work (H2): its builds a job's, each waiting for the whole-library turn.
        cratarr_core::run::job::background(move |job| async move {
            // An empty library (the first start, or a new layout) is built at once: until then the built-in source
            // has no albums to show.
            if me.library.counts().map(|(songs, _, _)| songs > 0).unwrap_or(true) {
                tokio::time::sleep(FIRST_AFTER).await;
            }
            let mut first = true;
            loop {
                let s = me.clone();
                match cratarr_core::run::spawn_blocking(move || s.refresh(cratarr_core::run::job::Builder::Job(job))).await {
                    Ok(Err(e)) => tracing::error!(target: "library", reason = %format!("{e:#}"), "library not built"),
                    Err(e) => tracing::error!(target: "library", reason = %e, "library build stopped"),
                    // Once ready after a start, the catalogue links the built-in source's ids without waiting for its
                    // next pass (a build pokes it too).
                    Ok(Ok(built)) if first && !built => me.catalogue().poke(),
                    Ok(Ok(_)) => {}
                }
                first = false;
                // Files Cratarr wrote and read again at once (`reread`), and what a pass read as it ends, are built without waiting
                // for the next check, and the words store's genres as it hands them (FINDINGS-SF).
                let cat = me.catalogue().clone();
                tokio::select! {
                    _ = tokio::time::sleep(CHECK_EVERY) => {}
                    _ = cat.reread_done() => {}
                    _ = me.library.genres_handed() => {}
                }
            }
        });
    }

    /// Who a stream for `account` is for (none: no one in particular). No lock on the way: the libraries as they stand,
    /// and the account's switches as kept.
    pub fn listener(&self, account: Option<&str>) -> listener::Listener {
        let mut who = listener::Listener { library: Some(self.library.clone()), ..Default::default() };
        let Some(name) = account else { return who };
        who.account = Some(AccountId::from_raw(name.to_string()) /* I2: served next */);
        if let Some(incoming) = self.incoming() {
            who.off = incoming.folders_off(&self.userdata.hidden_libraries_kept(&AccountId::from_raw(name) /* I2: served next */));
        }
        who
    }

    /// Which file of a song plays for `who`: the copy `copy_for` chose, else the row copy. Blocking.
    pub fn file_for(&self, song: &str, who: &listener::Listener) -> Result<Option<(i64, String)>> {
        let files = cratarr_rules::ids::track_of(song).map(|t| self.catalogue().files_of(cratarr_domain::ids::TrackId::from_raw(t))).unwrap_or_default();
        self.library.file_for(song, &files, who)
    }

    /// The file of a song, as it plays for `account`.
    pub async fn song_path(self: &Arc<Self>, song: &str, account: Option<&str>) -> Result<Option<PathBuf>> {
        let (me, id, who) = (self.clone(), song.to_string(), self.listener(account));
        let found = cratarr_core::run::spawn_blocking(move || me.file_for(&id, &who)).await??;
        let folders = self.catalogue().folders();
        Ok(found.and_then(|(folder, rel)| folders.get(FolderKey::of_row(folder)).map(|root| root.join(rel))))
    }

    /// The album an art id (an album's, a song's or an artist's, maybe with a fingerprint after `_`) stands for, and the
    /// fingerprint asked for. Blocking.
    fn art_album(&self, id: &str) -> Result<(Option<String>, Option<String>)> {
        let (id, asked) = match id.split_once('_') {
            Some((a, p)) => (a.to_string(), Some(p.to_string())),
            None => (id.to_string(), None),
        };
        let lib = &self.library;
        let album = if id.starts_with(cratarr_rules::ids::ARTIST) {
            lib.artist(&id)?.and_then(|a| a.album.and_then(|albums| albums.last().map(|al| al.id.clone())))
        } else if id.starts_with(cratarr_rules::ids::SONG) {
            lib.songs_by_id(std::slice::from_ref(&id))?.pop().map(|s| s.album_id)
        } else {
            Some(id)
        };
        Ok((album, asked))
    }

    /// An album's art as it is: (content type, bytes, its fingerprint), by the record's one picture resolver (COU.11, FA14): its
    /// kept cover where chosen (Cratarr's store, no file); else the folder's cover file, else the picture in its first track; else
    /// a service's picture kept as it first answered. Blocking.
    fn art_of(&self, album: &str) -> Result<Option<(String, Vec<u8>, String)>> {
        let Some((folder, dir, cover, first)) = self.library.album_art(album)? else { return Ok(None) };
        let print = cover.as_deref().and_then(|c| c.split_once('_')).map(|(_, p)| p.to_string()).unwrap_or_default();
        let kept = match (ids::record_number(album), self.catalogue_cell.get()) {
            (Some(record), Some(cat)) => cat.kept_cover(record)?,
            _ => None,
        };
        if let Some(k) = kept.as_ref().filter(|k| k.chosen()) {
            return Ok(Some((k.mime.clone(), k.bytes.clone(), print)));
        }
        // T-COU-22: the cover file, else the picture inside its files that speak, in track order (a file Cratarr placed, as placed,
        // says nothing).
        if let Some((ct, bytes)) = self.art_at(folder, &dir, None)? {
            return Ok(Some((ct, bytes, print)));
        }
        let placed = match self.catalogue_cell.get() {
            Some(cat) => cat.placed_as_placed(folder)?,
            None => Default::default(),
        };
        let mut files = self.library.art_files(album, folder, &dir)?;
        if files.is_empty() {
            files.extend(first);
        }
        for rel in files.into_iter().filter(|rel| !placed.contains(rel)) {
            if let Some((ct, bytes)) = self.art_at(folder, &dir, Some(rel))? {
                return Ok(Some((ct, bytes, print)));
            }
        }
        Ok(kept.map(|k| (k.mime, k.bytes, print)))
    }

    /// A file about to go to the trash (a better copy's replaced file, T-COU-15): where it gives its record's picture now (no cover
    /// chosen, no cover file beside, the first of its copy's files that speak with a picture inside), that picture is kept in Cratarr's
    /// store as the record's (`kept`, by `by`), so the record never loses it with the trash. Whether it was. Blocking.
    pub fn keep_picture_of(&self, album: &str, folder: FolderKey, rel: &str, by: &str) -> Result<bool> {
        let (Some(record), Some(cat)) = (ids::record_number(album), self.catalogue_cell.get()) else { return Ok(false) };
        if cat.kept_cover(record)?.is_some_and(|k| k.chosen()) {
            return Ok(false);
        }
        let Some((at, dir, _, first)) = self.library.album_art(album)? else { return Ok(false) };
        if at != folder || self.art_at(folder, &dir, None)?.is_some() {
            return Ok(false);
        }
        let placed = cat.placed_as_placed(folder)?;
        let mut files = self.library.art_files(album, folder, &dir)?;
        if files.is_empty() {
            files.extend(first);
        }
        for f in files.into_iter().filter(|f| !placed.contains(f)) {
            let Some((mime, bytes)) = self.art_at(folder, &dir, Some(f.clone()))? else { continue };
            if f != rel {
                return Ok(false);
            }
            let how = cratarr_store::catalogue::covers::KEPT.to_string();
            let cover = cratarr_store::catalogue::covers::Cover { mime, bytes, source: by.to_string(), who: None, at: now(), how, run: None, change: None };
            cat.keep_cover(record, &cover)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Whether a record shows a cover chosen in Cratarr's store (COU.11): what a track's own picture gives way to on its row and in
    /// the media notification. Blocking.
    pub fn has_chosen_cover(&self, album: &str) -> Result<bool> {
        match (ids::record_number(album), self.catalogue_cell.get()) {
            (Some(record), Some(cat)) => Ok(cat.kept_cover(record)?.is_some_and(|k| k.chosen())),
            _ => Ok(false),
        }
    }

    /// The picture of what lies at (`folder`, `dir`): its cover file, else what is inside `first`, its first file.
    fn art_at(&self, folder: FolderKey, dir: &str, first: Option<String>) -> Result<Option<(String, Vec<u8>)>> {
        let Some(root) = self.library.roots().into_iter().find(|(f, _)| *f == folder).map(|(_, r)| PathBuf::from(r)) else {
            return Ok(None);
        };
        if let Some(file) = art::cover_file(&root.join(dir))
            && std::fs::metadata(&file).is_ok_and(|m| m.len() <= art::MAX_BYTES)
            && let Ok(bytes) = std::fs::read(&file)
        {
            let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let ct = cratarr_media::covers::content_type(name).unwrap_or_else(|| art::sniff(&bytes));
            return Ok(Some((ct.to_string(), bytes)));
        }
        Ok(first.and_then(|rel| art::embedded(&root.join(rel))))
    }

    /// An album's cover image as it is: (content type, bytes); `None` when it has none.
    pub async fn cover_bytes(self: &Arc<Self>, album: &str) -> Result<Option<(String, Vec<u8>)>> {
        let (me, album) = (self.clone(), album.to_string());
        Ok(cratarr_core::run::spawn_blocking(move || me.art_of(&album)).await??.map(|(ct, bytes, _)| (ct, bytes)))
    }

    /// A record's cover made small for a device (`art::jpeg_at`), a decode at a time as `cover`'s are; none where it has none or
    /// it cannot be read.
    pub async fn small_cover(self: &Arc<Self>, album: &str, side: u32, quality: u8) -> Result<Option<Vec<u8>>> {
        let Some((_, bytes)) = self.cover_bytes(album).await? else { return Ok(None) };
        // The picture read, counted for the background item it is part of, where it is one (the device covers' maker: SCENARIOS-AN1).
        cratarr_core::run::pace::read(bytes.len() as u64);
        let asked = std::time::Instant::now();
        let _turn = self.resizing.acquire().await?;
        // Said in the request's slow line (S4.17): a list's new covers wait here for one another, one CPU's resizes in a row.
        cratarr_core::run::cost::permit_waited(asked.elapsed());
        Ok(cratarr_core::run::spawn_blocking(move || art::jpeg_at(&bytes, side, quality)).await?.ok())
    }

    /// The cover of a record's copy in `library`, as `cover_bytes` has it; none where it has no copy there.
    pub async fn copy_cover_bytes(self: &Arc<Self>, album: &str, library: &str) -> Result<Option<(String, Vec<u8>)>> {
        let (me, album, library) = (self.clone(), album.to_string(), library.to_string());
        cratarr_core::run::spawn_blocking(move || {
            let Some(folder) = me.folder_of_library(&library) else { return Ok(None) };
            let Some(copy) = me.library.copies_of(&album)?.into_iter().find(|c| c.folder == FolderKey::of_row(folder)) else { return Ok(None) };
            let first = me.library.first_file_of(&album, FolderKey::of_row(folder), &copy.dir)?;
            me.art_at(FolderKey::of_row(folder), &copy.dir, first)
        })
        .await?
    }

    /// A record's copy in `library`, else with none named its copy waiting in Incoming, as (catalogue folder, folder in it).
    /// Blocking.
    pub fn waiting_copy(&self, album: &str, library: Option<&str>) -> Result<Option<(i64, String)>> {
        let copies = self.library.copies_of(album)?;
        let place = |c: &copies::Copy| (c.folder.number(), c.dir.clone());
        match library {
            Some(l) => {
                let folder = self.folder_of_library(l);
                let copy = copies.iter().find(|c| Some(c.folder.number()) == folder).ok_or_else(|| anyhow::anyhow!("It has no copy in that library"))?;
                Ok(Some(place(copy)))
            }
            None => Ok(copies.iter().find(|c| c.kind == copies::Kind::Incoming).map(place)),
        }
    }

    /// Every album's lacks (`Library::lacking`), a source's by the catalogue's references (issue #3). Blocking.
    pub fn lacking(&self) -> Result<Vec<library::Lacks>> {
        self.library.lacking(&self.catalogue().sourced_records(None)?)
    }

    /// One album's lacks (`Library::lacks_of`), a source's by its record's references (issue #3). Blocking.
    pub fn lacks_of(&self, album: &str) -> Result<Option<library::Lacks>> {
        self.library.lacks_of(album, &self.catalogue().sourced_records(Some(album))?)
    }

    /// What a record's copy at (`folder`, `dir`) lacks: the row copy's are the library's, and another's only its own files can
    /// say, as `albums` holds the row copy's facts. None where it lacks nothing, or is not there. Blocking.
    pub fn lacks_at(&self, album: &str, folder: FolderKey, dir: &str) -> Result<Option<library::Lacks>> {
        if self.library.row_copy(album)?.is_some_and(|c| c.folder == folder && c.dir == dir) {
            return self.lacks_of(album);
        }
        let Some((_, artist, name)) = self.library.album_names(album)? else { return Ok(None) };
        let tags: Vec<cratarr_core::naming::Tags> = self.catalogue().album_tags(folder, dir)?.into_iter().map(|(_, t)| cratarr_core::naming::Tags(t)).collect();
        // A fact field's value through the one tag rule: a stamped ALBUMARTIST is one the files lack (WM.3).
        let has = |t: &cratarr_core::naming::Tags, n: &str| t.first(n).and_then(|v| cratarr_store::catalogue::fact_value(n, v)).is_some();
        let on_all = |n: &str| tags.iter().all(|t| has(t, n));
        let on_any = |n: &str| tags.iter().any(|t| has(t, n));
        let first = self.library.first_file_of(album, folder, dir)?;
        let lacks = library::Lacks {
            id: album.to_string(),
            name,
            artist,
            cover: self.art_at(folder, dir, first)?.is_none(),
            year: !tags.iter().any(|t| t.release_year().is_some()),
            genre: !on_any("genre"),
            album_artist: !on_all("albumartist"),
            track_no: !on_all("tracknumber"),
            musicbrainz: !on_any("musicbrainz_albumid"),
            // The record's, whichever copy (issue #3).
            source: self.catalogue().sourced_records(Some(album))?.is_empty(),
        };
        Ok(lacks.any().then_some(lacks))
    }

    /// The catalogue folder of one of Cratarr's own libraries: a library's id is its folder.
    pub fn folder_of_library(&self, library: &str) -> Option<i64> {
        let roots = self.library.roots();
        // A library of Cratarr's own is named by its folder's id for life (CU17): that folder, while it is in use. Anything else (a
        // path, a sign, another server's key) names none.
        let id: i64 = library.parse().ok().filter(|_| cratarr_store::catalogue::library_ids::is_id(library))?;
        roots.iter().any(|(f, _)| *f == FolderKey::of_row(id)).then_some(id)
    }

    /// Tests: the record a song is in; none for a song not held. Blocking.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn album_of_song(&self, song: &str) -> Option<String> {
        self.album_of_song_read(song).ok().flatten()
    }

    /// `album_of_song`, a failure to read said (M4: a cover's route answers it apart from "no cover"). Blocking.
    pub fn album_of_song_read(&self, song: &str) -> Result<Option<String>> {
        Ok(self.library.songs_by_id(&[song.to_string()])?.pop().map(|s| s.album_id))
    }

    /// A record's cover at most `size` pixels on its longer side, for a list or a grid (finding 86; the player and a panel keep the
    /// whole one): made once, then from the disk cache, which a Subsonic client's sizes share. Its print is the library's word, so
    /// a size made before costs no read of the picture, and the original is read only at the resizer's turn: a grid's asks waiting
    /// for it hold nothing (finding 87). A record with no print yet is made each time, as nothing could tell its cache entry stale.
    pub async fn sized_cover(self: &Arc<Self>, album: &str, size: u32) -> Result<Option<(String, Vec<u8>)>> {
        let key = self.cover_stamps().get(album).map(|print| format!("{album}:{print}:{size}"));
        if let Some(small) = key.as_deref().and_then(|k| self.art_cache.get(k)) {
            return Ok(Some(("image/jpeg".to_string(), small)));
        }
        let asked = std::time::Instant::now();
        let _turn = self.resizing.acquire().await?;
        // Said in the request's slow line (S4.17): a list's new covers wait here for one another, one CPU's resizes in a row.
        cratarr_core::run::cost::permit_waited(asked.elapsed());
        // Made while this one waited.
        if let Some(small) = key.as_deref().and_then(|k| self.art_cache.get(k)) {
            return Ok(Some(("image/jpeg".to_string(), small)));
        }
        let (me, album) = (self.clone(), album.to_string());
        cratarr_core::run::spawn_blocking(move || -> Result<Option<(String, Vec<u8>)>> {
            let Some((ct, bytes, _)) = me.art_of(&album)? else { return Ok(None) };
            // A picture the resizer cannot read, or one small enough already, goes as it is.
            Ok(Some(match art::resize(&bytes, size).ok().flatten() {
                Some(small) => {
                    if let Some(key) = &key {
                        me.art_cache.put(key, &small);
                    }
                    ("image/jpeg".to_string(), small)
                }
                None => (ct, bytes),
            }))
        })
        .await?
    }

    /// An album's (or a song's, or an artist's) cover, at most `size` pixels on its longer side when asked. An id with
    /// the current fingerprint may be kept for good; any other is to be checked again (Navidrome's rule, see `art`).
    pub async fn cover(self: &Arc<Self>, id: &str, size: Option<u32>, headers: &HeaderMap) -> Result<Response> {
        let (me, want) = (self.clone(), id.to_string());
        let (album, asked) = cratarr_core::run::spawn_blocking(move || me.art_album(&want)).await??;
        let Some(album) = album else { return Ok(StatusCode::NOT_FOUND.into_response()) };
        // The library's word on its print: a 304 costs no read of the picture (finding 87).
        let print = self.cover_stamps().get(&album).cloned().unwrap_or_default();
        let etag = format!("\"{print}-{}\"", size.unwrap_or(0));
        let lasting = !print.is_empty() && asked.as_deref() == Some(print.as_str());
        let cache = HeaderValue::from_static(if lasting { "public, max-age=31536000, immutable" } else { "no-cache" });
        let head = |ct: &str| {
            [
                (header::CACHE_CONTROL, cache.clone()),
                (header::ETAG, HeaderValue::from_str(&etag).unwrap_or(HeaderValue::from_static("\"\""))),
                (header::CONTENT_TYPE, HeaderValue::from_str(ct).unwrap_or(HeaderValue::from_static("image/jpeg"))),
            ]
        };
        if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()).is_some_and(|h| cratarr_media::covers::etag_matches(h, &etag)) {
            return Ok((StatusCode::NOT_MODIFIED, head("image/jpeg")).into_response());
        }
        let found = match size {
            Some(size) => self.sized_cover(&album, size).await?,
            None => self.cover_bytes(&album).await?,
        };
        Ok(match found {
            Some((ct, bytes)) => (head(&ct), bytes).into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        })
    }
}

/// The server as the stores below it see it (`view`, SPLIT-PLAN P4, P5): its own parts, and the crates' facts from the app.
impl view::ServeView for Serve {
    fn userdata(&self) -> &Arc<UserData> {
        &self.userdata
    }
    fn library(&self) -> &Arc<library::Library> {
        &self.library
    }
    fn data_dir(&self) -> Option<std::path::PathBuf> {
        self.data_dir.clone()
    }
    fn built_at(&self) -> i64 {
        Serve::built_at(self)
    }
    fn changed_at(&self) -> i64 {
        Serve::changed_at(self)
    }
    fn facts_changed_at(&self) -> i64 {
        Serve::facts_changed_at(self)
    }
    fn has_catalogue(&self) -> bool {
        Serve::has_catalogue(self)
    }
    fn catalogue(&self) -> &Arc<Catalogue> {
        Serve::catalogue(self)
    }
    fn words_stamp(&self) -> i64 {
        words_stamp::stamp(self)
    }
    fn classical_stamp(&self) -> i64 {
        classical_stamp::stamp(self)
    }
    fn add_classical(&self, facts: &mut [cratarr_rules::crates::Facts]) -> Result<()> {
        self.facts_from.get().map_or(Ok(()), |f| f.add_classical(self, facts))
    }
    fn classical_stands(&self, facts: &[cratarr_rules::crates::Facts]) -> Result<bool> {
        self.facts_from.get().map_or(Ok(true), |f| f.classical_stands(self, facts))
    }
    fn add_words(&self, album_of: &std::collections::HashMap<String, String>, facts: &mut [cratarr_rules::crates::Facts]) -> Result<()> {
        self.facts_from.get().map_or(Ok(()), |f| f.add_words(self, album_of, facts))
    }
    fn kept_labels(&self) -> Result<std::collections::HashMap<String, Vec<String>>> {
        self.facts_from.get().map_or_else(|| Ok(Default::default()), |f| f.kept_labels(self))
    }
}

/// A path segment, percent-encoded.
pub fn form_urlencoded_segment(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// What `GET /api/health` answers (TYPED-CONTRACT-T1 rank 16), open to anyone: that Cratarr answers, which install it is, its
/// page's build (`web`, decision 0085), whether it is short of space (AL03: a flag alone) and whether the crate facts are
/// built yet (SCENARIOS-S3.1).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct Health {
    pub status: &'static str,
    pub instance: Option<String>,
    #[cfg_attr(any(test, feature = "test-utils"), ts(type = "unknown"))]
    pub web: Option<serde_json::Value>,
    pub short_of_space: bool,
    pub facts: bool,
}

/// The tests' helpers, shared with those moved up out of this file (`served_tests_*`; test-utils for the crates above).
#[cfg(any(test, feature = "test-utils"))]
pub mod testing {
    use cratarr_domain::ids::AccountId;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::Duration;

    use super::Serve;
    use cratarr_library::ids;
    use cratarr_store::catalogue::Catalogue;
    use cratarr_domain::list_values::Rules;
    use cratarr_store::serve::copies::Kind;
    use cratarr_store::userdata::Kind as Item;

    /// A server on two kept folders with a catalogue of them, for a test named `name`.
    pub fn on_two_folders(name: &str) -> ([PathBuf; 2], Arc<Catalogue>, Arc<Serve>) {
        let roots = [0, 1].map(|n| std::env::temp_dir().join(format!("cratarr-serve-{name}-{n}-{}", std::process::id())));
        for root in &roots {
            std::fs::remove_dir_all(root).ok();
            std::fs::create_dir_all(root).unwrap();
        }
        let cat = Arc::new(Catalogue::open(None, roots.to_vec()).unwrap());
        let serve = Serve::open(None, Rules::default(), &|_| None).unwrap();
        serve.library.set_kinds(vec![(0, Kind::Main), (1, Kind::Main)]);
        serve.attach_catalogue(cat.clone());
        (roots, cat, serve)
    }

    /// These files, (path, title), of one album, as the catalogue holds them once read and identified.
    pub fn add(cat: &Catalogue, root: &Path, folder: i64, files: &[(&str, &str)]) {
        for (rel, _) in files {
            std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
            std::fs::write(root.join(rel), rel).unwrap();
        }
        cat.walk_all();
        cat.pretend_read_for_tests();
        for (rel, title) in files {
            cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(folder), rel, &[("album", "Album"), ("albumartist", "Artist"), ("title", title)]);
        }
        cat.identify().unwrap();
    }

    /// A check that finds something new, a second after the last: the walk reads a file's time in whole seconds.
    pub fn checked_again(serve: &Serve) {
        std::thread::sleep(Duration::from_millis(1100));
        serve.catalogue().changed_outside_pass();
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
    }

    pub fn plays_of(serve: &Serve, song: &str) -> u32 {
        serve.userdata.get(&AccountId::from_raw("me"), Item::Song, &[song.to_string()]).unwrap().get(song).map_or(0, |a| a.play_count)
    }

    /// The record a folder's album is, as the build gave it.
    pub fn record_in(serve: &Serve, folder: i64, dir: &str) -> i64 {
        ids::record_number(&serve.library.album_in(cratarr_domain::ids::FolderKey::of_row(folder), dir).unwrap().expect("built")).unwrap()
    }

    /// A record not had of `add`'s album's names ("Artist", "Album"), as a list keeps it: of `kind`, holding `refs`.
    pub fn listed(cat: &Catalogue, kind: &str, refs: &[(&str, &str, &str)]) -> i64 {
        use cratarr_store::{catalogue::records::Listing, catalogue::records::Ref};
        let artist = cat.artist_for("Artist").unwrap();
        let l = Listing { title: "Album".into(), artist: "Artist".into(), kind: Some(kind.into()), refs: refs.iter().map(|(s, k, v)| Ref::new(s, k, v)).collect(), ..Listing::default() };
        cat.keep_listing(Some(cratarr_domain::ids::ArtistId::from_raw(artist)), &[l], "link").unwrap()[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::testing::*;
    use cratarr_store::serve::copies::Kind;
    use cratarr_store::{userdata::Heard, userdata::Kind as Item};
        use cratarr_core::serve::who;
        use cratarr_library::ids;
        use cratarr_store::{serve::copies, serve::library};

    /// A3 (SCENARIOS-S3, the owner 2026-11-29: its own identity, not the first administrator's): Cratarr's own work reads no
    /// account's own data, whether signing in is on or off; an account reads its own. While signing in is off a request is the
    /// owner's account at the access check (`access::identify`), never here.
    /// A4: work an account asked for and Cratarr runs later acts as that account while it is kept and active; else as Cratarr.
    #[test]
    fn work_asked_for_by_an_account_acts_as_it_while_it_is_kept() {
        let serve = crate::serve::access::testing::served(true);
        assert!(matches!(serve.acting_as_stored(Some("me")), who::Acting::Account { ref account, home: false, .. } if account.as_str() == "me"));
        assert_eq!(serve.acting_as_stored(Some("gone")), who::Acting::Cratarr, "an account no longer kept");
        assert_eq!(serve.acting_as_stored(None), who::Acting::Cratarr, "none asked");
    }

    #[test]
    fn cratarr_s_own_work_reads_no_account_s_data_whether_signing_in_is_on_or_off() {
        for required in [false, true] {
            let serve = crate::serve::access::testing::served(required);
            assert_eq!(serve.account_for(&who::Acting::Cratarr), None, "Cratarr's own work, signing in {}", if required { "on" } else { "off" });
            let me = who::Acting::Account { account: AccountId::from_raw("me"), admin: true, scope: who::Scope::Full, home: true };
            assert_eq!(serve.account_for(&me).as_ref().map(AccountId::as_str), Some("me"));
        }
    }

    /// G2.3 (the journal attached late, as the catalogue is: the first start rewrites its rows before the app opens it): a server's
    /// journal read before its app attached one is refused, saying so, never a default nor a panic; once attached, that one.
    #[test]
    fn a_journal_read_before_it_is_attached_is_refused() {
        let serve = Serve::open(None, Rules::default(), &|_| None).unwrap();
        let refused = serve.journal().map(|_| ()).unwrap_err();
        assert_eq!(refused.to_string(), JOURNAL_NOT_OPEN);
        let journal = Arc::new(cratarr_store::journal::Journal::open(None).unwrap());
        serve.attach_journal(journal.clone());
        assert!(Arc::ptr_eq(&serve.journal().unwrap(), &journal), "the one attached");
    }

    /// LV11 (kind 4): a change is logged once the store the view reads has it: the catalogue commits, and the record's row moves into
    /// the change log after the check that builds the library, then the pages are told (LV3). Never told before the library has
    /// it. Red first: no record kind (a build tells nothing of a record).
    #[test]
    fn a_change_is_told_once_its_store_has_it() {
        use cratarr_library::change_log::{ChangeKind, Since};
        let (roots, cat, serve) = on_two_folders("lv11");
        let mut told = serve.subscribe_records();
        let logged = |s: &Serve| match s.userdata.changes_since(Some(0), &AccountId::from_raw("me"), "", &[ChangeKind::Record], 1_000).unwrap() {
            Since::Changes { changes, .. } => changes.into_iter().map(|c| c.item).collect::<Vec<_>>(),
            Since::Reset { .. } => panic!("a reset"),
        };
        add(&cat, &roots[0], 0, &[("A/01 One.flac", "One")]);
        assert!(logged(&serve).is_empty(), "the catalogue has it, the library not yet: nothing logged");
        assert!(told.try_recv().is_err(), "nothing told");
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let record = ids::record(record_in(&serve, 0, "A"));
        assert!(logged(&serve).contains(&record), "logged once built: {:?}", logged(&serve));
        let c = told.try_recv().expect("told");
        assert!(c.ids.iter().any(|i| i.id == record && i.op == "changed"), "{c:?}");
        // Nothing more owed: the next check logs nothing again.
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        assert!(told.try_recv().is_err());
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// The folder pass chained itself on production (2026-12-07, its log: woken passes back to back, each reading 0 files, a
    /// "library built again where it changed ... folders=0" between them): a pass's end tells the library to look again, the
    /// look judges the songs changed by the catalogue's fingerprint, the build changes no folder, and the build poked the
    /// catalogue for the next pass all the same. A build that built nothing has no new ids to link: it wakes no pass. One that
    /// built a folder, or the whole library, still does. Red first.
    #[test]
    fn a_build_that_built_no_folder_wakes_no_pass() {
        let (roots, cat, serve) = on_two_folders("no-chain");
        add(&cat, &roots[0], 0, &[("A/01 One.flac", "One")]);
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let before = cat.pokes_for_tests();
        serve.built_now("files, tags or rules changed", false, 0, true, false).unwrap();
        assert_eq!(cat.pokes_for_tests(), before, "no folder built, nothing to link: no pass woken");
        serve.built_now("files, tags or rules changed", false, 1, true, false).unwrap();
        assert_eq!(cat.pokes_for_tests(), before + 1, "a folder built: the pass links its ids");
        serve.built_now("files, tags or rules changed", true, 0, true, false).unwrap();
        assert_eq!(cat.pokes_for_tests(), before + 2, "built whole: the pass links its ids");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// Issue #12: a build of no folder (36 of 79 passes one night, back to back) moves the library's built stamp and leaves what
    /// the crate facts are read from as it was, so they are not due (at once or spaced) and the checks behind their rebuilds get
    /// their turn. A folder built still moves them. Red first.
    #[test]
    fn a_build_of_no_folder_leaves_what_the_crate_facts_are_read_from() {
        let (roots, cat, serve) = on_two_folders("no-folder-facts");
        add(&cat, &roots[0], 0, &[("A/01 One.flac", "One")]);
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let (before, built) = (cat.facts_stamps().unwrap(), serve.built_at());
        serve.built_now("files, tags or rules changed", false, 0, true, false).unwrap();
        assert!(serve.built_at() > built, "the library's built stamp moves");
        assert_eq!(cat.facts_stamps().unwrap(), before, "a build of no folder: nothing the facts are read from changed");
        serve.built_now("files, tags or rules changed", false, 1, true, false).unwrap();
        assert_ne!(cat.facts_stamps().unwrap().built, before.built, "a folder built: due at once");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// S4.14's fallback (0.19.3's list, red first): a build that failed is not taken as checked. The next check builds again though
    /// the catalogue told of nothing since, so the library catches up once what refused it is gone.
    #[test]
    fn a_build_that_failed_is_built_again_at_the_next_check() {
        let (roots, cat, serve) = on_two_folders("failed-build");
        let job = || cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests());
        // Checked once, empty: what only a first check writes (the types kept on their records) is behind it.
        serve.refresh(job()).unwrap();
        add(&cat, &roots[0], 0, &[("A/01 One.flac", "One")]);
        cat.changed_outside_pass();
        // The build's first write refused, as a full disk refuses it (SE1's fault hook).
        cat.fail_write_at_for_tests(Some(1));
        let failed = serve.refresh(job());
        cat.fail_write_at_for_tests(None);
        assert!(failed.is_err(), "the build refused: {failed:?}");
        let again = serve.refresh(job());
        assert!(matches!(again, Ok(true)), "the next check builds again: {again:?}");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// N1: `identify` hands a new file an id retired before there were records, plays and all, and the take then takes it. The
    /// plays go to the record's track at the same build, and nothing is left to follow.
    #[test]
    fn a_retired_id_with_plays_keeps_them_when_taken() {
        let (roots, cat, serve) = on_two_folders("retired");
        add(&cat, &roots[0], 0, &[("A/01 One.flac", "One")]);
        add(&cat, &roots[1], 1, &[("Old/01 One.flac", "One"), ("Stays/09 Stays.flac", "Stays")]);
        cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(1), "Stays/09 Stays.flac", &[("album", "Another"), ("albumartist", "Artist"), ("title", "Stays")]);
        let old = cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "Old/01 One.flac").unwrap();
        let song = cratarr_rules::ids::song(old);
        serve.userdata.record(&AccountId::from_raw("me"), (&song, "p"), "al-x", &[], &Heard::counted(100)).unwrap();
        std::fs::remove_file(roots[1].join("Old/01 One.flac")).unwrap();
        cat.walk_all();
        cat.gone_long_ago_for_tests();
        cat.identify().unwrap();
        assert!(cat.track_of_source(cratarr_store::source::CRATARR, &song).is_none(), "retired");

        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let track = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/01 One.flac").unwrap();
        let kept = cratarr_rules::ids::song(track);
        serve.userdata.record(&AccountId::from_raw("me"), (&kept, "q"), "al-x", &[], &Heard::counted(200)).unwrap();

        add(&cat, &roots[1], 1, &[("Back/01 One.flac", "One")]);
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "Back/01 One.flac"), Some(old), "its name and length: the old id, with what it held");
        checked_again(&serve);
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "Back/01 One.flac"), Some(track), "taken");
        let a = serve.userdata.get(&AccountId::from_raw("me"), Item::Song, &[kept.clone()]).unwrap().remove(&kept).unwrap();
        assert_eq!((a.play_count, a.play_date), (2, Some(200)), "both plays, once each");
        assert_eq!(plays_of(&serve, &song), 0, "none left on the id that went");
        assert!(cat.tracks_to_follow().unwrap().is_empty(), "followed");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// A5: a track on the Missing list is another by a person's word: its plays go to it at once, each once, and an old id in a queue
    /// plays what it chose.
    #[test]
    fn a_track_reconnected_by_hand_brings_its_plays_with_it() {
        let (roots, cat, serve) = on_two_folders("reconnected");
        add(&cat, &roots[0], 0, &[("A/01 One.flac", "One"), ("A/02 Two.flac", "Two")]);
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let (old, chosen) = (cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/01 One.flac").unwrap(), cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/02 Two.flac").unwrap());
        let (was, is) = (cratarr_rules::ids::song(old), cratarr_rules::ids::song(chosen));
        serve.userdata.record(&AccountId::from_raw("me"), (&was, "p"), "al-x", &[], &Heard::counted(100)).unwrap();
        serve.userdata.record(&AccountId::from_raw("me"), (&is, "q"), "al-x", &[], &Heard::counted(200)).unwrap();
        std::fs::remove_file(roots[0].join("A/01 One.flac")).unwrap();
        cat.walk_all();
        cat.gone_long_ago_for_tests();
        cat.identify().unwrap();
        cat.reconnect(old, chosen).unwrap();
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        assert_eq!((plays_of(&serve, &is), plays_of(&serve, &was)), (2, 0), "both plays on the one chosen, none left");
        assert!(cat.tracks_to_follow().unwrap().is_empty(), "followed");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// RF1 (RB5's first scenario): a record's type set by hand is the type it is had by. The owner's untagged eight versions of one
    /// song, built an album by the rule (eight tracks), set to Single in the Library: the build types it a single, the catalogue keeps
    /// that type on the record, and the Discogs list's single of its name reads had; MusicBrainz's album of the name, held while it
    /// was an album, is set apart from a single and reads missing. Never: the record's own files' rule winning over the hand.
    #[test]
    fn a_type_set_by_hand_is_the_type_a_record_is_had_by() {
        let (roots, cat, serve) = on_two_folders("rf1-set");
        let eight: Vec<(String, String)> = (1..=8).map(|n| (format!("A/0{n} Version {n}.flac"), format!("Version {n}"))).collect();
        add(&cat, &roots[0], 0, &eight.iter().map(|(rel, title)| (rel.as_str(), title.as_str())).collect::<Vec<_>>());
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let owned = record_in(&serve, 0, "A");
        let single = listed(&cat, "single", &[("discogs", "master", "6101")]);
        let album = listed(&cat, "album", &[("musicbrainz", "release-group", "00000000-0000-4000-8000-000000006102")]);
        let holders = || {
            let read = cat.requested(&[single, album]).unwrap();
            (read[&single].holder, read[&album].holder)
        };
        assert_eq!(cat.typed_for_tests(owned).as_deref(), Some("album"), "built an album by the rule");
        assert_eq!(holders(), (None, Some(owned)), "an album: the album had, the single not");
        serve.userdata.set_overrides(&[ids::record(owned)], &[("type".to_string(), Some(serde_json::json!("single")))], 100).unwrap();
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        assert_eq!(cat.typed_for_tests(owned).as_deref(), Some("single"), "the type set by hand, kept on the record");
        assert_eq!(holders(), (Some(owned), None), "set to Single: the single had, the album set apart");
        assert_eq!(library::type_by_files("Album", &[], &[Some(200_000); 8]).as_deref(), Some("album"), "its files say an album still: the hand wins");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// F2.9-hand (the owner: "Your hand wins"): RB5 in the other order, the lists read before the files came: the same as when the
    /// files came first. Built an album by the rule, the album had and the single not; set to Single by hand, the single had and the
    /// album set apart, a Want of its group asking for it.
    #[test]
    fn a_type_set_by_hand_is_the_type_a_record_is_had_by_whichever_came_first() {
        let (roots, cat, serve) = on_two_folders("rf1-set-lists-first");
        let single = listed(&cat, "single", &[("discogs", "master", "6101")]);
        let album = listed(&cat, "album", &[("musicbrainz", "release-group", "00000000-0000-4000-8000-000000006102")]);
        let eight: Vec<(String, String)> = (1..=8).map(|n| (format!("A/0{n} Version {n}.flac"), format!("Version {n}"))).collect();
        add(&cat, &roots[0], 0, &eight.iter().map(|(rel, title)| (rel.as_str(), title.as_str())).collect::<Vec<_>>());
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let owned = record_in(&serve, 0, "A");
        let holders = || {
            let read = cat.requested(&[single, album]).unwrap();
            (read[&single].holder, read[&album].holder)
        };
        assert_eq!(cat.typed_for_tests(owned).as_deref(), Some("album"), "built an album by the rule");
        assert_eq!(holders(), (None, Some(owned)), "an album: the album had, the single not");
        serve.userdata.set_overrides(&[ids::record(owned)], &[("type".to_string(), Some(serde_json::json!("single")))], 100).unwrap();
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        assert_eq!(cat.typed_for_tests(owned).as_deref(), Some("single"), "the type set by hand, kept on the record");
        assert_eq!(holders(), (Some(owned), None), "set to Single: the single had, the album set apart");
        let wanted = cratarr_store::catalogue::records::Wanted { group: Some("00000000-0000-4000-8000-000000006102".into()), artist: "Artist".into(), title: "Album".into(), ..Default::default() };
        assert_eq!(cat.record_for_request(&wanted).unwrap(), album, "a Want of its group asks for it");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// GOTO.S7 (a): no track answer is missed. Every `Serialize` struct of the server's crates with a track's shape (an `album_id`
    /// beside a `name` or a `title`) carries `album_type` and `album_secondary`, so a track's Go to names its record's type
    /// (GOTO.S1); the shapes that are no track are listed here, each with why. Red first: the answers GOTO's round 2 left (search,
    /// Home, works, the player, Play On's queues) carry none.
    #[test]
    fn no_track_answer_is_missed() {
        // Shapes with an album id and a name that are no track, by name, and why.
        const NO_TRACK: [(&str, &str); 6] = [
            ("AlbumRef", "an album's cover"),
            ("Album", "an album, its own type its `type`"),
            ("AlbumView", "an album's view, its own type its `type`"),
            ("JobView", "a conversion at work on a copy, no track"),
            ("Track", "Spotify's own track (requests/spotify): its album Spotify's, no record of Cratarr's"),
            ("Song", "OpenSubsonic's song, its standard's shape (its album's own `/getAlbum` says the type)"),
        ];
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut missed: Vec<String> = Vec::new();
        // Every crate's production code, the module tree's (`code::walk`).
        for (path, code) in cratarr_test_utils::code::walk(&crates).unwrap() {
            for part in code.split("#[derive(").skip(1) {
                let derive = part.split(')').next().unwrap_or("");
                if !derive.contains("Serialize") {
                    continue;
                }
                let Some(body) = part.split_once("pub struct ").map(|(_, b)| b) else { continue };
                let name = body.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or("");
                let Some(fields) = body.split_once('{').map(|(_, f)| f.split("\n}").next().unwrap_or("")) else { continue };
                let has = |f: &str| fields.contains(&format!("pub {f}:"));
                if has("album_id") && (has("name") || has("title")) && !(has("album_type") && has("album_secondary")) && !NO_TRACK.iter().any(|(n, _)| *n == name) {
                    missed.push(format!("{} {name}", path.display()));
                }
            }
        }
        missed.sort();
        assert!(missed.is_empty(), "track answers without their record's type: {missed:#?}");
    }

    /// OBJ5 (DC1b's OB3, moved) and NAMES.23 (its track-row half, the owner's move to DC1a.2): every track row the server sends
    /// carries one picture field, its record's by the one resolver (`ids::record_picture`), and its artists each by their id with
    /// one name, so each is its own link in the one track row; its `artist` string is the credit by the one formatter, never the
    /// file's ARTIST text raw ("Commodo / Alfa Mist" is "Commodo & Alfa Mist"). Red first: no picture on a row (the page's five
    /// resolvers), no artists, the raw ARTIST sent (library.rs's `artist_credit`).
    #[test]
    fn every_track_answer_carries_its_picture() {
        use crate::serve::playlists_row::PlaylistRow;
        let (roots, cat, serve) = on_two_folders("obj5-picture");
        add(&cat, &roots[0], 0, &[("Deep Harbour/01 Hydra.flac", "Hydra"), ("Deep Harbour/02 Echo.flac", "Echo")]);
        for rel in ["Deep Harbour/01 Hydra.flac", "Deep Harbour/02 Echo.flac"] {
            cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(0), rel, &[("artist", "Commodo / Alfa Mist")]);
        }
        cat.identify().unwrap();
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let album = ids::record(record_in(&serve, 0, "Deep Harbour"));
        let song_ids: Vec<String> = serve.library.songs_of_albums(std::slice::from_ref(&album)).unwrap().into_iter().map(|s| s.id).collect();
        assert_eq!(song_ids.len(), 2);
        let mut rows: Vec<PlaylistRow> = song_ids.iter().map(|id| PlaylistRow { id: Some(id.clone()), album_id: Some(album.clone()), ..Default::default() }).collect();
        serve.with_types(&mut rows);
        for r in &rows {
            assert_eq!(r.picture.as_deref(), Some(format!("/api/cover/cratarr/{album}").as_str()), "the record's picture, by the one resolver");
            let names: Vec<&str> = r.artists.iter().map(|a| a.name.as_str()).collect();
            assert_eq!(names, ["Commodo", "Alfa Mist"], "each artist its own link");
            assert!(r.artists.iter().all(|a| a.id.starts_with("ar-")), "by id: {:?}", r.artists);
        }
        let served = serve.library.songs_by_id(&song_ids).unwrap();
        assert!(served.iter().all(|s| s.artist == "Commodo & Alfa Mist"), "the credit by credit_text: {:?}", served.iter().map(|s| &s.artist).collect::<Vec<_>>());
        assert!(served.iter().all(|s| !s.artist.contains(" / ")), "never the raw slash text");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// S6, P4: a playlist row's year is its record's, as the record's own page shows it (`album_years`: its build's year by the
    /// one rule), not its file's. Set by hand to 1999, its rows say 1999; before, Two, dated 2011 alone, says its record's 1973.
    #[test]
    fn a_playlist_row_s_year_is_its_record_s() {
        use crate::serve::playlists_row::PlaylistRow;
        let (roots, cat, serve) = on_two_folders("row-year");
        add(&cat, &roots[0], 0, &[("A/01 One.flac", "One"), ("A/02 Two.flac", "Two")]);
        for (rel, title, dates) in [("A/01 One.flac", "One", vec![("date", "2011"), ("originaldate", "1973-03-01")]), ("A/02 Two.flac", "Two", vec![("date", "2011")])] {
            let mut tags = vec![("album", "Album"), ("albumartist", "Artist"), ("title", title)];
            tags.extend(dates);
            cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(0), rel, &tags);
        }
        cat.identify().unwrap();
        let built = || serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        built();
        let album = ids::record(record_in(&serve, 0, "A"));
        let shown = || serve.library.album_years(&album).unwrap().and_then(|y| y.shown);
        let row_year = || {
            let mut rows = vec![PlaylistRow { album_id: Some(album.clone()), year: Some(2011), ..Default::default() }];
            serve.with_types(&mut rows);
            rows[0].year
        };
        assert_eq!(shown(), Some(1973), "the record's page shows its original year");
        assert_eq!(row_year(), Some(1973), "Two's row shows its record's year, as the page does, not its file's 2011");
        serve.userdata.set_overrides(std::slice::from_ref(&album), &[("year".to_string(), Some(serde_json::json!(1999)))], 100).unwrap();
        built();
        assert_eq!((shown(), row_year()), (Some(1999), Some(1999)), "set by hand: the page and each row say the hand's year");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// RF1 (RB1's third scenario, RB5's second): a copy of three of an album's eight tracks, untagged, is a single by its own files.
    /// GOTO.S1, S2, S4: a track carries its record's type as the Library list serves it: a had album's kept `release_type` and
    /// `secondary` (here set as a build keeps them), a record not had's kept kind, none for an album of no record; one read for all of
    /// an answer's rows; and the reader works nothing out: its body names none of the three classifiers.
    #[test]
    fn the_library_list_and_its_tracks_say_one_type() {
        use crate::serve::playlists_row::PlaylistRow;
        let (roots, cat, serve) = on_two_folders("goto-types");
        add(&cat, &roots[0], 0, &[("A/01 One.flac", "One"), ("A/02 Two.flac", "Two")]);
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let had = ids::record(record_in(&serve, 0, "A"));
        serve.library.writer_for_tests().execute("UPDATE albums SET release_type = 'album', secondary = 'compilation' WHERE id = ?1", [&had]).unwrap();
        let not_had = {
            use cratarr_store::{catalogue::records::Listing, catalogue::records::Ref};
            let artist = cat.artist_for("Artist").unwrap();
            let l = Listing { title: "Slack Water".into(), artist: "Artist".into(), kind: Some("ep".into()), refs: vec![Ref::new("musicbrainz", "release-group", "00000000-0000-4000-8000-000000006301")], ..Listing::default() };
            ids::record(cat.keep_listing(Some(ArtistId::from_raw(artist)), &[l], "link").unwrap()[0])
        };
        let types = serve.record_types(&[had.clone(), not_had.clone(), "al-999999".to_string()]);
        assert_eq!(types[&had], (Some("album".to_string()), vec!["compilation".to_string()]), "the Library list's type and secondary");
        assert_eq!(types[&not_had], (Some("ep".to_string()), Vec::new()), "a record not had: its kept kind");
        assert!(!types.contains_key("al-999999"), "no record: none made up");
        let row = |album: &str| PlaylistRow { album_id: Some(album.into()), ..Default::default() };
        let mut rows = vec![row(&had), row(&not_had), row(&had)];
        serve.with_types(&mut rows);
        let said: Vec<(Option<&str>, Vec<String>)> = rows.iter().map(|r| (r.album_type.as_deref(), r.album_secondary.clone())).collect();
        assert_eq!(said, [(Some("album"), vec!["compilation".to_string()]), (Some("ep"), Vec::new()), (Some("album"), vec!["compilation".to_string()])]);
        let shown = serde_json::to_value(&rows[0]).unwrap();
        assert_eq!((shown["album_type"].as_str(), shown["album_secondary"].clone()), (Some("album"), serde_json::json!(["compilation"])));
        let src = cratarr_test_utils::code::production(include_str!("mod.rs"));
        let at = src.find("    pub fn record_types(&self, ids: &[String])").unwrap();
        let body = &src[at..at + src[at..].find("\n    }\n").unwrap()];
        for classifier in ["release_type_of", "type_by_files", "type_by_rule"] {
            assert!(!body.contains(classifier), "GOTO.S4: no second classifier: {classifier}");
        }
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// These files of folder `folder` (path, title) tagged as `add` tags them, each numbered by its place in the list.
    fn numbered(cat: &Catalogue, folder: i64, files: &[(&str, &str)]) {
        for (n, (rel, title)) in files.iter().enumerate() {
            let number = (n + 1).to_string();
            cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(folder), rel, &[("album", "Album"), ("albumartist", "Artist"), ("title", title), ("tracknumber", &number)]);
        }
    }

    /// RF2's shape: Music (catalogue folder 0, main) holds an untagged copy of `add`'s "Album" as MP3 at 320 kb/s, three numbered
    /// tracks; Incoming (folder 1) a copy of its names as FLAC under `B`, of `incoming`'s numbered tracks, each three seconds
    /// longer than Music's: a record of its own (the lengths tell two records, `identity::same_record`), as production's five
    /// are two only because Music's copy is untagged. The folders, the catalogue, the server, Music's record and the copy waiting.
    #[allow(clippy::type_complexity)]
    fn split_from_music(name: &str, incoming: &[(&str, &str)]) -> ([PathBuf; 2], Arc<Catalogue>, Arc<Serve>, i64, (String, copies::Copy)) {
        let (roots, cat, serve) = on_two_folders(name);
        serve.library.set_kinds(vec![(0, Kind::Main), (1, Kind::Incoming)]);
        let kept = [("A/01 One.mp3", "One"), ("A/02 Two.mp3", "Two"), ("A/03 Three.mp3", "Three")];
        add(&cat, &roots[0], 0, &kept);
        numbered(&cat, 0, &kept);
        cat.execute_for_tests("UPDATE files SET format = 'MP3', bitrate = 320 WHERE folder = 0");
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let music = record_in(&serve, 0, "A");
        add(&cat, &roots[1], 1, incoming);
        numbered(&cat, 1, incoming);
        cat.execute_for_tests("UPDATE files SET format = 'FLAC', bits = 16, rate = 44100, bitrate = 900, duration_ms = 203000 WHERE folder = 1");
        checked_again(&serve);
        let album = serve.library.album_in(cratarr_domain::ids::FolderKey::of_row(1), "B").unwrap().expect("built");
        let copy = serve.library.copies_of(&album).unwrap().into_iter().find(|c| c.folder == cratarr_domain::ids::FolderKey::of_row(1)).expect("its copy");
        (roots, cat, serve, music, (album, copy))
    }

    /// RF2 (RB2's scenario, the census's five): Music's untagged MP3 and Lidarr's FLAC of the same three tracks are two records of one
    /// name. The copy waiting pairs with Music's track for track (`incoming::pair`, as 0.16's Replace paired them), so it stands against
    /// it as a copy of one record does: better, and Music's a main library's copy, so Replace's to take (the badge, Health's better
    /// copies, the card's line), saying why; Replace takes Music's copy's place. Default taken: an untagged Music copy of the same names,
    /// paired one for one, is an upgrade. Never: "another edition" with no action for one tracklist.
    #[test]
    fn a_tracklist_split_from_musics_record_by_missing_tags_is_an_upgrade() {
        let three = [("B/01 One.flac", "One"), ("B/02 Two.flac", "Two"), ("B/03 Three.flac", "Three")];
        let (roots, _cat, serve, music, (album, copy)) = split_from_music("rf2-same", &three);
        assert_ne!(ids::record_number(&album), Some(music), "two records of one name");
        let stood = serve.stands_of(&[(album.clone(), copy.clone())], &[0]).unwrap();
        let (better, kept) = stood[0].clone().expect("stands against Music's copy");
        assert_eq!((better, kept.folder.number(), kept.dir.as_str()), (true, 0, "A"), "better than Music's copy");
        assert!(copies::replaces(better, kept.kind), "Replace's to take: Health's better copies, the badge");
        assert_eq!(copies::why(&copy, &kept), "lossless, yours is 320 kbps");
        let paired = serve.paired_editions(&[(album.clone(), copy)], &[0]).unwrap();
        assert_eq!(paired.get(&album).map(|(of, c)| (of.clone(), c.folder.number(), c.dir.clone())), Some((ids::record(music), 0, "A".to_string())), "Replace takes Music's copy's place");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// RF2, OQ1 kept (the census's sixth, 10 tracks against 12): Lidarr's copy holds a fourth track Music's has not. Another tracklist
    /// is another record: the copy stands against nothing, Replace has no copy to take the place of, and Music has another edition,
    /// said so with no action.
    #[test]
    fn another_tracklist_stays_another_edition() {
        let four = [("B/01 One.flac", "One"), ("B/02 Two.flac", "Two"), ("B/03 Three.flac", "Three"), ("B/04 Four.flac", "Four")];
        let (roots, cat, serve, _music, (album, copy)) = split_from_music("rf2-other", &four);
        assert_eq!(serve.stands_of(&[(album.clone(), copy.clone())], &[0]).unwrap(), [None], "no stand");
        assert!(serve.paired_editions(&[(album.clone(), copy)], &[0]).unwrap().is_empty(), "nothing for Replace");
        assert_eq!(cat.other_edition_in(ids::record_number(&album).unwrap(), &[cratarr_domain::ids::FolderKey::of_row(0)]).unwrap(), Some(0), "Music has another edition");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// F11.1 (the owner: "One record, two copies"), as a copy arrives: RF2's shape, Music's untagged MP3 of three tracks, hearts on two
    /// of them, and Lidarr's FLAC of the same three arriving in Incoming, a heart and a play on one of its tracks before its first build.
    /// At the build it arrives in, it pairs one for one with Music's copy (`paired_editions`) and joins Music's record: built again, one
    /// record of two copies (Music's, Incoming's), the FLAC's files on Music's tracks; the hearts and the play on the record's tracks,
    /// none lost, none left on the ids that went; Incoming's badge still says Upgrade, and Replace still takes Music's copy's place. A
    /// fourth track (another tracklist) stays another record. Never a join across tracklists, a heart or a play lost.
    #[test]
    fn a_copy_arriving_with_one_tracklist_joins_the_record_of_its_names() {
        let (roots, cat, serve) = on_two_folders("f11-arrives");
        serve.library.set_kinds(vec![(0, Kind::Main), (1, Kind::Incoming)]);
        let kept = [("A/01 One.mp3", "One"), ("A/02 Two.mp3", "Two"), ("A/03 Three.mp3", "Three")];
        add(&cat, &roots[0], 0, &kept);
        numbered(&cat, 0, &kept);
        cat.execute_for_tests("UPDATE files SET format = 'MP3', bitrate = 320 WHERE folder = 0");
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let music = record_in(&serve, 0, "A");
        let mine: Vec<String> = kept.iter().map(|(rel, _)| cratarr_rules::ids::song(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), rel).unwrap())).collect();
        serve.userdata.set_starred(&AccountId::from_raw("me"), Item::Song, &mine[..2], true).unwrap();
        let three = [("B/01 One.flac", "One"), ("B/02 Two.flac", "Two"), ("B/03 Three.flac", "Three")];
        add(&cat, &roots[1], 1, &three);
        numbered(&cat, 1, &three);
        cat.execute_for_tests("UPDATE files SET format = 'FLAC', bits = 16, rate = 44100, bitrate = 900, duration_ms = 203000 WHERE folder = 1");
        let theirs = cratarr_rules::ids::song(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "B/01 One.flac").unwrap());
        assert_ne!(theirs, mine[0], "a track of its own as it arrives");
        serve.userdata.set_starred(&AccountId::from_raw("me"), Item::Song, std::slice::from_ref(&theirs), true).unwrap();
        serve.userdata.record(&AccountId::from_raw("me"), (&theirs, "p"), "al-x", &[], &Heard::counted(100)).unwrap();
        checked_again(&serve);
        checked_again(&serve);
        assert_eq!(record_in(&serve, 1, "B"), music, "one record");
        let album = ids::record(music);
        let held = serve.library.copies_of(&album).unwrap();
        assert_eq!(held.iter().map(|c| (c.folder.number(), c.dir.as_str())).collect::<Vec<_>>(), [(0, "A"), (1, "B")], "two copies: Music's and Incoming's");
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "B/01 One.flac"), cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/01 One.mp3"), "its files on the record's tracks");
        let copy = held.iter().find(|c| c.folder == cratarr_domain::ids::FolderKey::of_row(1)).unwrap().clone();
        let (better, against) = serve.stands_of(&[(album.clone(), copy)], &[0]).unwrap()[0].clone().expect("stands against Music's copy");
        assert_eq!((better, against.folder.number(), against.dir.as_str()), (true, 0, "A"), "better than Music's copy: the badge says Upgrade");
        assert!(copies::replaces(better, against.kind), "Replace's to take");
        let starred = serve.userdata.starred(&AccountId::from_raw("me"), Item::Song).unwrap();
        assert!(starred.contains(&mine[0]) && starred.contains(&mine[1]) && !starred.contains(&theirs), "the hearts on the record's tracks: {starred:?}");
        assert_eq!((plays_of(&serve, &mine[0]), plays_of(&serve, &theirs)), (1, 0), "the play followed, once");
        assert!(cat.tracks_to_follow().unwrap().is_empty(), "followed");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));

        let four = [("B/01 One.flac", "One"), ("B/02 Two.flac", "Two"), ("B/03 Three.flac", "Three"), ("B/04 Four.flac", "Four")];
        let (roots, _cat, serve, music, _) = split_from_music("f11-other", &four);
        checked_again(&serve);
        assert_ne!(record_in(&serve, 1, "B"), music, "another tracklist: another record");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// Q8: the copy with more tracks keeps what points at the record, even from a later folder. The two copies' songs are tagged
    /// alike, one persistent id, and a build must not move the plays to the copy that left by it.
    #[test]
    fn a_copy_that_leaves_takes_nothing_that_points_at_the_record() {
        let (roots, cat, serve) = on_two_folders("leaves");
        let two = [("A/01 One.flac", "One"), ("A/02 Two.flac", "Two")];
        add(&cat, &roots[0], 0, &two);
        add(&cat, &roots[1], 1, &two);
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let track = cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A/01 One.flac").unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/01 One.flac"), Some(track));
        let song = cratarr_rules::ids::song(track);
        let (pid, _, _) = serve.library.play_targets(&song).unwrap().unwrap();
        serve.userdata.record(&AccountId::from_raw("me"), (&song, &pid), "al-x", &[], &Heard::counted(100)).unwrap();

        add(&cat, &roots[1], 1, &[("A/03 Three.flac", "Three")]);
        checked_again(&serve);
        let left = cratarr_rules::ids::song(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/01 One.flac").unwrap());
        assert_ne!(left, song, "the first folder's copy left");
        assert_eq!((plays_of(&serve, &song), plays_of(&serve, &left)), (1, 0), "the play stays on the record's track");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// The same for copies tagged otherwise, each with a persistent id of its own: `pids` cannot tell them for one track, and the
    /// row copy's id goes with the copy that left. An id for life names its track, so what is on one no one lost stays.
    #[test]
    fn a_copy_tagged_otherwise_that_leaves_takes_nothing_that_points_at_the_record() {
        let (roots, cat, serve) = on_two_folders("leaves-tagged");
        let two = [("A/01 One.flac", "One"), ("A/02 Two.flac", "Two")];
        add(&cat, &roots[0], 0, &two);
        add(&cat, &roots[1], 1, &two);
        for (rel, title) in two {
            cat.tag_for_tests(cratarr_domain::ids::FolderKey::of_row(0), rel, &[("album", "Album"), ("albumartist", "Artist"), ("title", title), ("date", "1999")]);
        }
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let track = cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A/01 One.flac").unwrap();
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/01 One.flac"), Some(track));
        let song = cratarr_rules::ids::song(track);
        let (pid, _, _) = serve.library.play_targets(&song).unwrap().unwrap();
        serve.userdata.record(&AccountId::from_raw("me"), (&song, &pid), "al-x", &[], &Heard::counted(100)).unwrap();

        add(&cat, &roots[1], 1, &[("A/03 Three.flac", "Three")]);
        checked_again(&serve);
        let left = cratarr_rules::ids::song(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/01 One.flac").unwrap());
        assert_ne!(left, song, "the first folder's copy left");
        assert_eq!((plays_of(&serve, &song), plays_of(&serve, &left)), (1, 0), "the play stays on the record's track");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// What names a taken track moves once, whatever stops in between: the mark comes after, and going over it changes nothing.
    #[test]
    fn a_stop_before_the_mark_loses_nothing_and_counts_nothing_twice() {
        let (roots, cat, serve) = on_two_folders("mark");
        let one = [("A/01 One.flac", "One")];
        add(&cat, &roots[0], 0, &one);
        add(&cat, &roots[1], 1, &one);
        // Which of two new copies stays is the first album met, by its hash: both have a play to bring.
        for folder in [0, 1] {
            let song = cratarr_rules::ids::song(cat.track_of(cratarr_domain::ids::FolderKey::of_row(folder), "A/01 One.flac").unwrap());
            serve.userdata.record(&AccountId::from_raw("me"), (&song, "p"), "al-x", &[], &Heard::counted(100)).unwrap();
        }
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        let stays = cratarr_rules::ids::song(cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/01 One.flac").unwrap());
        assert_eq!(cat.track_of(cratarr_domain::ids::FolderKey::of_row(1), "A/01 One.flac"), cratarr_rules::ids::track_of(&stays));
        assert_eq!(plays_of(&serve, &stays), 2);
        // Stopped before the mark: the user data moved, the catalogue says it has not. Nothing changed, so no build will ask.
        let moved = cat.moved_tracks().unwrap().into_iter().collect::<Vec<_>>();
        cat.not_followed_for_tests();
        assert_eq!(cat.tracks_to_follow().unwrap(), moved);
        assert!(!serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap(), "nothing to build");
        assert_eq!(plays_of(&serve, &stays), 2, "not a play more");
        assert!(cat.tracks_to_follow().unwrap().is_empty(), "the next check went over it");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    /// A library's folder renamed, every file as it was: only its path says the library is to be built again, and until it is
    /// nothing is listed there and no cover found, as both go by the folders it was built with.
    #[test]
    fn a_library_renamed_is_built_again_though_no_file_changed() {
        let (roots, cat, serve) = on_two_folders("renamed");
        add(&cat, &roots[1], 1, &[("A/01 One.flac", "One")]);
        checked_again(&serve);
        let renamed = roots[1].with_extension("renamed");
        std::fs::remove_dir_all(&renamed).ok();
        std::fs::rename(&roots[1], &renamed).unwrap();
        cat.set_folders(vec![roots[0].clone(), renamed.clone()]).unwrap();
        checked_again(&serve);
        assert!(serve.library.roots().contains(&(cratarr_domain::ids::FolderKey::of_row(1), renamed.display().to_string())), "{:?}", serve.library.roots());
        std::fs::remove_dir_all(&roots[0]).ok();
        std::fs::remove_dir_all(&renamed).ok();
    }

    /// Run 12's close (0101 point 6): an account new here has every other account's own music off, however many there are; never
    /// its own, nor a hidden folder.
    #[test]
    fn a_new_account_has_every_other_accounts_own_music_off() {
        let d = std::env::temp_dir().join(format!("cratarr-serve-others-own-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        let own = d.join("own");
        for name in ["ann", "bob", "carl", "dee", "root", ".cratarr-trash"] {
            std::fs::create_dir_all(own.join(name)).unwrap();
        }
        let source = serde_json::json!({ "id": "cratarr", "kind": "cratarr", "enabled": true, "libraries": [], "values": { "folders": [], "own_music": own.to_string_lossy() } });
        std::fs::write(d.join("settings.json"), serde_json::to_vec(&serde_json::json!({ "version": 4, "sources": [source] })).unwrap()).unwrap();
        let serve = Serve::open(Some(&d), Rules::default(), &|_| None).unwrap();
        let cat = Arc::new(Catalogue::open(None, Vec::new()).unwrap());
        serve.attach_catalogue(cat.clone());
        serve.others_own_off("root");
        let mut off = serve.userdata.hidden_libraries(&AccountId::from_raw("root")).unwrap();
        off.sort();
        // By each folder's id for life (CU17, LI11), given as it is switched off.
        let ids = cat.ids_by_path().unwrap();
        let mut others: Vec<String> = ["ann", "bob", "carl", "dee"].iter().map(|n| format!("cratarr/{}", ids[&own.join(n).display().to_string()])).collect();
        others.sort();
        assert_eq!(off, others);
        drop(serve);
        std::fs::remove_dir_all(&d).ok();
    }

    /// Run 12's close (RF8, the review of runs 11 and 12, RA5): a change told in the second of the library's last look is built at its
    /// next look, not at the next pass five minutes on. RY01's Undo told the library at its first `set_tracks`, the library looked at
    /// once at half of it, and the rest was told within that second: Music's MP3 never came back (`undo_puts_musics_copy_back_end_to_end`).
    #[test]
    fn a_change_told_in_the_second_of_the_last_look_is_built_at_the_next() {
        let (roots, cat, serve) = on_two_folders("same-second");
        add(&cat, &roots[0], 0, &[("A/01 One.flac", "One")]);
        checked_again(&serve);
        // At the start of a second, so the look, the change and its telling all fall in it.
        let into = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_millis();
        std::thread::sleep(Duration::from_millis(u64::from(1020 - into)));
        let second = now();
        cat.changed_outside_pass();
        serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap();
        add(&cat, &roots[1], 1, &[("B/01 Two.flac", "Two")]);
        cat.changed_outside_pass();
        assert_eq!(now(), second, "all in one second");
        assert!(serve.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests())).unwrap(), "built at the next look");
        assert!(serve.library.album_in(cratarr_domain::ids::FolderKey::of_row(1), "B").unwrap().is_some(), "what was told is listed");
        roots.iter().for_each(|r| drop(std::fs::remove_dir_all(r)));
    }

    #[test]
    fn two_builds_inside_a_second_are_two_stamps() {
        let s = Serve::open(None, Rules::default(), &|_| None).unwrap();
        let (first, second) = (s.build_stamped(), s.build_stamped());
        assert!(second > first, "{first} then {second}");
        assert_eq!(s.built_at(), second);
    }

    #[test]
    fn a_cover_changed_new_or_gone_is_told_an_unchanged_one_is_not() {
        let map = |pairs: &[(&str, &str)]| pairs.iter().map(|(a, v)| (a.to_string(), v.to_string())).collect::<std::collections::HashMap<_, _>>();
        let before = map(&[("al-1", "aaaa"), ("al-2", "bbbb"), ("al-3", "cccc")]);
        let now = map(&[("al-1", "aaaa"), ("al-2", "dddd"), ("al-4", "eeee")]);
        let told = cover_changes(&before, &now);
        let one = |album: &str, v: Option<&str>| CoverChange { album: album.into(), v: v.map(Into::into) };
        assert_eq!(told, vec![one("al-2", Some("dddd")), one("al-3", None), one("al-4", Some("eeee"))]);
        assert!(cover_changes(&now, &now).is_empty());
    }
}

/// An album's whole release as the missing-tracks check kept it (`app::incomplete::Incomplete`, JSON): its track count,
/// and its length and longest track where known.
fn whole_of(found: &str) -> Option<library::Whole> {
    #[derive(serde::Deserialize)]
    struct Found {
        of: usize,
        #[serde(default)]
        length_ms: Option<u64>,
        #[serde(default)]
        longest_ms: Option<u64>,
    }
    let f: Found = serde_json::from_str(found).ok()?;
    Some(library::Whole { tracks: f.of, duration_ms: f.length_ms, longest_ms: f.longest_ms })
}
