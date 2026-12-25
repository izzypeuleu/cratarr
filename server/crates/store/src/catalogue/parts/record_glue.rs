use cratarr_domain::ids::FolderKey;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use super::super::FolderRules;
use super::super::{Catalogue, PRESENT, PRESENT_F, Place, identity, now, records};
use super::served::{AlbumCopy, fact_value, served_fingerprint};

/// What a build's own write did to the catalogue's print (`served_fingerprint`): the print just before it and just after, both read
/// in the write's own transaction, so no other write lies between them (one writer: `Store::write_blocking`). The library notes the
/// print it was asked with and exactly these moves (`Library::build_from`), so its own writes owe it no build and another's still do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnWrite {
    pub before: String,
    pub after: String,
}
use super::analyses::AudioMuseRow;
use super::folders::{Held, InUse, line_in, said_apart};
use super::identify::tracks_of_several;

/// The crates' facts as last built (`Catalogue::build_crate_facts`), what they were built from and when (SCENARIOS-S3.1).
pub(crate) struct KeptFacts {
    pub(crate) kept: cratarr_domain::facts_due::Kept,
    pub(crate) facts: Arc<Vec<cratarr_rules::crates::Facts>>,
    /// The one similarity's account-free core over these very facts (SCENARIOS-S3.1, a2), built with them and swapped in with them:
    /// a pair, never one version's facts with another's core.
    pub(crate) core: Arc<cratarr_rules::crates::AlikeCore>,
}

/// Whether the facts (and the one similarity's library over them, the crates' `facts_job`) kept before are held while the next are
/// built (SCENARIOS-S3.1, (a): readers get the last version at once, at most two held, one build at a time), or let go first ((b):
/// 0.9.7's bound, one held; readers answer "being prepared" meanwhile). The one place that decides: (a). (b) was tried on 11-28
/// ~22:00 (speed2 and speed6 OOM-killed seconds after a second build, both held) and put back ~00:20 (the owner, "Keep both copies
/// again"): every rebuild stalled the background's readers for its minutes; the build taking the whole-library turn ends the
/// overlap that tipped it instead.
pub const HOLD_OLD_WHILE_BUILDING: bool = true;

/// What a request is told while no version of the crate facts is kept (SCENARIOS-S3 ruling 5: a request answers that they are
/// being prepared, never waits for the job; the page keeps its loader and asks again). The answer maps it to `{ "preparing": true }`.
#[derive(Debug, Clone, Copy)]
pub struct FactsPreparing;

impl std::fmt::Display for FactsPreparing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(FactsPreparing::WORDS)
    }
}

impl std::error::Error for FactsPreparing {}

impl FactsPreparing {
    /// Its words, the same however the error is carried on.
    pub const WORDS: &'static str = "the crate facts are being prepared";
}

/// The catalogue's writes to what the facts are read from since they were last built (SCENARIOS-S3.2): the first's time and the
/// last's (epoch s; 0: none since).
#[derive(Default)]
pub(crate) struct FactsWrites {
    pub(crate) first: std::sync::atomic::AtomicI64,
    pub(crate) last: std::sync::atomic::AtomicI64,
}

impl FactsWrites {
    pub(crate) fn wrote(&self, at: i64) {
        let _ = self.first.compare_exchange(0, at, Ordering::Relaxed, Ordering::Relaxed);
        self.last.store(at, Ordering::Relaxed);
    }

    pub(crate) fn since(&self) -> Option<cratarr_domain::facts_due::Writes> {
        let (first, last) = (self.first.load(Ordering::Relaxed), self.last.load(Ordering::Relaxed));
        (first > 0).then_some(cratarr_domain::facts_due::Writes { first, last })
    }

    pub(crate) fn cleared(&self) {
        self.first.store(0, Ordering::Relaxed);
    }
}

/// About how many megabytes the facts hold (SCENARIOS-S3.1: said with each build, so the speed gate and production's log show whether the
/// kept version and the one being built fit the 768 MB beside everything else): each file's own size, its strings and lists, its sound;
/// a word the files share (`share_words`) its text once, each file its pointer to it.
fn facts_megabytes(facts: &[cratarr_rules::crates::Facts]) -> u64 {
    let mut texts: std::collections::HashSet<*const u8> = std::collections::HashSet::new();
    let mut bytes = 0usize;
    for f in facts {
        bytes += std::mem::size_of::<cratarr_rules::crates::Facts>()
            + f.rel.len()
            + f.lines.iter().map(|s| s.len() + std::mem::size_of::<String>()).sum::<usize>()
            + f.folders.len() * 8
            + f.sound.as_ref().map_or(0, |s| s.len() * 4);
        for w in f.word_lists().into_iter().flatten() {
            bytes += std::mem::size_of::<Arc<str>>() + if texts.insert(w.as_ptr()) { w.len() } else { 0 };
        }
    }
    (bytes / 1_048_576) as u64
}

/// A stamp of what `Debug` says of a value (the folders in use, their tag rules): equal inputs, equal stamps.
fn stamp_of(v: &impl std::fmt::Debug) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{v:?}").hash(&mut h);
    h.finish()
}

/// What the crates' facts take from elsewhere that no build brings them, as one stamp: the library's words (0.9.7,
/// `app::words::stamp`), what Classical is made of (0.10), and Discogs' labels, which were only ever seen because the
/// connection's change count moved all the same.
pub fn said_stamp<S: crate::serve::view::ServeView + ?Sized>(s: &impl std::ops::Deref<Target = S>) -> i64 {
    let said = s.words_stamp().wrapping_mul(31).wrapping_add(s.classical_stamp());
    said.wrapping_mul(31).wrapping_add(s.userdata().discogs_albums_stamp().unwrap_or(0))
}

/// What the crates' facts are read from (`read_crate_facts`): a table read there goes here too, or a write to it shows
/// only at the next build.
pub(super) const FACTS_TABLES: [&str; 6] = ["files", "tags", "tracks", "analysis", "beat_this", "audiomuse"];

/// Where a row's file lies, its first two columns: the folder and the path in it.
fn place_at(r: &rusqlite::Row) -> rusqlite::Result<Place> {
    Ok((r.get(0)?, r.get(1)?))
}

/// A file's words pointed at the one copy of each that `one_copies` holds, as its facts are read: until the build's end (`share_words`,
/// over what the steps after the read set too) every file held its own, 60 MB of the same words.
fn point_at_one_copy(f: &mut cratarr_rules::crates::Facts, one_copies: &mut HashSet<Arc<str>>) {
    for word in f.word_lists_mut().into_iter().flatten() {
        match one_copies.get(&**word) {
            Some(one) => *word = one.clone(),
            None => {
                one_copies.insert(word.clone());
            }
        }
    }
}

