//! The conversion queue (decision 0013): an album with hi-res files waits here while they are converted to its target's
//! quality limit (decision 0096's amendment), one album and one file at a time (the NAS stays free for the media
//! server), then Keep or Replace runs on it.
//!
//! Each file is converted into `<Incoming folder>/.cratarr-convert/<album>/…`. When all are done, one plan of moves
//! puts the originals in the trash and the converted files in their place; then the action runs, its event carrying
//! what was converted, so Undo puts the originals back. A failure puts them back at once.
//!
//! Safe to interrupt: the jobs are kept in the data folder; a restart finishes each where it was (a converted file is
//! not converted again, the swap repeats safely, an intended action is finished or forgotten by the journal).

use cratarr_domain::ids::FolderKey;
use cratarr_domain::ids::AccountId;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{IncomingDir, IncomingService, KeepResult, Located};
use cratarr_base::app::library::epoch_now;
use cratarr_media::convert::STAGING_DIR;
use cratarr_store::{journal::Converted, journal::EventId};
use cratarr_gate::moves::Step;
use cratarr_gate::turn::Turn;

/// How long a finished job is kept, for the page to say how it went.
const KEEP_FINISHED_SECS: i64 = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(rename = "JobAction"))]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Keep,
    Replace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(rename = "ConversionState"))]
#[serde(rename_all = "snake_case")]
pub enum State {
    Waiting,
    Converting,
    Done,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Job {
    id: u64,
    source: String,
    album: cratarr_store::source::Album,
    folder: FolderKey,
    dir: String,
    release_group: Option<String>,
    action: Action,
    year: Option<String>,
    /// The music files to convert, inside the album folder.
    files: Vec<String>,
    /// The quality limit they are converted to: the target library's; jobs from before the limit were to CD.
    #[serde(default = "cd")]
    limit: cratarr_media::convert::Limit,
    /// How many are converted.
    done: usize,
    /// How far the one being converted is, 0 to 1 (not written down: it starts again from the file's beginning).
    #[serde(skip)]
    part: f32,
    state: State,
    /// The album's new folder, as planned when it was queued.
    to: String,
    /// The catalogue folder it moves into (decision 0034); jobs from before moves were into Music (0).
    #[serde(default)]
    target: i64,
    /// The swap's trash stamp, set before the swap (so a repeat uses the same paths).
    swap: Option<i64>,
    /// The action's event, set as soon as it is intended.
    event: Option<EventId>,
    undo: Option<String>,
    why: Option<String>,
    finished: Option<i64>,
    /// Who queued it (decision 0051): the journal says who changed the library.
    #[serde(default)]
    by: Option<String>,
    /// The library it moves into, as the pages key libraries (`source/library`): a job of a library switched off is
    /// not counted where those switched on are (the owner, 2026-11-02).
    #[serde(default)]
    library: Option<String>,
    /// Waiting for its library's layout to be learnt (PL1): passed over until it is known (`wake_queue`), its words in `why`.
    #[serde(default)]
    learning: bool,
}

/// A job as the page sees it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export, rename = "Job"))]
pub struct JobView {
    pub id: u64,
    pub source: String,
    pub album_id: String,
    pub title: String,
    pub action: Action,
    pub state: State,
    pub done: usize,
    /// How far the file being converted is, 0 to 1.
    pub part: f32,
    pub total: usize,
    /// The album's folder in Music.
    pub folder: String,
    /// The library it moves into (`source/library`), where known.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub library: Option<String>,
    /// The library it comes from: which of a record's copies this is.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub from: Option<String>,
    /// Its catalogue folder and its folder there, which tell two folders of one library apart. Not the page's.
    #[serde(skip)]
    pub place: (i64, String),
    /// Once done: pass to undo.
    pub undo: Option<String>,
    /// Once failed: why.
    pub why: Option<String>,
    /// Who queued it (G8): the account; none for one the server queued. A user is sent their own alone (`incoming::shown_jobs`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub by: Option<String>,
}

impl JobView {
    /// Whether it is yet to finish.
    pub fn at_work(&self) -> bool {
        matches!(self.state, State::Waiting | State::Converting)
    }

    /// A Keep of this copy being converted, for what reads the queue.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn converting(id: u64, source: &str, album: &str, from: &str, folder: FolderKey, dir: &str) -> Self {
        JobView {
            id,
            source: source.into(),
            album_id: album.into(),
            title: album.into(),
            action: Action::Keep,
            state: State::Converting,
            done: 0,
            part: 0.0,
            total: 1,
            folder: dir.into(),
            library: None,
            from: Some(from.into()),
            place: (folder.number(), dir.into()),
            undo: None,
            why: None,
            by: None,
        }
    }

