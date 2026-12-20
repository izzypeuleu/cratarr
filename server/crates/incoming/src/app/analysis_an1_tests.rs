//! SCENARIOS-AN1's tests of the analysis pass, in-process, with stand-in decoders and tokio's paused time: each item at its pace
//! (AN1.3), held while a request waits (AN1.4), decoded on a niced thread of its own (AN1.4), every work by its own peak (AN1.2), and a
//! restart that reads nothing done or failed again (AN1.5). No test reads real music: each writes its own files, small ones.
//!
//! One of these at a time (`ONE`): a request held here holds every pass in the process, as it would in production.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use cratarr_domain::pace::{MB, Pace, WORKS, Work};

use super::*;
use cratarr_core::run::pace::Gate;
use cratarr_base::app::analysis_pass_base::Mode;

static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The files the stand-ins opened, in order, by which work, and the nice each was decoded at (Linux; none elsewhere).
static OPENED: std::sync::Mutex<Vec<(PathBuf, Option<i64>, &'static str)>> = std::sync::Mutex::new(Vec::new());

/// This thread's nice (`/proc/thread-self/stat`'s 19th field).
fn nice_here() -> Option<i64> {
    let stat = std::fs::read_to_string("/proc/thread-self/stat").ok()?;
    stat.rsplit_once(')')?.1.split_whitespace().nth(16)?.parse().ok()
}

/// What a stand-in gives: an analysis of a second's silence.
fn stand_in() -> cratarr_media::analysis::Analysis {
    cratarr_media::analysis::Analysis {
        version: cratarr_media::analysis::VERSION,
        duration_secs: 1.0,
        loudness_lufs: -70.0,
        track_gain_db: 52.0,
        track_peak: 0.0,
        blocks: Default::default(),
        bpm: None,
        bpm_confidence: 0.0,
        waveform: vec![0; cratarr_media::analysis::WAVEFORM_BINS],
        complete: Some(true),
        beats: None,
        rhythm: None,
    }
}

/// The stand-in decode: reads the whole file through the counted reader, as a decode does, and notes it. A file named `fail-…` cannot
/// be heard; one named `slow-…` takes 300 ms (a decode under way while the test stops the round).
fn read_whole(path: &Path, work: &'static str) -> anyhow::Result<()> {
    let mut f = cratarr_media::analysis::reads::File::open(path)?;
    let mut all = Vec::new();
    f.read_to_end(&mut all)?;
    OPENED.lock().unwrap().push((path.to_path_buf(), nice_here(), work));
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if name.starts_with("slow-") {
        std::thread::sleep(Duration::from_millis(300));
    }
    if name.starts_with("fail-") {
        anyhow::bail!("the stand-in cannot hear {name}");
    }
    Ok(())
}

fn analyse(path: &Path, _: &[String]) -> anyhow::Result<cratarr_media::analysis::Analysis> {
    read_whole(path, "analysis").map(|()| stand_in())
}

fn hear(path: &Path) -> anyhow::Result<cratarr_media::analysis::Heard> {
    read_whole(path, "beats").map(|()| cratarr_media::analysis::Heard::default())
}

fn band(path: &Path) -> anyhow::Result<BandWave> {
    read_whole(path, "band").map(|()| super::tests::a_wave(5))
}

/// The pass's settings in the tests: `all` (it analyses whatever is due, as a NAS doing the first pass itself), no Beat this!.
fn all() -> cratarr_base::app::runtime_base::Runtime {
    cratarr_base::app::runtime_base::Runtime { analysis: Mode::All, beat_this: false, ..cratarr_base::app::runtime_base::now() }
}

/// The stand-ins, at `gate`'s pace.
fn stand_ins(gate: &'static Gate) -> Pass {
    Pass { gate, analyse, hear, band, settings: all }
}

/// The files of `dir` the stand-ins opened so far, by name, in order.
fn opened_in(dir: &Path) -> Vec<String> {
    OPENED.lock().unwrap().iter().filter(|(p, _, _)| p.starts_with(dir)).map(|(p, _, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
}

/// The files of `dir` the stand-ins analysed so far (a file's analysis, not its band waves after it), by name, in order.
fn analysed_in(dir: &Path) -> Vec<String> {
    OPENED.lock().unwrap().iter().filter(|(p, _, w)| p.starts_with(dir) && *w == "analysis").map(|(p, _, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
}

/// Waits until `done` says so, the runtime's paused time and the decode threads' real time both going on; at most a minute of either.
async fn until(done: impl Fn() -> bool) -> bool {
    for _ in 0..60_000 {
        if done() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
        std::thread::sleep(Duration::from_millis(1));
    }
    done()
}

/// A folder of the test's own with these files, `bytes` each, the first named the newest (a file's mtime orders the pass's batch where
/// no track says when it came), walked and read; a catalogue on it.
fn library(name: &str, files: &[&str], bytes: usize) -> (PathBuf, Arc<Catalogue>) {
    let d = std::env::temp_dir().join(format!("cratarr-an1-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(&d).unwrap();
    let newest = std::time::SystemTime::now();
    for (n, f) in files.iter().enumerate() {
        std::fs::write(d.join(f), vec![7u8; bytes]).unwrap();
        let file = std::fs::File::options().write(true).open(d.join(f)).unwrap();
        file.set_modified(newest - Duration::from_secs(100 * n as u64)).unwrap();
    }
    let cat = Arc::new(Catalogue::open(None, vec![d.clone()]).unwrap());
    cat.walk_all();
    cat.pretend_read_for_tests();
    (d, cat)
}

/// A round of the pass on `cat` with the stand-ins, at `gate`'s pace, its job on a runner of the test's own; what it begins with is
/// the pass's own answer.
#[allow(clippy::await_holding_invalid_type, reason = "the tests of a turn: one at a time by design")]
async fn round(cat: &Arc<Catalogue>, kept: &Arc<tokio::sync::Mutex<Kept>>, gate: &'static Gate) {
    let r: &'static cratarr_runner::Runner = Box::leak(Box::new(cratarr_runner::Runner::new()));
    let job = r.begin_keyed(KIND, KIND, None).unwrap();
    let Some(first) = next(cat, &mut *kept.lock().await, &all()).await else { return };
    drain(cat, kept, first, &job, stand_ins(gate)).await;
    job.finish(Ok::<_, anyhow::Error>(()));
}

/// The test's pace: the owner's, its budget 10 KB/s (4 MB/s scaled by 400, so a 30 KB file stands for 12 MB).
const PACE: Pace = Pace { budget: 10_000, ..cratarr_domain::pace::BACKGROUND };

/// AN1.3: three new files of 30 KB analysed, then their waveforms in three bands worked out (30 KB each again) and four kept waves
/// copied, each at the gate, never two at once. Each decode is followed by its 30 KB at the budget (3 s, past the gap and its rest), each
/// copy by the gap: 2 s, never a tight loop. The starts land at the rule's times.
#[tokio::test(start_paused = true)]
#[allow(clippy::await_holding_invalid_type, reason = "the tests of a turn: one at a time by design")]
async fn the_pass_keeps_its_pace_with_a_stand_in_decoder() {
    let _one = ONE.lock().await;
    let wave = Some(super::tests::a_wave(9).0);
    let (d, cat) = super::tests::escaped("an1-pace", &[("k1.flac", wave.clone()), ("k2.flac", wave.clone()), ("k3.flac", wave.clone()), ("k4.flac", wave)]);
    for f in ["n1.flac", "n2.flac", "n3.flac"] {
        std::fs::write(d.join(f), vec![7u8; 30_000]).unwrap();
    }
    cat.walk_all();
    cat.pretend_read_for_tests();
    let gate = Gate::leaked(PACE);
    round(&cat, &Arc::default(), gate).await;
    assert_eq!(opened_in(&d).len(), 6, "the three new files analysed and their band waves decoded, the kept waves copied: {:?}", opened_in(&d));
    let starts = gate.starts();
    assert_eq!(starts.len(), 10, "every item at the gate: three analyses, three band waves, four copies: {starts:?}");
    let apart: Vec<u64> = starts.windows(2).map(|w| w[1] - w[0]).collect();
    let near = |got: u64, want: u64| got.abs_diff(want) <= 50;
    assert!(apart[..3].iter().all(|a| near(*a, 3_000)), "each analysis then its 30 KB at the budget: {apart:?}");
    let (decoded, copied) = (apart.iter().filter(|a| near(**a, 3_000)).count(), apart.iter().filter(|a| near(**a, 2_000)).count());
    assert_eq!(decoded + copied, apart.len(), "each item then its bytes at the budget or the gap, nothing sooner: {apart:?}");
    assert!(copied >= 3, "each copy then the gap, never zero: {apart:?}");
    std::fs::remove_dir_all(&d).ok();
}

/// AN1.4: while a request has waited past `slow`, the pass starts no next item; it goes on once that request is answered, within a
/// look. Activity says what it waits for meanwhile. The first file decodes slowly (300 ms on its thread after it is read), so the
/// request's paused minute begins while that item is still under way, as on a loaded machine.
#[tokio::test(start_paused = true)]
#[allow(clippy::await_holding_invalid_type, reason = "the tests of a turn: one at a time by design")]
async fn the_pass_holds_its_next_item_while_a_request_waits() {
    let _one = ONE.lock().await;
    let (d, cat) = library("requests", &["slow-r1.flac", "r2.flac"], 1_000);
    let gate = Gate::leaked(cratarr_domain::pace::BACKGROUND);
    let r: &'static cratarr_runner::Runner = Box::leak(Box::new(cratarr_runner::Runner::new()));
    let job = Arc::new(r.begin_keyed(KIND, KIND, None).unwrap());
    let kept: Arc<tokio::sync::Mutex<Kept>> = Arc::default();
    let first = next(&cat, &mut *kept.lock().await, &all()).await.expect("two files due");
    let began = tokio::time::Instant::now();
    let (c, k, j) = (cat.clone(), kept.clone(), job.clone());
    let pass = tokio::spawn(async move { drain(&c, &k, first, &j, stand_ins(gate)).await });
    let opened = || analysed_in(&d).len();
    assert!(until(|| opened() > 0).await, "the first file decoded");
    // The first item over (its bytes counted as it ends), its time measured. Its last reads run on threads of their own, in real
    // time, while `until` moves the paused clock on: the item's time is what the paused clock moved meanwhile, and the rest after it
    // three times that (AN1.3). A paused sleep begun inside the item once made its time that sleep's, its rest past what the wait
    // below looks for, on a loaded machine.
    assert!(until(|| gate.bytes().len() == 1).await, "the first item over");
    // A request comes as the first item ends, and is not answered for a minute past the most that rest can be: the pass's look after
    // its rest comes before this sleep ends, on the paused clock alone, and finds the request waiting.
    let asked = cratarr_core::memwatch::request("/api/test/an1-held");
    tokio::time::sleep(began.elapsed() * 3 + Duration::from_secs(60)).await;
    let row = || r.rows().into_iter().find(|x| x.kind == KIND).map(|x| x.words(&|_| "14:05".into()));
    assert!(until(|| row().as_deref() == Some("Analysis · Waits for requests")).await, "it says so: {:?}", row());
    assert_eq!(opened(), 1, "no next item while a request waits past slow");
    drop(asked);
    tokio::time::sleep(Duration::from_millis(5_100)).await;
    assert!(until(|| opened() == 2).await, "answered: it goes on within a look: {:?}", analysed_in(&d));
    pass.await.unwrap();
    std::fs::remove_dir_all(&d).ok();
}

/// AN1.4 (Linux): the pass's decode runs on a thread of its own at nice 19, set by the thread itself: never a pooled blocking thread.
#[cfg(target_os = "linux")]
#[tokio::test(start_paused = true)]
#[allow(clippy::await_holding_invalid_type, reason = "the tests of a turn: one at a time by design")]
async fn the_pass_decodes_on_a_niced_thread_of_its_own() {
    let _one = ONE.lock().await;
    let (d, cat) = library("niced", &["x1.flac"], 1_000);
    round(&cat, &Arc::default(), Gate::leaked(cratarr_domain::pace::BACKGROUND)).await;
    let nice: Vec<Option<i64>> = OPENED.lock().unwrap().iter().filter(|(p, _, w)| p.starts_with(&d) && *w == "analysis").map(|(_, n, _)| *n).collect();
    assert_eq!(nice, [Some(19)], "decoded at nice 19");
    // The pool's threads are not lowered: a blocking task after it runs at the server's own priority.
    let pooled = cratarr_core::run::spawn_blocking(nice_here).await.unwrap();
    assert_eq!(pooled, Some(0), "the blocking pool as it was");
    std::fs::remove_dir_all(&d).ok();
}

/// AN1.5: ten files due; the third fails to decode; the round is stopped inside the seventh. A new pass on the same catalogue (a
/// restart: nothing kept in memory) opens the seventh to the tenth only: the done files by their rows, the failed one by its mark kept
/// in the catalogue. Once the third is touched (its mtime), it is opened again.
#[tokio::test(start_paused = true)]
#[allow(clippy::await_holding_invalid_type, reason = "the tests of a turn: one at a time by design")]
async fn a_restart_reads_nothing_done_or_failed_again() {
    let _one = ONE.lock().await;
    let names = ["01.flac", "02.flac", "fail-03.flac", "04.flac", "05.flac", "06.flac", "slow-07.flac", "08.flac", "09.flac", "10.flac"];
    let (d, cat) = library("restart", &names, 1_000);
    let gate = Gate::leaked(cratarr_domain::pace::BACKGROUND);
    let c = cat.clone();
    let first = tokio::spawn(async move { round(&c, &Arc::default(), gate).await });
    assert!(until(|| analysed_in(&d).contains(&"slow-07.flac".to_string())).await, "the round reaches the seventh");
    // The server stops inside the seventh's decode.
    first.abort();
    let _ = first.await;
    assert_eq!(analysed_in(&d), names[..7], "the first run, newest first, up to the seventh");
    // Its decode's thread ends on its own; what it gives goes nowhere.
    tokio::time::sleep(Duration::from_millis(400)).await;
    std::thread::sleep(Duration::from_millis(400));
    OPENED.lock().unwrap().retain(|(p, _, _)| !p.starts_with(&d));

    round(&cat, &Arc::default(), gate).await;
    let again = analysed_in(&d);
    assert!(!again.contains(&"fail-03.flac".to_string()), "the failed file is not read again after a restart: {again:?}");
    assert_eq!(again, names[6..], "the seventh to the tenth only");

    // The third touched: its mtime changed, walked again. It is read again (and still fails).
    OPENED.lock().unwrap().retain(|(p, _, _)| !p.starts_with(&d));
    let file = std::fs::File::options().write(true).open(d.join("fail-03.flac")).unwrap();
    file.set_modified(std::time::SystemTime::now() + Duration::from_secs(60)).unwrap();
    drop(file);
    cat.walk_all();
    cat.pretend_read_for_tests();
    round(&cat, &Arc::default(), gate).await;
    assert_eq!(analysed_in(&d), ["fail-03.flac"], "touched: read again, the others done");
    std::fs::remove_dir_all(&d).ok();
}

/// AN1.5: 60 files due and the 50 newest fail: the other 10 are analysed in the same run. Failed files never hold back new music.
#[tokio::test(start_paused = true)]
#[allow(clippy::await_holding_invalid_type, reason = "the tests of a turn: one at a time by design")]
async fn failed_files_never_hold_back_new_music() {
    let _one = ONE.lock().await;
    let names: Vec<String> = (0..60).map(|n| if n < 50 { format!("fail-{n:02}.flac") } else { format!("ok-{n:02}.flac") }).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let (d, cat) = library("held-back", &refs, 100);
    round(&cat, &Arc::default(), Gate::leaked(Pace { budget: 1_000_000_000, rest: 0, gap_ms: 1, ..cratarr_domain::pace::BACKGROUND })).await;
    let opened = analysed_in(&d);
    assert_eq!(opened.iter().filter(|n| n.starts_with("ok-")).count(), 10, "the ten after the fifty that failed, in the same run");
    assert!(cat.unanalysed(100).unwrap().iter().all(|w| w.1.starts_with("fail-")), "only the failed ones left wanting");
    std::fs::remove_dir_all(&d).ok();
}

/// AN1.2: every work the pass and the look ahead run declares its own peak, measured, for its file: a part whatever the file, and its
/// per-hour part, so a two-hour mix needs more than a five-minute track where the measurement shows growth. Never one figure for all.
#[test]
fn each_decoding_work_declares_its_own_peak() {
    for w in WORKS {
        let five = cratarr_domain::pace::need_mb(w, 300, 44_100);
        assert!(five.is_some_and(|n| n > 0), "{w:?} declares its peak");
        let mix = cratarr_domain::pace::need_mb(w, 7_200, 44_100).unwrap_or(0);
        assert!(mix >= five.unwrap_or(0), "{w:?}: a two-hour mix needs no less");
    }
    // The pass's works and the look ahead's, each by its own.
    for w in [Work::Analysis, Work::BeatThis, Work::BandWave, Work::Signals] {
        assert!(super::need(w, Some((300, 44_100))) > 0, "{w:?}");
    }
    let figures: std::collections::HashSet<u64> = WORKS.iter().filter_map(|w| cratarr_domain::pace::need_mb(*w, 300, 44_100)).collect();
    assert!(figures.len() > 1, "never one figure for every work");
    let _ = MB;
}

/// A FLAC the test writes itself: `secs` of a 440 Hz tone pulsing twice a second over a little noise, at `rate` Hz and `bits`, stereo
/// (a WAV streamed to disk a second at a time, then converted, so the test's own memory stays small).
#[cfg(target_os = "linux")]
fn flac_of(dir: &Path, name: &str, secs: u64, rate: u32, bits: u16) -> PathBuf {
    use std::io::Write;
    let wav = dir.join(format!("{name}.wav"));
    let frame = 2 * u32::from(bits / 8);
    let data = secs * u64::from(rate) * u64::from(frame);
    let mut w = std::io::BufWriter::new(std::fs::File::create(&wav).unwrap());
    w.write_all(b"RIFF").unwrap();
    w.write_all(&(36 + data as u32).to_le_bytes()).unwrap();
    w.write_all(b"WAVEfmt ").unwrap();
    w.write_all(&16u32.to_le_bytes()).unwrap();
    w.write_all(&1u16.to_le_bytes()).unwrap();
    w.write_all(&2u16.to_le_bytes()).unwrap();
    w.write_all(&rate.to_le_bytes()).unwrap();
    w.write_all(&(rate * frame).to_le_bytes()).unwrap();
    w.write_all(&(frame as u16).to_le_bytes()).unwrap();
    w.write_all(&bits.to_le_bytes()).unwrap();
    w.write_all(b"data").unwrap();
    w.write_all(&(data as u32).to_le_bytes()).unwrap();
    // One second, written again and again.
    let mut second = Vec::with_capacity((rate * frame) as usize);
    let mut noise = 12_345u32;
    for i in 0..rate {
        let t = f64::from(i) / f64::from(rate);
        let pulse = if (t * 2.0).fract() < 0.05 { 1.0 } else { 0.3 };
        noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let s = 0.4 * pulse * (t * 440.0 * std::f64::consts::TAU).sin() + 0.02 * (f64::from(noise >> 16) / 32_768.0 - 1.0);
        let v = (s * f64::from((1u32 << (bits - 1)) - 1)) as i32;
        for _ in 0..2 {
            second.extend_from_slice(&v.to_le_bytes()[..usize::from(bits / 8)]);
        }
    }
    for _ in 0..secs {
        w.write_all(&second).unwrap();
    }
    drop(w);
    // flacenc writes no FLAC above 96 kHz: a hi-res file is measured as the WAV it is (the decoders stream either a packet at a time).
    if rate > 96_000 {
        return wav;
    }
    let flac = dir.join(format!("{name}.flac"));
    cratarr_media::convert::to_flac_told(&wav, &flac, cratarr_media::convert::Limit { bits: u32::from(bits), rate }, |_| {}).unwrap();
    std::fs::remove_file(&wav).ok();
    flac
}

/// Resident memory now and its peak since the last reset (`clear_refs` 5), MB.
#[cfg(target_os = "linux")]
fn resident() -> (u64, u64) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let kb = |key: &str| status.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()).unwrap_or(0);
    (kb("VmRSS:") / 1024, kb("VmHWM:") / 1024)
}

/// The works measured, by name.
#[cfg(target_os = "linux")]
fn work_on(work: &str, file: &Path) -> anyhow::Result<()> {
    match work {
        "analysis" => cratarr_media::analysis::analyse(file, &[]).map(drop),
        "band wave" => cratarr_media::analysis::band_wave::work_out(file).map(drop),
        "check (decode and print)" => cratarr_outside::acoustid::print(file).map(drop),
        "spectrum" => cratarr_media::analysis::spectrum::work_out(file).map(drop),
        "signals (beats and signals)" => cratarr_media::analysis::analyse_with_signals(file, &[], None).map(drop),
        "Beat this!" => crate::app::beat_this::hear(file).map(drop),
        // The device covers' maker's resize (`Serve::small_cover`): the picture read whole, decoded and made small.
        "cover resize" => cratarr_media::serve::art::jpeg_at(&std::fs::read(file)?, 160, 75).map(drop),
        other => anyhow::bail!("no work {other}"),
    }
}

/// One work on one file, in a process of its own (`an1_measure_one`, the test binary run again): its peak of resident memory over the
/// fresh process's, so what the test did before (writing the file) never counts.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "AN1.2's measurement: run by its parent, `measure_works`"]
fn an1_measure_one() {
    let (Ok(file), Ok(work), Ok(label)) = (std::env::var("CRATARR_AN1_FILE"), std::env::var("CRATARR_AN1_WORK"), std::env::var("CRATARR_AN1_LABEL")) else { return };
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    let (before, _) = resident();
    let started = std::time::Instant::now();
    let ok = work_on(&work, Path::new(&file)).map_err(|e| format!("{e:#}"));
    let (_, peak) = resident();
    println!("AN1-PEAK {work} · {label}: peak {peak} MB, {before} MB before, +{} MB, {:.0} s{}", peak.saturating_sub(before), started.elapsed().as_secs_f64(), ok.err().map(|e| format!(", failed: {e}")).unwrap_or_default());
}

/// Each work's peak on `file`, each in a process of its own, said as it is measured (the log keeps what a timeout cuts off); Beat
/// this! too where `beat_this` (a test build hears a five-minute file in about nine minutes: the runner's limit is fifteen).
#[cfg(target_os = "linux")]
fn measure_works(label: &str, file: &Path, beat_this: bool) {
    let works = ["analysis", "band wave", "check (decode and print)", "spectrum", "signals (beats and signals)", "Beat this!"];
    let works: Vec<&str> = works.into_iter().filter(|w| beat_this || *w != "Beat this!").collect();
    measure(label, file, &works);
}

/// `works`' peaks on `file`, each in a process of its own, said as each is measured.
#[cfg(target_os = "linux")]
fn measure(label: &str, file: &Path, works: &[&str]) {
    for work in works {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "--nocapture", "--test-threads=1", "app::analysis_pass::an1_tests::an1_measure_one"])
            .env("CRATARR_AN1_FILE", file)
            .env("CRATARR_AN1_WORK", work)
            .env("CRATARR_AN1_LABEL", label)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        // libtest says the test's name first, on the same line as what it prints.
        let line = said.lines().find_map(|l| l.find("AN1-PEAK").map(|at| l[at..].to_string())).unwrap_or_else(|| format!("AN1-PEAK {work} · {label}: no line ({})", out.status));
        println!("{line}");
    }
}

/// AN1.2's measurement (Q-AN1-6: the AN1 builder's, in the runner, on files the test writes itself, never production's): each
/// decoding work's peak on a five-minute 16/44.1 FLAC (Beat this! too), and how it grows on a long one. Linux only (`/proc/self`). Run
/// alone, by name, one test at a time: `rt test incoming --ignored --nocapture --test-threads=1 each_works_peak`. Its figures are
/// `pace::peak`'s. The long file is `CRATARR_AN1_LONG` seconds (half an hour where unset: a two-hour one does not fit the runner's
/// fifteen minutes in a test build, the signals alone taking about a quarter of an hour).
#[cfg(target_os = "linux")]
#[test]
#[ignore = "AN1.2's measurement: run by name, alone"]
fn each_works_peak_on_a_long_file() {
    let d = std::env::temp_dir().join(format!("cratarr-an1-peaks-long-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let secs = std::env::var("CRATARR_AN1_LONG").ok().and_then(|v| v.parse().ok()).unwrap_or(1_800);
    let long = flac_of(&d, "long", secs, 44_100, 16);
    let label = format!("{} minutes 16/44.1", secs / 60);
    println!("AN1-PEAK file {label}: {} MB", std::fs::metadata(&long).unwrap().len() / 1_000_000);
    measure_works(&label, &long, false);
    std::fs::remove_dir_all(&d).ok();
}

/// AN1.2's measurement, the hi-res file: five minutes of 24/192 (Linux; run alone, by name, as the long file's).
#[cfg(target_os = "linux")]
#[test]
#[ignore = "AN1.2's measurement: run by name, alone"]
fn each_works_peak_on_a_hi_res_file() {
    let d = std::env::temp_dir().join(format!("cratarr-an1-peaks-hires-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let hires = flac_of(&d, "hi-res", 300, 192_000, 24);
    println!("AN1-PEAK file five minutes 24/192: {} MB", std::fs::metadata(&hires).unwrap().len() / 1_000_000);
    measure_works("five minutes 24/192", &hires, false);
    std::fs::remove_dir_all(&d).ok();
}

/// Waits until `done` says so, `step_ms` of the runtime's paused time at a go (and a real millisecond, for the decode threads); at most
/// 100,000 steps.
async fn by_steps(step_ms: u64, done: impl Fn() -> bool) -> bool {
    for _ in 0..100_000 {
        if done() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(step_ms)).await;
        std::thread::sleep(Duration::from_millis(1));
    }
    done()
}

/// AN1.7 (AN1b): a start never runs at full speed, and a burst of arrivals keeps the pace. The pass's own schedule on a runner of the
/// test's own, its stand-ins at the test's gate (`PACE`: 10 KB/s). Nothing is read before the first look (`FIRST_LOOK`, 120 s after the
/// start); from then on every item starts at the rule's time, the first minutes no faster than any later ones. Then 600 arrivals and a
/// wake (Settings changed) as the first round ends: they are one job of 600 analyses, each an item at the pace, and the wake does not
/// reset it (the first arrival waits for the last item's pause). Over the whole run the reads stay within the budget, plus one item.
#[tokio::test(start_paused = true)]
#[allow(clippy::await_holding_invalid_type, reason = "the tests of a turn: one at a time by design")]
async fn a_start_and_a_burst_of_arrivals_keep_the_pace() {
    let _one = ONE.lock().await;
    let (d, cat) = library("start", &["s1.flac", "s2.flac", "s3.flac"], 30_000);
    let gate = Gate::leaked(PACE);
    let r: &'static cratarr_runner::Runner = Box::leak(Box::new(cratarr_runner::Runner::new()));
    let started = tokio::time::Instant::now();
    super::schedule(r, cat.clone(), stand_ins(gate)).expect("scheduled");

    // A start: nothing read before the first look.
    tokio::time::sleep(FIRST_LOOK - Duration::from_secs(1)).await;
    assert!(opened_in(&d).is_empty(), "nothing read before the first look: {:?}", opened_in(&d));
    assert!(by_steps(100, || !opened_in(&d).is_empty()).await, "the first look reads");
    let first = gate.first_start().expect("a first item");
    assert!(first.duration_since(started) >= FIRST_LOOK, "the first item at the first look: {:?}", first.duration_since(started));

    // The first round: three analyses, then their band waves; it ends.
    let bands = || OPENED.lock().unwrap().iter().filter(|(p, _, w)| p.starts_with(&d) && *w == "band").count();
    assert!(by_steps(100, || bands() == 3).await, "the first round's band waves: {}", bands());
    assert!(until(|| r.running(KIND, KIND).is_none()).await, "the first round ends");
    let before = gate.starts().len();

    // 600 arrivals, and a wake as the round ends.
    for n in 0..600 {
        std::fs::write(d.join(format!("a{n:03}.flac")), vec![7u8; 100]).unwrap();
    }
    cat.walk_all();
    cat.pretend_read_for_tests();
    cratarr_base::app::runtime_base::CHANGED.notify_waiters();
    let arrived = || OPENED.lock().unwrap().iter().filter(|(p, _, w)| p.starts_with(&d) && *w == "analysis" && p.file_name().is_some_and(|n| n.as_encoded_bytes()[0] == b'a')).count();
    let mut job = None;
    for _ in 0..50_000 {
        if job.is_none() {
            job = r.running(KIND, KIND).map(|x| x.id);
        }
        if arrived() == 600 && bands() == 603 && r.running(KIND, KIND).is_none() {
            break;
        }
        if arrived() > 0 && arrived() < 600 {
            assert_eq!(r.running(KIND, KIND).map(|x| x.id), job, "600 arrivals are one job");
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(arrived(), 600, "600 arrivals are 600 analyses");
    assert_eq!(bands(), 603, "and their band waves");

    let starts = gate.starts();
    let bytes = gate.bytes();
    assert_eq!(starts.len(), 6 + 1_200, "each an item at the gate: {}", starts.len());
    let apart: Vec<u64> = starts.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(apart.iter().all(|a| *a + 50 >= PACE.gap_ms), "never two items closer than the gap: {:?}", apart.iter().min());
    assert!(apart[before - 1] + 50 >= 3_000, "the wake keeps the pace: the first arrival waits for the last band wave's 30 KB at the budget: {}", apart[before - 1]);
    // Over the whole run, from its first start: within the budget, plus one item.
    let read: u64 = bytes.iter().sum();
    let largest = bytes.iter().copied().max().unwrap_or(0);
    let last = *starts.last().unwrap_or(&0);
    assert!(read <= PACE.budget * last / 1_000 + largest, "{read} bytes in {last} ms at {} a second", PACE.budget);
    std::fs::remove_dir_all(&d).ok();
}

/// AN1b: the look ahead stays unpaced. It works out the next tracks' signals for Play, a person's own request: its decode is no
/// background read (nothing counted against the budget, its pages kept, as a play's), and it takes no turn at the pace's gate. Never
/// a test holding the process's gate: a test of paced time beside it would wait on it.
#[tokio::test]
async fn the_look_ahead_is_never_paced() {
    let d = std::env::temp_dir().join(format!("cratarr-an1-ahead-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(&d).unwrap();
    let clicks: Vec<f64> = (0..8).map(|k| 0.25 + 0.5 * k as f64).collect();
    let made = cratarr_media::analysis::tests::click_track("an1-ahead", 4.0, &clicks, |_| 1.0);
    std::fs::rename(&made, d.join("next.wav")).unwrap();
    let cat = Arc::new(Catalogue::open(None, vec![d.clone()]).unwrap());
    cat.walk_all();
    let read = || super::DECODED_AS.lock().unwrap().iter().filter(|(p, _)| p.starts_with(&d)).map(|(_, b)| *b).collect::<Vec<bool>>();
    // A look finds the decode turn held now and then, by a test beside this one: the look after it decodes.
    let until = std::time::Instant::now() + Duration::from_secs(60);
    while read().is_empty() && std::time::Instant::now() < until {
        super::ahead(cat.clone(), FolderKey::of_row(0), "next.wav".into()).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(read(), [false], "decoded once, and not as a background read");
    assert!(super::kept(&cat, FolderKey::of_row(0), "next.wav").1.is_some(), "its signals kept");
    // It takes no turn at the pace: the look ahead's code names no gate.
    let source = cratarr_test_utils::code::production(include_str!("analysis_pass.rs"));
    for f in ["pub fn look_ahead(", "async fn ahead(", "fn work_out("] {
        let body = &source[source.find(f).expect(f)..];
        let body = &body[..body.find("\n}\n").unwrap_or(body.len())];
        assert!(!body.contains("pace::") && !body.contains(".turn(") && !body.contains("counted("), "{f}: no turn at the pace");
    }
    std::fs::remove_dir_all(&d).ok();
}

/// AN1.2's measurement (AN1b), a two-hour 16/44.1 FLAC: each work's peak but the signals' (Linux; run alone, by name). As one test with
/// the signals it does not fit the runner's fifteen minutes in a test build: their half hour took 186 s, so two hours take about 12
/// minutes alone, beside the file's writing.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "AN1.2's measurement: run by name, alone"]
fn each_works_peak_on_a_two_hour_file() {
    let d = std::env::temp_dir().join(format!("cratarr-an1-peaks-two-hours-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let started = std::time::Instant::now();
    let long = flac_of(&d, "two-hours", 7_200, 44_100, 16);
    println!("AN1-PEAK file two hours 16/44.1: {} MB, written in {:.0} s", std::fs::metadata(&long).unwrap().len() / 1_000_000, started.elapsed().as_secs_f64());
    measure("two hours 16/44.1", &long, &["analysis", "band wave", "check (decode and print)", "spectrum"]);
    std::fs::remove_dir_all(&d).ok();
}

/// AN1b's measurement: the device covers' resize (`Serve::small_cover`, `art::jpeg_at`) on covers of 1,400, 3,000 and 6,000 px square,
/// each in a process of its own, for its room figure (`pace::peak`'s `Cover`). Linux; run alone, by name.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "AN1b's measurement: run by name, alone"]
fn the_cover_resizes_peak() {
    let d = std::env::temp_dir().join(format!("cratarr-an1-peaks-covers-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    for side in [1_400u32, 3_000, 6_000] {
        let mut noise = 12_345u32;
        let img = image::RgbImage::from_fn(side, side, |x, y| {
            noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            image::Rgb([(x % 256) as u8, (y % 256) as u8, (noise >> 24) as u8])
        });
        let file = d.join(format!("cover-{side}.jpg"));
        img.save_with_format(&file, image::ImageFormat::Jpeg).unwrap();
        drop(img);
        let label = format!("{side} px JPEG, {} KB", std::fs::metadata(&file).unwrap().len() / 1_000);
        measure(&label, &file, &["cover resize"]);
    }
    std::fs::remove_dir_all(&d).ok();
}
