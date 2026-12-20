//! Decision 0035: the NAS keeps the analysis up to date. The first pass over the whole library is a PC's
//! (`cratarr-server --analyse`, its results imported by file); after it, this pass analyses what comes or changes (a
//! new album, a replaced file, a newer analysis version), one file at a time, at the one pace of background reads of the music
//! volume (SCENARIOS-AN1: the owner's 4 MB/s, a gap after every item, three times its time for the CPU; held while a request waits
//! or there is no room), each decode on a thread of its own at nice 19, so Cratarr and the NAS answer as fast as ever meanwhile.
//!
//! When it has nothing to analyse, it hears new music's beats with Beat this! (decision 0049, amended; `beat_this`), a
//! file at a time, at the same pace, where `CRATARR_BEAT_THIS=on` asks for it: the model takes about 650 MB while
//! it hears, more than the NAS's 768 MB leaves beside the rest, so by default the PC hears new music as it heard the
//! library (`beat_this::write_wanted` lists it; the owner, 2026-10-24). With no beats left to hear either, it works out
//! the waveform in three bands (`analysis::band_wave`) of a file that has none yet, a file at a time, at the same pace; or
//! copies the one 0.16 kept in the file's shape row, where 0.17's step was told to skip moving it (P6), with no decode, and
//! its gap after it.
//!
//! One file is decoded at a time, whoever asked (the runner's `DECODE`, RN): the pass, a page's visuals, a play's waveform, the
//! look ahead; one asked for goes before the pass's next file. The pass is a job of Cratarr's own on the runner (`analysis`):
//! Health › Activity says what it does now, to which file, and why (asked for, or catching up), or what it waits for: its pace,
//! requests, memory. And only with room for its work's own peak (`memwatch::room_of`, AN1.1): the pass waits; one asked for now or
//! looked ahead to is not made then. A file that cannot be heard is marked in the catalogue, so a restart reads it no more (AN1.5).
//! The turn is held by the work itself, so a page that stops waiting (a skip, a timeout) cannot let a second decode in
//! beside one still running: one decode for the visuals takes about half a gigabyte for a moment, and two at once, or
//! one beside an import, went over the NAS's 768 MB (eighteen restarts, 2026-10-23/24).
//!
//! `CRATARR_ANALYSIS`: `keep` (the default: waits until most of the library has an analysis, as after a PC's
//! import, then keeps up), `all` (does the first pass itself, when no PC is at hand), `off`.

use cratarr_domain::ids::FolderKey;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cratarr_domain::pace::Work as Decoding;

use cratarr_media::analysis::Beats;
use cratarr_media::analysis::band_wave::BandWave;
use cratarr_media::analysis::spectrum::Spectrum;
use cratarr_media::analysis::signals::Signals;
use cratarr_store::catalogue::Catalogue;

/// Before the first look: Cratarr has just started, and its catalogue is still catching up.
const FIRST_LOOK: Duration = Duration::from_secs(120);
/// With nothing to do, looked at again after this long.
pub const IDLE: Duration = Duration::from_secs(600);
/// `keep` starts once this share (percent) of the library has an analysis.
const STARTED_AT: u64 = 50;
/// How many files' waveforms in three bands the pass asks the catalogue for at once (M1): a question a batch, not a file.
const BANDS: usize = 50;

/// A file the pass works on: (folder, rel, path, size, mtime).
type Work = (i64, String, std::path::PathBuf, u64, i64);

/// The files whose waveform in three bands the pass works out next (M1): taken `BANDS` at a time, with room for those that
/// failed this run (the answer holds them again), handed out one at a time, and asked for again once all are.
#[derive(Default)]
struct BandWaves(std::collections::VecDeque<Work>);

impl BandWaves {
    /// The next file not among those that `failed` this run: of those taken, else of a new batch `ask` answers, at most the
    /// number it is given.
    fn next(&mut self, failed: &HashSet<(i64, String, u64, i64)>, ask: impl FnOnce(usize) -> Vec<Work>) -> Option<Work> {
        let fresh = |w: &Work| !failed.contains(&(w.0, w.1.clone(), w.3, w.4));
        if let Some(w) = std::iter::from_fn(|| self.0.pop_front()).find(fresh) {
            return Some(w);
        }
        self.0 = ask(BANDS + failed.len()).into();
        std::iter::from_fn(|| self.0.pop_front()).find(fresh)
    }
}

use cratarr_base::app::analysis_pass_base::Mode;

/// What the pass keeps between its rounds: the files that could not be analysed, or their beats heard, or their waveform in three
/// bands worked out, as they were (not tried again until Cratarr starts again); the band waves taken a batch at a time; how many it
/// has worked out this run; and whether it said it waits for the first pass.
#[derive(Default)]
struct Kept {
    failed: HashSet<(i64, String, u64, i64)>,
    unheard: HashSet<(i64, String, u64, i64)>,
    unbanded: HashSet<(i64, String, u64, i64)>,
    banding: BandWaves,
    banded: u64,
    waiting_said: bool,
    /// Whether it said Beat this! never fits here (said once a start).
    beats_said: bool,
}

/// The pass's next work: new music to analyse (a batch), new music's beats to hear (a file), a waveform in three bands (a file).
enum Next {
    Analyse(Vec<Work>),
    Beats(Work),
    Band(Work),
}

/// The pass is off (Settings, or `CRATARR_ANALYSIS=off`): its schedule holds, and no job is shown.
fn off() -> bool {
    cratarr_base::app::runtime_base::now().analysis == Mode::Off
}

/// Whether Beat this! can fit in this container at all (SCENARIOS-AN1 AN1.2): Settings refuses it where it never fits, and where the
/// environment switched it on all the same, the pass never meets it (said once).
fn beat_this_fits(kept: &mut Kept) -> bool {
    let never = cratarr_core::memwatch::room_of(need(Decoding::BeatThis, Some((300, 44_100)))) == cratarr_domain::pace::Room::Never;
    if never && !kept.beats_said {
        tracing::info!("analysis: Beat this! is switched on, but its model never fits in this container's memory: new music's beats are left to the PC");
        kept.beats_said = true;
    }
    !never
}

/// The pass's next work now, its mode and Beat this! as Settings has them now (`app::runtime`, 0.9.8): none while it is off, while
/// `keep` waits for most of the library to have an analysis, or with nothing to do. Asked without a job, once a batch (AN1.3): the
/// files that failed are left out by their marks in the catalogue (AN1.5), so they never hold back new music.
async fn next(cat: &Arc<Catalogue>, kept: &mut Kept, settings: &cratarr_base::app::runtime_base::Runtime) -> Option<Next> {
    let (mode, hear_beats) = (settings.analysis, settings.beat_this && beat_this_fits(kept));
    if mode == Mode::Off {
        return None;
    }
    let c = cat.clone();
    let counts = cratarr_core::run::spawn_blocking(move || c.analysis_counts()).await.ok().and_then(|r| r.ok());
    if mode == Mode::Keep && counts.is_some_and(|(done, all)| all > 0 && done * 100 < all * STARTED_AT) {
        if !kept.waiting_said {
            let (done, all) = counts.unwrap_or_default();
            tracing::info!("analysis: {done} of {all} files analysed; the NAS keeps up once the first pass is imported (or set CRATARR_ANALYSIS=all)");
            kept.waiting_said = true;
        }
        return None;
    }
    let (c, limit) = (cat.clone(), 50 + kept.failed.len());
    let batch = cratarr_core::run::spawn_blocking(move || c.unanalysed(limit)).await.ok().and_then(|r| r.ok()).unwrap_or_default();
    let batch: Vec<_> = batch.into_iter().filter(|(f, r, _, s, m)| !kept.failed.contains(&(*f, r.clone(), *s, *m))).take(50).collect();
    if !batch.is_empty() {
        // New music to analyse: the waveforms in three bands are asked for again after it, so the newest come first (T13.4), not
        // after the rest of a batch taken before it came.
        kept.banding = BandWaves::default();
        return Some(Next::Analyse(batch));
    }
    // Nothing to analyse: new music's beats, one file (where this server hears them).
    if hear_beats {
        let (c, limit) = (cat.clone(), 1 + kept.unheard.len());
        let heard = cratarr_core::run::spawn_blocking(move || crate::app::beat_this::new_music(&c, limit)).await.ok().and_then(|r| r.ok()).unwrap_or_default();
        if let Some(w) = heard.into_iter().find(|(f, r, _, s, m)| !kept.unheard.contains(&(*f, r.clone(), *s, *m))) {
            return Some(Next::Beats(w));
        }
    }
    // No beats to hear either: the next file's waveform in three bands, of a batch taken at once (M1).
    let (c, mut queue, failed) = (cat.clone(), std::mem::take(&mut kept.banding), kept.unbanded.clone());
    let (queue, next) = cratarr_core::run::spawn_blocking(move || {
        let next = queue.next(&failed, |limit| c.without_band_wave(limit).unwrap_or_default());
        (queue, next)
    })
    .await
    .unwrap_or_default();
    kept.banding = queue;
    next.map(Next::Band)
}

