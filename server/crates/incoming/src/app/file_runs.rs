//! One way to change the library's files (decision 0092), the same for every writer:
//!
//! - **A proposal** (`Proposal`): each file's fields before and after, where each new value comes from, by record. The
//!   page shows it as the review sheet (`PlanView`: per record its fields old → new, a field the same in every file once).
//! - **The gate:** a run starts only from an administrator's apply of the ticked records (the routes are theirs).
//! - **Applied one way:** one album at a time under one lock; each file read again first and set aside where it no
//!   longer holds what was planned ("changed since it was planned"); written through `retag::rewrite` (only what
//!   changes, the audio compared byte for byte); a failure set aside with its reason, the rest still written.
//! - **Recorded once:** one journal entry per run (`Journal::record_run`, kept as long as the trash keeps), in before its
//!   first file and kept up as it goes (`RunEntry`: a stop loses nothing, and what a stop cut off is held to what it wrote
//!   before anything writes again, `settle`), its Undo per run or per album, putting back only files that still hold what
//!   the run wrote.
//! - **Told once:** one status for every run (`Status`), and each record's state (`FilesState`), on the live channel.
//!
//! Its writers so far: types, years and Classical into the files (`file_facts`). Health's fixes, Renumber, the tempo,
//! the covers, the length fixes and single-track intake move here in that order (0092).
//!
//! The album actions (Keep, a move between libraries, Replace, Delete) are on the one list too (the owner, 2026-11-02:
//! a move "was hard to see … Health activity had no listing of this"): a Keep, a move and a Replace told as they go
//! (`Tracked`: moving, then adding while the library reads it), then from the journal, each with its own Undo (`m…`).

use cratarr_domain::ids::AccountId;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{Context, Result, bail};

use super::incoming_host::IncomingHost;
use cratarr_gate::turn::Turn;
use cratarr_store::{
    journal::EventId, journal::FileRun, journal::FileWrite, journal::Journal, journal::RunFailed, journal::RunRecord, journal::print,
};

use cratarr_base::{app::file_runs_base::FieldView, app::file_runs_base::flat, app::file_runs_base::Planned, app::file_runs_base::PlanView, app::file_runs_base::Proposal, app::file_runs_base::RecordView, app::file_runs_base::Status, app::file_runs_base::view};
use cratarr_store::source::FilesState;