/// What `rows` say of `file`: rows by path, read on as far as it, so files asked for by path have theirs one at a time.
fn of_file<T>(rows: &mut std::iter::Peekable<impl Iterator<Item = rusqlite::Result<(Place, T)>>>, file: &Place) -> rusqlite::Result<Vec<T>> {
    let mut said = Vec::new();
    while let Some(row) = rows.next_if(|row| row.as_ref().map_or(true, |(at, _)| at <= file)) {
        let (at, value) = row?;
        if at == *file {
            said.push(value);
        }
    }
    Ok(said)
}

impl Catalogue {

    /// How many times the rows were told changed (a pass ended, or `changed_outside_pass`): a look that read a lower count has not
    /// seen the change since (RF8).
    /// How many rows were written to what the crates' facts are read from since the start (`count_facts_writes`): a stamp of the
    /// files' facts, which a reader keeping an answer about them keys it by (SCENARIOS-DC1b IS2: Insights).
    pub fn facts_stamp(&self) -> u64 {
        self.facts_written.load(Ordering::Relaxed)
    }

    /// The files present in every folder in use (the Music folder and the Incoming ones, decision 0024 amended
    /// 2026-10-23: a crate draws from every library switched on), newest first, each as its playlist line (`line_of`)
    /// with its folder and what the crates' axes test: genres, year, BPM, AudioMuse's. Kept until what they are read from
    /// or the folders change: reading them means reading every file's tags. Background work's (H2: a job's alone): none kept, it
    /// waits for the job's version. Blocking. A request has no `Job` to hand it, nor to the build:
    ///
    /// ```compile_fail
    /// fn a_request(cat: &cratarr_store::catalogue::Catalogue) {
    ///     let _ = cat.crate_facts();
    /// }
    /// ```
    ///
    /// ```compile_fail
    /// fn a_request_builds(cat: &cratarr_store::catalogue::Catalogue) {
    ///     let _ = cat.build_crate_facts(cratarr_domain::facts_due::Why::ByHand);
    /// }
    /// ```
    ///
    /// Its twin compiles, so the path above is right: a request reads `crate_facts_for_request`.
    ///
    /// ```no_run
    /// fn a_request(cat: &cratarr_store::catalogue::Catalogue) {
    ///     let _ = cat.crate_facts_for_request();
    /// }
    /// ```
    pub fn crate_facts(&self, _job: &cratarr_core::run::job::Job) -> Result<Arc<Vec<cratarr_rules::crates::Facts>>> {
        if let Some(read) = self.facts_unwatched() {
            return read;
        }
        // The crates' watcher builds them (SCENARIOS-S3.1): the last complete version at once, its rebuild begun behind where due.
        if let Some(facts) = self.crate_facts_kept() {
            return Ok(facts);
        }
        // None kept (the start's first, or a rebuild under way with the version before let go): background work waits for the job's
        // version.
        self.wake_facts();
        let mut kept = self.facts.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            if let Some(k) = kept.as_ref() {
                return Ok(k.facts.clone());
            }
            kept = self.facts_built.wait_timeout(kept, Duration::from_secs(5)).unwrap_or_else(|p| p.into_inner()).0;
        }
    }

    /// The facts as a request reads them (SCENARIOS-S3.1, H2): the last complete version at once, its rebuild begun behind where
    /// due; none kept, `FactsPreparing`, never a wait for the job (ruling 5: the job may wait for the whole-library turn that
    /// request holds). Blocking.
    pub fn crate_facts_for_request(&self) -> Result<Arc<Vec<cratarr_rules::crates::Facts>>> {
        if let Some(read) = self.facts_unwatched() {
            return read;
        }
        if let Some(facts) = self.crate_facts_kept() {
            return Ok(facts);
        }
        self.wake_facts();
        Err(FactsPreparing.into())
    }

    /// With no job building them (a test, a tool: no watcher set its hook), a reader that finds them due builds them, as before;
    /// none where a job builds them.
    fn facts_unwatched(&self) -> Option<Result<Arc<Vec<cratarr_rules::crates::Facts>>>> {
        if self.facts_hook.get().is_some() {
            return None;
        }
        Some(match self.facts_due(now()) {
            Ok(Some(why)) => self.build_facts(why),
            Ok(None) => self.facts.lock().unwrap_or_else(|p| p.into_inner()).as_ref().map(|k| k.facts.clone()).ok_or_else(|| anyhow::anyhow!("the crate facts are not built")),
            Err(e) => Err(e),
        })
    }

    /// What the facts are read from as it stands now, as stamps (SCENARIOS-S3.1): its server's among them, none attached answering
    /// `CATALOGUE_UNSERVED` (never stamps of nothing, which would read as changed or as never built).
    fn facts_inputs(&self) -> Result<cratarr_domain::facts_due::Stamps> {
        let served = Some(self.server()?);
        // The library its server attached (`attach_library`): its credits and albums, none where none was attached (a test's).
        let library = self.library.get().and_then(std::sync::Weak::upgrade);
        Ok(cratarr_domain::facts_due::Stamps {
            folders: stamp_of(&self.folders()),
            rules: stamp_of(&self.folder_rules()),
            built: served.as_ref().map_or(0, |s| s.facts_changed_at()),
            marks: served.as_ref().map_or(0, |s| s.userdata().marks_stamp().unwrap_or(0)),
            credited: library.as_ref().map_or(0, |l| l.builds().saturating_sub(l.builds_for_genres())),
            genres: library.as_ref().map_or(0, |l| l.builds_for_genres()),
            by_hand: library.as_ref().map_or(0, |l| l.builds_by_hand()),
            written: self.facts_written.load(Ordering::Relaxed),
            words: served.as_ref().map_or(0, |s| said_stamp(s)),
            // A person's own words: at once (the owner, 2026-12-07), apart from the services' (`said_stamp`, spaced).
            hand_words: served.as_ref().map_or(0, |s| s.userdata().hand_words_stamp().unwrap_or(0)),
        })
    }

    /// Its server, once (G3: what its facts read of it, never a locator): `Serve::attach_catalogue` attaches it.
    pub fn attach_server(&self, server: std::sync::Weak<dyn crate::serve::view::ServeView>) {
        let _ = self.server.set(server);
    }

    /// Tests: `server` attached and held by the catalogue itself, for the test's life (a stand-in: `serve::view::StandInForTests`).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn hold_server_for_tests(&self, server: Arc<dyn crate::serve::view::ServeView>) {
        self.attach_server(Arc::downgrade(&server));
        let _ = self.held.set(server);
    }

    /// Its server, attached and still there; else `CATALOGUE_UNSERVED`.
    fn server(&self) -> Result<Arc<dyn crate::serve::view::ServeView>> {
        self.server.get().and_then(std::sync::Weak::upgrade).ok_or_else(|| anyhow::anyhow!(crate::catalogue::CATALOGUE_UNSERVED))
    }

    /// Whether the facts are due a rebuild at `now`, and why (`domain::facts_due::due`): none built yet, an input changed, or the
    /// catalogue written to and quiet since (SCENARIOS-S3.1, S3.2).
    pub fn facts_due(&self, now: i64) -> Result<Option<cratarr_domain::facts_due::Why>> {
        // Not before its library's first check since it opened: read from a library not yet built, every file's facts would
        // hold none of its credits or release types, and be served until their rebuild (a device's first index with them).
        if self.library.get().and_then(std::sync::Weak::upgrade).is_some_and(|l| !l.checked_once()) {
            return Ok(None);
        }
        let kept = self.facts.lock().unwrap_or_else(|p| p.into_inner()).as_ref().map(|k| k.kept);
        let failed = self.facts_failed.lock().unwrap_or_else(|p| p.into_inner()).as_ref().map(|(f, _)| *f);
        Ok(cratarr_domain::facts_due::due(kept.as_ref(), &self.facts_inputs()?, self.facts_writes.since(), failed.as_ref(), now))
    }

    /// The job's waits before the build just kept (for room, for the whole-library turn), counted in how long it took (issue #12):
    /// what spaces the next build is the whole job's time, never the build's alone.
    pub fn facts_waited(&self, secs: i64) {
        if let Some(kept) = self.facts.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
            kept.kept.took = kept.kept.took.saturating_add(secs.max(0));
        }
    }

    /// What the facts are read from as it stands now, as stamps: the job keeps them beside a build that fails (SCENARIOS-FB FB3).
    pub fn facts_stamps(&self) -> Result<cratarr_domain::facts_due::Stamps> {
        self.facts_inputs()
    }

    /// A build failed at `now`, tried with `stamps`, for `error`: one more in the run, kept with the error's first line (FB2).
    pub fn facts_failed(&self, stamps: Option<cratarr_domain::facts_due::Stamps>, error: &str, now: i64) -> cratarr_domain::facts_due::Failed {
        let mut kept = self.facts_failed.lock().unwrap_or_else(|p| p.into_inner());
        let failed = cratarr_domain::facts_due::failed_again(kept.as_ref().map(|(f, _)| f), stamps, now);
        *kept = Some((failed, error.lines().next().unwrap_or_default().to_string()));
        failed
    }

    /// A build succeeded: the run of failures over (FB4).
    pub fn facts_succeeded(&self) {
        *self.facts_failed.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }

    /// The facts failing to build `FAILING` times in a row or more, as Health says it (FB4); none otherwise.
    pub fn facts_failing(&self) -> Option<cratarr_domain::facts_due::Failing> {
        let kept = self.facts_failed.lock().unwrap_or_else(|p| p.into_inner());
        kept.as_ref()
            .filter(|(f, _)| f.failures >= cratarr_domain::facts_due::FAILING)
            .map(|(f, error)| cratarr_domain::facts_due::Failing { failures: f.failures, since: f.first, error: error.clone() })
    }

    /// The last complete version of the facts, at once, never built here; its rebuild begun behind (the watcher woken) where due.
    /// None: none built yet (a request answers that they are being prepared). SCENARIOS-S3.1.
    pub fn crate_facts_kept(&self) -> Option<Arc<Vec<cratarr_rules::crates::Facts>>> {
        let facts = self.facts.lock().unwrap_or_else(|p| p.into_inner()).as_ref().map(|k| k.facts.clone());
        // Woken only where they are due: a catalogue with no server (`CATALOGUE_UNSERVED`) wakes nothing here; that error
        // surfaces where the facts are asked (`crate_facts`) and in the job's own build (`build_crate_facts`).
        if self.facts_hook.get().is_some() && matches!(self.facts_due(now()), Ok(Some(_))) {
            self.wake_facts();
        }
        facts
    }

    /// The one similarity's core over these facts, where they are the version kept (a2: built with them); none for another version's.
    pub fn crate_core_of(&self, facts: &Arc<Vec<cratarr_rules::crates::Facts>>) -> Option<Arc<cratarr_rules::crates::AlikeCore>> {
        let kept = self.facts.lock().unwrap_or_else(|p| p.into_inner());
        kept.as_ref().filter(|k| Arc::ptr_eq(&k.facts, facts)).map(|k| k.core.clone())
    }

    /// The room the next facts build waits for (the owner 2026-11-29, "one big build at a time"): how far the last one's memory
    /// went above its start; none built yet, none.
    pub fn facts_need_mb(&self) -> u64 {
        self.facts_need_mb.load(Ordering::Relaxed)
    }

    /// Whether a version of the facts is built: what health says (`facts`), from what is kept, no store read.
    pub fn facts_ready(&self) -> bool {
        self.facts.lock().unwrap_or_else(|p| p.into_inner()).is_some()
    }

    /// The watcher's wake (the crates' facts job, SCENARIOS-S3.1), set once at the start: with it, no reader builds the facts.
    pub fn set_facts_hook(&self, wake: Box<dyn Fn() + Send + Sync>) {
        let _ = self.facts_hook.set(wake);
    }

    /// `let_go` told each time a new version of the facts is swapped in, after the version before is dropped: what keeps results
    /// over a version lets go of the one gone, so no cache holds a version's parts after it (its sounds, its layers). One per
    /// `name`: told again under a name it holds, it is kept once.
    pub fn on_facts_swapped(&self, name: &'static str, let_go: Box<dyn Fn() + Send + Sync>) {
        let mut told = self.facts_swapped.lock().unwrap_or_else(|p| p.into_inner());
        if !told.iter().any(|(n, _)| *n == name) {
            told.push((name, let_go));
        }
    }

    /// Each `on_facts_swapped` told, outside the facts' lock (one may read the facts kept).
    fn tell_facts_swapped(&self) {
        let told = self.facts_swapped.lock().unwrap_or_else(|p| p.into_inner());
        for (_, let_go) in told.iter() {
            let_go();
        }
    }

    /// Whether a job builds the facts (the crates' watcher set its hook): a request then reads `crate_facts_kept` and never builds.
    pub fn facts_watched(&self) -> bool {
        self.facts_hook.get().is_some()
    }

    /// Its library's first check ended (`Serve::refresh`): the facts looked at now, so their first build follows at once.
    pub fn library_checked(&self) {
        self.wake_facts();
    }

    fn wake_facts(&self) {
        if let Some(wake) = self.facts_hook.get() {
            wake();
        }
    }

    /// The facts built (the job's, SCENARIOS-S3.1), `why` they were due said in the log with their size; the version before served
    /// to readers until this one is swapped in. One build at a time (`facts_building`): 0.9.7's double read cannot come back, as at
    /// most the kept version and this one are held. Blocking.
    pub fn build_crate_facts(&self, _job: &cratarr_core::run::job::Job, why: cratarr_domain::facts_due::Why) -> Result<Arc<Vec<cratarr_rules::crates::Facts>>> {
        self.build_facts(why)
    }

    /// The facts kept, where the library's genres are all that moved since and no file's Classical with them (`Why::Genres`): what a
    /// build would make again, noted as read with those genres. None where they are to be built.
    fn facts_as_they_stand(&self) -> Result<Option<Arc<Vec<cratarr_rules::crates::Facts>>>> {
        let genres = self.facts_inputs()?.genres;
        let Some(facts) = self.facts.lock().unwrap_or_else(|p| p.into_inner()).as_ref().map(|k| k.facts.clone()) else { return Ok(None) };
        if !self.server()?.classical_stands(&facts)? {
            return Ok(None);
        }
        if let Some(kept) = self.facts.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
            kept.kept.stamps.genres = genres;
        }
        tracing::info!(target: "library", files = facts.len(), "the crate facts stand: of the library only the words' genres moved, and no file's Classical");
        Ok(Some(facts))
    }

    /// `build_crate_facts`' work: the job's, and a reader's where no job builds them (`facts_unwatched`).
    fn build_facts(&self, why: cratarr_domain::facts_due::Why) -> Result<Arc<Vec<cratarr_rules::crates::Facts>>> {
        let _one = self.facts_building.lock().unwrap_or_else(|p| p.into_inner());
        if why == cratarr_domain::facts_due::Why::Genres
            && let Some(facts) = self.facts_as_they_stand()?
        {
            return Ok(facts);
        }
        let began = std::time::Instant::now();
        // Its memory part by part (S4.0 by phase, the owner 2026-11-29): said with its size at the end.
        let mut steps = cratarr_core::memwatch::Steps::begin();
        // What they are built from, read first: a write while they are built counts toward the next build.
        let inputs = self.facts_inputs()?;
        self.facts_writes.cleared();
        // (b): the version before let go first, so only one is ever held; readers answer "being prepared" until this one is in.
        if !HOLD_OLD_WHILE_BUILDING {
            let old = self.facts.lock().unwrap_or_else(|p| p.into_inner()).take();
            drop(old);
            self.tell_facts_swapped();
        }
        let served = Some(self.server()?);
        let folders = self.folders();
        let rules = self.folder_rules();
        // The library its server attached (`attach_library`): its credits and albums, none where none was attached (a test's).
        let library = self.library.get().and_then(std::sync::Weak::upgrade);
        // Beside the catalogue, not under its one lock: a play starting and every writer would wait out the whole read.
        let reader = self.reader()?;
        let shared = tracks_of_several(&reader)?;
        // Asked first, as nothing here may wait on the library with the catalogue held.
        let mut several: HashMap<i64, Option<Place>> = shared.iter().map(|t| (*t, None)).collect();
        if let Some(s) = served.as_ref().filter(|_| !shared.is_empty()) {
            let songs: Vec<String> = shared.iter().map(|t| cratarr_rules::ids::song(*t)).collect();
            for (song, place) in s.library().song_places(&songs)? {
                if let Some(t) = cratarr_rules::ids::track_of(&song) {
                    several.insert(t, Some(place));
                }
            }
        }
        steps.at("places");
        let mut facts = Self::read_crate_facts(&reader, &folders, &rules, &several)?;
        drop(reader);
        steps.at("read");
        // One year, the record's (SIM.21): what similarity, a crate's year and Radio's era read.
        if let Some(s) = &served {
            match s.library().song_years() {
                Ok(years) => Self::with_record_years(&mut facts, &years),
                Err(e) => tracing::warn!("crates: the records' years not read: {e:#}"),
            }
        }
        // Each track's own title and its record's, as served (issue #5: the crates' title axes).
        Self::titles_served(&mut facts, served.as_deref());
        steps.at("years");
        // Its credited artists, the catalogue's credit by id as the library serves it (NAMES.11, NAMES.17, CRED.26; DC3a 3a-3).
        if let Some(l) = &library {
            match l.song_credits() {
                Ok(credits) => Self::with_credits(&mut facts, &credits),
                Err(e) => tracing::warn!("crates: the tracks' credits not read: {e:#}"),
            }
        }
        steps.at("credits");
        if let Some(s) = &served
            && let Ok(types) = s.library().song_release_types()
        {
            for f in &mut facts {
                if let Some(t) = f.track.and_then(|t| types.get(&cratarr_rules::ids::song(t))) {
                    f.release_types = cratarr_rules::crates::word_list(t);
                }
            }
        }
        // And Classical where its album is one (0.10): a Type value of every list and crate.
        if let Some(s) = &served
            && let Err(e) = s.add_classical(&mut facts)
        {
            tracing::warn!("crates: Classical not read: {e:#}");
        }
        steps.at("types and classical");
        // Each song's album, its own server's library's (`attach_library`, as its credits: 3a-3), else the server's.
        let albums = match &library {
            Some(l) => l.song_album_map().inspect_err(|e| tracing::warn!("crates: the albums not read: {e:#}")).ok(),
            None => None,
        };
        steps.at("albums");
        if let (Some(s), Some(albums)) = (&served, &albums) {
            // Each file with its record's words and its own, from the one store (decision 0097): every source.
            if let Err(e) = s.add_words(albums, &mut facts) {
                tracing::warn!("crates: the words not read: {e:#}");
            }
        }
        steps.at("words");
        if let Some(albums) = &albums {
            // And with its album's id (0.11, quick crates: the Album axis, an album seed; an Out entry kept as its own list, NAMES.17),
            // one copy for all its tracks; its labels Discogs' for its album where its tags name none, as kept (never asked for here).
            let labels = match served.as_ref().map(|s| s.kept_labels()) {
                Some(Ok(labels)) => labels,
                Some(Err(e)) => {
                    tracing::warn!("crates: the labels not read: {e:#}");
                    Default::default()
                }
                None => Default::default(),
            };
            // Its record's labels by id (LBL.7, UPG.10): what a label's Out and "Label is" kept by id match, as the device's index says.
            let tied = self.labels_by_record().inspect_err(|e| tracing::warn!("crates: the records' labels not read: {e:#}")).unwrap_or_default();
            let mut shared: HashMap<&str, Arc<str>> = HashMap::new();
            for f in &mut facts {
                let Some(album) = f.track.and_then(|t| albums.get(&cratarr_rules::ids::song(t))) else { continue };
                f.album = Some(shared.entry(album.as_str()).or_insert_with(|| Arc::from(album.as_str())).clone());
                if let Some(of) = cratarr_library::ids::record_number(album).and_then(|r| tied.get(&r)) {
                    f.label_ids = of.iter().map(|l| cratarr_library::ids::label(*l).into()).collect();
                }
                if f.labels.is_empty()
                    && let Some(l) = labels.get(album)
                {
                    f.labels = cratarr_rules::crates::word_list(l);
                }
            }
        }
        steps.at("labels");
        // Each file's facts copied to their exact size, one at a time, the grown copy let go (S4.9: they keep ~150 MB for the 82
        // they say; a list grown by pushes keeps room for more). Said as its own step, so the harness shows what it gives back.
        // The list too: collected by pushes it doubled (0.19 memory, stage C: 65,536 places for 36,066 files, ~18 MB empty).
        facts.shrink_to_fit();
        // Each word one copy the files point at (0.19 memory, stage C: ~60 MB of the same words copied per file); after the
        // words' step, which sets them last.
        cratarr_rules::crates::share_words(&mut facts);
        for f in facts.iter_mut() {
            *f = f.clone();
        }
        cratarr_core::memwatch::give_back();
        steps.at("exact");
        let facts = Arc::new(facts);
        // Their core with them (a2): readers get both of the version before until both of this one are in.
        let core = Arc::new(cratarr_rules::crates::AlikeCore::of(&facts, &HashMap::new()));
        cratarr_core::memwatch::kept("alike", core.bytes() as u64);
        steps.at("core");
        let old = self.facts.lock().unwrap_or_else(|p| p.into_inner()).replace(KeptFacts { kept: cratarr_domain::facts_due::Kept { stamps: inputs, at: now(), took: began.elapsed().as_secs() as i64 }, facts: facts.clone(), core: core.clone() });
        // Who still holds the version before as it goes (S4.0): none, and what stays resident after is the allocator's.
        let old_held = old.as_ref().map_or(0, |k| Arc::strong_count(&k.facts) - 1);
        drop(old);
        // What keeps results over the version before lets go of it now (its layers, the radio's index), not at its next ask.
        self.tell_facts_swapped();
        self.facts_built.notify_all();
        steps.at("swapped");
        // What the build and the version before let go, handed back (the allocator keeps it otherwise: S4.0, 2026-11-29).
        cratarr_core::memwatch::give_back();
        steps.at("given back");
        self.facts_need_mb.store(steps.grew_mb(), Ordering::Relaxed);
        let (files, ms, mb, alike_mb) = (facts.len(), began.elapsed().as_millis() as u64, facts_megabytes(&facts), core.bytes() / (1 << 20));
        tracing::info!(target: "library", files, ms, why = why.word(), facts_mb = mb, alike_mb, old_held, memory = %steps.line(), "crate facts built");
        // Its size in the memory's minute line (S0.2, SCENARIOS-S4 S4.0).
        cratarr_core::memwatch::kept("crate facts", mb << 20);
        Ok(facts)
    }

    /// The library its server builds from it, once: what the crates' facts read each track's credited artists from (`crate_facts`).
    pub fn attach_library(&self, library: &Arc<crate::serve::library::Library>) {
        let _ = self.library.set(Arc::downgrade(library));
    }

    /// Each file's credited artists its song's, as the library serves them (`song_credits`, by song): each artist's id and one name,
    /// main and featured, in order, each once. A file of a song the library has not built credits no one yet.
    pub fn with_credits(facts: &mut [cratarr_rules::crates::Facts], credits: &HashMap<String, Vec<(String, String)>>) {
        for f in facts {
            let Some(of) = f.track.and_then(|t| credits.get(&cratarr_rules::ids::song(t))) else { continue };
            let (mut ids, mut names): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
            for (id, name) in of {
                if !ids.contains(id) {
                    ids.push(id.clone());
                    names.push(name.clone());
                }
            }
            (f.credits, f.credit_names) = (cratarr_rules::crates::word_list(&ids), cratarr_rules::crates::word_list(&names));
        }
    }

    /// The titles as `served` reads them, into the facts (`with_titles`); a read that fails leaves them without and is logged.
    fn titles_served(facts: &mut [cratarr_rules::crates::Facts], served: Option<&dyn crate::serve::view::ServeView>) {
        let Some(s) = served else { return };
        match s.library().song_titles() {
            Ok(titles) => Self::with_titles(facts, &titles),
            Err(e) => tracing::warn!("crates: the titles not read: {e:#}"),
        }
    }

    /// Each file's own title and its record's (`song_titles`, by song; issue #5), the record's one copy shared by its tracks. A file
    /// of a song the library has not built has neither.
    pub fn with_titles(facts: &mut [cratarr_rules::crates::Facts], titles: &HashMap<String, (String, String)>) {
        let mut records: HashMap<&str, Arc<str>> = HashMap::new();
        for f in facts {
            let Some((title, record)) = f.track.and_then(|t| titles.get(&cratarr_rules::ids::song(t))) else { continue };
            f.title = Some(Arc::from(title.as_str()));
            f.record_title = Some(records.entry(record.as_str()).or_insert_with(|| Arc::from(record.as_str())).clone());
        }
    }

    /// Each file's year its record's, as the library resolves it (`song_years`, by song): one year for similarity, a crate's year
    /// and Radio's era (SIM.21, T-SIM-17). A file of a song the library has no year for keeps its own.
    pub fn with_record_years(facts: &mut [cratarr_rules::crates::Facts], years: &HashMap<String, u32>) {
        for f in facts {
            if let Some(&y) = f.track.and_then(|t| years.get(&cratarr_rules::ids::song(t))) {
                f.year = Some(f64::from(y));
            }
        }
    }

    /// One `Facts` a track: `several` holds each track with more than one file present, by the place its row copy has in the
    /// library (none: the first by folder). The other files lend their lines and folders and are read no further, so a
    /// second copy costs no memory here: this read is what the 768 MB limit is tightest on.
    pub(crate) fn read_crate_facts(db: &Connection, folders: &InUse, rules: &FolderRules, several: &HashMap<i64, Option<Place>>) -> Result<Vec<cratarr_rules::crates::Facts>> {
        // The files of the tracks that have several, with their lines.
        let mut copies: HashMap<i64, Vec<(Place, String)>> = HashMap::new();
        if !several.is_empty() {
            let mut st = db.prepare(&format!("SELECT folder, rel, track FROM files WHERE track IS NOT NULL AND {PRESENT}"))?;
            let mut rows = st.query([])?;
            while let Some(r) = rows.next()? {
                let track: i64 = r.get(2)?;
                if !several.contains_key(&track) {
                    continue;
                }
                let place: Place = (r.get(0)?, r.get(1)?);
                if let Some(line) = line_in(folders, FolderKey::of_row(place.0), &place.1) {
                    copies.entry(track).or_default().push((place, line));
                }
            }
        }
        // What each such track's `Facts` takes from its other files, and those files, left out of every read below.
        let mut lent: HashMap<i64, (Vec<String>, Vec<i64>)> = HashMap::new();
        let mut left: HashSet<Place> = HashSet::new();
        for (track, mut held) in copies {
            held.sort();
            let row = several.get(&track).and_then(Option::as_ref).and_then(|p| held.iter().position(|(h, _)| h == p)).unwrap_or(0);
            let ((row_place, _), mut lines, mut in_folders) = (held.remove(row), Vec::new(), Vec::new());
            in_folders.push(row_place.0);
            for (place, line) in held {
                lines.push(line);
                if !in_folders.contains(&place.0) {
                    in_folders.push(place.0);
                }
                left.insert(place);
            }
            lent.insert(track, (lines, in_folders));
        }
        // Everything below is read by path, as the files are, a file's rows at a time (`of_file`): every file's at once were 60 MB
        // beside the facts themselves (2026-12-24).
        // The key its tags say (ID3v2 TKEY, Vorbis INITIALKEY or KEY).
        let mut st = db.prepare("SELECT folder, rel, value FROM tags WHERE folder >= 0 AND raw IN ('TKEY', 'INITIALKEY', 'KEY') ORDER BY folder, rel, n")?;
        let mut tag_keys = st.query_map([], |r| Ok((place_at(r)?, r.get::<_, String>(2)?)))?.peekable();
        // Its labels (0.11, quick crates): Vorbis LABEL or ORGANIZATION and MP4's LABEL (read as "label"), ID3v2 TPUB and
        // Vorbis PUBLISHER (lofty reads those as the publisher: kept by their raw keys). Every tag is kept, so no file
        // needs reading again for them.
        let mut st = db.prepare("SELECT folder, rel, value FROM tags WHERE folder >= 0 AND (name = 'label' OR raw IN ('TPUB', 'PUBLISHER')) ORDER BY folder, rel, n")?;
        let mut tag_labels = st.query_map([], |r| Ok((place_at(r)?, r.get::<_, String>(2)?)))?.peekable();
        let mut st = db.prepare(
            "SELECT folder, rel, name, value FROM tags WHERE folder >= 0 AND name IN ('genre', 'date', 'originaldate', 'bpm', 'artist', 'albumartist', 'mood', 'style', 'grouping') ORDER BY folder, rel, n",
        )?;
        let mut words = st.query_map([], |r| Ok((place_at(r)?, (r.get::<_, String>(2)?, r.get::<_, String>(3)?))))?.peekable();
        // The tempo where the file has no BPM tag: its analysis' when sure enough (decision 0035), while the file is as
        // it was then. The tag comes first. With it, four on the floor (0.15), measured in the same analysis.
        let mut st = db.prepare(
            "SELECT a.folder, a.rel, a.bpm, a.four FROM analysis a JOIN files f ON f.folder = a.folder AND f.rel = a.rel
             WHERE a.folder >= 0 AND (a.bpm IS NOT NULL OR a.four IS NOT NULL) AND a.size = f.size AND a.mtime = f.mtime
               AND (a.complete IS NULL OR a.complete != 0) ORDER BY a.folder, a.rel",
        )?;
        let mut analysed = st.query_map([], |r| Ok((place_at(r)?, (r.get::<_, Option<f64>>(2)?, r.get::<_, Option<f64>>(3)?))))?.peekable();
        // The time signature, where Beat this! heard the file as it is and was sure enough of one (0.15).
        let mut st = db.prepare(
            "SELECT b.folder, b.rel, b.meter FROM beat_this b JOIN files f ON f.folder = b.folder AND f.rel = b.rel
             WHERE b.folder >= 0 AND b.meter > 0 AND b.size = f.size AND b.mtime = f.mtime ORDER BY b.folder, b.rel",
        )?;
        let mut meters = st.query_map([], |r| Ok((place_at(r)?, r.get::<_, i64>(2)?.clamp(0, 255) as u8)))?.peekable();
        // AudioMuse's (decision 0054), where it heard the track: energy, style tags, CLAP's moods. By track: every file of
        // it is the one sound, and a track of two files must not weigh double in what stands out below.
        type Muse = (Option<f64>, Option<String>, Option<String>, Option<Vec<u8>>, Option<String>);
        let mut muse = db.prepare("SELECT energy, style, moods, embedding, key FROM audiomuse WHERE track = ?1")?;
        // A mood a file has: one that stands out against the library's (the owner, 2026-10-23: CLAP scores every mood
        // between about 0.5 and 0.65, so a fixed 0.3 gave every heard file all five, every mood pill the same count).
        let mut st = db.prepare(&format!("SELECT a.moods FROM audiomuse a WHERE EXISTS (SELECT 1 FROM files f WHERE f.track = a.track AND {PRESENT_F})"))?;
        let scores = st.query_map([], |r| Ok(crate::app::audiomuse::mood_scores(r.get_ref(0)?.as_str_or_null()?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let stand_out = crate::app::audiomuse::stand_out(scores.into_iter().flatten());
        // Every file present, with its track (the one similarity finds a file by it, heard or not), its length and its format and
        // bitrate (the crates' Length and Quality).
        type File = (Place, (Option<i64>, Option<i64>, Option<i64>, Option<String>, Option<i64>));
        let mut st = db.prepare(&format!(
            "SELECT folder, rel, tracks.born, files.track, files.duration_ms, files.format, files.bitrate
             FROM files LEFT JOIN tracks ON tracks.id = files.track WHERE {PRESENT} ORDER BY folder, rel"
        ))?;
        let files = st.query_map([], |r| Ok((place_at(r)?, (r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))))?;
        let mut one_copies = HashSet::new();
        let mut facts = files
            .map(|file| {
                let (place, (born, file_track, duration_ms, format, bitrate)): File = file?;
                if left.contains(&place) {
                    return Ok(None);
                }
                // A file no line can name (in a folder there is no way to from Music) is in no crate.
                let Some(line) = line_in(folders, FolderKey::of_row(place.0), &place.1) else { return Ok(None) };
                let tags = of_file(&mut words, &place)?;
                let first: BTreeMap<&str, &str> =
                    tags.iter().rev().map(|(n, v)| (n.as_str(), v.as_str())).collect::<BTreeMap<_, _>>();
                let (mut genres, mut artists): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
                // The file's genres, moods, styles and grouping (0.9.7, the library's words), each value split by the one
                // split, by its library's encoding (GEN.5: the four fields alike, the owner's exceptions first).
                let encoding = rules.encoding(FolderKey::of_row(place.0));
                let (mut file_moods, mut file_styles, mut file_tags): (Vec<String>, Vec<String>, Vec<String>) = (Vec::new(), Vec::new(), Vec::new());
                for (n, v) in &tags {
                    let (into, parts): (&mut Vec<String>, Vec<String>) = match n.as_str() {
                        "genre" => (&mut genres, encoding.words(v)),
                        // A compilation's album artist is no artist (as the radio has it); a site's stamp none either (WM.2).
                        "artist" | "albumartist" if !cratarr_rules::crates::various(v) => (&mut artists, fact_value(n, v).into_iter().collect()),
                        "mood" => (&mut file_moods, encoding.words(v)),
                        "style" => (&mut file_styles, encoding.words(v)),
                        "grouping" => (&mut file_tags, encoding.words(v)),
                        _ => continue,
                    };
                    for p in parts.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
                        if !into.iter().any(|g| g.eq_ignore_ascii_case(p)) {
                            into.push(p.to_string());
                        }
                    }
                }
                let (mut energy, mut danceability, mut moods, mut styles, mut sound, mut clap_moods, mut muse_key) = (None, None, Vec::new(), Vec::new(), None, None, None);
                let mut heard: Vec<(String, f32)> = Vec::new();
                let said: Option<Muse> = muse.query_row([file_track], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).optional()?;
                if let Some((e, style, clap, embedding, k)) = said {
                    muse_key = k;
                    // Its "sounds like" (decision 0054), of unit length: what a Sounds like condition compares. Made so
                    // twice: `similarity::Library` shares this vector now, and made so again what it was handed when it
                    // kept a copy. Once alone is a last bit off in most vectors, and a near tie would fall the other way.
                    let v: Vec<f32> = embedding.unwrap_or_default().chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
                    sound = cratarr_rules::similarity::mean_sound(&[&v]).and_then(|v| cratarr_rules::similarity::mean_sound(&[&v])).map(std::sync::Arc::from);
                    // Every mood's score, for a list's profile; none until CLAP heard the file (all 0).
                    clap_moods = crate::app::audiomuse::mood_scores(clap.as_deref());
                    moods = crate::app::audiomuse::moods_of(clap_moods, &stand_out).into_iter().map(|(m, _)| m.to_string()).collect();
                    let d = crate::app::audiomuse::danceability(&AudioMuseRow { moods: clap, ..AudioMuseRow::default() });
                    energy = e.map(|e| (e * 100.0).round());
                    danceability = d.map(|d| (d * 100.0).round());
                    // Its top styles with their scores (GEN.26): a record's AudioMuse word rises by its average score.
                    heard = crate::app::audiomuse::weighted(style.as_deref()).into_iter().take(crate::app::audiomuse::STYLES).map(|(n, s)| (n, s as f32)).collect();
                    styles = heard.iter().map(|(n, _)| n.clone()).collect();
                }
                // The files' STYLE and MOOD words apart from AudioMuse's, and AudioMuse's with their scores: the words' store
                // sorts and weighs them (decision 0097).
                let read_words = (!file_styles.is_empty() || !file_moods.is_empty() || !heard.is_empty())
                    .then(|| Box::new(cratarr_rules::crates::ReadWords { style: file_styles, mood: file_moods, heard }));
                // Its credited artists are the catalogue's, by id, set from the library's credits (`with_credits`); its tags' artists
                // list stays its own (a list's profile).
                let (credits, credit_names) = (Vec::new(), Vec::new());
                let (lines, in_folders) = file_track.and_then(|t| lent.remove(&t)).unwrap_or_else(|| (Vec::new(), vec![place.0]));
                let (tempo, four) = of_file(&mut analysed, &place)?.pop().unwrap_or_default();
                let mut into: Vec<String> = Vec::new();
                for l in of_file(&mut tag_labels, &place)?.iter().flat_map(|said| cratarr_rules::crates::labels_of(said)) {
                    if !into.iter().any(|x| x.eq_ignore_ascii_case(&l)) {
                        into.push(l);
                    }
                }
                let mut f = cratarr_rules::crates::Facts {
                    year: cratarr_rules::crates::year_of(&first),
                    bpm: first.get("bpm").and_then(|b| cratarr_rules::crates::bpm_of(b)).or_else(|| tempo.map(f64::round)),
                    four: four.map(|f| f as f32),
                    meter: of_file(&mut meters, &place)?.pop().map(cratarr_media::analysis::rhythm::meter_name),
                    genres: cratarr_rules::crates::word_list(&genres),
                    rel: line,
                    lines,
                    folders: in_folders,
                    born,
                    energy,
                    danceability,
                    moods: cratarr_rules::crates::word_list(&moods),
                    styles: cratarr_rules::crates::word_list(&styles),
                    track: file_track,
                    sound,
                    credits,
                    credit_names,
                    artists: cratarr_rules::crates::word_list(&artists),
                    clap_moods,
                    length: duration_ms.filter(|d| *d > 0).map(|d| d as f64 / 1000.0),
                    quality: cratarr_rules::crates::quality_of(format.as_deref(), bitrate),
                    // The key the tags say, else AudioMuse's; as one spelling ("D minor").
                    key: of_file(&mut tag_keys, &place)?.into_iter().next().and_then(|k| cratarr_rules::crates::key_name(&k)).or_else(|| muse_key.and_then(|k| cratarr_rules::crates::key_name(&k))),
                    release_types: Vec::new(),
                    tags: cratarr_rules::crates::word_list(&file_tags),
                    album: None,
                    labels: cratarr_rules::crates::word_list(&into),
                    // Its record's (LBL.7), as the albums are read below.
                    label_ids: Vec::new(),
                    read_words,
                    // Its record's title and its own, as served (issue #5), set below.
                    record_title: None,
                    title: None,
                };
                point_at_one_copy(&mut f, &mut one_copies);
                Ok(Some(f))
            })
            .filter_map(Result::transpose)
            .collect::<Result<Vec<_>>>()?;
        // Newest first, a day's by path.
        facts.sort_by_key(|f| std::cmp::Reverse(f.born));
        Ok(facts)
    }

    /// Whether a track in use has no record yet, or is back from retirement and not yet held against its album: only then,
    /// or with a stray in an album (`AlbumCopy::split`), is [`Self::assign_records`] worth its reading. Blocking.
    /// On a reader (S4.12: on the writer it held every write up to 40 s in the gate).
    pub fn records_unsettled(&self) -> bool {
        self.reader()
            .ok()
            .and_then(|db| db.prepare_cached("SELECT 1 FROM tracks WHERE (record IS NULL OR back IS NOT NULL) AND retired_at IS NULL LIMIT 1").and_then(|mut st| st.exists([])).ok())
            .unwrap_or(false)
    }

    /// `records_unsettled` of the tracks a present file holds (S4.14): what a build where it changed must leave to a whole
    /// build. A track no file holds any more is no copy's, so no build gives it a record: production's catalogue keeps 57 such,
    /// and with them `records_unsettled` is always so, and no build would be made from the marks. On a reader. Blocking.
    pub fn records_unsettled_held(&self) -> bool {
        self.reader()
            .ok()
            .and_then(|db| {
                db.prepare_cached(&format!(
                    "SELECT 1 FROM tracks t WHERE (t.record IS NULL OR t.back IS NOT NULL) AND t.retired_at IS NULL
                       AND EXISTS (SELECT 1 FROM files f WHERE f.track = t.id AND {PRESENT_F}) LIMIT 1"
                ))
                .and_then(|mut st| st.exists([]))
                .ok()
            })
            .unwrap_or(true)
    }

    /// Give these albums their records (0100, docs/explanation/records-and-copies.md), every album there is. An album is the record
    /// more than half of its tracks hold, or the one nothing else holds ([`Held::vote`]), where it holds the same tracks as
    /// the largest album that says so; else it is held against the others as a new one is: a copy of the record it is the
    /// same as (`identity::same_record`), or a record of its own. A new track joins its album's record. A track keeps its
    /// record for life, unless its only file now sits in another record's album, where it moves: a retired id handed to a
    /// file of a best-of must not take that album with it.
    ///
    /// A copy takes the record's tracks (0101), place by place: its files go to the record's track, and the id they held
    /// retires for good, with what it became in `track_moved`, for what names it to follow (`Serve::built_now`). Copies of
    /// one record always hold the same tracks (Q8, the owner): one that no longer can leaves the record to the first by kind,
    /// then the largest (CR18), and takes tracks of its own, as what points at them stays with the record. What each album's
    /// files name at MusicBrainz becomes its record's `files` references (`records::files_references`), and whom and which labels
    /// they credit its `record_artists` and `record_labels` (`records::record_credits`). The tracks given a
    /// record, taken or let go of. Blocking.
    pub fn assign_records(&self, albums: &[AlbumCopy]) -> Result<usize> {
        Ok(self.assign_records_own(albums)?.0)
    }

    /// `assign_records`, and what it did to the print (a build's: a copy's tracks taken move the files' part, a holder's artist
    /// reference the ids').
    pub fn assign_records_own(&self, albums: &[AlbumCopy]) -> Result<(usize, OwnWrite)> {
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let (given, apart, own) = self.store.write_blocking(|tx| {
            let before = served_fingerprint(tx)?;
            let read_half_way = self.read_half_way.swap(false, Ordering::SeqCst);
            let (given, records) = Self::assign(tx, albums, now(), read_half_way || self.copies_are_moving())?;
            records::files_references(tx, albums, &records, now())?;
            let apart = records::record_credits(tx, albums, &records, now())?;
            records::record_places(tx, albums, &records)?;
            Ok((given, apart, OwnWrite { before, after: served_fingerprint(tx)? }))
        })?;
        said_apart(&apart);
        Ok((given, own))
    }

    /// What these albums' files name and credit, kept for the records their tracks hold (`records::files_references`,
    /// `records::record_credits`), where no album needed a record (`assign_records` did not run): a retag shows at the next
    /// build. A library as it was writes nothing. Blocking.
    pub fn keep_files_names(&self, albums: &[AlbumCopy]) -> Result<()> {
        self.keep_files_names_own(albums).map(|_| ())
    }

    /// `keep_files_names`, and what it did to the print (a holder's artist reference moves the ids' part).
    pub fn keep_files_names_own(&self, albums: &[AlbumCopy]) -> Result<OwnWrite> {
        // SE1 by type: its transaction a `write_blocking`; what follows its commit follows it, as before.
        let (apart, own) = self.store.write_blocking(|tx| {
            let before = served_fingerprint(tx)?;
            let records = {
                let mut st = tx.prepare_cached("SELECT record FROM tracks WHERE id = ?1")?;
                let mut records = Vec::with_capacity(albums.len());
                for a in albums {
                    let mut of = None;
                    for (track, ..) in &a.tracks {
                        if let Some(record) = st.query_row([track], |r| r.get::<_, Option<i64>>(0)).optional()?.flatten() {
                            of = Some(record);
                            break;
                        }
                    }
                    records.push(of);
                }
                records
            };
            records::files_references(tx, albums, &records, now())?;
            let apart = records::record_credits(tx, albums, &records, now())?;
            records::record_places(tx, albums, &records)?;
            Ok((apart, OwnWrite { before, after: served_fingerprint(tx)? }))
        })?;
        said_apart(&apart);
        Ok(own)
    }

    /// The type each record's album was built with (RF1, `Library::record_types`), kept on its record (`records.typed`): what the had
    /// rule classes a had record by (`records::classes_of`), its type set by hand and an incomplete album's whole release with it.
    /// Only a type that changed is written; a row of an artist's list joined to the record by its names alone whose kind the new type
    /// contradicts is given back its own record (F2.9-hand, the owner: "Your hand wins", `records::give_back_joins_in`). How many
    /// changed. Blocking.
    pub fn keep_types(&self, types: &[(i64, String)]) -> Result<usize> {
        // SE2: the records' tables written here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        self.store.write_blocking(|tx| {
            let mut changed = 0;
            {
                let mut st = tx.prepare_cached("UPDATE records SET typed = ?2 WHERE id = ?1 AND typed IS NOT ?2")?;
                for (record, kind) in types {
                    let typed = st.execute(params![record, kind])?;
                    if typed > 0 {
                        records::give_back_joins_in(tx, *record, kind, now())?;
                    }
                    changed += typed;
                }
            }
            Ok(changed)
        })
    }

    /// A build is about to read the albums it gives [`Self::assign_records`]: what it reads half way is no better for the
    /// action ending before it gets there, and a read takes seconds.
    pub fn reading_albums(&self) {
        self.read_half_way.store(self.copies_are_moving(), Ordering::SeqCst);
    }

    /// What a few folders' albums can settle alone: a track with no record takes the one its album's tracks say. Nothing
    /// is born and nothing moves, as both need every album there is: a new folder held against a few would be a record
    /// of its own for life. The next [`Self::assign_records`] does the rest. The tracks given a record. Blocking.
    pub fn join_records(&self, albums: &[AlbumCopy]) -> Result<usize> {
        self.store.owned::<cratarr_catalogue::Mark>().write_blocking(|tx| {
            let held = Held::read(tx)?;
            let mut given = 0;
            {
                let mut join = tx.prepare_cached("UPDATE tracks SET record = ?2, disc = ?3, number = ?4 WHERE id = ?1 AND record IS NULL")?;
                for (a, record) in albums.iter().filter_map(|a| Some((a, held.vote(a)?))) {
                    for (track, disc, number) in &a.tracks {
                        given += join.execute(params![track, record, disc, number])?;
                    }
                }
            }
            Ok(given)
        })
    }

    /// A copy's audio files (catalogue folder `folder`, under `dir`; all of it where `dir` is empty), present, each with its track
    /// and its numbers as its tags give them (S.1, T5). On a reader where there is one. Blocking.
    pub fn numbers_under(&self, folder: FolderKey, dir: &str) -> Result<Vec<(Option<i64>, identity::FileNumbers)>> {
        let prefix = if dir.is_empty() { String::new() } else { format!("{}/", dir.trim_end_matches('/')) };
        let read = |db: &Connection| -> Result<Vec<(Option<i64>, identity::FileNumbers)>> {
            let tag = |name: &str| format!("(SELECT t.value FROM tags t WHERE t.folder = f.folder AND t.rel = f.rel AND t.name = '{name}' ORDER BY t.n LIMIT 1)");
            let sql = format!(
                "SELECT f.track, {}, {}, {} FROM files f WHERE {PRESENT_F} AND f.folder = ?1 AND f.track IS NOT NULL AND substr(f.rel, 1, ?2) = ?3 ORDER BY f.rel",
                tag("tracknumber"),
                tag("totaltracks"),
                tag("discnumber")
            );
            let mut st = db.prepare_cached(&sql)?;
            let rows = st.query_map(params![folder.number(), prefix.chars().count() as i64, prefix], |r| {
                let (n, t, d): (Option<String>, Option<String>, Option<String>) = (r.get(1)?, r.get(2)?, r.get(3)?);
                Ok((r.get(0)?, identity::FileNumbers::of(n.as_deref(), t.as_deref(), d.as_deref())))
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        };
        read(&*self.reader()?)
    }
}