/// The next waveform in three bands of the batch already taken, without asking the catalogue again (AN1.3: its questions once a batch,
/// not before every file); none once the batch is done.
fn next_band(kept: &mut Kept) -> Option<Work> {
    let Kept { banding, unbanded, .. } = kept;
    std::iter::from_fn(|| banding.0.pop_front()).find(|w| !unbanded.contains(&(w.0, w.1.clone(), w.3, w.4)))
}

/// Runs the pass in the background for as long as Cratarr runs: a schedule on the runner (SCENARIOS-RN2 RN2.1), its first look
/// `FIRST_LOOK` after the start, then every `IDLE` and whenever Settings changes the pass; held while it is off. Its round is its job
/// on the runner (AC2) only where there is work, and drains it file by file at the one pace of background reads (SCENARIOS-AN1 AN1.3),
/// until nothing is left. A wake asks its due set again; the pace is the gate's, so a wake never resets it (AN1.7).
pub fn run(cat: Arc<Catalogue>) {
    if off() {
        tracing::info!("analysis: the pass is off (Settings, or CRATARR_ANALYSIS=off)");
    }
    if let Err(e) = schedule(cratarr_runner::runner(), cat, Pass::own()) {
        tracing::warn!("analysis: the pass not scheduled: {e}");
    }
}

/// The pass's schedule on `runner`, its rounds worked with `pass` (`run`'s: the runner's, the pass's own; a test's: its own runner, its
/// stand-ins at its gate).
#[allow(clippy::await_holding_invalid_type, reason = "the analysis pass's queue: its one job's, its due-probe and its drain")]
fn schedule(runner: &'static cratarr_runner::Runner, cat: Arc<Catalogue>, pass: Pass) -> Result<(), String> {
    let kept: Arc<tokio::sync::Mutex<Kept>> = Default::default();
    let due = {
        let (cat, kept) = (cat.clone(), kept.clone());
        move || {
            let (cat, kept) = (cat.clone(), kept.clone());
            async move { next(&cat, &mut *kept.lock().await, &(pass.settings)()).await.map(|n| (KIND.to_string(), n)) }
        }
    };
    let work = move |first: Next, job: Arc<cratarr_runner::Running>| {
        let (cat, kept) = (cat.clone(), kept.clone());
        async move {
            drain(&cat, &kept, first, &job, pass).await;
            Ok(())
        }
    };
    let when = cratarr_runner::When::every(IDLE).first(FIRST_LOOK).paused(off).woken(&cratarr_base::app::runtime_base::CHANGED);
    runner.every_with(KIND, when, due, work)
}

/// What a round of the pass works with (SCENARIOS-AN1 AN1.3): the gate whose pace it keeps, its decoders (one seam for all its works:
/// each reads its file and works it out, and the pass keeps what it gives), and its settings as they are now. A test's stand-ins read
/// what they are given.
#[derive(Clone, Copy)]
struct Pass {
    gate: &'static cratarr_core::run::pace::Gate,
    analyse: fn(&std::path::Path, &[String]) -> anyhow::Result<cratarr_media::analysis::Analysis>,
    hear: fn(&std::path::Path) -> anyhow::Result<cratarr_media::analysis::Heard>,
    band: fn(&std::path::Path) -> anyhow::Result<BandWave>,
    settings: fn() -> cratarr_base::app::runtime_base::Runtime,
}

impl Pass {
    /// The pass's own: the background's one pace, the analysis, Beat this!'s hearing, the waveform in three bands, Settings.
    fn own() -> Pass {
        Pass {
            gate: &cratarr_core::run::pace::BACKGROUND,
            analyse: cratarr_media::analysis::analyse,
            hear: crate::app::beat_this::hear,
            band: cratarr_media::analysis::band_wave::work_out,
            settings: cratarr_base::app::runtime_base::now,
        }
    }

    fn off(&self) -> bool {
        (self.settings)().analysis == Mode::Off
    }
}

/// A file's length as the catalogue keeps it (`Catalogue::length_of`), for its works' own peaks.
async fn length_of(cat: &Arc<Catalogue>, folder: FolderKey, rel: &str) -> Option<(u64, u32)> {
    let (c, r) = (cat.clone(), rel.to_string());
    cratarr_core::run::spawn_blocking(move || c.length_of(folder, &r)).await.ok().flatten()
}

/// One decode of the pass's (AN1.4): on a thread of its own at nice 19, never the blocking pool, its bytes counted at the reader into
/// `item` (AN1.3), its decode turn held by the work itself until it ends, so a round stopped meanwhile cannot let a second decode in
/// beside it. What it gives is kept by the caller, on the runtime's side: a round stopped inside a decode keeps nothing of it.
async fn decoded<T: Send + 'static>(item: &mut cratarr_core::run::pace::Item, turn: cratarr_runner::resource::Permit, what: String, work: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> anyhow::Result<T> {
    let done = cratarr_core::run::pace::own_thread(move || {
        let _turn = turn;
        let _job = cratarr_core::memwatch::job(what);
        cratarr_media::analysis::reads::counted(work)
    })
    .await?;
    item.read(done.1);
    done.0
}

/// A file the pass could not hear for `work`, marked in the catalogue with its size, mtime and the work's version (AN1.5): not read again
/// after a restart either, until the file or the version changes. Kept this run besides, should the mark not be written.
async fn mark_failed(cat: &Arc<Catalogue>, kept: &tokio::sync::Mutex<Kept>, work: Decoding, (folder, rel, size, mtime): (i64, String, u64, i64)) {
    let (c, r, name) = (cat.clone(), rel.clone(), if work == Decoding::BeatThis { "beat_this" } else { "analysis" });
    let version = if work == Decoding::BeatThis { 0 } else { cratarr_media::analysis::VERSION };
    match cratarr_core::run::spawn_blocking(move || c.store_failed(FolderKey::of_row(folder), &r, size, mtime, name, version)).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => tracing::warn!("analysis: {rel}: its failure not marked: {e:#}"),
        Err(e) => tracing::warn!("analysis: {rel}: its failure not marked: {e}"),
    }
    let mut k = kept.lock().await;
    if work == Decoding::BeatThis {
        k.unheard.insert((folder, rel, size, mtime));
    } else {
        k.failed.insert((folder, rel, size, mtime));
    }
}