    /// That job, done.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn done(self) -> Self {
        JobView { state: State::Done, ..self }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Jobs {
    next: u64,
    list: Vec<Job>,
}

pub(super) struct Queue {
    file: Option<PathBuf>,
    /// Nothing is written to `file`: it could be neither read nor set aside at the start, and a swapped album's way back in it is
    /// never written over.
    frozen: bool,
    jobs: std::sync::Mutex<Jobs>,
    wake: std::sync::Arc<tokio::sync::Notify>,
    /// The whole queue after every change, for pages that follow it (`/api/events`).
    tell: tokio::sync::broadcast::Sender<Vec<JobView>>,
}

/// The limit of a job from before a library had one (0.13's Keep converted to CD).
fn cd() -> cratarr_media::convert::Limit {
    cratarr_media::convert::CD
}

/// Where a file is converted to: in the staging folder, named `.flac`.
fn staged(dir: &str, rel: &str) -> String {
    format!("{STAGING_DIR}/{dir}/{}", flac_name(rel))
}

/// A file's name once converted: the same, ending in `.flac`.
fn flac_name(rel: &str) -> String {
    Path::new(rel).with_extension("flac").to_string_lossy().replace('\\', "/")
}

/// What converting the album's files does: each original into the trash under `stamp`, its converted file in its place.
fn conversions(dir: &str, files: &[String], stamp: i64) -> Vec<Converted> {
    files
        .iter()
        .map(|rel| Converted {
            original: format!("{dir}/{rel}"),
            trashed: format!("{}/{stamp}/{dir}/{rel}", cratarr_store::catalogue::TRASH_DIR),
            converted: format!("{dir}/{}", flac_name(rel)),
        })
        .collect()
}

/// The swap as moves: every original out first (a converted file may take its name), then the converted files in.
fn swap_steps(root: &Path, dir: &str, files: &[String], converted: &[Converted]) -> Vec<Step> {
    let at = |rel: &str| (root.to_path_buf(), rel.to_string());
    let mut steps: Vec<Step> = converted.iter().map(|c| Step { from: at(&c.original), to: at(&c.trashed) }).collect();
    steps.extend(files.iter().zip(converted).map(|(rel, c)| Step { from: at(&staged(dir, rel)), to: at(&c.converted) }));
    steps
}

/// Where Undo puts a converted file (`c.converted`): the trash, under the swap's stamp plus one, so it never meets the
/// original (which may have its name) and a repeated Undo uses the same path.
pub(super) fn converted_trash(c: &Converted) -> Option<String> {
    let rest = c.trashed.strip_prefix(&format!("{}/", cratarr_store::catalogue::TRASH_DIR))?;
    let (stamp, _) = rest.split_once('/')?;
    let dir_rel = c.converted.as_str();
    Some(format!("{}/{}/{dir_rel}", cratarr_store::catalogue::TRASH_DIR, stamp.parse::<i64>().ok()? + 1))
}

/// Remove an album's staging folder, and the staging root when that is left empty. Blocking.
fn clear_staging(root: &Path, dir: &str) {
    let staging = root.join(STAGING_DIR);
    let _ = std::fs::remove_dir_all(staging.join(dir));
    let mut d = staging.join(dir).parent().map(Path::to_path_buf);
    while let Some(p) = d {
        if !p.starts_with(&staging) || std::fs::remove_dir(&p).is_err() {
            break;
        }
        d = p.parent().map(Path::to_path_buf);
    }
}

/// The jobs kept in `file`, and whether nothing may be written to it (`Queue::open`). Blocking.
fn read(file: &Path) -> (Jobs, bool) {
    let why = match std::fs::read(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Jobs::default(), false),
        Err(e) => e.to_string(),
        Ok(bytes) => match serde_json::from_slice::<Jobs>(&bytes) {
            Ok(jobs) => return (jobs, false),
            Err(e) => e.to_string(),
        },
    };
    (Jobs::default(), !set_aside_unreadable(file, &why))
}

/// A queue that could not be read (`why`) set aside whole under its time (`read`), said in the log as an error, with where it
/// went or why it could not; whether it could be. Blocking.
fn set_aside_unreadable(file: &Path, why: &str) -> bool {
    let aside = cratarr_store::data_file::set_aside(file, epoch_now());
    let (to, then) = match &aside {
        Ok(to) => (to.display().to_string(), "set aside whole, the queue begins empty"),
        Err(e) => (format!("nowhere: {e}"), "not set aside either, nothing is written to it"),
    };
    tracing::error!(file = %file.display(), aside = %to, reason = why, "the conversion queue could not be read: {then}");
    aside.is_ok()
}

impl Queue {
    /// The jobs kept in `file` (none without one, nor before the first job). One that cannot be read (its write cut off) is set
    /// aside whole (`convert-queue.json.unreadable-<time>`), said in the log as an error and on Health while it lies there, and
    /// the queue begins empty, never written over it: it may hold a swapped album's way back. Where it cannot be set aside
    /// either, nothing is written to it (`frozen`, on Health too). Blocking.
    pub(super) fn open(file: Option<PathBuf>) -> Self {
        let (jobs, frozen) = file.as_deref().map_or_else(|| (Jobs::default(), false), read);
        Self { file, frozen, jobs: std::sync::Mutex::new(jobs), wake: Default::default(), tell: tokio::sync::broadcast::channel(16).0 }
    }