/// What a run's id and undo token start with (a kept run: its journal id).
pub const RUN: char = 'r';
/// An album action's (its journal event's id).
pub const MOVE: char = 'm';
/// The one path's own steps (0092), which only it calls in production (`pub(super)`): `pub` under test-utils alone, for
/// the top crate's tests moved up from here (`app::incoming_tests_top`, SP2-MOVE-NIGHT §4.7).
#[cfg(not(any(test, feature = "test-utils")))]
macro_rules! step {
    ($(#[$m:meta])* pub(super) $($item:tt)*) => { $(#[$m])* pub(super) $($item)* };
}
#[cfg(any(test, feature = "test-utils"))]
macro_rules! step {
    ($(#[$m:meta])* pub(super) $($item:tt)*) => { $(#[$m])* pub $($item)* };
}

/// How long a Keep or a move waits for its library to read the record before it says done anyway.
const ADDING_MOST: std::time::Duration = std::time::Duration::from_secs(600);
/// A run not kept yet (waiting or writing).
const LIVE: char = 'l';
/// Albums apart, so a run never takes the disk from playback.
const PACE: std::time::Duration = std::time::Duration::from_millis(50);
/// How long a record says "written".
const WRITTEN_SECS: i64 = 24 * 3600;
step! {
/// What a run's entry says of a record it has not finished with: what the page has to say of a run cut off.
pub(super) const CUT: &str = "Cratarr stopped before this was done";
}
/// How often a run's entry is written again as it goes. It goes in whole, so at every album a long run's cost would grow
/// with its square; and a stop misses only which records were reached, as every file's before is in from the start.
const SAVE_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// Runs waiting or writing, by their journal (`Journal::key`) and id: a kept run's id is its journal's number for it, and two
/// journals number theirs alike (in one process, tests open many). An Undo going in one is no run of another's.
static LIVE_RUNS: Mutex<Option<HashMap<(u64, String), Status>>> = Mutex::new(None);
/// Records' states from runs (waiting, writing, written, changed), by album.
static STATES: Mutex<Option<HashMap<String, FilesState>>> = Mutex::new(None);
static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn channel() -> &'static tokio::sync::broadcast::Sender<Status> {
    static C: OnceLock<tokio::sync::broadcast::Sender<Status>> = OnceLock::new();
    C.get_or_init(|| tokio::sync::broadcast::channel(64).0)
}

/// Runs as they go, for the live channel (administrators').
pub fn subscribe() -> tokio::sync::broadcast::Receiver<Status> {
    channel().subscribe()
}

/// A run's status as it goes, `journal` the key of the journal it is kept in.
fn tell(journal: u64, s: &Status) {
    let mut live = LIVE_RUNS.lock().unwrap_or_else(|e| e.into_inner());
    let live = live.get_or_insert_with(HashMap::new);
    if s.state == cratarr_base::app::file_runs_base::RunState::Done {
        live.remove(&(journal, s.id.clone()));
    } else {
        live.insert((journal, s.id.clone()), s.clone());
    }
    let _ = channel().send(s.clone());
}

fn set_state(album: &str, state: FilesState) {
    STATES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(album.to_string(), state);
}

/// A record's state from runs, where it has one (a "written" only within a day).
pub fn state_of(album: &str, now: i64) -> Option<FilesState> {
    let states = STATES.lock().unwrap_or_else(|e| e.into_inner());
    let s = states.as_ref()?.get(album)?;
    (s.state != "written" || s.at.is_some_and(|at| now - at < WRITTEN_SECS)).then(|| s.clone())
}

/// Whether a writer has a run waiting or writing.
pub fn busy(journal: &Journal, what: &str) -> bool {
    let key = journal.key();
    LIVE_RUNS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|l| l.iter().any(|((j, _), s)| *j == key && s.what == what && s.state != cratarr_base::app::file_runs_base::RunState::Done))
}

/// The fields of a file named in `names`, each with its values as items (the tag reader's names).
pub fn fields_of(path: &Path, names: &[&str]) -> Result<HashMap<String, Vec<String>>> {
    let (tags, _) = cratarr_catalogue::tags::read(path)?;
    let mut out: HashMap<String, Vec<String>> = names.iter().map(|n| (n.to_string(), Vec::new())).collect();
    for (_, name, value) in tags.items {
        if let Some(n) = name.filter(|n| names.contains(n)) {
            out.entry(n.to_string()).or_default().push(value);
        }
    }
    Ok(out)
}

step! {
/// Whether a file's fields hold `want` (each field's values as compared, `flat`).
pub(super) fn holds(now: &HashMap<String, Vec<String>>, want: &[(String, Vec<String>)]) -> bool {
    want.iter().all(|(n, v)| flat(now.get(n).map(Vec::as_slice).unwrap_or_default()) == flat(v))
}
}

/// Fields written by their name, lofty having no key for them (`retag::rewrite_named`): a style.
const NAMED: [&str; 1] = ["style"];

/// The key a field is written by.
fn key_of(name: &str) -> Option<lofty::tag::ItemKey> {
    use lofty::tag::ItemKey;
    Some(match name {
        "releasetype" => ItemKey::MusicBrainzReleaseType,
        "date" => ItemKey::RecordingDate,
        "genre" => ItemKey::Genre,
        "albumartist" => ItemKey::AlbumArtist,
        "musicbrainz_albumid" => ItemKey::MusicBrainzReleaseId,
        "musicbrainz_releasegroupid" => ItemKey::MusicBrainzReleaseGroupId,
        "musicbrainz_albumartistid" => ItemKey::MusicBrainzReleaseArtistId,
        "musicbrainz_artistid" => ItemKey::MusicBrainzArtistId,
        "musicbrainz_trackid" => ItemKey::MusicBrainzRecordingId,
        // A BPM as its tag type keeps it (ID3v2's whole-number TBPM): `write`.
        "bpm" => ItemKey::Bpm,
        "tracknumber" => ItemKey::TrackNumber,
        "totaltracks" => ItemKey::TrackTotal,
        "discnumber" => ItemKey::DiscNumber,
        "totaldiscs" => ItemKey::DiscTotal,
        // A record's words (0.15, decision 0097): its moods, its tags as grouping (a style by its name: `NAMED`).
        "mood" => ItemKey::Mood,
        "grouping" => ItemKey::ContentGroup,
        _ => return None,
    })
}

/// Writes `fields` into a file (each field's values as items; none: the field cleared), read back before it takes
/// the file's place.
fn write(turn: &Turn, path: &Path, fields: &[(String, Vec<String>)]) -> Result<()> {
    use lofty::tag::{ItemKey, ItemValue, TagItem};
    let named: Vec<(String, Vec<String>)> = fields.iter().filter(|(n, _)| NAMED.contains(&n.as_str())).cloned().collect();
    let keys: Vec<(lofty::tag::ItemKey, &Vec<String>)> = fields
        .iter()
        .filter(|(n, _)| !NAMED.contains(&n.as_str()))
        .map(|(n, v)| Ok((key_of(n).with_context(|| format!("no field {n}"))?, v)))
        .collect::<Result<_>>()?;
    let names: Vec<&str> = fields.iter().map(|(n, _)| n.as_str()).collect();
    cratarr_gate::retag::rewrite_named(
        turn,
        path,
        |tag| {
            for (k, values) in &keys {
                tag.remove_key(*k);
                let mut k = *k;
                if k == ItemKey::Bpm {
                    tag.remove_key(ItemKey::IntegerBpm);
                    if tag.tag_type() == lofty::tag::TagType::Id3v2 {
                        k = ItemKey::IntegerBpm;
                    }
                }
                for v in *values {
                    tag.push(TagItem::new(k, ItemValue::Text(v.clone())));
                }
            }
        },
        &named,
        |copy| {
            if !holds(&fields_of(copy, &names)?, fields) {
                bail!("the written fields did not read back as written");
            }
            Ok(())
        },
    )
}

step! {
/// One file: read again first; set aside where it no longer holds `from`; else `to` written.
pub(super) fn apply_one(turn: &Turn, path: &Path, from: &[(String, Vec<String>)], to: &[(String, Vec<String>)], moved: &str) -> Result<()> {
    let names: Vec<&str> = from.iter().chain(to).map(|(n, _)| n.as_str()).collect();
    if !holds(&fields_of(path, &names)?, from) {
        bail!("{moved}");
    }
    write(turn, path, to)
}
}

step! {
/// A file written whole (a length's fix): set aside where it is no longer as planned; else its original copied into
/// `keep` first and the change made, beside the file: where that fails the file is as it was, and its copy not needed. Its
/// copy and its print as written kept. `noted` has it with all its Undo needs, before the file changes: what stops this
/// after that finds it in the run's entry. A record's chosen cover (`covers::PICK`) is kept in the store as the run's (`run`:
/// its id, who wrote it), its print noted first; no file changes.
pub(super) fn apply_whole(turn: &Turn, served: Option<&cratarr_served::serve::Serve>, f: &mut FileWrite, keep: &Path, n: usize, run: (Option<i64>, Option<&str>), noted: impl FnOnce(&FileWrite)) -> Result<()> {
    let Some(w) = f.whole.clone() else { bail!("not a whole file's change") };
    if w.op == super::covers::PICK {
        let picked = w.kept.clone().context("the picture is no longer kept")?;
        return super::covers::keep_picked(served.context("Cratarr's own library is not open")?, &picked, run, |print| {
            f.whole = Some(cratarr_store::journal::Whole { wrote: Some(print.to_string()), ..w });
            noted(f);
        });
    }
    // A cover: its folder's picture and its tracks', from what `covers` kept.
    if w.op == "cover" {
        return super::covers::write_kept(turn, served, w.kept.as_ref().context("the picture is no longer kept")?, || noted(f));
    }
    if print(&f.path)? != w.planned {
        bail!("changed since it was planned");
    }
    if w.op == "reread" {
        f.whole = Some(cratarr_store::journal::Whole { wrote: Some(w.planned.clone()), ..w });
        return Ok(());
    }
    std::fs::create_dir_all(keep)?;
    let kept = keep.join(format!("{n}-{}", f.path.file_name().and_then(|x| x.to_str()).unwrap_or("track")));
    std::fs::copy(&f.path, &kept).with_context(|| format!("keeping {} first", f.path.display()))?;
    let path = f.path.clone();
    let changed = super::length_fixes::write(turn, &w.op, &path, w.ms, |made| {
        f.whole = Some(cratarr_store::journal::Whole { kept: Some(kept.clone()), wrote: Some(print(made)?), ..w.clone() });
        noted(f);
        Ok(())
    });
    if changed.is_err() {
        let _ = std::fs::remove_file(&kept);
    }
    changed
}
}

step! {
/// A file written whole put back: as planned already, nothing (false); as written, its copy back (true); else set aside.
pub(super) fn restore_whole(turn: &Turn, served: Option<&cratarr_served::serve::Serve>, path: &Path, w: &cratarr_store::journal::Whole) -> Result<bool> {
    // A record's chosen cover kept by the run: the cover shown before back, where the store still holds the run's.
    if w.op == super::covers::PICK {
        super::covers::undo_picked(served.context("Cratarr's own library is not open")?, w.kept.as_ref().context("its cover before is no longer kept")?, w.wrote.as_deref())?;
        return Ok(true);
    }
    if w.op == "cover" {
        super::covers::undo_kept(turn, served, w.kept.as_ref().context("its old cover is no longer kept")?, path)?;
        return Ok(true);
    }
    // A track added: to the trash, the one it replaced back.
    if w.op == "track" {
        cratarr_requests::app::track_fetch::undo_at(turn, served, w.kept.as_ref().context("that can no longer be undone")?, path)?;
        return Ok(true);
    }
    let now = print(path)?;
    if now == w.planned || w.kept.is_none() {
        return Ok(false);
    }
    if w.wrote.as_deref() != Some(now.as_str()) {
        bail!("changed since it was written");
    }
    let kept = w.kept.as_ref().context("its original is no longer kept")?;
    // Through a copy beside it: an Undo cut short must not leave half a track, which no Undo would take back.
    cratarr_gate::moves::replace_through_part(turn, path, |part| {
        std::fs::copy(kept, part).with_context(|| format!("{} not given back", path.display()))?;
        Ok(())
    })?;
    Ok(true)
}
}

/// Where a run keeps the originals of files it writes whole: beside the journal, under its server's data folder.
fn kept_dir(served: Option<&cratarr_served::serve::Serve>, run: &str) -> Result<PathBuf> {
    let served = served.context("Cratarr's own library is not open")?;
    let data = served.data_dir.clone().context("Cratarr's data folder is needed")?;
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_millis();
    Ok(Path::new(&data).join("run-files").join(format!("{at}-{run}")))
}

/// One file put back: already as it was before (an Undo cut short, a person's own undo): nothing to write, undone all
/// the same (false); holding what the run wrote: `before` written (true); else set aside ("changed since it was
/// written").
fn restore_one(turn: &Turn, path: &Path, after: &[(String, Vec<String>)], before: &[(String, Vec<String>)]) -> Result<bool> {
    let names: Vec<&str> = after.iter().chain(before).map(|(n, _)| n.as_str()).collect();
    let now = fields_of(path, &names)?;
    if holds(&now, before) {
        return Ok(false);
    }
    if !holds(&now, after) {
        bail!("changed since it was written");
    }
    write(turn, path, before).map(|()| true)
}

step! {
/// A run's entry in the journal while it writes. In before the first file, with every file's before and after, so whatever
/// stops the run nothing is lost: the files then say what was reached, and it is held to that (`settle`). A file written
/// whole comes in on its way, with all its Undo needs and before it changes (`whole_file`):
/// what its Undo needs comes of starting it, and a cover's Undo with its old pictures not kept yet would take the pictures
/// out of its tracks.
pub(super) struct RunEntry {
    journal: Arc<Journal>,
    #[cfg(not(any(test, feature = "test-utils")))]
    pub(super) id: Option<EventId>,
    #[cfg(any(test, feature = "test-utils"))]
    pub id: Option<EventId>,
    #[cfg(not(any(test, feature = "test-utils")))]
    pub(super) run: FileRun,
    #[cfg(any(test, feature = "test-utils"))]
    pub run: FileRun,
    /// The records not finished with, as the entry says them.
    cut: Vec<RunFailed>,
    saved: std::time::Instant,
}
}

impl RunEntry {
    step! {
    /// `keep`: as `Journal::record_run`. Nothing to write and nothing set aside: no entry.
    pub(super) fn begin(journal: Arc<Journal>, p: &Proposal, at: i64, account: Option<&str>, keep: i64) -> Self {
        let cut = cut_of(p);
        let files = p.files.iter().filter(|f| f.whole.is_none()).cloned().collect();
        let failed = p.failed.iter().chain(&cut).cloned().collect();
        let planned = cut.iter().map(|c| c.album.clone()).collect();
        let run = FileRun { what: p.kind.clone(), title: p.title.clone(), records: p.records.clone(), files, failed, planned };
        // Kept and writing in one step: a reading of the list in between would say it done before it wrote (F5).
        let id = (!p.files.is_empty() || !p.failed.is_empty()).then(|| journal.record_run_writing(at, &run, account.map(AccountId::from_raw).as_ref() /* I2: incoming next */, keep)).and_then(|kept| match kept {
            Ok(id) => Some(id),
            Err(e) => {
                tracing::warn!(target: "library", reason = %format!("{e:#}"), "a run of file changes not kept for Undo");
                None
            }
        });
        Self { journal, id, run, cut, saved: std::time::Instant::now() }
    }
    }

    step! {
    /// A file written whole, about to change: saved at once, at every file and not by `SAVE_EVERY`, as its Undo is in nothing
    /// else. Its own copy costs far more than this.
    pub(super) fn whole_file(&mut self, f: &FileWrite) {
        self.run.files.push(f.clone());
        self.save();
    }
    }

    step! {
    /// An album finished: what it wrote takes the place of what it planned, and `failed` is all the run set aside so far.
    pub(super) fn album_done(&mut self, album: &str, wrote: Vec<FileWrite>, failed: &[RunFailed]) {
        self.cut.retain(|c| c.album != album);
        self.run.planned.retain(|a| a != album);
        self.run.files.retain(|f| f.album != album);
        self.run.files.extend(wrote);
        self.run.failed = failed.iter().chain(&self.cut).cloned().collect();
        if self.saved.elapsed() >= SAVE_EVERY {
            self.save();
        }
    }
    }

    fn save(&mut self) {
        let Some(id) = self.id else { return };
        if let Err(e) = self.journal.update_run(id, &self.run, None) {
            tracing::warn!(target: "library", reason = %format!("{e:#}"), "a run's progress not kept");
        }
        self.saved = std::time::Instant::now();
    }

    /// The run over, every album done: its Undo's token, where it is kept.
    fn end(&mut self) -> Option<String> {
        self.save();
        let id = self.id?;
        self.journal.run_ended(id);
        if self.run.files.is_empty() && self.run.failed.is_empty() {
            if let Err(e) = self.journal.forget_run(id) {
                tracing::warn!(target: "library", reason = %format!("{e:#}"), "a run that came to nothing still kept");
            }
            return None;
        }
        Some(format!("{RUN}{id}"))
    }
}

/// The one turn over the libraries' files (0092's one lock): one per Cratarr, made where it is put together and handed to
/// every writer of them. Before each turn is handed out, in the lock, every run a stop cut off is held to what it wrote
/// (`settle`).
pub fn turns(journal: Arc<Journal>) -> cratarr_gate::turn::Turns {
    cratarr_gate::turn::Turns::new(move || {
        if let Err(e) = settle(&journal) {
            tracing::warn!(target: "library", reason = %format!("{e:#}"), "a run cut off not read");
        }
    })
}

/// The runs a stop cut off, at start: a turn alone would leave them for the next, and what writes outside the one turn (a
/// person's tagger, a fix) could write the same meanwhile.
pub async fn settle_cut_off(incoming: Arc<super::incoming::IncomingService>) {
    drop(incoming.turn().await);
}

/// Each run a stop cut off held to the files it reached. Its entry names every file it planned, and once anything else has
/// written the same into one of them neither its page nor its Undo can tell that file from its own, so what the files say
/// is taken now, before anything writes again. A record with a file that cannot be read is read again next time: a mount
/// not up yet says nothing of what was written, and until then that file stays. Blocking.
fn settle(journal: &Journal) -> Result<()> {
    for (id, _, mut run, undone) in journal.file_runs_since(0)? {
        if undone || run.planned.is_empty() {
            continue;
        }
        let planned = std::mem::take(&mut run.planned);
        let mut unread = Vec::new();
        run.files.retain(|f| {
            if f.undone || !planned.contains(&f.album) {
                return true;
            }
            reached(f).unwrap_or_else(|e| {
                tracing::warn!(target: "library", file = %f.path.display(), reason = %format!("{e:#}"), "a file of a run cut off not read");
                unread.push(f.album.clone());
                true
            })
        });
        run.planned = planned.into_iter().filter(|a| unread.contains(a)).collect();
        journal.update_run(id, &run, None)?;
    }
    Ok(())
}

/// Starts a run of a proposal's ticked records (an administrator's yes, given by the route): one album at a time under
/// the one lock, each file's failure set aside with its reason, the run kept in the journal. Returns its first status
/// ("waiting" while another run holds the lock).
pub fn start<H: IncomingHost>(app: &Arc<H>, p: Proposal, acting: &cratarr_core::serve::who::Acting) -> Status {
    start_on(app.clone(), p, acting)
}

/// `start`, on its host.
#[allow(clippy::await_holding_invalid_type, reason = "0092's one turn over the libraries' files: one change at a time by design")]
pub fn start_on(app: Arc<dyn IncomingHost>, p: Proposal, acting: &cratarr_core::serve::who::Acting) -> Status {
    let id =format!("{LIVE}{}", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let albums = albums_of(&p.files);
    let mut status = Status {
        id: id.clone(),
        what: p.kind.clone(),
        title: p.title.clone(),
        state: cratarr_base::app::file_runs_base::RunState::Waiting,
        done: 0,
        of: albums.len(),
        failed: p.failed.clone(),
        at: None,
        undo: None,
        undone: false,
        albums: albums.len(),
    };
    for (album, _) in &albums {
        set_state(album, FilesState { facts: None, state: "waiting".into(), done: None, of: None, run: Some(id.clone()), at: None });
    }
    tell(app.journal().key(), &status);
    let first = status.clone();
    let account = (acting).account().map(ToString::to_string);
    cratarr_core::run::spawn(async move {
        let turn = app.incoming().turn().await;
        status.state = cratarr_base::app::file_runs_base::RunState::Writing;
        tell(app.journal().key(), &status);
        let at = cratarr_store::app::moment::now_secs();
        // Shared with the blocking pool: a file written whole goes into it from there.
        let entry = Arc::new(Mutex::new(RunEntry::begin(app.journal().clone(), &p, at, account.as_deref(), i64::from(app.incoming().trash_days()) * 86_400)));
        for (album, files) in albums {
            let of = files.len();
            set_state(&album, FilesState { facts: None, state: "writing".into(), done: Some(0), of: Some(of), run: Some(id.clone()), at: None });
            let (keep, noted, served, t) = (kept_dir(app.served().as_deref(), &id), entry.clone(), app.served().clone(), turn.clone());
            let (run, who) = (entry.lock().unwrap_or_else(|e| e.into_inner()).id, account.clone());
            let done = cratarr_core::run::spawn_blocking(move || {
                let mut ok = Vec::new();
                let mut failed = Vec::new();
                let mut seen = Vec::new();
                for (n, mut f) in files.into_iter().enumerate() {
                    let wrote = match (&f.whole, &keep) {
                        (None, _) => apply_one(&t, &f.path, &f.before, &f.after, "changed since it was planned"),
                        (Some(_), Ok(keep)) => apply_whole(&t, served.as_deref(), &mut f, keep, n, (run, who.as_deref()), |f| noted.lock().unwrap_or_else(|e| e.into_inner()).whole_file(f)),
                        (Some(_), Err(e)) => Err(anyhow::anyhow!("{e:#}")),
                    };
                    match wrote {
                        Ok(()) => ok.push(f),
                        Err(e) => {
                            failed.push((f.path.file_name().and_then(|n| n.to_str()).map(str::to_string), cratarr_store::app::error::plain(format!("{e:#}"))));
                            seen.push(f.path);
                        }
                    }
                }
                (ok, failed, seen)
            })
            .await;
            let (ok, failed, seen) = done.unwrap_or_else(|e| (Vec::new(), vec![(None, e.to_string())], Vec::new()));
            let record = p.records.iter().find(|r| r.album == album);
            let changed = failed.iter().any(|(_, why)| why.contains("changed since"));
            status.failed.extend(failed.into_iter().map(|(file, why)| RunFailed {
                album: album.clone(),
                title: record.map(|r| r.title.clone()),
                artist: record.map(|r| r.artist.clone()),
                file,
                why,
            }));
            let (wrote, again): (usize, Vec<PathBuf>) = (ok.len(), ok.iter().map(|f| f.path.clone()).chain(seen).collect());
            entry.lock().unwrap_or_else(|e| e.into_inner()).album_done(&album, ok, &status.failed);
            // The written files read again, and those set aside too: the catalogue learns what changed them.
            reread(app.served().clone(), &again).await;
            set_state(
                &album,
                FilesState {
                    facts: None,
                    state: if changed { "changed" } else { "written" }.into(),
                    done: Some(wrote),
                    of: Some(of),
                    run: Some(id.clone()),
                    at: Some(cratarr_store::app::moment::now_secs()),
                },
            );
            status.done += 1;
            tell(app.journal().key(), &status);
            tokio::time::sleep(PACE).await;
        }
        let kept = entry.lock().unwrap_or_else(|e| e.into_inner()).end();
        if let Some(kept) = kept {
            let mut states = STATES.lock().unwrap_or_else(|e| e.into_inner());
            for s in states.get_or_insert_with(HashMap::new).values_mut().filter(|s| s.run.as_deref() == Some(id.as_str())) {
                s.run = Some(kept.clone());
            }
            status.undo = Some(kept);
        }
        status.state = cratarr_base::app::file_runs_base::RunState::Done;
        status.at = Some(at);
        tracing::info!(target: "library", what = %status.what, albums = status.of, failed = status.failed.len(), "files changed");
        tell(app.journal().key(), &status);
        if let Some(kept) = &status.undo {
            // Its id from now on: the kept run's.
            LIVE_RUNS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).remove(&(app.journal().key(), id.clone()));
            let _ = channel().send(Status { id: kept.clone(), ..status.clone() });
        }
    });
    first
}

/// A change a writer makes itself (a track added to its record: its fetch's own steps), made under the one lock and kept as a run
/// (decision 0092's writers' map, 0.14): in Changes to files, its Undo the run's. `plan` says what it will write, reading only;
/// the run is kept with that before anything changes ("in before its first file"), then the plan's `write` makes the change, and
/// the run is closed with what was written. A stop between leaves the run cut off, held at the next turn to what its files say
/// (`settle`). `kept`: where the change keeps what its Undo needs; a run that names it, its file in place, is this change made
/// before, a stop having come before its run was closed: taken up, nothing written again (DS5). Returns the run's status, its
/// Undo the kept run's.
pub async fn made<H: IncomingHost>(app: &Arc<H>, kept: PathBuf, plan: impl FnOnce(&Turn) -> Result<Planned> + Send + 'static, acting: &cratarr_core::serve::who::Acting) -> Result<Status> {
    made_on(&**app, kept, plan, None, acting).await
}

/// `made`, `also` written in the commit that closes the run, given its Undo (RN's R2: a step that journals commits its row with its
/// entry, or neither).
pub async fn made_with<H: IncomingHost>(app: &Arc<H>, kept: PathBuf, plan: impl FnOnce(&Turn) -> Result<Planned> + Send + 'static, also: Option<cratarr_store::intake::Also>, acting: &cratarr_core::serve::who::Acting) -> Result<Status> {
    made_on(&**app, kept, plan, also, acting).await
}

/// `made`, on its host.
#[allow(clippy::await_holding_invalid_type, reason = "0092's one turn over the libraries' files: one change at a time by design")]
async fn made_on(app: &dyn IncomingHost, kept: PathBuf, plan: impl FnOnce(&Turn) -> Result<Planned> + Send + 'static, also: Option<cratarr_store::intake::Also>, acting: &cratarr_core::serve::who::Acting) -> Result<Status> {
    let turn = app.incoming().turn().await;
    if let Some((id, at, run)) = made_before(app.journal(), &kept)? {
        return taken_up(app.journal(), id, at, run, also);
    }
    let at = cratarr_store::app::moment::now_secs();
    let account = (acting).account().map(ToString::to_string);
    let keep = i64::from(app.incoming().trash_days()) * 86_400;
    let (journal, t) = (app.journal().clone(), turn.clone());
    let (Planned { proposal: p, write }, id) = cratarr_core::run::spawn_blocking(move || kept_planned(&journal, &t, plan, at, account.as_deref(), keep)).await??;
    let t = turn.clone();
    let wrote = cratarr_core::run::spawn_blocking(move || write(&t)).await.map_err(anyhow::Error::from).and_then(|w| w);
    if let Err(e) = wrote {
        failed_change(app.journal(), id, &p, &e);
        return Err(e);
    }
    closed(app.journal(), id, at, &p, also)
}

/// A change planned (`plan`) and its run kept, and writing, before anything changes: cut off until it is closed, so a stop finds
/// it. Blocking.
fn kept_planned(journal: &Journal, t: &Turn, plan: impl FnOnce(&Turn) -> Result<Planned>, at: i64, account: Option<&str>, keep: i64) -> Result<(Planned, EventId)> {
    let planned = plan(t)?;
    let id = journal.record_run_writing(at, &begun(&planned.proposal), account.map(AccountId::from_raw).as_ref() /* I2: incoming next */, keep).context("Nothing was changed: the change could not be kept for its Undo")?;
    Ok((planned, id))
}

/// A change made (`p`, kept as run `id` at `at`): its run closed in one commit, `also` given its Undo; its records said written.
fn closed(journal: &Journal, id: EventId, at: i64, p: &Proposal, also: Option<cratarr_store::intake::Also>) -> Result<Status> {
    let token = format!("{RUN}{id}");
    let run = FileRun { failed: p.failed.clone(), planned: Vec::new(), ..begun(p) };
    close_run(journal, id, &run, &token, also)?;
    for (album, files) in albums_of(&p.files) {
        set_state(&album, FilesState { facts: None, state: "written".into(), done: Some(files.len()), of: Some(files.len()), run: Some(token.clone()), at: Some(at) });
    }
    let status = kept_status(id, at, &run, false);
    tracing::info!(target: "library", what = %status.what, albums = status.of, "files changed");
    let _ = channel().send(status.clone());
    Ok(status)
}

/// A kept run (`run`, its token `token`) closed in one commit, `also` given its Undo, and no longer writing. Not closed, its files
/// changed and its run kept cut off: the next turn holds it to them, as after a stop.
fn close_run(journal: &Journal, id: EventId, run: &FileRun, token: &str, also: Option<cratarr_store::intake::Also>) -> Result<()> {
    let closed = journal.write(|tx| {
        tx.update_run(id, run)?;
        if let Some(also) = also {
            also(tx, token)?;
        }
        Ok(())
    });
    journal.run_ended(id);
    closed.inspect_err(|e| tracing::error!(target: "library", run = %token, reason = %format!("{e:#}"), "a change made and its run not closed"))
}

/// A planned change kept as a run before it writes: its files as they will be, each of its records cut off until it is closed.
fn begun(p: &Proposal) -> FileRun {
    FileRun {
        what: p.kind.clone(),
        title: p.title.clone(),
        records: p.records.clone(),
        files: p.files.clone(),
        failed: p.failed.iter().cloned().chain(cut_of(p)).collect(),
        planned: albums_of(&p.files).into_iter().map(|(album, _)| album).collect(),
    }
}

/// Each album of a proposal said cut off: what its run's entry holds until the album is done.
fn cut_of(p: &Proposal) -> Vec<RunFailed> {
    albums_of(&p.files)
        .into_iter()
        .map(|(album, _)| {
            let r = p.records.iter().find(|r| r.album == album);
            RunFailed { title: r.map(|r| r.title.clone()), artist: r.map(|r| r.artist.clone()), album, file: None, why: CUT.into() }
        })
        .collect()
}

/// A planned change whose writing failed: what it reached kept with its Undo and why it failed; where it reached nothing, the run
/// forgotten, as no change was made.
fn failed_change(journal: &Journal, id: EventId, p: &Proposal, e: &anyhow::Error) {
    let reached: Vec<FileWrite> = p.files.iter().filter(|f| reached(f).unwrap_or(true)).cloned().collect();
    let settled = if reached.is_empty() {
        journal.forget_run(id)
    } else {
        let why = cratarr_store::app::error::plain(format!("{e:#}"));
        let failed = cut_of(p).into_iter().map(|f| RunFailed { why: why.clone(), ..f });
        journal.update_run(id, &FileRun { files: reached, failed: p.failed.iter().cloned().chain(failed).collect(), planned: Vec::new(), ..begun(p) }, None)
    };
    journal.run_ended(id);
    if let Err(k) = settled {
        tracing::warn!(target: "library", run = %format!("{RUN}{id}"), reason = %format!("{k:#}"), "a change that failed not settled: read at the next turn");
    }
}

/// The run a change that keeps what its Undo needs at `kept` was made by already: one not undone that names it, its file in place.
/// A stop came before that run was closed; the next turn has held it to its files (`settle`).
fn made_before(journal: &Journal, kept: &Path) -> Result<Option<(EventId, i64, FileRun)>> {
    let names = |f: &FileWrite| !f.undone && f.path.exists() && f.whole.as_ref().and_then(|w| w.kept.as_deref()) == Some(kept);
    Ok(journal.file_runs_since(0)?.into_iter().find(|(_, _, run, undone)| !undone && run.files.iter().any(names)).map(|(id, at, run, _)| (id, at, run)))
}

/// A change made before taken up (DS5): its run closed now, no longer cut off, with `also` given its Undo; nothing written again.
fn taken_up(journal: &Journal, id: EventId, at: i64, mut run: FileRun, also: Option<cratarr_store::intake::Also>) -> Result<Status> {
    let token = format!("{RUN}{id}");
    run.failed.retain(|f| f.why != CUT);
    close_run(journal, id, &run, &token, also)?;
    tracing::info!(target: "library", run = %token, "a change made before a stop taken up");
    Ok(kept_status(id, at, &run, false))
}

/// A kept run's status, from the journal.
fn kept_status(id: i64, at: i64, run: &FileRun, undone: bool) -> Status {
    let albums = albums_of(&run.files).len();
    Status {
        id: format!("{RUN}{id}"),
        what: run.what.clone(),
        title: run.title.clone(),
        state: cratarr_base::app::file_runs_base::RunState::Done,
        done: run.records.len(),
        of: run.records.len(),
        failed: run.failed.clone(),
        at: Some(at),
        undo: Some(format!("{RUN}{id}")),
        undone,
        albums,
    }
}

/// Every run since `since`: those going, then those kept and the album actions, newest first.
pub fn runs<H: IncomingHost>(app: &Arc<H>, since: i64) -> Result<Vec<Status>> {
    runs_on(&**app, since)
}

/// `runs`, on its host.
fn runs_on(app: &dyn IncomingHost, since: i64) -> Result<Vec<Status>> {
    let key = app.journal().key();
    let mut out: Vec<Status> = LIVE_RUNS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|l| l.iter().filter(|((j, _), _)| *j == key).map(|(_, s)| s.clone()).collect()).unwrap_or_default();
    out.retain(|s| s.state != cratarr_base::app::file_runs_base::RunState::Done);
    let mut kept: Vec<Status> = app.journal().file_runs_since(since)?.into_iter().map(|(id, at, run, undone)| kept_status(id, at, &run, undone)).collect();
    kept.extend(app.journal().album_events_since(since)?.iter().filter(|(id, ..)| !out.iter().any(|s| s.id == format!("{MOVE}{id}"))).map(|(id, at, e, undone)| moved_status(app, *id, *at, e, *undone)));
    kept.sort_by(|a, b| b.at.cmp(&a.at));
    out.extend(kept);
    Ok(out)
}

/// What an album action is called on the list, and its title (a keep or a move as Incoming names it as it goes).
fn named(app: &dyn IncomingHost, e: &cratarr_store::journal::Event) -> (&'static str, String) {
    use cratarr_store::journal::Event;
    match e {
        Event::AlbumAdopted { source, title, from_dir, to_dir, .. } => app.incoming().adopted_named(source, from_dir.0, to_dir.0, title),
        Event::AlbumReplaced { title, .. } => ("replace", format!("Replaced: {title}")),
        Event::AlbumRejected { title, .. } => ("delete", format!("Deleted: {title}")),
        Event::AlbumCopied { source, title, to_dir, .. } => app.incoming().copied_named(source, to_dir.0, title),
        Event::AlbumReplacedFromCopy { source, title, from_dir, to_dir, .. } => app.incoming().replaced_from_named(source, from_dir.0, to_dir.0, title),
    }
}

/// An album action's status, from the journal.
fn moved_status(app: &dyn IncomingHost, id: i64, at: i64, e: &cratarr_store::journal::Event, undone: bool) -> Status {
    let (what, title) = named(app, e);
    Status { id: format!("{MOVE}{id}"), what: what.into(), title, state: cratarr_base::app::file_runs_base::RunState::Done, done: 1, of: 1, failed: Vec::new(), at: Some(at), undo: Some(format!("{MOVE}{id}")), undone, albums: 1 }
}

/// An album action told on the list as it goes (`track`): moving, then adding until its library has read it, then done
/// with its Undo; or failed, with why.
pub struct Tracked {
    status: Status,
    /// The journal its Undo is kept in (`Journal::key`).
    journal: u64,
}

/// An album action starting (`what`: keep, move, replace; `title` as the list names it), kept in `journal`: told moving.
pub fn track(journal: &Journal, what: &str, title: String) -> Tracked {
    let status = Status {
        id: format!("{LIVE}{}", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)),
        what: what.into(),
        title,
        state: cratarr_base::app::file_runs_base::RunState::Writing,
        done: 0,
        of: 1,
        failed: Vec::new(),
        at: None,
        undo: None,
        undone: false,
        albums: 1,
    };
    tell(journal.key(), &status);
    Tracked { status, journal: journal.key() }
}