/// A round of the pass: `first`, then whatever is next, until nothing is left or the pass is switched off. Each item (a file's analysis,
/// its beats, its waveform in three bands, a copy) takes its turn at the one pace of background reads (SCENARIOS-AN1 AN1.3): it starts
/// only when the rule says so, and while it is held its job says why (AN1.6). One decode at a time, on a niced thread of its own.
#[allow(clippy::await_holding_invalid_type, reason = "the analysis pass's queue: its one job's, its due-probe and its drain")]
async fn drain(cat: &Arc<Catalogue>, kept: &tokio::sync::Mutex<Kept>, first: Next, job: &cratarr_runner::Handle, dec: Pass) {
    let pass = Some(job);
    let tell = move |h: Option<cratarr_core::run::pace::Held>| held(pass, h);
    let mut work = Some(first);
    while let Some(w) = work.take() {
        let banding = matches!(w, Next::Band(_));
        match w {
            Next::Analyse(batch) => {
                let of = batch.len() as u64;
                for (n, (folder, rel, path, size, mtime)) in batch.into_iter().enumerate() {
                    let length = length_of(cat, FolderKey::of_row(folder), &rel).await;
                    let Ok(mut item) = dec.gate.turn(Some(need(Decoding::Analysis, length)), &tell).await else {
                        tracing::info!("analysis: {rel}: its analysis never fits in this container's memory: passed over");
                        mark_failed(cat, kept, Decoding::Analysis, (folder, rel, size, mtime)).await;
                        continue;
                    };
                    working(pass, "Analysis", &rel, true, Some((n as u64 + 1, of)));
                    let (c, r) = (cat.clone(), rel.clone());
                    let genres = cratarr_core::run::spawn_blocking(move || c.genres_of_file(FolderKey::of_row(folder), &r)).await.unwrap_or_default();
                    let turn = cratarr_runner::resource::DECODE.take_for(cratarr_runner::Priority::Background, pass, None).await;
                    let analyse = dec.analyse;
                    let done = decoded(&mut item, turn, format!("analysis: {rel}"), move || analyse(&path, &genres)).await;
                    match done {
                        Ok(a) => {
                            let (c, r) = (cat.clone(), rel.clone());
                            match cratarr_core::run::spawn_blocking(move || c.store_analysis(FolderKey::of_row(folder), &r, size, mtime, &a)).await {
                                Ok(Ok(())) => {}
                                Ok(Err(e)) => tracing::warn!("analysis: {rel}: not kept: {e:#}"),
                                Err(e) => tracing::warn!("analysis: {rel}: not kept: {e}"),
                            }
                        }
                        Err(e) => {
                            tracing::warn!("analysis: {rel}: {e:#}");
                            mark_failed(cat, kept, Decoding::Analysis, (folder, rel, size, mtime)).await;
                        }
                    }
                    drop(item);
                    if dec.off() {
                        return;
                    }
                }
            }
            Next::Beats((folder, rel, path, size, mtime)) => {
                let length = length_of(cat, FolderKey::of_row(folder), &rel).await;
                match dec.gate.turn(Some(need(Decoding::BeatThis, length)), &tell).await {
                    Err(_) => {
                        tracing::info!("beats: {rel}: Beat this! never fits in this container's memory for it: passed over");
                        mark_failed(cat, kept, Decoding::BeatThis, (folder, rel, size, mtime)).await;
                    }
                    Ok(mut item) => {
                        working(pass, "Beats", &rel, false, None);
                        let started = tokio::time::Instant::now();
                        let turn = cratarr_runner::resource::DECODE.take_for(cratarr_runner::Priority::Background, pass, None).await;
                        let hear = dec.hear;
                        match decoded(&mut item, turn, format!("Beat this!: {rel}"), move || hear(&path)).await {
                            Ok(heard) => {
                                let (c, r) = (cat.clone(), rel.clone());
                                match cratarr_core::run::spawn_blocking(move || crate::app::beat_this::keep_heard(&c, FolderKey::of_row(folder), &r, size, mtime, &heard)).await {
                                    Ok(Ok(n)) => tracing::info!("beats: {rel}: {n} heard in {:.1} s", started.elapsed().as_secs_f64()),
                                    Ok(Err(e)) => tracing::warn!("beats: {rel}: not kept: {e:#}"),
                                    Err(e) => tracing::warn!("beats: {rel}: not kept: {e}"),
                                }
                            }
                            Err(e) => {
                                tracing::warn!("beats: {rel}: {e:#}");
                                mark_failed(cat, kept, Decoding::BeatThis, (folder, rel, size, mtime)).await;
                            }
                        }
                        drop(item);
                    }
                }
            }
            Next::Band(w) => {
                let (folder, rel, size, mtime) = (w.0, w.1.clone(), w.3, w.4);
                let far = {
                    let mut k = kept.lock().await;
                    k.banded += 1;
                    (k.banded, k.banded + k.banding.0.len() as u64)
                };
                let item = band_wave_item(cat, w, dec.gate, dec.band, pass, Some(far)).await;
                if item == Banded::Missed {
                    kept.lock().await.unbanded.insert((folder, rel, size, mtime));
                }
            }
        }
        if dec.off() {
            return;
        }
        // The band waves' batch goes on without the catalogue's questions; the next batch, or new music, asks them again.
        let queued = if banding { next_band(&mut *kept.lock().await) } else { None };
        work = match queued {
            Some(w) => Some(Next::Band(w)),
            None => next(cat, &mut *kept.lock().await, &(dec.settings)()).await,
        };
    }
}

/// What `work` needs for a file of `length` (seconds and rate, as the catalogue keeps them; an hour at 44.1 kHz where it keeps none):
/// its own measured peak (SCENARIOS-AN1 AN1.2), never another work's figure.
fn need(work: Decoding, length: Option<(u64, u32)>) -> u64 {
    let (secs, rate) = length.unwrap_or((3_600, 44_100));
    cratarr_domain::pace::need_mb(work, secs, rate).unwrap_or(0)
}

/// Whether `work` on the file `folder`/`rel` fits in memory now (AN1.1), by its own peak for that file.
async fn room_for(cat: &Arc<Catalogue>, work: Decoding, folder: FolderKey, rel: &str) -> bool {
    let (c, r) = (cat.clone(), rel.to_string());
    let length = cratarr_core::run::spawn_blocking(move || c.length_of(folder, &r)).await.ok().flatten();
    cratarr_core::memwatch::room_for(need(work, length))
}

/// The pass's job kind on the runner.
pub const KIND: &str = "analysis";
/// The look ahead's schedule on the runner (SCENARIOS-RN2 RN2.1): on every change of a player, and once a minute.
pub const AHEAD_KIND: &str = "look-ahead";
pub const AHEAD_EVERY: Duration = Duration::from_secs(60);

/// The pass at work (AC2): what it works out ("Band waves", "Beats", "Analysis"), to which file, why (it catches up, nobody asked
/// for it), and how far this run, where it counts.
pub(crate) fn working(job: Option<&cratarr_runner::Handle>, what: &str, rel: &str, counted: bool, far: Option<(u64, u64)>) {
    let Some(j) = job else { return };
    let why = cratarr_runner::words::word("catching_up").unwrap_or_default();
    j.detail(Some(if counted { format!("{rel} · {why}") } else { rel.to_string() }), None);
    match far {
        Some((done, of)) => j.step(what, done, Some(of)),
        None => j.step(what, 0, None),
    }
}

/// A decode a page asked for, as Activity shows it while it waits for its turn and while it decodes (AC2 (b)): "Waveform · <file> ·
/// asked for".
pub(crate) fn asked_for(work: &str, rel: &str) -> String {
    format!("{work} · {rel} · {}", cratarr_runner::words::word("asked_for").unwrap_or_default())
}

/// What holds the pass's next item, told to its job (SCENARIOS-AN1 AN1.6): between its items it waits, its kind's name and the rule's
/// reason in the table's words ("Analysis · Waits for its pace until 14:05", "… · Waits for requests", "… · Waits for memory"), with a
/// time only where the rule gave one; none: it goes on, and its next step says what it works on.
pub fn held(job: Option<&cratarr_runner::Handle>, h: Option<cratarr_core::run::pace::Held>) {
    let Some(j) = job else { return };
    if h.is_some() {
        j.detail(None, None);
        j.step(&cratarr_runner::kinds::named(KIND), 0, None);
    }
    cratarr_runner::held_at_pace(j, h);
}