    /// The queues set aside beside this one's file (`convert-queue.json.unreadable-<time>`), as its folder holds them now, the
    /// latest first. Blocking.
    pub(super) fn set_aside(&self) -> Vec<(String, Option<i64>)> {
        let Some(file) = self.file.as_deref() else { return Vec::new() };
        let (Some(dir), Some(name)) = (file.parent(), file.file_name().and_then(|n| n.to_str())) else { return Vec::new() };
        cratarr_store::data_file::set_aside_in(dir, name)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Jobs> {
        self.jobs.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Change the jobs and write them down whole (`data_file::write_whole`: on the disk before they take the file's name), unless
    /// nothing may be written to the file (`frozen`).
    fn change<T>(&self, f: impl FnOnce(&mut Jobs) -> T) -> T {
        let mut jobs = self.lock();
        let out = f(&mut jobs);
        let now = epoch_now();
        jobs.list.retain(|j| j.finished.is_none_or(|at| now - at < KEEP_FINISHED_SECS));
        if let Some(file) = self.file.as_deref().filter(|_| !self.frozen) {
            let written = serde_json::to_vec(&*jobs).map_err(anyhow::Error::from).and_then(|b| Ok(cratarr_store::data_file::write_whole(file, &b)?));
            if let Err(e) = written {
                tracing::warn!("the conversion queue cannot be saved: {e:#}");
            }
        }
        let _ = self.tell.send(views(&jobs, now));
        out
    }

    /// The whole queue after every change. A listener that falls behind reads `views` instead.
    pub(super) fn subscribe(&self) -> tokio::sync::broadcast::Receiver<Vec<JobView>> {
        self.tell.subscribe()
    }

    fn update(&self, id: u64, f: impl FnOnce(&mut Job)) {
        self.change(|jobs| {
            if let Some(j) = jobs.list.iter_mut().find(|j| j.id == id) {
                f(j)
            }
        })
    }

    /// How far job `id`'s current file is, told to the pages; not written down (it changes every percent).
    fn part(&self, id: u64, part: f32) {
        let mut jobs = self.lock();
        if let Some(j) = jobs.list.iter_mut().find(|j| j.id == id) {
            j.part = part;
        }
        let _ = self.tell.send(views(&jobs, epoch_now()));
    }

    fn get(&self, id: u64) -> Option<Job> {
        self.lock().list.iter().find(|j| j.id == id).cloned()
    }

    /// The action of job `id` was intended as `event`.
    pub(super) fn intended(&self, id: u64, event: EventId) {
        self.update(id, |j| j.event = Some(event));
    }

    /// Whether a record's copy in catalogue folder `folder` waits or is being converted.
    pub(super) fn busy(&self, album_id: &str, folder: FolderKey) -> bool {
        self.lock().list.iter().any(|j| j.album.id == album_id && j.folder == folder && matches!(j.state, State::Waiting | State::Converting))
    }

    /// The next job to work on: one cut short first, else the oldest waiting.
    pub(super) fn next(&self) -> Option<u64> {
        let jobs = self.lock();
        let open = |s: State| jobs.list.iter().filter(move |j| j.state == s && !j.learning).map(|j| j.id).min();
        open(State::Converting).or_else(|| open(State::Waiting))
    }

    pub(super) fn views(&self) -> Vec<JobView> {
        views(&self.lock(), epoch_now())
    }
}

/// The jobs as the page sees them, finished ones only for a while.
fn views(jobs: &Jobs, now: i64) -> Vec<JobView> {
    jobs.list
        .iter()
        .filter(|j| j.finished.is_none_or(|at| now - at < KEEP_FINISHED_SECS))
        .map(|j| JobView {
            id: j.id,
            source: j.source.clone(),
            album_id: j.album.id.clone(),
            title: j.album.title.clone(),
            action: j.action,
            state: j.state,
            done: j.done,
            part: j.part,
            total: j.files.len(),
            folder: j.to.clone(),
            library: j.library.clone(),
            from: j.album.library.clone(),
            place: (j.folder.number(), j.dir.clone()),
            undo: j.undo.clone(),
            why: j.why.clone(),
            by: j.by.clone(),
        })
        .collect()
}

/// How a job ended.
enum Outcome {
    Done(Option<String>),
    Failed(String),
    /// Cancelled while converting: the job is gone already.
    Cancelled,
}

impl IncomingService {
    /// Queue Keep or Replace of an album whose `files` need converting first. Returns at once.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn enqueue(&self, source_id: &str, at: Located, action: Action, year: Option<&str>, files: Vec<String>, limit: cratarr_media::convert::Limit, to: String, target: i64, acting: &cratarr_core::serve::who::Acting) -> KeepResult {
        let title = at.album.title.clone();
        // The library its target folder is, as the pages key it.
        let into = self.lib.catalogue().folders().get(cratarr_domain::ids::FolderKey::of_row(target)).cloned();
        let library = self.lib.live().iter().find(|a| a.cfg.id == source_id).and_then(|a| {
            let l = a.placement.libraries.iter().find(|l| into.as_ref().is_some_and(|p| l.folders.iter().any(|f| PathBuf::from(f) == *p)))?;
            Some(format!("{source_id}/{}", l.id))
        });
        self.queue.change(|jobs| {
            jobs.next += 1;
            jobs.list.push(Job {
                id: jobs.next,
                source: source_id.to_string(),
                album: at.album,
                folder: at.dir.folder,
                dir: at.dir.dir,
                release_group: at.dir.release_group,
                action,
                year: year.map(str::to_string),
                files,
                limit,
                done: 0,
                part: 0.0,
                state: State::Waiting,
                to: to.clone(),
                target,
                swap: None,
                event: None,
                undo: None,
                why: None,
                finished: None,
                by: (acting).account().map(ToString::to_string),
                library,
                learning: false,
            });
        });
        self.queue.wake.notify_one();
        KeepResult { undo: None, title, folder: to, queued: true }
    }

    /// Queue Keep or Replace into `target` while that library's layout is still being learnt (PL1): it waits there, saying so
    /// (`waits`), and is placed by the layout once it is known. Returns at once.
    pub(super) fn enqueue_waiting(&self, source_id: &str, at: Located, action: Action, year: Option<&str>, target: i64, waits: String, acting: &cratarr_core::serve::who::Acting) -> KeepResult {
        let queued = self.enqueue(source_id, at, action, year, Vec::new(), cratarr_media::convert::CD, String::new(), target, acting);
        self.queue.change(|jobs| {
            if let Some(j) = jobs.list.iter_mut().max_by_key(|j| j.id) {
                (j.learning, j.why) = (true, Some(waits));
            }
        });
        queued
    }

    /// The queue looks again (a layout became known: PL1's placings that waited for it go on, each by its library's layout).
    pub(crate) fn wake_queue(&self) {
        let lib = self.lib.clone();
        self.queue.change(|jobs| {
            for j in jobs.list.iter_mut().filter(|j| j.learning) {
                if lib.layout(FolderKey::of_row(j.target)) != cratarr_base::app::library::Layout::Pending {
                    (j.learning, j.why) = (false, None);
                }
            }
        });
        self.queue.wake.notify_one();
    }

    /// The conversion queue as the page sees it.
    pub fn jobs(&self) -> Vec<JobView> {
        self.queue.views()
    }

    /// The whole queue after every change (`jobs` for the first look, and after falling behind).
    pub fn subscribe_jobs(&self) -> tokio::sync::broadcast::Receiver<Vec<JobView>> {
        self.queue.subscribe()
    }

    /// The conversion queue's files set aside in the data folder (`convert-queue.json.unreadable-<time>`), the latest first:
    /// Health's, while any lies there. Blocking.
    pub fn conversion_queues_set_aside(&self) -> Vec<(String, Option<i64>)> {
        self.queue.set_aside()
    }

    /// Whether nothing is written to the conversion queue's file (one neither read nor set aside at the start): Health's.
    pub fn conversion_queue_frozen(&self) -> bool {
        self.queue.frozen
    }

    /// Take a job out of the queue while it waits or converts (a file being converted is finished first, then
    /// dropped). Refused once its files are being swapped in.
    pub async fn cancel(&self, id: u64) -> Result<(), super::ToggleError> {
        let job = self.queue.get(id).ok_or_else(|| super::ToggleError::Refused("that conversion is over".into()))?;
        if job.swap.is_some() || !matches!(job.state, State::Waiting | State::Converting) {
            return Err(super::ToggleError::Refused(format!("{} is already going into {}", job.album.title, self.library_name(&job.source, FolderKey::of_row(job.target)))));
        }
        self.queue.change(|jobs| jobs.list.retain(|j| j.id != id));
        if job.state == State::Waiting
            && let Some(root) = self.lib.catalogue().folders().get(job.folder).cloned()
        {
            let dir = job.dir.clone();
            let _ = cratarr_core::run::spawn_blocking(move || clear_staging(&root, &dir)).await;
        }
        Ok(())
    }

    /// Work through the queue, one job at a time, for as long as Cratarr runs.
    pub fn work(self: &std::sync::Arc<Self>) {
        let me = std::sync::Arc::downgrade(self);
        cratarr_core::run::spawn(async move {
            loop {
                let Some(svc) = me.upgrade() else { return };
                match svc.queue.next() {
                    Some(id) => svc.run(id).await,
                    None => {
                        // Not holding the service while asleep, so it can go when Cratarr stops.
                        let wake = svc.queue.wake.clone();
                        drop(svc);
                        wake.notified().await;
                    }
                }
            }
        });
    }

    async fn run(&self, id: u64) {
        let Some(job) = self.queue.get(id) else { return };
        // A queued job runs on its own: its work is Cratarr's (no request's); its journal entries are its queuer's (`job.by`, handed
        // down by `run_job`).
        let outcome = self.run_job(job, &cratarr_core::serve::who::Acting::Cratarr).await;
        let (state, undo, why) = match outcome {
            Outcome::Done(undo) => (State::Done, undo, None),
            Outcome::Failed(why) => (State::Failed, None, Some(why)),
            Outcome::Cancelled => return,
        };
        if let Some(w) = &why {
            tracing::warn!("conversion job {id}: {w}");
        }
        self.queue.update(id, |j| {
            j.state = state;
            j.undo = undo;
            j.why = why;
            j.finished = Some(epoch_now());
        });
    }

    #[allow(clippy::await_holding_invalid_type, reason = "0092's one turn over the libraries' files: one change at a time by design")]
    async fn run_job(&self, job: Job, acting: &cratarr_core::serve::who::Acting) -> Outcome {
        let Some(root) = self.lib.catalogue().folders().get(job.folder).cloned() else {
            return Outcome::Failed("that Incoming folder is not in use any more".into());
        };
        // Cut short after its action was intended: the journal knows whether it happened.
        if let Some(event) = job.event {
            self.reconcile_in_turn(acting).await;
            if self.journal.get(event).ok().flatten().is_some_and(|e| e.applied) {
                return Outcome::Done(Some(event.to_string()));
            }
            self.queue.update(job.id, |j| j.event = None);
        }
        let stamp = match job.swap {
            Some(s) => s,
            None => {
                self.queue.update(job.id, |j| j.state = State::Converting);
                for (i, rel) in job.files.iter().enumerate().skip(job.done) {
                    if self.queue.get(job.id).is_none() {
                        let (r, d) = (root.clone(), job.dir.clone());
                        let _ = cratarr_core::run::spawn_blocking(move || clear_staging(&r, &d)).await;
                        return Outcome::Cancelled;
                    }
                    let (input, output, limit) = (root.join(&job.dir).join(rel), root.join(staged(&job.dir, rel)), job.limit);
                    let (tell, mut told) = tokio::sync::watch::channel(0f32);
                    let mut work = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<()> {
                        // Written whole or not at all, and the same input gives the same bytes: one already there is done.
                        if !output.is_file() {
                            cratarr_gate::moves::create_dirs_like_parent(output.parent().unwrap_or(Path::new(".")))?;
                            cratarr_media::convert::to_flac_told(&input, &output, limit, |p| {
                                let _ = tell.send(p);
                            })?;
                        }
                        Ok(())
                    });
                    // How far it is, to the pages as it goes: a long file (a 40-minute track) would otherwise show
                    // nothing until it is done.
                    let converted = loop {
                        tokio::select! {
                            r = &mut work => break r.map_err(|e| anyhow::anyhow!("{e}")).and_then(|r| r),
                            Ok(()) = told.changed() => {
                                let p = *told.borrow_and_update();
                                self.queue.part(job.id, p);
                            }
                        }
                    };
                    if let Err(e) = converted {
                        let (r, d) = (root.clone(), job.dir.clone());
                        let _ = cratarr_core::run::spawn_blocking(move || clear_staging(&r, &d)).await;
                        return Outcome::Failed(format!("{rel} could not be converted: {e:#}"));
                    }
                    self.queue.update(job.id, |j| {
                        j.done = i + 1;
                        j.part = 0.0;
                    });
                }
                if self.queue.get(job.id).is_none() {
                    let (r, d) = (root.clone(), job.dir.clone());
                    let _ = cratarr_core::run::spawn_blocking(move || clear_staging(&r, &d)).await;
                    return Outcome::Cancelled;
                }
                let s = epoch_now();
                self.queue.update(job.id, |j| j.swap = Some(s));
                s
            }
        };
        // The swap: originals into the trash, converted files in their place.
        let converted = conversions(&job.dir, &job.files, stamp);
        let steps = swap_steps(&root, &job.dir, &job.files, &converted);
        let moving = self.lib.catalogue().copies_moving();
        // In the one turn over the libraries' files (0092) from here to the action's end: the originals never go while a run
        // writes, nor the album moves beside one. The conversion above stays outside it.
        let (turn, swapped) = self.swap_in_turn(steps.clone(), moving.clone()).await;
        if let Err(e) = swapped {
            let (r, d) = (root.clone(), job.dir.clone());
            let _ = cratarr_core::run::spawn_blocking(move || clear_staging(&r, &d)).await;
            return Outcome::Failed(format!("the converted files could not take the originals' place: {e:#}"));
        }
        self.rename_rows(job.folder, &converted, false).await;
        drop(moving);
        *self.owned.lock().await = None;
        // The action, on what is now a CD-format album.
        let at = Located {
            source: job.source.clone(),
            album: job.album.clone(),
            dir: IncomingDir { folder: job.folder, dir: job.dir.clone(), release_group: job.release_group.clone() },
            root: root.clone(),
        };
        let by = job.by.clone().map(AccountId::from_raw) /* I2: incoming next */;
        let done = match job.action {
            Action::Keep => self.keep_in_turn(&turn, &at, job.target, job.year.as_deref(), converted.clone(), Some(job.id), by.as_ref(), acting).await,
            // The copy that was previewed, not whichever a match finds now.
            Action::Replace => self.replace_in_turn(&turn, &at, job.target, job.year.as_deref(), converted.clone(), Some(job.id), by.as_ref(), acting).await,
        };
        let outcome = match done {
            Ok(r) => Outcome::Done(r.undo),
            Err(e) => {
                // The album stays in Incoming as it was: the originals back, the converted files dropped.
                let (files, t) = (self.files.clone(), turn.clone());
                let back = steps.clone();
                let undone = cratarr_core::run::spawn_blocking(move || files.move_back(&t, &back)).await.map_err(|e| anyhow::anyhow!("{e}")).and_then(|r| r);
                match undone {
                    Ok(()) => self.rename_rows(job.folder, &converted, true).await,
                    Err(b) => tracing::error!("could not put the originals of {} back: {b:#}", job.album.title),
                }
                Outcome::Failed(e.to_string())
            }
        };
        drop(turn);
        let (r, d) = (root, job.dir.clone());
        let _ = cratarr_core::run::spawn_blocking(move || clear_staging(&r, &d)).await;
        self.lib.catalogue().poke();
        outcome
    }

    /// A conversion's swap (`steps`: the originals into the trash, the converted files in their place), in the one turn over the
    /// libraries' files, which it hands back for the action after it. `held`: kept to the swap's end.
    #[allow(clippy::await_holding_invalid_type, reason = "0092's one turn over the libraries' files: one change at a time by design")]
    async fn swap_in_turn(&self, steps: Vec<Step>, held: impl Send + 'static) -> (Turn, anyhow::Result<()>) {
        let turn = self.turn().await;
        let (files, t) = (self.files.clone(), turn.clone());
        let swapped = cratarr_core::run::spawn_blocking(move || {
            let _held = held;
            files.move_all(&t, &steps)
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))
        .and_then(|r| r);
        (turn, swapped)
    }

    /// The rows of renamed files (a WAV became FLAC) follow the swap, or go back (`back`); track ids kept.
    async fn rename_rows(&self, folder: FolderKey, converted: &[Converted], back: bool) {
        let (c, converted) = (self.lib.catalogue(), converted.to_vec());
        let done = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<()> {
            for v in converted.iter().filter(|v| v.converted != v.original) {
                let (from, to) = if back { (&v.converted, &v.original) } else { (&v.original, &v.converted) };
                if !c.has_row(folder, to) {
                    c.move_files(folder.number(), from, folder.number(), to)?;
                }
            }
            c.changed_outside_pass();
            Ok(())
        })
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))
        .and_then(|r| r);
        if let Err(e) = done {
            tracing::warn!("catalogue: could not follow the converted files: {e:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixture's store is what 0.15 left, or a move proved on it proves nothing: the queue reads it.
    #[test]
    fn the_jobs_of_0_15_are_read_as_the_queue_reads_them() {
        let jobs: Jobs = serde_json::from_str(include_str!("../../../../../tests/fixtures/0.15/convert-queue.json")).unwrap();
        assert_eq!((jobs.next, jobs.list[0].album.id.as_str(), jobs.list[0].state), (2, "al-5CBklbfbpDtbwWYNnJiHHl", State::Done));
    }

    #[test]
    fn a_swap_moves_the_originals_out_before_the_converted_files_take_their_names() {
        let root = std::env::temp_dir().join(format!("cratarr-queue-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let put = |rel: &str, body: &[u8]| {
            std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
            std::fs::write(root.join(rel), body).unwrap();
        };
        put("X/A/01.flac", b"hi-res flac");
        put("X/A/02.wav", b"hi-res wav");
        let files = vec!["01.flac".to_string(), "02.wav".to_string()];
        put(&staged("X/A", "01.flac"), b"cd flac 1");
        put(&staged("X/A", "02.wav"), b"cd flac 2");
        let converted = conversions("X/A", &files, 100);
        assert_eq!(converted[1].converted, "X/A/02.flac");
        assert_eq!(converted[1].trashed, ".cratarr-trash/100/X/A/02.wav");
        let steps = swap_steps(&root, "X/A", &files, &converted);
        cratarr_gate::moves::apply(&cratarr_gate::turn::Turn::for_tests(), &steps).unwrap();
        cratarr_gate::moves::apply(&cratarr_gate::turn::Turn::for_tests(), &steps).unwrap();
        assert_eq!(std::fs::read(root.join("X/A/01.flac")).unwrap(), b"cd flac 1");
        assert_eq!(std::fs::read(root.join("X/A/02.flac")).unwrap(), b"cd flac 2");
        assert!(!root.join("X/A/02.wav").exists());
        assert_eq!(std::fs::read(root.join(".cratarr-trash/100/X/A/01.flac")).unwrap(), b"hi-res flac");
        // A conversion undone where its files still are: converted files to the trash under the next stamp, originals back.
        let at = |rel: &str| (root.clone(), rel.to_string());
        let mut back: Vec<Step> = converted.iter().map(|c| Step { from: at(&c.converted), to: at(&converted_trash(c).unwrap()) }).collect();
        back.extend(converted.iter().map(|c| Step { from: at(&c.trashed), to: at(&c.original) }));
        cratarr_gate::moves::apply(&cratarr_gate::turn::Turn::for_tests(), &back).unwrap();
        cratarr_gate::moves::apply(&cratarr_gate::turn::Turn::for_tests(), &back).unwrap();
        assert_eq!(std::fs::read(root.join("X/A/01.flac")).unwrap(), b"hi-res flac");
        assert_eq!(std::fs::read(root.join("X/A/02.wav")).unwrap(), b"hi-res wav");
        assert_eq!(std::fs::read(root.join(".cratarr-trash/101/X/A/02.flac")).unwrap(), b"cd flac 2");
        clear_staging(&root, "X/A");
        assert!(!root.join(STAGING_DIR).exists(), "an empty staging folder goes");
        std::fs::remove_dir_all(&root).ok();
    }

    /// Converting the Incoming copy must not block a Delete of the kept one beside it.
    #[test]
    fn a_job_keeps_only_its_own_copy_busy() {
        let album = cratarr_store::source::Album {
            id: "al-1".into(),
            title: "A".into(),
            artist: None,
            year: None,
            added: None,
            path: None,
            tracks: 1,
            format: None,
            bitrate_kbps: None,
            duration_secs: None,
            tags: Vec::new(),
            library: Some("/in".into()),
            copies: Vec::new(),
            artists: Vec::new(),
            editions: None,
            release: Default::default(),
        };
        let job = Job {
            id: 1,
            source: "cratarr".into(),
            album,
            folder: FolderKey::of_row(2),
            dir: "A/Album".into(),
            release_group: None,
            action: Action::Keep,
            year: None,
            files: vec!["1.flac".into()],
            limit: cd(),
            done: 0,
            part: 0.0,
            state: State::Waiting,
            to: "A/Album".into(),
            target: 0,
            swap: None,
            event: None,
            undo: None,
            why: None,
            finished: None,
            by: None,
            library: None,
            learning: false,
        };
        let queue = Queue::open(None);
        queue.change(|jobs| jobs.list.push(job));
        assert!(queue.busy("al-1", FolderKey::of_row(2)));
        assert!(!queue.busy("al-1", FolderKey::of_row(0)), "the record's copy in Music");
        assert!(!queue.busy("al-2", FolderKey::of_row(2)));
        assert_eq!(queue.views()[0].place, (2, "A/Album".to_string()), "the page's job says which copy");
    }

    fn folder(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cratarr-undo-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(root: &Path, rel: &str, body: &[u8]) {
        std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
        std::fs::write(root.join(rel), body).unwrap();
    }

    fn read(root: &Path, rel: &str) -> Vec<u8> {
        std::fs::read(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    fn moved(from: (i64, String), to: (i64, String)) -> cratarr_store::journal::TrackMove {
        cratarr_store::journal::TrackMove { track: None, from, to, was: None }
    }

    /// An album of Incoming's (folder 1) converted as `run_job` does it: `X/A/01.flac` and `X/A/02.wav`, each hi-res, in
    /// the trash under stamp 100, their converted files in their place. Its moves into `Y`, its cover's too.
    fn converted_album(inc: &Path) -> (Vec<Converted>, Vec<cratarr_store::journal::TrackMove>) {
        put(inc, "X/A/01.flac", b"hi-res flac");
        put(inc, "X/A/02.wav", b"hi-res wav");
        put(inc, "X/A/cover.jpg", b"cover");
        let files = vec!["01.flac".to_string(), "02.wav".to_string()];
        put(inc, &staged("X/A", "01.flac"), b"cd flac 1");
        put(inc, &staged("X/A", "02.wav"), b"cd flac 2");
        let converted = conversions("X/A", &files, 100);
        cratarr_gate::moves::apply(&cratarr_gate::turn::Turn::for_tests(), &swap_steps(inc, "X/A", &files, &converted)).unwrap();
        clear_staging(inc, "X/A");
        let to = |n: &str| (0, format!("Y/{n}"));
        let moves = vec![
            moved((1, "X/A/01.flac".into()), to("01 One.flac")),
            moved((1, "X/A/02.flac".into()), to("02 Two.flac")),
            moved((1, "X/A/cover.jpg".into()), to("cover.jpg")),
        ];
        (converted, moves)
    }

    fn adopted(converted: Vec<Converted>, moves: Vec<cratarr_store::journal::TrackMove>) -> cratarr_store::journal::Event {
        cratarr_store::journal::Event::AlbumAdopted {
            source: "cratarr".into(),
            album_id: "al-1".into(),
            title: "A".into(),
            from_dir: (1, "X/A".into()),
            to_dir: (0, "Y".into()),
            moves,
            release_group: None,
            converted,
        }
    }

    /// Written down and moved by its own steps, as Keep and Replace do it: what an Undo finds. Its undo key.
    fn done(svc: &IncomingService, event: &cratarr_store::journal::Event) -> String {
        let id = svc.journal.intend(100, event, None).unwrap();
        cratarr_gate::moves::apply(&cratarr_gate::turn::Turn::for_tests(), &svc.steps(event).unwrap()).unwrap();
        svc.journal.applied(id).unwrap();
        id.to_string()
    }

    #[tokio::test]
    async fn undo_of_a_keep_that_converted_puts_the_originals_back() {
        let (music, inc) = (folder("keep-music"), folder("keep-inc"));
        let svc = super::super::tests::on_disk(&music, &inc).await;
        let (converted, moves) = converted_album(&inc);
        let key = done(&svc, &adopted(converted, moves));
        assert_eq!(read(&music, "Y/01 One.flac"), b"cd flac 1");

        svc.undo(&key, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(read(&inc, "X/A/01.flac"), b"hi-res flac", "the original takes back the name its converted file had");
        assert_eq!(read(&inc, "X/A/02.wav"), b"hi-res wav");
        assert_eq!(read(&inc, "X/A/cover.jpg"), b"cover");
        assert!(!inc.join("X/A/02.flac").exists());
        assert!(!music.join("Y").exists(), "nothing is left in the library");
        assert_eq!(read(&inc, ".cratarr-trash/101/X/A/01.flac"), b"cd flac 1", "the converted files wait in the trash");
        assert_eq!(read(&inc, ".cratarr-trash/101/X/A/02.flac"), b"cd flac 2");
        assert!(!inc.join(".cratarr-trash/100").exists(), "the originals' place in the trash is empty");
        for d in [music, inc] {
            std::fs::remove_dir_all(d).ok();
        }
    }

    /// 0092's one lock, taken by every writer of library files (the audit of 2026-12-10): a conversion's swap takes the one turn
    /// over the libraries' files and keeps it through its Keep, so nothing writes between the two; the conversion itself goes on
    /// outside it. While a run holds the turn, an album converted already waits with its originals in place; once the run lets
    /// go, the swap and its Keep go on. Red first: the swap took no turn, and moved the originals into the trash beside the run.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests of a turn: one at a time by design")]
    async fn a_conversions_swap_never_writes_beside_a_file_run() {
        use super::super::adding_tests::{located, pass, placed_arrival, record_of_list, template, L, LOW_TIDE};
        let (music, inc) = (folder("lock-swap-music"), folder("lock-swap-inc"));
        let svc = std::sync::Arc::new(super::super::tests::on_disk(&music, &inc).await);
        svc.lib.set_saved_template(Some(template()));
        let cat = svc.lib.catalogue();
        let r = record_of_list(&cat, "Low Tide", "Glass Harbour", "R305", &L, "2016");
        placed_arrival(&cat, &inc, r, LOW_TIDE, &L, Some("www.flacsite.net"));
        pass(&cat);
        let at = located(r, "Low Tide", LOW_TIDE, &inc);
        // Converted already: each file staged as its own copy, the swap next.
        let files: Vec<String> = ["a", "b", "c", "d", "e"].iter().map(|n| format!("{n}.flac")).collect();
        for rel in &files {
            let to = inc.join(staged(LOW_TIDE, rel));
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(inc.join(LOW_TIDE).join(rel), &to).unwrap();
        }
        let job = Job {
            id: 1,
            source: at.source.clone(),
            album: at.album.clone(),
            folder: at.dir.folder,
            dir: at.dir.dir.clone(),
            release_group: None,
            action: Action::Keep,
            year: None,
            files: files.clone(),
            limit: cratarr_media::convert::CD,
            done: files.len(),
            part: 0.0,
            state: State::Converting,
            to: String::new(),
            target: 0,
            swap: Some(100),
            event: None,
            undo: None,
            why: None,
            finished: None,
            by: None,
            library: None,
            learning: false,
        };
        let run = svc.turn().await;
        let s = svc.clone();
        let converting = tokio::spawn(async move { s.run_job(job, &cratarr_core::serve::who::Acting::Cratarr).await });
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        assert!(!inc.join(cratarr_store::catalogue::TRASH_DIR).join("100").exists(), "the originals stay in place while a run writes");
        assert!(!converting.is_finished(), "the swap waits");
        drop(run);
        let outcome = tokio::time::timeout(std::time::Duration::from_secs(30), converting).await.expect("it goes on once the run lets go").unwrap();
        let said = match &outcome {
            Outcome::Done(undo) => format!("done, its Undo {undo:?}"),
            Outcome::Failed(why) => format!("failed: {why}"),
            Outcome::Cancelled => "cancelled".into(),
        };
        assert!(matches!(outcome, Outcome::Done(Some(_))), "{said}");
        assert!(music.join("Glass Harbour/Low Tide (2016)").is_dir(), "kept");
        for d in [music, inc] {
            std::fs::remove_dir_all(d).ok();
        }
    }

    #[tokio::test]
    async fn undo_of_a_replace_that_converted_puts_both_albums_back() {
        let (music, inc) = (folder("replace-music"), folder("replace-inc"));
        let svc = super::super::tests::on_disk(&music, &inc).await;
        let (converted, moves) = converted_album(&inc);
        // The old album's first track has the name the new one takes.
        put(&music, "Y/01 One.flac", b"old one");
        put(&music, "Y/02 Two.mp3", b"old two");
        let replaced = ["01 One.flac", "02 Two.mp3"].map(|n| moved((0, format!("Y/{n}")), (0, format!(".cratarr-trash/100/Y/{n}")))).to_vec();
        let event = cratarr_store::journal::Event::AlbumReplaced {
            source: "cratarr".into(),
            album_id: "al-1".into(),
            title: "A".into(),
            from_dir: (1, "X/A".into()),
            to_dir: (0, "Y".into()),
            moves,
            replaced,
            token: "100/Y".into(),
            release_group: None,
            converted,
        };
        let key = done(&svc, &event);
        assert_eq!(read(&music, "Y/01 One.flac"), b"cd flac 1");

        svc.undo(&key, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(read(&music, "Y/01 One.flac"), b"old one");
        assert_eq!(read(&music, "Y/02 Two.mp3"), b"old two");
        assert_eq!(read(&inc, "X/A/01.flac"), b"hi-res flac");
        assert_eq!(read(&inc, "X/A/02.wav"), b"hi-res wav");
        assert_eq!(read(&inc, ".cratarr-trash/101/X/A/02.flac"), b"cd flac 2");
        for d in [music, inc] {
            std::fs::remove_dir_all(d).ok();
        }
    }

    /// Why relaxing `apply`'s look alone would not do: a step that reached the trash must read as done.
    #[tokio::test]
    async fn an_undo_cut_short_after_a_converted_file_went_is_finished_by_another() {
        let (music, inc) = (folder("cut-music"), folder("cut-inc"));
        let svc = super::super::tests::on_disk(&music, &inc).await;
        let (converted, moves) = converted_album(&inc);
        let event = adopted(converted, moves);
        let key = done(&svc, &event);
        let steps = svc.undo_steps(&event).unwrap();
        cratarr_gate::moves::apply(&cratarr_gate::turn::Turn::for_tests(), &steps[..2]).unwrap();
        assert_eq!(read(&inc, ".cratarr-trash/101/X/A/02.flac"), b"cd flac 2");

        svc.undo(&key, &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
        assert_eq!(read(&inc, "X/A/01.flac"), b"hi-res flac");
        assert_eq!(read(&inc, "X/A/02.wav"), b"hi-res wav");
        assert!(!music.join("Y").exists());
        for d in [music, inc] {
            std::fs::remove_dir_all(d).ok();
        }
    }

    #[tokio::test]
    async fn undo_after_the_trash_was_emptied_says_so_and_moves_nothing() {
        let (music, inc) = (folder("gone-music"), folder("gone-inc"));
        let svc = super::super::tests::on_disk(&music, &inc).await;
        let (converted, moves) = converted_album(&inc);
        let key = done(&svc, &adopted(converted, moves));
        std::fs::remove_dir_all(inc.join(".cratarr-trash/100")).unwrap();

        assert!(svc.undo(&key, &cratarr_core::serve::who::Acting::Cratarr).await.is_err());
        assert_eq!(read(&music, "Y/01 One.flac"), b"cd flac 1");
        assert_eq!(read(&music, "Y/02 Two.flac"), b"cd flac 2");
        assert_eq!(read(&music, "Y/cover.jpg"), b"cover");
        for d in [music, inc] {
            std::fs::remove_dir_all(d).ok();
        }
    }

    /// What waits finds its album by its id when its turn comes, and a job's Undo finds the job by it.
    #[test]
    fn a_job_waiting_keeps_its_album_after_the_move() {
        let d = std::env::temp_dir().join(format!("cratarr-queue-moved-job-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        let album = serde_json::json!({ "id": "al-old", "title": "T", "tracks": 1, "tags": [] });
        let job = serde_json::json!({
            "id": 1, "source": "cratarr", "album": album, "folder": 1, "dir": "X", "action": "keep", "files": ["01.flac"], "done": 0, "state": "waiting", "to": "X - T",
        });
        std::fs::write(d.join("convert-queue.json"), serde_json::json!({ "next": 2, "list": [job] }).to_string()).unwrap();
        let moved = cratarr_store::moved::Moved { ids: [("al-old".to_string(), "al-7".to_string())].into(), ..Default::default() };
        let report = moved.stores(&d).unwrap();
        let q = Queue::open(Some(d.join("convert-queue.json")));
        assert_eq!(q.lock().list.iter().map(|j| j.album.id.as_str()).collect::<Vec<_>>(), ["al-7"], "read as a server reads it");
        assert_eq!(report.table_named("convert-queue.json").unwrap().before, 1);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn the_queue_survives_a_restart_and_forgets_finished_jobs_after_a_while() {
        let d = std::env::temp_dir().join(format!("cratarr-queue-file-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("convert-queue.json");
        let job = |id, state, finished| Job {
            id,
            source: "jellyfin".into(),
            album: cratarr_store::source::Album {
                id: format!("a{id}"),
                title: "T".into(),
                artist: None,
                year: None,
                added: None,
                path: None,
                tracks: 1,
                format: None,
                bitrate_kbps: None,
                duration_secs: None,
                tags: Vec::new(),
                library: None,
                copies: Vec::new(),
                artists: Vec::new(),
                editions: None,
                release: Default::default(),
            },
            folder: FolderKey::of_row(1),
            dir: "X".into(),
            release_group: None,
            action: Action::Keep,
            year: None,
            files: vec!["01.flac".into()],
            limit: cratarr_media::convert::CD,
            done: 0,
            part: 0.0,
            state,
            to: "X - T".into(),
            target: 0,
            swap: None,
            event: None,
            undo: None,
            why: None,
            finished,
            by: None,
            library: None,
            learning: false,
        };
        {
            let q = Queue::open(Some(file.clone()));
            q.change(|j| {
                j.list.push(job(1, State::Waiting, None));
                j.list.push(job(2, State::Converting, None));
                j.list.push(job(3, State::Done, Some(epoch_now() - KEEP_FINISHED_SECS - 1)));
            });
        }
        let q = Queue::open(Some(file));
        assert_eq!(q.views().iter().map(|v| v.id).collect::<Vec<_>>(), vec![1, 2], "the old finished job is gone");
        assert_eq!(q.next(), Some(2), "a job cut short goes first");
        assert!(q.busy("a1", FolderKey::of_row(1)) && q.busy("a2", FolderKey::of_row(1)) && !q.busy("a3", FolderKey::of_row(1)));
        let mut rx = q.subscribe();
        q.update(1, |j| j.done = 1);
        assert_eq!(rx.try_recv().unwrap().iter().find(|v| v.id == 1).map(|v| v.done), Some(1), "every change is told, whole");
        let mut old = serde_json::to_value(job(4, State::Done, None)).unwrap();
        old.as_object_mut().unwrap().remove("limit");
        assert_eq!(serde_json::from_value::<Job>(old).unwrap().limit, cratarr_media::convert::CD, "a job from 0.13, before the limit, was to CD");
        std::fs::remove_dir_all(&d).ok();
    }

    /// A4.6, 0.19's changes: a queued job acts as Cratarr's own, so the players held while its files leave are every account's
    /// (A3: PlayOn's `cratarrs_own_sweep_lists_every_accounts_players`), and its journal entry is its queuer's (`job.by`), so their
    /// Undo list shows it. Read from the source: no fixture converts an album while another account's player follows one of its
    /// tracks. Passed when written; a guard against falling back.
    fn queued_as_cratarrs_own_for_its_queuer(action: &str) {
        let src = cratarr_test_utils::code::production(include_str!("queue.rs"));
        assert!(src.contains("self.run_job(job, &cratarr_core::serve::who::Acting::Cratarr)"), "a queued job acts as Cratarr's own");
        assert!(src.contains("let by = job.by.clone().map(AccountId::from_raw)"), "its entry is its queuer's");
        let call = format!("self.{action}(&turn, &at, job.target, job.year.as_deref(), converted.clone(), Some(job.id), by.as_ref(), acting)");
        assert!(src.contains(&call), "{action} gets the queuer for its entry and Cratarr's own for the players");
    }

    #[test]
    fn a_queued_keep_is_its_queuers_and_holds_every_players_track() {
        queued_as_cratarrs_own_for_its_queuer("keep_in_turn");
    }

    #[test]
    fn a_queued_replace_is_its_queuers_and_holds_every_players_track() {
        queued_as_cratarrs_own_for_its_queuer("replace_in_turn");
    }

    /// A data folder of the test's own.
    fn data_folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cratarr-queue-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// The audit of 2026-12-10 (server outside 7): a queue that cannot be read (its write cut off by a power cut) is set aside whole
    /// as `convert-queue.json.unreadable-<time>`, as Soulseek's is, and the queue begins empty. What is written next goes to a new
    /// file, never over the one set aside, which may hold a swapped album's way back (its originals in the trash, its Keep not yet
    /// begun). A restart reads the new one and sets nothing more aside.
    #[test]
    fn an_unreadable_queue_is_set_aside_never_written_over() {
        let d = data_folder("unreadable");
        let file = d.join("convert-queue.json");
        let cut = br#"{"next": 9, "list": [{"id": 8, "source": "cratarr", "album": {"id": "al-1""#;
        std::fs::write(&file, cut).unwrap();
        let q = Queue::open(Some(file.clone()));
        assert!(q.views().is_empty(), "begun empty");
        assert!(!q.frozen, "kept");
        let aside = q.set_aside();
        assert_eq!(aside.len(), 1, "set aside: {aside:?}");
        assert!(aside[0].0.starts_with("convert-queue.json.unreadable-") && aside[0].1.is_some(), "under its time: {aside:?}");
        assert_eq!(std::fs::read(d.join(&aside[0].0)).unwrap(), cut, "whole");
        q.change(|j| j.next = 10);
        assert_eq!(std::fs::read(d.join(&aside[0].0)).unwrap(), cut, "never written over");
        let written: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(written["next"], 10, "the new queue in a file of its own");
        assert_eq!(Queue::open(Some(file)).set_aside(), aside, "a restart sets nothing more aside");
        std::fs::remove_dir_all(&d).ok();
    }

    /// Server outside 7, as Soulseek's P7.2: a queue that can be neither read nor set aside (its data folder refusing the rename) is
    /// frozen: nothing is written to its file while the server runs, even once the folder takes writes again. The tests run as root
    /// in the container, whom no mode refuses: the open runs on a thread of its own as another account (`setresuid` by the system
    /// call, that thread alone, as moves.rs's test).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_queue_neither_read_nor_set_aside_is_frozen() {
        use std::os::unix::fs::PermissionsExt;
        let d = data_folder("frozen");
        let file = d.join("convert-queue.json");
        let cut = br#"{"next": 9, "list": ["#;
        std::fs::write(&file, cut).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o555)).unwrap();
        let f = file.clone();
        let q = std::thread::spawn(move || {
            // SAFETY: plain numbers to a system call that changes the calling thread's account alone; the thread ends with the open.
            if unsafe { libc::geteuid() } == 0 {
                let nobody: libc::uid_t = 65_534;
                let done = unsafe { libc::syscall(libc::SYS_setresuid, nobody, nobody, nobody) };
                assert_eq!(done, 0, "another account: {}", std::io::Error::last_os_error());
            }
            Queue::open(Some(f))
        })
        .join()
        .unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(q.frozen, "frozen");
        assert!(q.set_aside().is_empty(), "nothing set aside");
        q.change(|j| j.next = 10);
        assert_eq!(std::fs::read(&file).unwrap(), cut, "nothing written over it");
        std::fs::remove_dir_all(&d).ok();
    }
}