impl Tracked {
    /// It could not be done: why, and done.
    pub fn failed(mut self, album: &str, why: String) {
        self.status.failed.push(RunFailed { album: album.into(), title: None, artist: None, file: None, why });
        self.end(None);
    }

    /// Its files moved (`undo`: the action's journal id): adding while `added` says its library has not read it yet,
    /// asked every few seconds for at most `ADDING_MOST`, then done.
    pub fn moved<F, Fut>(mut self, undo: Option<String>, added: F)
    where
        F: Fn() -> Fut + Send + 'static,
        Fut: std::future::Future<Output = bool> + Send,
    {
        self.status.state = cratarr_base::app::file_runs_base::RunState::Adding;
        self.status.done = 1;
        tell(self.journal, &self.status);
        cratarr_core::run::spawn(async move {
            let started = std::time::Instant::now();
            while started.elapsed() < ADDING_MOST && !added().await {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            }
            self.end(undo);
        });
    }

    fn end(mut self, undo: Option<String>) {
        self.status.state = cratarr_base::app::file_runs_base::RunState::Done;
        self.status.at = Some(cratarr_store::app::moment::now_secs());
        self.status.undo = undo.map(|id| format!("{MOVE}{id}"));
        tell(self.journal, &self.status);
        // Its id from now on: the journal's, as the list reads it.
        if let Some(kept) = self.status.undo.clone() {
            let _ = channel().send(Status { id: kept, ..self.status.clone() });
        }
    }
}