/// What one file of the pass's waveforms in three bands came to (`band_wave_item`).
#[derive(Debug, PartialEq)]
enum Banded {
    /// The wave 0.16 kept in its shape row, copied apart (P6): nothing decoded.
    Copied,
    /// Worked out and kept.
    Worked,
    /// Not kept: the file changed or went since it was taken, its decode failed, or it never fits. Not tried again this run.
    Missed,
}

/// One file of the pass's waveforms in three bands, an item at `gate`'s pace (a copy too: SCENARIOS-AN1 AN1.3, never an item with no
/// pause after it). Where none is apart, the wave 0.16 kept in its shape row is copied (`Catalogue::copy_kept_band_wave`; P6, W6: with
/// `017:band_wave` marked by hand, `analysis_band_wave` is empty and the question lists every analysed file, so a copy each costs a read
/// where a decode each cost days), with no decode turn and no wait for room. Else it is worked out by `decode`, with room for its own
/// peak and on the one decode (the runner's `DECODE`), on a niced thread of its own.
async fn band_wave_item(
    cat: &Arc<Catalogue>,
    (folder, rel, path, size, mtime): Work,
    gate: &'static cratarr_core::run::pace::Gate,
    decode: fn(&std::path::Path) -> anyhow::Result<BandWave>,
    job: Option<&cratarr_runner::Handle>,
    far: Option<(u64, u64)>,
) -> Banded {
    use cratarr_domain::pace::Why;
    let tell = move |h: Option<cratarr_core::run::pace::Held>| held(job, h);
    // Its work's room is asked below, once it is known not to be a copy: a copy needs none.
    let Ok(mut item) = gate.turn(None, &tell).await else { return Banded::Missed };
    working(job, "Band waves", &rel, true, far);
    let (c, r) = (cat.clone(), rel.clone());
    match cratarr_core::run::spawn_blocking(move || c.copy_kept_band_wave(FolderKey::of_row(folder), &r, size, mtime)).await {
        Ok(Ok(true)) => return Banded::Copied,
        Ok(Ok(false)) => {}
        Ok(Err(e)) => tracing::warn!("band waveform: {rel}: the one kept not copied: {e:#}"),
        Err(e) => tracing::warn!("band waveform: {rel}: the one kept not copied: {e}"),
    }
    let need = need(Decoding::BandWave, length_of(cat, FolderKey::of_row(folder), &rel).await);
    // By the one rule for every waiting job (issue #12); its place held until its wave is kept.
    let mut waiting = cratarr_core::memwatch::Waiting::begun(need);
    let mut waited = false;
    let _place = loop {
        match waiting.look() {
            Ok(Some(place)) => break place,
            Err(cratarr_core::memwatch::NeverFits) => {
                tracing::info!("band waveform: {rel}: never fits in this container's memory: passed over");
                let (c, r) = (cat.clone(), rel.clone());
                let _ = cratarr_core::run::spawn_blocking(move || c.store_band_wave_failed(FolderKey::of_row(folder), &r, size, mtime)).await;
                return Banded::Missed;
            }
            Ok(None) => {
                if !waited {
                    held(job, Some(cratarr_core::run::pace::Held { why: Why::Memory, until: None }));
                    waited = true;
                }
                tokio::time::sleep(Duration::from_millis(gate.pace().look_ms)).await;
            }
        }
    };
    if waited {
        working(job, "Band waves", &rel, true, far);
    }
    let turn = cratarr_runner::resource::DECODE.take_for(cratarr_runner::Priority::Background, job, None).await;
    // Taken with its batch, a while ago maybe: still there as it was, or passed over.
    let (c, r) = (cat.clone(), rel.clone());
    let current = cratarr_core::run::spawn_blocking(move || c.file_to_analyse(FolderKey::of_row(folder), &r).is_some_and(|(_, s, m)| (s, m) == (size, mtime))).await.unwrap_or(false);
    if !current {
        return Banded::Missed;
    }
    let done = decoded(&mut item, turn, format!("band wave: {rel}"), move || decode(&path)).await;
    let (c, r) = (cat.clone(), rel.clone());
    let kept = match done {
        Ok(w) => cratarr_core::run::spawn_blocking(move || c.store_band_wave(FolderKey::of_row(folder), &r, size, mtime, &w)).await,
        Err(e) => {
            tracing::warn!("band waveform: {rel}: {e:#}");
            // Marked, so it is not tried again after a restart either.
            let _ = cratarr_core::run::spawn_blocking(move || c.store_band_wave_failed(FolderKey::of_row(folder), &r, size, mtime)).await;
            return Banded::Missed;
        }
    };
    match kept {
        Ok(Ok(true)) => Banded::Worked,
        Ok(Ok(false)) => Banded::Missed,
        Ok(Err(e)) => {
            tracing::warn!("band waveform: {rel}: {e:#}");
            Banded::Missed
        }
        Err(e) => {
            tracing::warn!("band waveform: {rel}: {e}");
            Banded::Missed
        }
    }
}

/// Winding's own turns (Tape rewind, a wind, decision 0074), apart from the one decode (the runner's `DECODE`): a wind decodes a few seconds of a
/// file at a time (a few MB), so it never waits behind a whole file's decode, which takes about half a gigabyte for a
/// moment, nor holds one up for as long as a hold lasts (the owner, 2026-10-27: a hold back just after a track began
/// stopped the track and never wound; the track's analysis held the one turn for up to 10 s). Two, so a new hold need
/// not wait for the last one's stream to be let go.
static WINDS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

/// A wind's turn, waited for at most `within`; moved into the work, as a decode's.
pub async fn wind_turn(within: Duration) -> Option<tokio::sync::SemaphorePermit<'static>> {
    tokio::time::timeout(within, WINDS.acquire()).await.ok()?.ok()
}

/// A file's waveform in three bands (`analysis::band_wave`): as kept, or worked out now and kept, the first time a
/// track plays. `None`: the file cannot be decoded, or it took too long (`DECODE`; it is still kept when it comes).
pub async fn band_wave(cat: Arc<Catalogue>, folder: FolderKey, rel: String) -> Option<BandWave> {
    let (c, r) = (cat.clone(), rel.clone());
    let kept = cratarr_core::run::spawn_blocking(move || c.band_wave_of(folder, &r)).await.ok().flatten();
    match kept {
        Some(Some(w)) if w.current() => return Some(w),
        // Tried before and failed, the file as it is now.
        Some(Some(w)) if w.failed() => return None,
        _ => {}
    }
    let asked = asked_for("Waveform", &rel);
    let turn = cratarr_runner::resource::DECODE.take_within(cratarr_runner::Priority::Asked, TURN, Some(asked)).await?;
    if !room_for(&cat, Decoding::BandWave, folder, &rel).await {
        return None;
    }
    let work = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<BandWave> {
        let _turn = turn;
        let _job = cratarr_core::memwatch::job(format!("band wave when asked for: {rel}"));
        // Kept while this one waited.
        if let Some(Some(w)) = cat.band_wave_of(folder, &rel).filter(|k| k.as_ref().is_some_and(BandWave::current)) {
            return Ok(w);
        }
        let (path, size, mtime) = cat.file_to_analyse(folder, &rel).ok_or_else(|| anyhow::anyhow!("not in the library"))?;
        // Without an analysis of the file as it is now neither is kept: the pass analyses it first.
        let w = match cratarr_media::analysis::band_wave::work_out(&path) {
            Ok(w) => w,
            Err(e) => {
                cat.store_band_wave_failed(folder, &rel, size, mtime)?;
                return Err(e);
            }
        };
        cat.store_band_wave(folder, &rel, size, mtime, &w)?;
        Ok(w)
    });
    match tokio::time::timeout(DECODE, work).await {
        Ok(Ok(Ok(w))) => Some(w),
        Ok(Ok(Err(e))) => {
            tracing::warn!("band waveform when asked for: {e:#}");
            None
        }
        Ok(Err(e)) => {
            tracing::warn!("band waveform when asked for: {e}");
            None
        }
        Err(_) => {
            tracing::warn!("band waveform when asked for took over {} s", DECODE.as_secs());
            None
        }
    }
}

/// A file's spectrum (`analysis::spectrum`): as kept, or worked out now and kept, the first time a track plays with the
/// full-screen player's bands on (never by the pass: the owner, 2026-10-24). `None`: the file cannot be decoded (marked,
/// so it is not tried again until it changes), or it took too long (`DECODE`; it is still kept when it comes).
pub async fn spectrum(cat: Arc<Catalogue>, folder: FolderKey, rel: String) -> Option<Spectrum> {
    let (c, r) = (cat.clone(), rel.clone());
    let kept = cratarr_core::run::spawn_blocking(move || c.spectrum_of(folder, &r)).await.ok().flatten();
    match kept {
        Some(Some(s)) if s.current() => return Some(s),
        Some(Some(s)) if s.failed() => return None,
        _ => {}
    }
    let asked = asked_for("Spectrum", &rel);
    let turn = cratarr_runner::resource::DECODE.take_within(cratarr_runner::Priority::Asked, TURN, Some(asked)).await?;
    if !room_for(&cat, Decoding::Spectrum, folder, &rel).await {
        return None;
    }
    let work = cratarr_core::run::spawn_blocking(move || -> anyhow::Result<Spectrum> {
        let _turn = turn;
        let _job = cratarr_core::memwatch::job(format!("spectrum when asked for: {rel}"));
        // Kept while this one waited.
        if let Some(Some(s)) = cat.spectrum_of(folder, &rel).filter(|k| k.as_ref().is_some_and(Spectrum::current)) {
            return Ok(s);
        }
        let (path, size, mtime) = cat.file_to_analyse(folder, &rel).ok_or_else(|| anyhow::anyhow!("not in the library"))?;
        // Without an analysis of the file as it is now neither is kept: the pass analyses it first.
        let s = match cratarr_media::analysis::spectrum::work_out(&path) {
            Ok(s) => s,
            Err(e) => {
                cat.store_spectrum(folder, &rel, size, mtime, &Spectrum(vec![cratarr_media::analysis::spectrum::FAILED]))?;
                return Err(e);
            }
        };
        cat.store_spectrum(folder, &rel, size, mtime, &s)?;
        Ok(s)
    });
    match tokio::time::timeout(DECODE, work).await {
        Ok(Ok(Ok(s))) => Some(s),
        Ok(Ok(Err(e))) => {
            tracing::warn!("spectrum when asked for: {e:#}");
            None
        }
        Ok(Err(e)) => {
            tracing::warn!("spectrum when asked for: {e}");
            None
        }
        Err(_) => {
            tracing::warn!("spectrum when asked for took over {} s", DECODE.as_secs());
            None
        }
    }
}

/// The files decoded for the visuals, one entry a decode: the tests count their own files' (a count of all would count
/// another test's too, run beside them).
#[cfg(any(test, feature = "test-utils"))]
static DECODED: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());
/// Tests: each file the visuals' decode read, and whether as a background read (counted, its pages let go: SCENARIOS-AN1).
#[cfg(any(test, feature = "test-utils"))]
static DECODED_AS: std::sync::Mutex<Vec<(std::path::PathBuf, bool)>> = std::sync::Mutex::new(Vec::new());
/// How long a request waits for its turn, and then for its decode (a 40-minute track takes about 7 s on the NAS).
const TURN: Duration = Duration::from_secs(20);
const DECODE: Duration = Duration::from_secs(60);

/// A file's beats (decision 0046): as kept, or worked out now (see `visual`). `None`: the file cannot be analysed, or
/// its turn or its decode took too long (its result is still kept when it comes).
pub async fn beats(cat: Arc<Catalogue>, folder: FolderKey, rel: String) -> Option<Beats> {
    visual(cat, folder, rel, false).await.map(|(beats, _)| beats)
}

/// A file's sound in signals (decision 0046, amended): as kept, or worked out now, as `beats`.
pub async fn signals(cat: Arc<Catalogue>, folder: FolderKey, rel: String) -> Option<Signals> {
    visual(cat, folder, rel, true).await.map(|(_, signals)| signals)
}

/// What is kept of a file's beats and signals, as the file is now. Signals of an older form count as not worked out;
/// so do both while Beat this! has heard the file and the beats kept are not its (decision 0049, amended). Also what a
/// page asks for when it must not cause a decode (`?stored=1`, 0.12: a track's menu).
pub fn kept(cat: &Catalogue, folder: FolderKey, rel: &str) -> (Option<Beats>, Option<Signals>) {
    if !cat.beats_are_beat_this(folder, rel) && cat.beat_this_of(folder, rel).is_some() {
        return (None, None);
    }
    let signals = cat.signals_of(folder, rel).flatten().filter(|b| b.0.first().is_none_or(|f| *f == cratarr_media::analysis::signals::FORMAT));
    (cat.beats_of(folder, rel).flatten(), signals)
}

/// A file's beats and, when `with_signals`, its signals: as kept, or worked out now and kept. The page asks for both at
/// once for a new track: whichever comes first decodes the file once for all that is missing (beats, signals or both)
/// and keeps it, and the other finds it kept once it has its turn. What was kept stays as it was (byte for byte), until
/// Beat this! has heard the file: then its beats and downbeats replace the analysis' own, and the signals follow them. A file
/// without an analysis of it as it is now gets the whole analysis kept, as the pass would. A decode that does not cover
/// the whole file gives no beats and no signals, kept as none, so it is not decoded again at every request.
async fn visual(cat: Arc<Catalogue>, folder: FolderKey, rel: String, with_signals: bool) -> Option<(Beats, Signals)> {
    let enough = move |k: &(Option<Beats>, Option<Signals>)| k.0.is_some() && (!with_signals || k.1.is_some());
    let c = cat.clone();
    let r = rel.clone();
    let k = cratarr_core::run::spawn_blocking(move || kept(&c, folder, &r)).await.ok()?;
    if enough(&k) {
        return Some((k.0.unwrap_or_default(), k.1.unwrap_or_default()));
    }
    // The turn goes with the decode: one past its deadline, or whose page stopped waiting, still holds it until done.
    let asked = asked_for("Beats and signals", &rel);
    let turn = cratarr_runner::resource::DECODE.take_within(cratarr_runner::Priority::Asked, TURN, Some(asked)).await?;
    if !room_for(&cat, Decoding::Signals, folder, &rel).await {
        return None;
    }
    let work = cratarr_core::run::spawn_blocking(move || {
        let _turn = turn;
        let _job = cratarr_core::memwatch::job(format!("visuals when asked for: {rel}"));
        work_out(&cat, folder, &rel, with_signals)
    });
    match tokio::time::timeout(DECODE, work).await {
        Ok(Ok(Ok(got))) => Some(got),
        Ok(Ok(Err(e))) => {
            tracing::warn!("analysis: beats and signals when asked for: {e:#}");
            None
        }
        Ok(Err(e)) => {
            tracing::warn!("analysis: beats and signals when asked for: {e}");
            None
        }
        Err(_) => {
            tracing::warn!("analysis: beats and signals when asked for took over {} s", DECODE.as_secs());
            None
        }
    }
}