/// A kept run's id as the journal's.
fn kept_id(token: &str) -> Result<i64> {
    token.strip_prefix(RUN).and_then(|n| n.parse().ok()).context("Not a kept run")
}

step! {
/// Whether a file of a run cut off holds what the run was to write: its entry cannot say, a file it never reached being in
/// it too. A file written whole is in it on its way, so one the stop caught before it took the file's place is still as
/// planned; a cover is in it from before its first change, and its Undo is right however far it got. An error says neither.
pub(super) fn reached(f: &FileWrite) -> Result<bool> {
    if let Some(w) = &f.whole {
        // A track added: by what its Undo keeps, written before its album changed.
        if w.op == "track" {
            return cratarr_requests::app::track_fetch::reached(w.kept.as_ref().context("its Undo is no longer kept")?);
        }
        return Ok(w.op == "cover" || print(&f.path)? != w.planned);
    }
    let names: Vec<&str> = f.after.iter().chain(&f.before).map(|(n, _)| n.as_str()).collect();
    let now = fields_of(&f.path, &names)?;
    Ok(holds(&now, &f.after) && !holds(&now, &f.before))
}
}

/// A kept run, its records as written; an album action, its folder before and after.
pub async fn run<H: IncomingHost>(app: &Arc<H>, token: &str) -> Result<(Status, PlanView)> {
    run_on(&**app, token).await
}

/// `run`, on its host.
async fn run_on(app: &dyn IncomingHost, token: &str) -> Result<(Status, PlanView)> {
    if let Some(id) = token.strip_prefix(MOVE).and_then(|n| n.parse::<i64>().ok()) {
        use cratarr_store::journal::Event;
        let entry = app.journal().get(id)?.filter(|e| e.applied).context("That is no longer kept")?;
        let status = moved_status(app, id, entry.at, &entry.event, entry.undone);
        let folders = app.library().catalogue().folders();
        let place = |(f, rel): &(i64, String)| folders.get(cratarr_domain::ids::FolderKey::of_row(*f)).map_or_else(|| rel.clone(), |root| root.join(rel).display().to_string());
        let (album, title, before, after, files) = match &entry.event {
            Event::AlbumAdopted { album_id, title, from_dir, to_dir, moves, .. } => (album_id, title, vec![place(from_dir)], vec![place(to_dir)], moves.len()),
            Event::AlbumReplaced { album_id, title, moves, .. } => (album_id, title, Vec::new(), Vec::new(), moves.len()),
            Event::AlbumCopied { album_id, title, from_dir, to_dir, copies, .. } => (album_id, title, vec![place(from_dir)], vec![place(to_dir)], copies.len()),
            Event::AlbumReplacedFromCopy { album_id, title, copies, .. } => (album_id, title, Vec::new(), Vec::new(), copies.len()),
            Event::AlbumRejected { album_id, title, folder, dir, token, .. } => {
                // A delete keeps no list of its files: they are those of its folder in the trash, or back in its place once undone.
                let lies = folders.get(*folder).map(|root| if entry.undone { root.join(dir) } else { root.join(cratarr_store::catalogue::TRASH_DIR).join(token) });
                let files = match lies {
                    Some(at) => cratarr_core::run::spawn_blocking(move || super::incoming::files_under(&at).len()).await?,
                    None => 0,
                };
                (album_id, title, vec![place(&(folder.number(), dir.clone()))], vec!["the trash".to_string()], files)
            }
        };
        let fields = if before.is_empty() { Vec::new() } else { vec![FieldView { field: "folder".into(), track: None, library: None, before, after, from: status.what.clone(), certainty: None, options: Vec::new() }] };
        // Every file went at once, so all of them were written: the page shows a record, and its Undo, by what was written.
        let record = RecordView { album: album.clone(), title: title.clone(), artist: String::new(), files, fields, written: Some(files), undone: Some(entry.undone), stamp: None };
        let sheet = PlanView { kind: status.what.clone(), title: status.title.clone(), records: vec![record], making: false };
        return Ok((status, sheet));
    }
    let id = kept_id(token)?;
    let (run, at, undone) = app.journal().file_run(id)?.context("That run is no longer kept")?;
    let mut sheet = view(app.served().as_deref(), &run.what, &run.title, &run.records, &run.files, true);
    // Cut off and not read yet (`settle`): its entry names more than it wrote, so the files say.
    if !run.planned.is_empty() {
        let files: Vec<FileWrite> = run.files.iter().filter(|f| run.planned.contains(&f.album)).cloned().collect();
        let wrote = cratarr_core::run::spawn_blocking(move || files.into_iter().filter(|f| reached(f).unwrap_or(false)).map(|f| f.album).collect::<Vec<_>>()).await?;
        for r in sheet.records.iter_mut().filter(|r| run.planned.contains(&r.album)) {
            r.written = Some(wrote.iter().filter(|a| **a == r.album).count());
        }
    }
    Ok((kept_status(id, at, &run, undone), sheet))
}

/// Undoes a run (`r…`), or its records `albums`: each file put back where it still holds what the run wrote, the
/// others set aside ("changed since it was written"). Its status, `undone` once all of it is.
pub async fn undo<H: IncomingHost>(app: &Arc<H>, token: &str, albums: Option<Vec<String>>, acting: &cratarr_core::serve::who::Acting) -> Result<Status> {
    undo_on(app.clone(), token, albums, acting).await
}

/// `undo`, on its host.
#[allow(clippy::await_holding_invalid_type, reason = "0092's one turn over the libraries' files: one change at a time by design")]
async fn undo_on(app: Arc<dyn IncomingHost>, token: &str, albums: Option<Vec<String>>, acting: &cratarr_core::serve::who::Acting) -> Result<Status> {
    // An album action: its own Undo (Incoming's), then its status as the list has it.
    if let Some(key) = token.strip_prefix(MOVE) {
        app.incoming().undo(key, acting).await.map_err(|e| anyhow::anyhow!("{e}"))?;
        let id: i64 = key.parse().context("Not an album action")?;
        let entry = app.journal().get(id)?.context("That is no longer kept")?;
        let status = moved_status(&*app, id, entry.at, &entry.event, true);
        tell(app.journal().key(), &status);
        return Ok(status);
    }
    let id = kept_id(token)?;
    let (run, at, undone) = app.journal().file_run(id)?.context("That run is no longer kept")?;
    if undone {
        bail!("Already undone");
    }
    let mut todo: Vec<String> = Vec::new();
    for f in run.files.iter().filter(|f| !f.undone && albums.as_ref().is_none_or(|a| a.contains(&f.album))) {
        if !todo.contains(&f.album) {
            todo.push(f.album.clone());
        }
    }
    if todo.is_empty() {
        bail!("Nothing to undo");
    }
    // As a run writes (0092): in the background under the one lock, an album at a time, told as it goes; the answer is
    // its first status. (Once one blocking batch: with 57 records on a slow disk the page's call waited minutes.)
    let mut status = kept_status(id, at, &run, false);
    (status.state, status.done, status.of, status.failed) = (cratarr_base::app::file_runs_base::RunState::Waiting, 0, todo.len(), Vec::new());
    for album in &todo {
        set_state(album, FilesState { facts: None, state: "waiting".into(), done: None, of: None, run: Some(token.to_string()), at: None });
    }
    tell(app.journal().key(), &status);
    let (token, first) = (token.to_string(), status.clone());
    cratarr_core::run::spawn(async move {
        let turn = app.incoming().turn().await;
        // Read again in the turn: another Undo may have taken some of it meanwhile, a run cut off been held to what it
        // wrote. Its files by their place in this reading, so an album's are found here and not before.
        let Ok(Some((mut run, at, _))) = app.journal().file_run(id) else { return };
        status.state = cratarr_base::app::file_runs_base::RunState::Writing;
        tell(app.journal().key(), &status);
        for album in todo {
            let files: Vec<(usize, FileWrite)> = run.files.iter().enumerate().filter(|(_, f)| f.album == album && !f.undone).map(|(i, f)| (i, f.clone())).collect();
            let of = files.len();
            set_state(&album, FilesState { facts: None, state: "writing".into(), done: Some(0), of: Some(of), run: Some(token.clone()), at: None });
            let (cat, served, t) = (app.library().catalogue(), app.served().clone(), turn.clone());
            let results = cratarr_core::run::spawn_blocking(move || {
                files
                    .into_iter()
                    .map(|(i, f)| {
                        // Where its file is now (CU17, LI5): under the folder whose path held it when the run wrote it, at that
                        // folder's path now, a Change folder or two since; under a folder parked since, not on the server; under
                        // none, where it was written (the Undo adds no gate the run lacked).
                        let path = match cat.path_now(&f.path, at) {
                            Ok(cratarr_store::catalogue::FileNow::At(p)) => p,
                            Ok(cratarr_store::catalogue::FileNow::Away) => return (i, f.path.clone(), Err(anyhow::anyhow!("Its library isn't on the server"))),
                            Ok(cratarr_store::catalogue::FileNow::Unheld) => f.path.clone(),
                            Err(e) => {
                                tracing::warn!(target: "library", reason = %format!("{e:#}"), "where a run's file is now not read: undone where it was written");
                                f.path.clone()
                            }
                        };
                        let back = match &f.whole {
                            Some(w) => restore_whole(&t, served.as_deref(), &path, w),
                            None => restore_one(&t, &path, &f.after, &f.before),
                        };
                        (i, path, back)
                    })
                    .collect::<Vec<_>>()
            })
            .await
            .unwrap_or_default();
            let mut back = Vec::new();
            for (i, path, r) in results {
                match r {
                    Ok(wrote) => {
                        run.files[i].undone = true;
                        if wrote {
                            back.push(path);
                        }
                    }
                    Err(e) => status.failed.push(failed_of(&run.records, &album, &path, &e)),
                }
            }
            let changed = status.failed.iter().any(|f| f.album == album);
            set_state(
                &album,
                FilesState {
                    facts: None,
                    state: if changed { "changed" } else { "differs" }.into(),
                    done: None,
                    of: None,
                    run: changed.then(|| token.clone()),
                    at: changed.then(cratarr_store::app::moment::now_secs),
                },
            );
            reread(app.served().clone(), &back).await;
            // Kept after each album, so an Undo cut short (a restart) is not done twice.
            let all = run.files.iter().all(|f| f.undone);
            if let Err(e) = app.journal().update_run(id, &run, all.then(cratarr_store::app::moment::now_secs)) {
                tracing::warn!(target: "library", reason = %format!("{e:#}"), "an undo's progress not kept");
            }
            status.done += 1;
            tell(app.journal().key(), &status);
            tokio::time::sleep(PACE).await;
        }
        let all = run.files.iter().all(|f| f.undone);
        // T-COU-21 (COU.20): a 0.17 Change cover's pick, carried into Cratarr's store at 0.18's step, goes with its run's Undo, so the
        // cover shown before the run shows again.
        if run.files.iter().any(|f| f.undone && f.whole.as_ref().is_some_and(|w| w.op == "cover"))
            && let Some(served) = app.served().clone()
        {
            let cat = served.catalogue().clone();
            match cratarr_core::run::spawn_blocking(move || cat.drop_covers_of_run(id)).await {
                Ok(Ok(records)) if !records.is_empty() => {
                    if let Err(e) = cratarr_core::run::spawn_blocking(move || served.refresh(cratarr_core::run::job::ByHand::hand_edit().into())).await.map_err(anyhow::Error::from).and_then(|r| r) {
                        tracing::warn!(target: "library", reason = %format!("{e:#}"), "the library not built after a cover's Undo");
                    }
                }
                Ok(Ok(_)) => {}
                Ok(Err(e)) => tracing::warn!(target: "library", reason = %format!("{e:#}"), "a carried cover pick not dropped with its run"),
                Err(e) => tracing::warn!(target: "library", reason = %e, "a carried cover pick not dropped with its run"),
            }
        }
        let failed = std::mem::take(&mut status.failed);
        status = Status { failed, ..kept_status(id, at, &run, all) };
        tracing::info!(target: "library", what = %status.what, undone = all, failed = status.failed.len(), "file changes undone");
        tell(app.journal().key(), &status);
    });
    Ok(first)
}