/// The decode for the visuals, blocking: whatever of the beats and signals is missing, worked out and kept (see `visual`).
fn work_out(cat: &Catalogue, folder: FolderKey, rel: &str, with_signals: bool) -> anyhow::Result<(Beats, Signals)> {
    // Kept while this one waited its turn.
    let (had_beats, had_signals) = kept(&cat, folder, &rel);
    if had_beats.is_some() && (!with_signals || had_signals.is_some()) {
        return Ok((had_beats.unwrap_or_default(), had_signals.unwrap_or_default()));
    }
    let (path, size, mtime) = cat.file_to_analyse(folder, &rel).ok_or_else(|| anyhow::anyhow!("not in the library"))?;
    let started = Instant::now();
    let heard = cat.beat_this_of(folder, rel).map(|(beats, downbeats)| cratarr_media::analysis::Heard { beats, downbeats });
    let (a, signals) = cratarr_media::analysis::analyse_with_signals(&path, &cat.genres_of_file(folder, &rel), heard.as_ref())?;
    #[cfg(any(test, feature = "test-utils"))]
    {
        DECODED.lock().unwrap().push(path.clone());
        DECODED_AS.lock().unwrap().push((path.clone(), cratarr_media::analysis::reads::background()));
    }
    let whole = a.complete != Some(false);
    let beats = match had_beats {
        Some(b) => b,
        None => {
            let beats = if whole { a.beats.clone().unwrap_or_default() } else { Beats::default() };
            if cat.analysis_of(folder, &rel).is_none() {
                cat.store_analysis(folder, &rel, size, mtime, &cratarr_media::analysis::Analysis { beats: Some(beats.clone()), ..a })?;
            }
            cat.store_beats(folder, &rel, size, mtime, &beats, heard.is_some())?;
            beats
        }
    };
    let signals = match had_signals {
        Some(b) => b,
        None => {
            let signals = if whole { signals } else { Signals::default() };
            cat.store_signals(folder, &rel, size, mtime, &signals)?;
            signals
        }
    };
    tracing::info!("analysis: {rel}'s beats and signals when asked for, in {:.1} s", started.elapsed().as_secs_f64());
    Ok((beats, signals))
}

/// Tracks ahead in a player's queue whose signals are worked out while the one before plays.
const AHEAD: usize = 2;

/// The look ahead woken: a player changed.
static AHEAD_WAKE: tokio::sync::Notify = tokio::sync::Notify::const_new();
/// A queue being built settles this long before the look ahead takes it.
const SETTLE: Duration = Duration::from_secs(2);

/// Look-ahead (decision 0046, amended): the next tracks in each playing or paused player's queue get their signals
/// worked out before they play, so the visuals have them at once. A schedule on the runner (SCENARIOS-RN2 RN2.1): on every change of a
/// player and once a minute, a round a job only where a track ahead has its beats or signals still to work out; a queue being built
/// settles first. Only on a free turn, as a page waiting for a decode comes first, and with room for one: what finds none waits for the
/// next look.
pub fn look_ahead(cat: Arc<Catalogue>, play_on: Arc<cratarr_playing::app::playon::PlayOn>, served: Option<Arc<cratarr_served::serve::Serve>>) {
    // Woken by the players alone: it wakes the look, nothing more.
    let mut changes = play_on.subscribe();
    cratarr_core::run::spawn(async move {
        while !matches!(changes.recv().await, Err(tokio::sync::broadcast::error::RecvError::Closed)) {
            AHEAD_WAKE.notify_one();
        }
    });
    let due = {
        let (cat, play_on, served) = (cat.clone(), play_on.clone(), served.clone());
        move || {
            let (cat, play_on, served) = (cat.clone(), play_on.clone(), served.clone());
            async move { (!tracks_ahead(&cat, &play_on, served.as_ref(), true, &cratarr_core::serve::who::Acting::Cratarr).await.is_empty()).then(|| (AHEAD_KIND.to_string(), ())) }
        }
    };
    let work = move |(), _| {
        let (cat, play_on, served) = (cat.clone(), play_on.clone(), served.clone());
        async move {
            tokio::time::sleep(SETTLE).await;
            for (folder, rel) in tracks_ahead(&cat, &play_on, served.as_ref(), true, &cratarr_core::serve::who::Acting::Cratarr).await {
                ahead(cat.clone(), FolderKey::of_row(folder), rel).await;
            }
            Ok(())
        }
    };
    if let Err(e) = cratarr_runner::runner().every_with(AHEAD_KIND, cratarr_runner::When::every(AHEAD_EVERY).woken(&AHEAD_WAKE), due, work) {
        tracing::warn!("analysis: the look ahead not scheduled: {e}");
    }
}

/// The files of the tracks ahead in each playing or paused player's queue, as its owner will hear them; `missing`: only those whose
/// beats or signals are not kept yet.
async fn tracks_ahead(cat: &Arc<Catalogue>, play_on: &cratarr_playing::app::playon::PlayOn, served: Option<&Arc<cratarr_served::serve::Serve>>, missing: bool, acting: &cratarr_core::serve::who::Acting) -> Vec<(i64, String)> {
    let queues = play_on
        .list(acting)
        .into_iter()
        .filter(|p| p.playing || p.state == "paused")
        .filter_map(|p| Some((play_on.owner_of(&p.name), play_on.get(&p.name, acting)?)))
        .map(|(owner, v)| (owner, v.index, v.queue.unwrap_or_default().into_iter().map(|t| (t.source, t.id)).collect::<Vec<_>>()))
        .collect::<Vec<_>>();
    let mut out = Vec::new();
    for (owner, index, tracks) in queues {
        // The file its owner will hear, or the beats worked out are another copy's.
        let who = served.map_or_else(Default::default, |s| s.listener(owner.as_deref()));
        for (source, id) in upcoming(&[(index, tracks)]) {
            let (c, w) = (cat.clone(), who.clone());
            let found = cratarr_core::run::spawn_blocking(move || {
                let (folder, rel) = w.place(&c, &source, &id)?;
                let (beats, signals) = kept(&c, FolderKey::of_row(folder), &rel);
                (!missing || beats.is_none() || signals.is_none()).then_some((folder, rel))
            })
            .await;
            if let Ok(Some(place)) = found
                && !out.contains(&place)
            {
                out.push(place);
            }
        }
    }
    out
}