/// A file set aside, with its record's title and artist (a record set aside whole has no files in the run to name it).
fn failed_of(records: &[RunRecord], album: &str, path: &Path, e: &anyhow::Error) -> RunFailed {
    let r = records.iter().find(|r| r.album == album);
    RunFailed {
        album: album.to_string(),
        title: r.map(|r| r.title.clone()),
        artist: r.map(|r| r.artist.clone()),
        file: path.file_name().and_then(|n| n.to_str()).map(str::to_string),
        why: cratarr_store::app::error::plain(format!("{e:#}")),
    }
}

/// The files by album, in order.
fn albums_of(files: &[FileWrite]) -> Vec<(String, Vec<FileWrite>)> {
    let mut out: Vec<(String, Vec<FileWrite>)> = Vec::new();
    for f in files {
        match out.iter_mut().find(|(a, _)| *a == f.album) {
            Some((_, v)) => v.push(f.clone()),
            None => out.push((f.album.clone(), vec![f.clone()])),
        }
    }
    out
}

/// Written files read again at once, their analyses carried over (`Serve::reread`).
async fn reread(served: Option<std::sync::Arc<cratarr_served::serve::Serve>>, paths: &[PathBuf]) {
    if paths.is_empty() {
        return;
    }
    let Some(served) = served else { return };
    // Files only: a cover's run names its folder (its tracks read again by `covers`).
    let paths: Vec<PathBuf> = paths.iter().filter(|p| !p.is_dir()).cloned().collect();
    let _ = cratarr_core::run::spawn_blocking(move || served.reread(cratarr_core::run::job::ByHand::hand_edit().into(), &paths)).await;
}

/// Test helpers, for this module's tests and those moved up to the top (`app::incoming_tests_top`).
#[cfg(any(test, feature = "test-utils"))]
pub mod testing {
    // Shared with the tests of the crates above (test-utils): idle where no test calls it.
    #![cfg_attr(not(test), allow(dead_code, unused_imports))]
    use super::*;
            use cratarr_base::app::file_runs_base::Proposal;

    pub fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    pub fn tag_write(album: &str, path: &Path, after: &[&str]) -> FileWrite {
        FileWrite {
            album: album.into(),
            path: path.into(),
            track: None,
            before: vec![("releasetype".into(), Vec::new())],
            after: vec![("releasetype".into(), s(after))],
            from: Vec::new(),
            undone: false,
            whole: None,
        }
    }

    pub fn proposal(files: Vec<FileWrite>) -> Proposal {
        let records = ["a", "b"].map(|a| RunRecord { album: a.into(), title: a.to_uppercase(), artist: "X".into() }).to_vec();
        Proposal { kind: "types".into(), title: "Types".into(), records, files, failed: Vec::new() }
    }

    pub fn entry(p: &Proposal) -> (Arc<Journal>, RunEntry) {
        let j = Arc::new(Journal::open(None).unwrap());
        (j.clone(), RunEntry::begin(j, p, 100, None, 1000))
    }