/// The next `AHEAD` tracks of each queue (its playing place, its tracks as source and id), each once.
fn upcoming(queues: &[(i64, Vec<(String, String)>)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (index, tracks) in queues {
        let from = usize::try_from(index + 1).unwrap_or(0);
        for t in tracks.iter().skip(from).take(AHEAD) {
            if !out.contains(t) {
                out.push(t.clone());
            }
        }
    }
    out
}

/// One track's beats and signals ahead of its turn, when they are not kept yet, no page is waiting for a decode and
/// there is room for one: the log saw this decode start at 500 MB resident, where every other path refuses.
async fn ahead(cat: Arc<Catalogue>, folder: FolderKey, rel: String) {
    let (c, r) = (cat.clone(), rel.clone());
    let Ok((beats, signals)) = cratarr_core::run::spawn_blocking(move || kept(&c, folder, &r)).await else { return };
    if beats.is_some() && signals.is_some() {
        return;
    }
    let Some(turn) = cratarr_runner::resource::DECODE.try_take() else { return };
    if !room_for(&cat, Decoding::Signals, folder, &rel).await {
        return;
    }
    let r = rel.clone();
    match cratarr_core::run::spawn_blocking(move || {
        let _turn = turn;
        let _job = cratarr_core::memwatch::job(format!("visuals ahead: {rel}"));
        work_out(&cat, folder, &rel, true)
    })
    .await
    {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => tracing::warn!("analysis: {r}'s signals ahead of its turn: {e:#}"),
        Err(e) => tracing::warn!("analysis: {r}'s signals ahead of its turn: {e}"),
    }
}

// SCENARIOS-AN1's tests of the pass (AN1.2–AN1.5): its pace, its holds, its thread, what a restart reads.
#[cfg(test)]
#[path = "analysis_an1_tests.rs"]
mod an1_tests;

#[cfg(test)]
mod tests {
    use super::*;
            use cratarr_base::{app::analysis_pass_base::hears_beats, app::analysis_pass_base::Mode};

    /// M1: the pass asks the catalogue for the files with no waveform in three bands a batch at a time, not once a file; one
    /// that failed this run is passed over, and the batch leaves room for it.
    #[test]
    fn band_waves_are_asked_for_a_batch_at_a_time() {
        let work = |n: usize| -> Work { (0, format!("{n}.flac"), std::path::PathBuf::new(), 1, 1) };
        let mut left: Vec<Work> = (0..120).map(work).collect();
        let failed: HashSet<(i64, String, u64, i64)> = [(0, "7.flac".to_string(), 1, 1)].into();
        let (mut queue, asked, mut done) = (BandWaves::default(), std::cell::Cell::new(0), Vec::new());
        loop {
            let next = queue.next(&failed, |limit| {
                asked.set(asked.get() + 1);
                left.iter().take(limit).cloned().collect()
            });
            let Some(w) = next else { break };
            // Worked out: no longer in the answer.
            left.retain(|l| l.1 != w.1);
            done.push(w.1);
        }
        assert_eq!(done.len(), 119, "all but the one that failed");
        assert!(!done.contains(&"7.flac".to_string()));
        assert_eq!(asked.get(), 4, "three batches, and the answer that holds only the one that failed");
    }

    /// A wave of the current form, its bins `bin`.
    pub(super) fn a_wave(bin: u8) -> BandWave {
        let mut w = vec![cratarr_media::analysis::band_wave::FORMAT];
        w.resize(cratarr_media::analysis::band_wave::LEN, bin);
        BandWave(w)
    }

    /// The runbook's escape (P6): a catalogue of these files in a folder of the test's own, each analysed as it is now, its shape
    /// row as 0.16 left it (the visuals' signals of 300 KB, beats, a spectrum, and its wave, None where none was worked out), and
    /// `017:band_wave` marked by hand, so nothing is apart.
    pub(super) fn escaped(name: &str, waves: &[(&str, Option<Vec<u8>>)]) -> (std::path::PathBuf, Arc<Catalogue>) {
        let d = std::env::temp_dir().join(format!("cratarr-escape-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        for (rel, _) in waves {
            std::fs::write(d.join(rel), b"never decoded here").unwrap();
        }
        let cat = Arc::new(Catalogue::open(None, vec![d.clone()]).unwrap());
        cat.walk_all();
        cat.pretend_read_for_tests();
        cat.set_meta("017:band_wave", "{}");
        let db = cat.writer_for_tests();
        for (rel, wave) in waves {
            db.execute(
                "INSERT INTO analysis (folder, rel, size, mtime, version, analysed_at, complete) SELECT folder, rel, size, mtime, ?2, 1, 1 FROM files WHERE folder = 0 AND rel = ?1",
                rusqlite::params![rel, cratarr_media::analysis::VERSION],
            )
            .unwrap();
            db.execute(
                "INSERT INTO analysis_shape (folder, rel, waveform, beats, bands, band_wave, spectrum) VALUES (0, ?1, x'07', x'0102', zeroblob(300000), ?2, x'0304')",
                rusqlite::params![rel, wave],
            )
            .unwrap();
        }
        drop(db);
        (d, cat)
    }

    /// A file's shape row as it lies, every column.
    fn shape_row(cat: &Catalogue, rel: &str) -> Vec<String> {
        cat.writer_for_tests()
            .query_row(
                "SELECT quote(rowid), quote(waveform), quote(blocks), quote(beats), quote(bands), quote(beats_by), quote(band_wave), quote(spectrum) FROM analysis_shape WHERE folder = 0 AND rel = ?1",
                [rel],
                |r| (0..8usize).map(|i| r.get::<_, String>(i)).collect::<rusqlite::Result<Vec<String>>>(),
            )
            .unwrap()
    }

    /// P6.1 (W6): with `017:band_wave` marked by hand and nothing apart, the pass takes a file whose shape row holds a wave of the
    /// current form: it is copied apart as it was, nothing decoded, no decode turn taken nor room waited for, and the shape row byte for
    /// byte as before. A copy is an item at the pace all the same (SCENARIOS-AN1 AN1.3: never an item with no pause after it): its gap
    /// follows it, where 0.17 gave it no rest.
    #[tokio::test]
    async fn a_kept_wave_is_copied_not_decoded() {
        static DECODES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        fn decode(_: &std::path::Path) -> anyhow::Result<BandWave> {
            DECODES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(a_wave(5))
        }
        let kept = a_wave(9);
        let (d, cat) = escaped("copied", &[("F.flac", Some(kept.0.clone()))]);
        let before = shape_row(&cat, "F.flac");
        let work = cat.without_band_wave(10).unwrap();
        assert_eq!(work.iter().map(|w| w.1.as_str()).collect::<Vec<_>>(), ["F.flac"], "the escape: asked for");

        // The turn held here, and no room on this thread, all along: an item that waited for either would never end.
        let turn = cratarr_runner::resource::DECODE.take(cratarr_runner::Priority::Background).await;
        let permits = cratarr_runner::resource::DECODE.available();
        cratarr_core::memwatch::FULL.set(true);
        let gate = cratarr_core::run::pace::Gate::leaked(cratarr_domain::pace::BACKGROUND);
        let item = tokio::time::timeout(Duration::from_secs(10), band_wave_item(&cat, work[0].clone(), gate, decode, None, None)).await;
        cratarr_core::memwatch::FULL.set(false);
        assert_eq!(cratarr_runner::resource::DECODE.available(), permits, "the decode's turns as before");
        drop(turn);
        let item = item.expect("no turn nor room waited for");
        assert_eq!(item, Banded::Copied);
        assert_eq!((gate.starts().len(), gate.bytes()), (1, vec![0]), "an item at the pace, its gap after it (AN1.3), its bytes none");
        assert_eq!(DECODES.load(std::sync::atomic::Ordering::SeqCst), 0, "not decoded");

        let apart: (u8, Vec<u8>) = cat
            .writer_for_tests()
            .query_row("SELECT form, band_wave FROM analysis_band_wave WHERE folder = 0 AND rel = 'F.flac'", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!(apart, (cratarr_media::analysis::band_wave::FORMAT, kept.0.clone()), "the shape's wave, apart");
        assert_eq!(cat.band_wave_of(cratarr_domain::ids::FolderKey::of_row(0), "F.flac"), Some(Some(kept)));
        assert_eq!(shape_row(&cat, "F.flac"), before, "the shape row byte for byte as before");
        assert!(cat.without_band_wave(10).unwrap().is_empty(), "asked for no more");
        std::fs::remove_dir_all(&d).ok();
    }

    /// P6.2 (W6): of the files the escape lists, (i) one whose shape row holds a wave of an older form and (ii) one with none are
    /// each decoded once and kept; (iii) one rewritten since it was analysed has its old wave never copied (nor decoded), and the
    /// question leaves it out until it is analysed again.
    #[tokio::test]
    async fn a_wave_of_another_form_or_none_is_worked_out() {
        static DECODES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        fn decode(_: &std::path::Path) -> anyhow::Result<BandWave> {
            DECODES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(a_wave(5))
        }
        let older = vec![0; cratarr_media::analysis::band_wave::LEN];
        assert_eq!(BandWave(older.clone()).form(), 0, "an older form");
        let (d, cat) = escaped("worked", &[("older.flac", Some(older)), ("none.flac", None), ("rewritten.flac", Some(a_wave(9).0))]);
        let work = cat.without_band_wave(10).unwrap();
        assert_eq!(work.len(), 3, "{work:?}");
        // (iii): rewritten after the pass took it, and walked.
        std::fs::write(d.join("rewritten.flac"), b"rewritten since it was analysed, and longer").unwrap();
        cat.walk_all();
        cat.pretend_read_for_tests();

        // At a pace of no length: the items' gaps are AN1's tests', not this one's.
        let gate = cratarr_core::run::pace::Gate::leaked(cratarr_domain::pace::Pace { budget: u64::MAX / 1_000, rest: 0, gap_ms: 0, ..cratarr_domain::pace::BACKGROUND });
        let mut came = Vec::new();
        for w in work {
            let rel = w.1.clone();
            let banded = band_wave_item(&cat, w, gate, decode, None, None).await;
            came.push((rel, banded == Banded::Worked));
        }
        came.sort();
        assert_eq!(came, [("none.flac".to_string(), true), ("older.flac".to_string(), true), ("rewritten.flac".to_string(), false)]);
        assert_eq!(DECODES.load(std::sync::atomic::Ordering::SeqCst), 2, "the older form and the one with none, once each");
        assert_eq!(cat.band_wave_of(cratarr_domain::ids::FolderKey::of_row(0), "older.flac"), Some(Some(a_wave(5))), "worked out and kept");
        assert_eq!(cat.band_wave_of(cratarr_domain::ids::FolderKey::of_row(0), "none.flac"), Some(Some(a_wave(5))), "worked out and kept");
        let apart: i64 = cat.writer_for_tests().query_row("SELECT count(*) FROM analysis_band_wave WHERE rel = 'rewritten.flac'", [], |r| r.get(0)).unwrap();
        assert_eq!(apart, 0, "its old wave never copied");
        assert!(cat.without_band_wave(10).unwrap().iter().all(|w| w.1 != "rewritten.flac"), "left out until analysed again");
        assert!(cat.unanalysed(10).unwrap().iter().any(|w| w.1 == "rewritten.flac"), "analysed again first");
        std::fs::remove_dir_all(&d).ok();
    }

    #[tokio::test]
    async fn the_visuals_decode_a_track_once_and_what_was_kept_stays_as_it_was() {
        let d = std::env::temp_dir().join(format!("cratarr-visuals-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let clicks: Vec<f64> = (0..60).map(|k| 0.25 + 0.5 * k as f64).collect();
        for name in ["one", "two"] {
            let made = cratarr_media::analysis::tests::click_track(&format!("visuals-{name}"), 30.0, &clicks, |_| 1.0);
            std::fs::rename(&made, d.join(format!("{name}.wav"))).unwrap();
        }
        let cat = Arc::new(Catalogue::open(None, vec![d.clone()]).unwrap());
        cat.walk_all();
        let decodes = || DECODED.lock().unwrap().iter().filter(|p| p.starts_with(&d)).count();
        let before = decodes();

        // A new track, its beats and signals asked for at once: one decode, both kept.
        let (beats_one, signals_one) = tokio::join!(beats(cat.clone(), FolderKey::of_row(0), "one.wav".into()), signals(cat.clone(), FolderKey::of_row(0), "one.wav".into()));
        let (beats_one, signals_one) = (beats_one.unwrap(), signals_one.unwrap());
        assert_eq!(decodes() - before, 1, "one decode for both");
        assert!(beats_one.each().count() >= 55 && signals_one.hits(cratarr_media::analysis::signals::id::HITS).is_some_and(|h| h.iter().any(|band| band.len() >= 55)));
        assert_eq!((cat.beats_of(cratarr_domain::ids::FolderKey::of_row(0), "one.wav"), cat.signals_of(cratarr_domain::ids::FolderKey::of_row(0), "one.wav")), (Some(Some(beats_one.clone())), Some(Some(signals_one.clone()))));
        // Asked again: kept, no decode.
        assert_eq!(signals(cat.clone(), FolderKey::of_row(0), "one.wav".into()).await, Some(signals_one));
        assert_eq!(decodes() - before, 1);

        // A track whose beats are kept (here, other ones than its own would be) and its signals not yet: decoded for its
        // signals alone, and its beats stay byte for byte.
        let (path, size, mtime) = cat.file_to_analyse(cratarr_domain::ids::FolderKey::of_row(0), "two.wav").unwrap();
        let kept = cratarr_media::analysis::Beats(vec![1, 2, 3, 4, 5]);
        let a = cratarr_media::analysis::analyse(&path, &[]).unwrap();
        cat.store_analysis(cratarr_domain::ids::FolderKey::of_row(0), "two.wav", size, mtime, &cratarr_media::analysis::Analysis { beats: Some(kept.clone()), ..a }).unwrap();
        let got = signals(cat.clone(), FolderKey::of_row(0), "two.wav".into()).await.unwrap();
        assert_eq!(decodes() - before, 2);
        assert!(got.read().is_some());
        assert_eq!(cat.beats_of(cratarr_domain::ids::FolderKey::of_row(0), "two.wav"), Some(Some(kept.clone())));
        assert_eq!(beats(cat.clone(), FolderKey::of_row(0), "two.wav".into()).await, Some(kept));
        assert_eq!(decodes() - before, 2, "beats kept: no decode");
        std::fs::remove_dir_all(&d).ok();
    }

    #[tokio::test]
    async fn a_decode_keeps_its_turn_when_the_page_stops_waiting() {
        // As `visual` takes it, on a gate of the test's own.
        static GATE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
        let asked = cratarr_core::run::spawn(async {
            let turn = GATE.acquire().await.unwrap();
            cratarr_core::run::spawn_blocking(move || {
                let _turn = turn;
                std::thread::sleep(Duration::from_millis(400));
            })
            .await
        });
        while GATE.available_permits() == 1 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        // The page stops waiting: the decode goes on, and nothing else gets in beside it.
        asked.abort();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(GATE.try_acquire().is_err(), "a second decode got in beside the first");
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(GATE.try_acquire().is_ok(), "the turn ends with the decode");
    }

    #[tokio::test]
    async fn a_look_ahead_waits_while_there_is_no_room_and_decodes_once_there_is() {
        let d = std::env::temp_dir().join(format!("cratarr-ahead-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let clicks: Vec<f64> = (0..12).map(|k| 0.25 + 0.5 * k as f64).collect();
        let made = cratarr_media::analysis::tests::click_track("ahead", 6.0, &clicks, |_| 1.0);
        std::fs::rename(&made, d.join("next.wav")).unwrap();
        let cat = Arc::new(Catalogue::open(None, vec![d.clone()]).unwrap());
        cat.walk_all();
        let decodes = || DECODED.lock().unwrap().iter().filter(|p| p.starts_with(&d)).count();

        // The turn free first: held by a test beside this one, it would turn the look away for another reason.
        cratarr_core::memwatch::FULL.set(true);
        drop(cratarr_runner::resource::DECODE.take(cratarr_runner::Priority::Background).await);
        ahead(cat.clone(), FolderKey::of_row(0), "next.wav".into()).await;
        cratarr_core::memwatch::FULL.set(false);
        assert_eq!(decodes(), 0, "no room: not decoded");
        assert_eq!(kept(&cat, FolderKey::of_row(0), "next.wav"), (None, None));

        // A look finds the turn held now and then, here by a test beside this one: the look after it decodes.
        let until = Instant::now() + Duration::from_secs(60);
        while decodes() == 0 && Instant::now() < until {
            ahead(cat.clone(), FolderKey::of_row(0), "next.wav".into()).await;
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(decodes(), 1, "room again: the next look decodes it");
        assert!(kept(&cat, FolderKey::of_row(0), "next.wav").0.is_some());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn the_next_tracks_of_each_queue_are_looked_ahead_to_once() {
        let t = |id: &str| ("cratarr".to_string(), id.to_string());
        let queues = vec![
            (0, vec![t("a"), t("b"), t("c"), t("d")]),
            // Nothing playing yet: its first two.
            (-1, vec![t("c"), t("e"), t("f")]),
            // At its end: none.
            (1, vec![t("x"), t("y")]),
        ];
        assert_eq!(upcoming(&queues), vec![t("b"), t("c"), t("e")]);
    }

    #[test]
    fn the_server_hears_beats_only_when_asked_to() {
        assert!(!hears_beats(None));
        assert!(!hears_beats(Some("off")));
        assert!(hears_beats(Some(" On ")));
    }

    #[test]
    fn its_mode_comes_from_the_environment() {
        assert_eq!(Mode::from_env(None), Mode::Keep);
        assert_eq!(Mode::from_env(Some(" ALL ")), Mode::All);
        assert_eq!(Mode::from_env(Some("off")), Mode::Off);
        assert_eq!(Mode::from_env(Some("whatever")), Mode::Keep);
    }
}