    /// `a`'s file written, `b`'s not, then a stop inside the second before the next save: as a restart finds it.
    pub fn cut_after_the_first(j: &Arc<Journal>, p: &Proposal) -> i64 {
        let mut e = RunEntry::begin(j.clone(), p, cratarr_store::app::moment::now_secs(), None, 1000);
        let first = p.files[0].clone();
        apply_one(&cratarr_gate::turn::Turn::for_tests(), &first.path, &first.before, &first.after, "moved").unwrap();
        e.album_done("a", vec![first], &[]);
        let id = e.id.unwrap();
        j.run_ended(id);
        id
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;
    use cratarr_base::app::file_runs_base::view_in;
    use cratarr_catalogue::tags::fixtures::*;
            use cratarr_base::{app::file_runs_base::flat, app::file_runs_base::Proposal, app::file_runs_base::stamp, app::file_runs_base::ticked, app::file_runs_base::view};

    #[test]
    fn values_compare_as_items_whatever_their_separator() {
        assert_eq!(flat(&s(&["Album\0Compilation"])), ["album", "compilation"]);
        assert_eq!(flat(&s(&["\u{feff}album", " compilation "])), ["album", "compilation"]);
        assert_eq!(flat(&s(&["Electronic; Ambient"])), ["electronic", "ambient"]);
        assert!(flat(&[]).is_empty());
    }

    #[test]
    fn a_file_is_written_only_where_it_holds_the_plan_s_before_and_put_back_only_where_it_holds_the_after() {
        let d = dir("file-runs");
        let f = flac(&d, "one");
        let m = d.join("two.mp3");
        mp3(&m);
        for t in [&f, &m] {
            let none = vec![("releasetype".to_string(), Vec::new()), ("date".to_string(), Vec::new())];
            let to = vec![("releasetype".to_string(), s(&["album", "compilation"])), ("date".to_string(), s(&["2010"]))];
            apply_one(&cratarr_gate::turn::Turn::for_tests(), t, &none, &to, "moved").unwrap();
            let now = fields_of(t, &["releasetype", "date"]).unwrap();
            assert!(holds(&now, &to), "{}: {now:?}", t.display());
            assert_eq!(apply_one(&cratarr_gate::turn::Turn::for_tests(), t, &none, &to, "changed since").unwrap_err().to_string(), "changed since");            // Undo: back to none; again, nothing to write (already as it was).
            assert!(restore_one(&cratarr_gate::turn::Turn::for_tests(), t, &to, &none).unwrap());
            assert!(holds(&fields_of(t, &["releasetype", "date"]).unwrap(), &none));
            assert!(!restore_one(&cratarr_gate::turn::Turn::for_tests(), t, &to, &none).unwrap(), "already as it was: undone, not set aside");
        }
        // A FLAC's second release type field follows (lofty has no key for it: read as the file keeps it).
        apply_one(&cratarr_gate::turn::Turn::for_tests(), &f, &[("releasetype".to_string(), Vec::new())], &[("releasetype".to_string(), s(&["ep"]))], "moved").unwrap();
        use lofty::prelude::*;
        let vc = lofty::flac::FlacFile::read_from(&mut std::fs::File::open(&f).unwrap(), lofty::config::ParseOptions::new()).unwrap().remove_vorbis_comments().unwrap();
        assert_eq!(vc.get_all("MUSICBRAINZ_ALBUMTYPE").collect::<Vec<_>>(), ["ep"]);
        assert_eq!(vc.get_all("RELEASETYPE").collect::<Vec<_>>(), ["ep"]);
        std::fs::remove_dir_all(&d).ok();
    }

    /// An MP3 with no info frame, 50 silent frames: what a length's fix writes a new frame into.
    fn bare_mp3(path: &Path) -> Vec<u8> {
        let mut b = b"ID3\x04\x00\x00\x00\x00\x00\x00".to_vec();
        for _ in 0..50 {
            let mut frame = vec![0xFF, 0xFB, 0x90, 0x64];
            frame.resize(417, 0);
            b.extend_from_slice(&frame);
        }
        std::fs::write(path, &b).unwrap();
        b
    }

    fn whole(path: &Path, op: &str) -> FileWrite {
        let w = cratarr_store::journal::Whole { op: op.into(), ms: None, kept: None, planned: print(path).unwrap(), wrote: None };
        FileWrite { album: "al-1".into(), path: path.into(), track: None, before: Vec::new(), after: Vec::new(), from: Vec::new(), undone: false, whole: Some(w) }
    }

    fn names_in(d: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    /// A second name for the file sees what is done to its bytes, and a rename leaves it be: so these two hold the old
    /// file whole for as long as the new one is being made.
    #[test]
    fn a_length_fix_and_its_undo_never_write_into_the_library_s_own_file() {
        let d = dir("whole-beside");
        let (track, keep) = (d.join("track.mp3"), d.join("keep"));
        let before = bare_mp3(&track);
        let seen = d.join("seen");
        std::fs::hard_link(&track, &seen).unwrap();
        let mut f = whole(&track, "length");

        apply_whole(&cratarr_gate::turn::Turn::for_tests(), None, &mut f, &keep, 0, (None, None), |_| ()).unwrap();
        let after = std::fs::read(&track).unwrap();
        assert!(after.len() > before.len(), "its info frame went in");
        assert_eq!(std::fs::read(&seen).unwrap(), before, "the old file left whole, not written over");
        let w = f.whole.as_ref().unwrap();
        assert_eq!(std::fs::read(w.kept.as_ref().unwrap()).unwrap(), before);
        assert_eq!(w.wrote.as_deref(), Some(print(&track).unwrap().as_str()));

        std::fs::remove_file(&seen).unwrap();
        std::fs::hard_link(&track, &seen).unwrap();
        assert!(restore_whole(&cratarr_gate::turn::Turn::for_tests(), None, &track, w).unwrap());
        assert_eq!(std::fs::read(&track).unwrap(), before);
        assert_eq!(std::fs::read(&seen).unwrap(), after, "an Undo does not write over the file either");
        assert_eq!(names_in(&d), ["keep", "seen", "track.mp3"], "no copy left beside it");
        std::fs::remove_dir_all(&d).ok();
    }

    #[cfg(unix)]
    #[test]
    fn a_length_fix_and_its_undo_keep_the_file_s_rights() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir("whole-rights");
        let track = d.join("track.mp3");
        bare_mp3(&track);
        std::fs::set_permissions(&track, std::fs::Permissions::from_mode(0o640)).unwrap();
        let mode = || std::fs::metadata(&track).unwrap().permissions().mode() & 0o7777;
        let mut f = whole(&track, "length");
        apply_whole(&cratarr_gate::turn::Turn::for_tests(), None, &mut f, &d.join("keep"), 0, (None, None), |_| ()).unwrap();
        assert_eq!(mode(), 0o640);
        assert!(restore_whole(&cratarr_gate::turn::Turn::for_tests(), None, &track, f.whole.as_ref().unwrap()).unwrap());
        assert_eq!(mode(), 0o640);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_length_fix_that_fails_leaves_the_file_as_it_was_and_nothing_beside_it() {
        let d = dir("whole-fails");
        let (track, keep) = (d.join("track.mp3"), d.join("keep"));
        std::fs::write(&track, b"no frames here at all").unwrap();
        let mut f = whole(&track, "length");
        apply_whole(&cratarr_gate::turn::Turn::for_tests(), None, &mut f, &keep, 0, (None, None), |_| panic!("nothing was made to tell of")).unwrap_err();
        assert_eq!(std::fs::read(&track).unwrap(), b"no frames here at all");
        assert_eq!(names_in(&d), ["keep", "track.mp3"]);
        assert!(names_in(&keep).is_empty(), "its copy kept for nothing goes");
        assert_eq!(f.whole.as_ref().unwrap().kept, None);
        std::fs::remove_dir_all(&d).ok();
    }

    fn cut_albums(run: &FileRun) -> Vec<&str> {
        run.failed.iter().filter(|f| f.why == CUT).map(|f| f.album.as_str()).collect()
    }

    /// As a restart finds it: only the journal, nothing `start` still held.
    #[test]
    fn a_run_stopped_before_its_first_album_is_there_with_every_file_s_before() {
        let d = dir("run-entry-first");
        let (one, two) = (flac(&d, "one"), flac(&d, "two"));
        let p = proposal(vec![tag_write("a", &one, &["ep"]), tag_write("b", &two, &["ep"])]);
        let (j, e) = entry(&p);
        let (run, _, undone) = j.file_run(e.id.unwrap()).unwrap().unwrap();
        assert_eq!(run.files, p.files);
        assert_eq!(cut_albums(&run), ["a", "b"]);
        assert_eq!((run.failed[0].title.as_deref(), undone), (Some("A"), false));
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_run_stopped_half_way_undoes_what_it_wrote_and_passes_what_it_did_not() {
        let d = dir("run-entry-half");
        let (one, two) = (flac(&d, "one"), flac(&d, "two"));
        let p = proposal(vec![tag_write("a", &one, &["ep"]), tag_write("b", &two, &["ep"])]);
        let (j, mut e) = entry(&p);
        let first = p.files[0].clone();
        apply_one(&cratarr_gate::turn::Turn::for_tests(), &first.path, &first.before, &first.after, "moved").unwrap();
        e.saved -= SAVE_EVERY;
        e.album_done("a", vec![first], &[]);

        let (run, ..) = j.file_run(e.id.unwrap()).unwrap().unwrap();
        assert_eq!(cut_albums(&run), ["b"], "the album finished is not said to be cut");
        assert_eq!(run.files.len(), 2, "the one not reached is in it all the same");
        let of = |path: &Path| run.files.iter().find(|f| f.path == path).unwrap();
        assert!(reached(of(&one)).unwrap() && !reached(of(&two)).unwrap(), "its page says what is so");
        assert!(restore_one(&cratarr_gate::turn::Turn::for_tests(), &one, &of(&one).after, &of(&one).before).unwrap(), "the file it wrote is put back");
        assert!(!restore_one(&cratarr_gate::turn::Turn::for_tests(), &two, &of(&two).after, &of(&two).before).unwrap(), "the one it did not reach is passed");
        assert!(holds(&fields_of(&one, &["releasetype"]).unwrap(), &of(&one).before));
        std::fs::remove_dir_all(&d).ok();
    }

    /// A stop inside the second before the next save: the entry is behind, and the file's before is still there.
    #[test]
    fn an_album_not_saved_yet_can_still_be_undone() {
        let d = dir("run-entry-behind");
        let one = flac(&d, "one");
        let p = proposal(vec![tag_write("a", &one, &["ep"])]);
        let (j, mut e) = entry(&p);
        let first = p.files[0].clone();
        apply_one(&cratarr_gate::turn::Turn::for_tests(), &first.path, &first.before, &first.after, "moved").unwrap();
        e.album_done("a", vec![first], &[]);

        let (run, ..) = j.file_run(e.id.unwrap()).unwrap().unwrap();
        assert_eq!(cut_albums(&run), ["a"], "not saved within the second");
        assert!(restore_one(&cratarr_gate::turn::Turn::for_tests(), &one, &run.files[0].after, &run.files[0].before).unwrap());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_whole_file_is_in_the_entry_before_it_changes_and_not_before_it_is_reached() {
        let d = dir("run-entry-whole");
        let track = d.join("track.mp3");
        let before = bare_mp3(&track);
        let mut f = whole(&track, "length");
        f.album = "a".into();
        let p = proposal(vec![f.clone()]);
        let (j, mut e) = entry(&p);
        let id = e.id.unwrap();
        assert!(j.file_run(id).unwrap().unwrap().0.files.is_empty(), "not reached: nothing of it to undo");
        apply_whole(&cratarr_gate::turn::Turn::for_tests(), None, &mut f, &d.join("keep"), 0, (None, None), |noted| {
            e.whole_file(noted);
            assert_eq!(std::fs::read(&track).unwrap(), before, "the entry first, the file after");
        })
        .unwrap();
        assert_eq!(j.file_run(id).unwrap().unwrap().0.files, [f], "saved at once, its kept copy and its print as written named");
        std::fs::remove_dir_all(&d).ok();
    }

    /// A stop inside an album of whole files, as a restart finds it: `album_done` never came, and only the journal is left.
    #[test]
    fn a_stop_inside_an_album_of_whole_files_loses_the_undo_of_none_it_wrote() {
        let d = dir("run-entry-whole-cut");
        let tracks: Vec<PathBuf> = ["one", "two", "three"].map(|n| d.join(format!("{n}.mp3"))).to_vec();
        let originals: Vec<Vec<u8>> = tracks.iter().map(|t| bare_mp3(t)).collect();
        let files: Vec<FileWrite> = tracks.iter().map(|t| FileWrite { album: "a".into(), ..whole(t, "length") }).collect();
        let (j, mut e) = entry(&proposal(files.clone()));
        let id = e.id.unwrap();
        for (n, mut f) in files.into_iter().take(2).enumerate() {
            apply_whole(&cratarr_gate::turn::Turn::for_tests(), None, &mut f, &d.join("keep"), n, (None, None), |noted| e.whole_file(noted)).unwrap();
        }

        let (run, ..) = j.file_run(id).unwrap().unwrap();
        assert_eq!(cut_albums(&run), ["a"], "its album not finished with");
        assert_eq!(run.files.iter().map(|f| f.path.clone()).collect::<Vec<_>>(), tracks[..2], "the two it wrote, and not the one it did not reach");
        assert!(run.files.iter().all(|f| reached(f).unwrap()), "its page says so");
        for f in &run.files {
            assert!(restore_whole(&cratarr_gate::turn::Turn::for_tests(), None, &f.path, f.whole.as_ref().unwrap()).unwrap());
        }
        assert_eq!(tracks.iter().map(|t| std::fs::read(t).unwrap()).collect::<Vec<_>>(), originals, "each as it was");
        std::fs::remove_dir_all(&d).ok();
    }

    /// A stop in the moment between the entry and the rename: it names a file that has not changed.
    #[test]
    fn a_whole_file_stopped_before_it_took_the_file_s_place_is_said_not_written_and_its_undo_passes_it() {
        let d = dir("run-entry-whole-ahead");
        let track = d.join("track.mp3");
        bare_mp3(&track);
        let mut f = whole(&track, "length");
        let w = f.whole.as_mut().unwrap();
        (w.kept, w.wrote) = (Some(d.join("kept")), Some("what it would have been".into()));
        assert!(!reached(&f).unwrap());
        assert!(!restore_whole(&cratarr_gate::turn::Turn::for_tests(), None, &track, f.whole.as_ref().unwrap()).unwrap(), "as planned: nothing to put back");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_run_that_ended_says_only_what_it_wrote_and_what_it_set_aside() {
        let d = dir("run-entry-end");
        let (one, two) = (flac(&d, "one"), flac(&d, "two"));
        let p = proposal(vec![tag_write("a", &one, &["ep"]), tag_write("b", &two, &["ep"])]);
        let (j, mut e) = entry(&p);
        let id = e.id.unwrap();
        let aside = [RunFailed { album: "b".into(), title: None, artist: None, file: Some("two.flac".into()), why: "changed since it was planned".into() }];
        e.album_done("a", vec![p.files[0].clone()], &[]);
        e.album_done("b", Vec::new(), &aside);
        assert_eq!(e.end(), Some(format!("{RUN}{id}")));
        let (run, ..) = j.file_run(id).unwrap().unwrap();
        assert_eq!(run.files, [p.files[0].clone()]);
        assert_eq!(run.failed, aside);
        assert_eq!(j.file_runs_since(0).unwrap().len(), 1, "on the list now");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_run_that_came_to_nothing_leaves_no_entry() {
        let p = proposal(vec![tag_write("a", Path::new("/m/a.flac"), &["ep"])]);
        let (j, mut e) = entry(&p);
        let id = e.id.unwrap();
        e.album_done("a", Vec::new(), &[]);
        assert_eq!(e.end(), None);
        assert_eq!(j.file_run(id).unwrap(), None);
        let (j, e) = entry(&proposal(Vec::new()));
        assert_eq!((e.id, j.file_runs_since(0).unwrap().len()), (None, 0), "nothing to write, nothing set aside: not even begun");
    }

    /// F5 (the e2e saw the cover run listed done, its cover not written yet): a run is kept before it writes, and is writing
    /// from that same moment. A reading of the list wherever another thread's could come between the journal's steps
    /// (`between`) never finds it kept and not writing, which the list says done; once it ended, it is there.
    #[test]
    fn a_run_begun_is_on_no_reading_of_the_list_before_it_ends() {
        let j = Arc::new(Journal::open(None).unwrap());
        let p = proposal(vec![tag_write("a", Path::new("/m/a.flac"), &["ep"])]);
        let seen: std::rc::Rc<std::cell::RefCell<Vec<Vec<EventId>>>> = Default::default();
        let (reads, into) = (j.clone(), seen.clone());
        cratarr_store::journal::between(Some(Box::new(move || {
            let listed = reads.file_runs_since(0).unwrap().into_iter().map(|(id, ..)| id).collect();
            into.borrow_mut().push(listed);
        })));
        let mut e = RunEntry::begin(j.clone(), &p, 100, None, 1000);
        cratarr_store::journal::between(None);
        let id = e.id.unwrap();
        let seen = seen.borrow().clone();
        assert!(seen.len() >= 2, "read before and after each of the journal's steps: {seen:?}");
        assert!(seen.iter().all(|listed| !listed.contains(&id)), "never on the list while it writes: {seen:?}");
        e.album_done("a", vec![p.files[0].clone()], &[]);
        assert_eq!(e.end(), Some(format!("{RUN}{id}")));
        assert_eq!(j.file_runs_since(0).unwrap().into_iter().map(|(id, ..)| id).collect::<Vec<_>>(), [id], "on it once it ended");
    }

    /// F5, the other side: one reading of the list is one look at the journal. A run begun as it reads, as another thread's
    /// could (`between`: before the reading takes the journal), is on it as writing or not at all, never as done.
    #[test]
    fn a_run_begun_while_the_list_is_read_is_not_on_it_as_done() {
        let j = Arc::new(Journal::open(None).unwrap());
        let p = proposal(vec![tag_write("a", Path::new("/m/a.flac"), &["ep"])]);
        let begun: std::rc::Rc<std::cell::RefCell<Option<RunEntry>>> = Default::default();
        let (writes, into) = (j.clone(), begun.clone());
        cratarr_store::journal::between(Some(Box::new(move || {
            if into.borrow().is_none() {
                let e = RunEntry::begin(writes.clone(), &p, 100, None, 1000);
                *into.borrow_mut() = Some(e);
            }
        })));
        let listed: Vec<EventId> = j.file_runs_since(0).unwrap().into_iter().map(|(id, ..)| id).collect();
        cratarr_store::journal::between(None);
        let id = begun.borrow().as_ref().and_then(|e| e.id).expect("begun while the list was read");
        assert!(!listed.contains(&id), "begun as the list was read, and on it as done: {listed:?}");
    }

    #[test]
    fn a_run_cut_off_keeps_to_the_files_it_wrote_and_is_read_once() {
        let d = dir("settle-once");
        let (one, two) = (flac(&d, "one"), flac(&d, "two"));
        let p = proposal(vec![tag_write("a", &one, &["ep"]), tag_write("b", &two, &["ep"])]);
        let j = Arc::new(Journal::open(None).unwrap());
        let id = cut_after_the_first(&j, &p);
        settle(&j).unwrap();
        let (run, ..) = j.file_run(id).unwrap().unwrap();
        assert_eq!(run.files, [p.files[0].clone()]);
        assert!(run.planned.is_empty());
        assert_eq!(cut_albums(&run), ["a", "b"], "it still says it was cut off");

        // Read once: whatever comes to hold what it was to write from now on is not its doing.
        apply_one(&cratarr_gate::turn::Turn::for_tests(), &two, &p.files[1].before, &p.files[1].after, "moved").unwrap();
        settle(&j).unwrap();
        assert_eq!(j.file_run(id).unwrap().unwrap().0.files, [p.files[0].clone()]);
        std::fs::remove_dir_all(&d).ok();
    }

    /// A mount not up after a restart reads as files gone, and that says nothing of what the run wrote.
    #[test]
    fn a_file_that_cannot_be_read_stays_and_its_record_is_read_again_next_time() {
        let d = dir("settle-unread");
        let (one, two) = (flac(&d, "one"), flac(&d, "two"));
        let p = proposal(vec![tag_write("a", &one, &["ep"]), tag_write("b", &two, &["ep"])]);
        let j = Arc::new(Journal::open(None).unwrap());
        let id = cut_after_the_first(&j, &p);
        let away = d.join("away");
        std::fs::create_dir_all(&away).unwrap();
        for f in [&one, &two] {
            std::fs::rename(f, away.join(f.file_name().unwrap())).unwrap();
        }

        settle(&j).unwrap();
        let (run, ..) = j.file_run(id).unwrap().unwrap();
        assert_eq!(run.files.len(), 2, "neither forgotten");
        assert_eq!(run.planned, ["a", "b"]);

        for f in [&one, &two] {
            std::fs::rename(away.join(f.file_name().unwrap()), f).unwrap();
        }
        settle(&j).unwrap();
        let (run, ..) = j.file_run(id).unwrap().unwrap();
        assert_eq!(run.files, [p.files[0].clone()]);
        assert!(run.planned.is_empty());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_run_finished_or_part_undone_is_not_read_for_what_it_reached() {
        let d = dir("settle-kept");
        let (one, two) = (flac(&d, "one"), flac(&d, "two"));
        let j = Arc::new(Journal::open(None).unwrap());

        // Finished with: its entry says what it wrote, whatever the file holds now.
        let p = proposal(vec![tag_write("a", &one, &["ep"])]);
        let mut e = RunEntry::begin(j.clone(), &p, 100, None, 1000);
        e.album_done("a", p.files.clone(), &[]);
        e.end();
        settle(&j).unwrap();
        assert_eq!(j.file_run(e.id.unwrap()).unwrap().unwrap().0.files.len(), 1);

        // A file its Undo took back holds its before: still in the entry, undone.
        let p = proposal(vec![tag_write("a", &one, &["ep"]), tag_write("b", &two, &["ep"])]);
        let id = cut_after_the_first(&j, &p);
        let (mut run, ..) = j.file_run(id).unwrap().unwrap();
        run.files[0].undone = true;
        j.update_run(id, &run, None).unwrap();
        assert!(restore_one(&cratarr_gate::turn::Turn::for_tests(), &one, &p.files[0].after, &p.files[0].before).unwrap());
        settle(&j).unwrap();
        let (run, ..) = j.file_run(id).unwrap().unwrap();
        assert_eq!(run.files.iter().map(|f| (f.path.clone(), f.undone)).collect::<Vec<_>>(), [(one.clone(), true)]);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_run_of_whole_files_cut_off_keeps_what_changed_and_a_cover_however_far_it_got() {
        let d = dir("settle-whole");
        let (done, ahead) = (d.join("done.mp3"), d.join("ahead.mp3"));
        bare_mp3(&done);
        bare_mp3(&ahead);
        let mut changed = FileWrite { album: "a".into(), ..whole(&done, "length") };
        let f = FileWrite { album: "a".into(), ..whole(&ahead, "length") };
        let cover = FileWrite { album: "b".into(), ..whole(&done, "cover") };
        let (j, mut e) = entry(&proposal(vec![changed.clone(), f.clone(), cover.clone()]));
        apply_whole(&cratarr_gate::turn::Turn::for_tests(), None, &mut changed, &d.join("keep"), 0, (None, None), |noted| e.whole_file(noted)).unwrap();
        e.whole_file(&f);
        e.whole_file(&cover);
        let id = e.id.unwrap();
        j.run_ended(id);

        settle(&j).unwrap();
        let (run, ..) = j.file_run(id).unwrap().unwrap();
        assert_eq!(run.files, [changed, cover], "not the one still as planned");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_record_no_longer_as_its_sheet_showed_is_set_aside() {
        let file = |album: &str, before: &[&str]| FileWrite {
            album: album.into(),
            path: format!("/m/{album}.flac").into(),
            track: None,
            before: vec![("releasetype".into(), s(before))],
            after: vec![("releasetype".into(), s(&["ep"]))],
            from: Vec::new(),
            undone: false,
            whole: None,
        };
        let shown = vec![file("a", &["album"]), file("b", &["album"])];
        let stamps: HashMap<String, String> = ["a", "b"].iter().map(|x| (x.to_string(), stamp(&shown, x))).collect();
        // Since the sheet, a tagger changed b's file: what would be written there is not what was shown.
        let now = Proposal { kind: "types".into(), files: vec![file("a", &["album"]), file("b", &["single"]), file("c", &["album"])], ..Proposal::default() };
        let p = ticked(now, &s(&["a", "b"]), Some(&stamps));
        assert_eq!(p.files.iter().map(|f| f.album.as_str()).collect::<Vec<_>>(), ["a"], "c was not ticked; b set aside");
        assert_eq!(p.failed, vec![RunFailed { album: "b".into(), title: None, artist: None, file: None, why: "changed since it was planned".into() }]);
    }

    /// One track, two files: a change they share is one row, as the sheet shows a track. Where they differ it cannot be, and
    /// each row says its library, or the two read the same.
    #[test]
    fn the_sheet_says_a_track_once_and_names_the_library_where_its_copies_differ() {
        let file = |path: &str, track: Option<&str>, before: &str| FileWrite {
            album: "a".into(),
            path: path.into(),
            track: track.map(str::to_string),
            before: vec![("bpm".into(), s(&[before]))],
            after: vec![("bpm".into(), s(&["60"]))],
            from: vec![("bpm".into(), "halved".into())],
            undone: false,
            whole: None,
        };
        let records = [RunRecord { album: "a".into(), title: "A".into(), artist: "B".into() }];
        let roots = [PathBuf::from("/music"), PathBuf::from("/incoming")];
        let rows = |files: &[FileWrite]| -> Vec<(Option<String>, Option<String>, Vec<String>)> {
            let v = view_in("tempo", "Tempo", &records, files, false, &roots);
            assert_eq!(v.records[0].files, files.len(), "what changes is still every file");
            v.records[0].fields.iter().map(|f| (f.track.clone(), f.library.clone(), f.before.clone())).collect()
        };
        let one = || Some("One".to_string());
        let (music, incoming) = (Some("/music".to_string()), Some("/incoming".to_string()));
        let files = [file("/music/1.flac", Some("One"), "120"), file("/incoming/1.mp3", Some("One"), "120"), file("/music/2.flac", Some("Two"), "100"), file("/incoming/2.mp3", Some("Two"), "100")];
        assert_eq!(rows(&files), [(one(), None, s(&["120"])), (Some("Two".to_string()), None, s(&["100"]))]);
        let files = [file("/music/1.flac", Some("One"), "120"), file("/incoming/1.mp3", Some("One"), "118")];
        assert_eq!(rows(&files), [(one(), music.clone(), s(&["120"])), (one(), incoming.clone(), s(&["118"]))]);
        // A cover, on no track: two copies' folders.
        let files = [file("/music/A", None, "its cover"), file("/incoming/A", None, "none")];
        assert_eq!(rows(&files), [(None, music, s(&["its cover"])), (None, incoming, s(&["none"]))]);
        // Two tracks of one name in one library: no library tells them apart.
        let files = [file("/music/1.flac", Some("One"), "120"), file("/music/9.flac", Some("One"), "118")];
        assert_eq!(rows(&files), [(one(), None, s(&["120"])), (one(), None, s(&["118"]))]);
    }

    #[test]
    fn the_sheet_says_a_change_once_where_every_file_has_it_and_per_track_where_not() {
        let file = |track: &str, before: &[&str], after: &[&str]| FileWrite {
            album: "al-1".into(),
            path: format!("/m/{track}.flac").into(),
            track: Some(track.into()),
            before: vec![("date".into(), s(before)), ("releasetype".into(), s(&["album"]))],
            after: vec![("date".into(), s(after)), ("releasetype".into(), s(&["album", "compilation"]))],
            from: vec![("date".into(), "the album's year".into()), ("releasetype".into(), "the release type rule".into())],
            undone: false,
            whole: None,
        };
        let records = [RunRecord { album: "al-1".into(), title: "Skylon".into(), artist: "Ott".into() }];
        let v = view(None, "types", "Types and years", &records, &[file("A", &[], &["2010"]), file("B", &["2011"], &["2010"])], false);
        let r = &v.records[0];
        assert_eq!((r.files, r.written), (2, None));
        let tracks: Vec<(&str, Option<&str>)> = r.fields.iter().map(|f| (f.field.as_str(), f.track.as_deref())).collect();
        assert_eq!(tracks, [("date", Some("A")), ("date", Some("B")), ("releasetype", None)]);
    }
}
