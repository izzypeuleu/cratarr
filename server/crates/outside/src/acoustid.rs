//! A file's fingerprint and what AcoustID says it is (0.9.8, single-track replacement): the gate a downloaded track
//! passes before it goes into an album. The fingerprint is Chromaprint's (rusty-chromaprint, MIT, on Symphonia's
//! decode, so no fpcalc binary), over the first two minutes as fpcalc takes it; the whole file is decoded too, a frame
//! that will not decode is counted, and the same decode is heard for flaws (`analysis::flaws`: highs that stop at a
//! lossy encoder's wall, clicks, a pop at the end, clipping). AcoustID's lookup (an application key the owner types
//! into Settings) names the MusicBrainz recordings the fingerprint is of, each with its title, length and release groups;
//! which of them the file is held as is the one twin rule's (`cratarr_domain::twin`, SCENARIOS-SKR SKR1). Whether a requested
//! recording has any fingerprints at all is a second question ([`has_prints`]), about the recording, never the file.

use std::path::Path;

use anyhow::{Context, Result, bail};
use base64::Engine;
use rusty_chromaprint::{Configuration, FingerprintCompressor, Fingerprinter};
use serde::Deserialize;

use cratarr_media::{analysis::flaws::Findings, analysis::flaws::Flaws, analysis::flaws::Sold};
use crate::app::turn::Turn;

/// How much of the sound the fingerprint hears (fpcalc's own length).
const HEARD_SECS: u64 = 120;
/// The lowest AcoustID score that counts as a recording: the twin rule's.
pub use cratarr_domain::twin::SURE;

/// A file as the gate sees it.
#[derive(Debug, Clone)]
pub struct Print {
    /// Chromaprint's compressed fingerprint, in its own base64 (URL-safe, no padding), as AcoustID takes it.
    pub fingerprint: String,
    pub duration_secs: f64,
    /// Frames that would not decode.
    pub damaged: u32,
    /// What its sound was heard to have wrong with it, if anything.
    pub flaws: Findings,
}

/// Decodes the whole file, hears all of it for flaws and fingerprints its start. Blocking.
pub fn print(path: &Path) -> Result<Print> {
    let config = Configuration::preset_test2();
    let mut printer = Fingerprinter::new(&config);
    let mut started = false;
    let mut heard = 0u64;
    let mut interleaved: Vec<i16> = Vec::new();
    let mut failed = None;
    let mut flaws: Option<Flaws> = None;
    let walked = cratarr_media::analysis::walk(path, |planes, rate, channels| {
        flaws.get_or_insert_with(|| Flaws::new(rate)).hear(planes);
        if failed.is_some() || heard >= HEARD_SECS * u64::from(rate) {
            return;
        }
        if !started {
            if let Err(e) = printer.start(rate, channels as u32) {
                failed = Some(format!("{e:?}"));
                return;
            }
            started = true;
        }
        let n = planes[0].len();
        interleaved.clear();
        interleaved.reserve(n * channels);
        for i in 0..n {
            for p in planes {
                interleaved.push((p[i].clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16);
            }
        }
        printer.consume(&interleaved);
        heard += n as u64;
    })?;
    if let Some(e) = failed {
        bail!("the fingerprint could not be made: {e}");
    }
    printer.finish();
    let compressed = FingerprintCompressor::from(&config).compress(printer.fingerprint());
    let duration_secs = walked.frames as f64 / f64::from(walked.rate);
    let sold = Sold::of(walked.codec, walked.bytes, duration_secs);
    Ok(Print {
        fingerprint: base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(compressed),
        duration_secs,
        damaged: walked.damaged,
        flaws: flaws.map(|f| f.finish(sold)).unwrap_or_default(),
    })
}

/// One of AcoustID's answers: how sure, and the MusicBrainz recordings it names.
#[derive(Debug, Clone, Deserialize)]
pub struct Found {
    #[serde(default)]
    pub score: f32,
    #[serde(default)]
    pub recordings: Vec<Recording>,
}

/// A recording as AcoustID names it (`meta=recordings releasegroups`, SKR1.1): its MusicBrainz id, title, length (AcoustID's
/// whole seconds) and the release groups it is on. A field AcoustID leaves out is unknown.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Recording {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub releasegroups: Vec<Group>,
}

/// A release group a recording is on, by its MusicBrainz id.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Group {
    pub id: String,
}

impl Recording {
    /// A recording known by its id alone (the tests' answers).
    pub fn of(id: impl Into<String>) -> Self {
        Recording { id: id.into(), ..Recording::default() }
    }

    /// Its length in whole milliseconds, where AcoustID gives one.
    pub fn length_ms(&self) -> Option<i64> {
        self.duration.filter(|d| d.is_finite() && *d >= 0.0).map(|d| (d * 1000.0).round() as i64)
    }

    /// Its release groups' ids.
    pub fn groups(&self) -> Vec<String> {
        self.releasegroups.iter().map(|g| g.id.clone()).collect()
    }
}

/// What a recording's fingerprints are, as `track/list_by_mbid` answers: the AcoustID tracks it has.
#[derive(Deserialize)]
struct Listed {
    status: String,
    #[serde(default)]
    tracks: Vec<serde_json::Value>,
    #[serde(default)]
    error: Option<Problem>,
}

#[derive(Deserialize)]
struct Answer {
    status: String,
    #[serde(default)]
    results: Vec<Found>,
    #[serde(default)]
    error: Option<Problem>,
}

/// AcoustID's own error answer (`status: error`): its code and its words (TN.1). Reads as "AcoustID: " and its words.
#[derive(Debug, Deserialize)]
pub struct Problem {
    #[serde(default)]
    pub code: u32,
    #[serde(default)]
    message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AcoustID: {}", self.message)
    }
}

impl std::error::Error for Problem {}

/// AcoustID's codes the failure class reads (its web service's list): a fingerprint it refused, a duration it refused, its rate limit.
pub const BAD_PRINT: u32 = 3;
pub const BAD_DURATION: u32 = 8;
pub const LIMIT: u32 = 14;

/// AcoustID's one turn (O6, TN): its limit is three questions a second, whoever asks (the gate, every account's hearing); its limit
/// answer holds them all.
/// Where AcoustID's lookup is asked.
const LOOKUP: &str = "https://api.acoustid.org/v2/lookup";
/// Where AcoustID is asked which fingerprints a recording has.
const LIST_BY_MBID: &str = "https://api.acoustid.org/v2/track/list_by_mbid";

/// Tests: a fake AcoustID, the App's (G4): each ask's form answered by `answer` (its status and body; a leading `Retry-After:` line
/// its wait), asked by the `By` given back, in that App's own turn for AcoustID. The fake counts every ask.
#[cfg(any(test, feature = "test-utils"))]
pub fn faked(answer: impl Fn(Vec<(String, String)>) -> (u16, String) + Send + Sync + 'static) -> (crate::app::outside::By, std::sync::Arc<crate::app::fake::Fake>) {
    let fake = crate::app::fake::Fake::new(std::sync::Arc::new(move |a: &crate::app::fake::Asked| Some(answer(a.form()))));
    (crate::app::outside::By::faked(&fake), fake)
}

/// What AcoustID knows of this fingerprint: asked in its turn, with Cratarr's User-Agent, its answer noted for Health (O6). Its limit
/// answer is the pause it asks for (TN.1), its error answer a `Problem`.
pub async fn lookup(key: &str, print: &Print, by: crate::app::outside::By) -> Result<Vec<Found>> {
    lookup_in(by.outside().turn(crate::app::outside::Source::AcoustId), |form| posted(LOOKUP.to_string(), form, by.clone()), key, print, &by).await
}

/// AcoustID's answer as it came: its status, its headers and its body.
pub struct Heard {
    pub status: reqwest::StatusCode,
    pub headers: reqwest::header::HeaderMap,
    pub body: String,
}

/// A lookup's form posted to `at` on AcoustID's kept client (O5), by `by`'s App's transport.
pub async fn posted(at: String, form: Vec<(&'static str, String)>, by: crate::app::outside::By) -> Result<Heard> {
    let r = crate::app::outside::sent(crate::app::outside::Source::AcoustId, &by, |c| c.post(at).form(&form)).await.context("AcoustID could not be reached")?;
    heard(r).await
}

/// AcoustID's answer as it came, read.
pub async fn heard(r: reqwest::Response) -> Result<Heard> {
    let (status, headers) = (r.status(), r.headers().clone());
    let body = r.text().await.context("AcoustID's answer could not be read")?;
    Ok(Heard { status, headers, body })
}

/// `lookup`, in `turn`, its form sent by `send` (the tests' stand in for AcoustID). Its limit (a 429, or its code 14 whatever the
/// status) holds the turn for its Retry-After or its default (TN.2), and is the pause; any other answer ends a run.
/// Busy, the background's waits each hold out and asks again (O6, `outside::waited_out`).
pub async fn lookup_in<S, F>(turn: &Turn, mut send: S, key: &str, print: &Print, by: &crate::app::outside::By) -> Result<Vec<Found>>
where
    S: FnMut(Vec<(&'static str, String)>) -> F,
    F: std::future::Future<Output = Result<Heard>>,
{
    let mut refused = 0;
    loop {
        match lookup_once(turn, &mut send, key, print, by).await {
            Err(e) => crate::app::outside::waited_out(Some(turn), by, &mut refused, e).await?,
            found => return found,
        }
    }
}

/// `lookup_in` once: its own answer the pause, `HeldByItsAnswer`.
async fn lookup_once<S, F>(turn: &Turn, send: &mut S, key: &str, print: &Print, by: &crate::app::outside::By) -> Result<Vec<Found>>
where
    S: FnMut(Vec<(&'static str, String)>) -> F,
    F: std::future::Future<Output = Result<Heard>>,
{
    // Through the outside sources' gate (OS1): its turn taken there; its answer heard here, its limit read from its body too (code 14).
    // As a person's, as before it: a fetch's checks look at the pause themselves (SRC-3); OS2 tells the two apart.
    let _asking = crate::app::outside::begin(Some(turn), crate::app::outside::Source::AcoustId, by).await?;
    let duration = (print.duration_secs.round() as u64).to_string();
    let form = vec![("client", key.to_string()), ("meta", "recordings releasegroups".to_string()), ("duration", duration), ("fingerprint", print.fingerprint.clone())];
    // Out of reach (a timeout, a refused connection; RN2.4): counted, the turn held at its threshold, and the pause told.
    let heard = match send(form).await {
        Ok(heard) => heard,
        Err(e) => {
            if crate::app::turn::unreachable(&e)
                && let Some(paused) = turn.heard_unreachable()
            {
                return Err(paused.into());
            }
            return Err(e);
        }
    };
    let answer: Option<Answer> = serde_json::from_str(&heard.body).ok();
    let code = answer.as_ref().and_then(|a| a.error.as_ref()).map(|p| p.code);
    if heard.status == reqwest::StatusCode::TOO_MANY_REQUESTS || code == Some(LIMIT) {
        return Err(crate::app::outside::HeldByItsAnswer(turn.limited(crate::app::turn::retry_after(&heard.headers, cratarr_store::app::moment::now_secs(), turn.policy().longest))).into());
    }
    if heard.status.is_server_error() {
        // A 5xx that is no limit answer: unreachable, never an answer that ends a run (RN2.4).
        if let Some(paused) = turn.heard_unreachable() {
            return Err(crate::app::outside::HeldByItsAnswer(paused).into());
        }
    } else {
        turn.heard(false, None);
    }
    let Some(answer) = answer else {
        if !heard.status.is_success() {
            return Err(crate::app::turn::Refused::new("acoustid", heard.status, format!("AcoustID answered {}", heard.status)).into());
        }
        bail!("AcoustID's answer could not be read");
    };
    if answer.status != "ok" {
        return Err(answer.error.unwrap_or(Problem { code: 0, message: answer.status }).into());
    }
    Ok(answer.results)
}

/// Whether `recording` has any fingerprints at AcoustID (`track/list_by_mbid`, SKR1.5): asked in AcoustID's one turn, as a lookup.
pub async fn has_prints(key: &str, recording: &str, by: crate::app::outside::By) -> Result<bool> {
    prints_in(by.outside().turn(crate::app::outside::Source::AcoustId), |form| posted(LIST_BY_MBID.to_string(), form, by.clone()), key, recording, &by).await
}

/// `has_prints`, in `turn`, its form sent by `send`: AcoustID's limit and its errors read as a lookup's (TN.1, TN.2).
/// Busy, the background's waits each hold out and asks again (O6, `outside::waited_out`).
pub async fn prints_in<S, F>(turn: &Turn, mut send: S, key: &str, recording: &str, by: &crate::app::outside::By) -> Result<bool>
where
    S: FnMut(Vec<(&'static str, String)>) -> F,
    F: std::future::Future<Output = Result<Heard>>,
{
    let mut refused = 0;
    loop {
        match prints_once(turn, &mut send, key, recording, by).await {
            Err(e) => crate::app::outside::waited_out(Some(turn), by, &mut refused, e).await?,
            has => return has,
        }
    }
}

/// `prints_in` once: its own answer the pause, `HeldByItsAnswer`.
async fn prints_once<S, F>(turn: &Turn, send: &mut S, key: &str, recording: &str, by: &crate::app::outside::By) -> Result<bool>
where
    S: FnMut(Vec<(&'static str, String)>) -> F,
    F: std::future::Future<Output = Result<Heard>>,
{
    // Through the outside sources' gate (OS1), as a lookup.
    let _asking = crate::app::outside::begin(Some(turn), crate::app::outside::Source::AcoustId, by).await?;
    let form = vec![("client", key.to_string()), ("mbid", recording.to_string())];
    let heard = match send(form).await {
        Ok(heard) => heard,
        Err(e) => {
            if crate::app::turn::unreachable(&e)
                && let Some(paused) = turn.heard_unreachable()
            {
                return Err(paused.into());
            }
            return Err(e);
        }
    };
    let answer: Option<Listed> = serde_json::from_str(&heard.body).ok();
    let code = answer.as_ref().and_then(|a| a.error.as_ref()).map(|p| p.code);
    if heard.status == reqwest::StatusCode::TOO_MANY_REQUESTS || code == Some(LIMIT) {
        return Err(crate::app::outside::HeldByItsAnswer(turn.limited(crate::app::turn::retry_after(&heard.headers, cratarr_store::app::moment::now_secs(), turn.policy().longest))).into());
    }
    if heard.status.is_server_error() {
        if let Some(paused) = turn.heard_unreachable() {
            return Err(crate::app::outside::HeldByItsAnswer(paused).into());
        }
    } else {
        turn.heard(false, None);
    }
    let Some(answer) = answer else {
        if !heard.status.is_success() {
            return Err(crate::app::turn::Refused::new("acoustid", heard.status, format!("AcoustID answered {}", heard.status)).into());
        }
        bail!("AcoustID's answer could not be read");
    };
    if answer.status != "ok" {
        return Err(answer.error.unwrap_or(Problem { code: 0, message: answer.status }).into());
    }
    Ok(!answer.tracks.is_empty())
}

/// What one lookup's answers name, for the twin rule: every recording of every answer, at its answer's score.
pub fn named(found: &[Found]) -> Vec<(f32, &Recording)> {
    found.iter().flat_map(|f| f.recordings.iter().map(move |r| (f.score, r))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn found(score: f32, ids: &[&str]) -> Found {
        Found { score, recordings: ids.iter().map(|id| Recording::of(*id)).collect() }
    }

    #[test]
    fn every_recording_of_every_answer_is_named_at_its_answers_score() {
        let found = [found(0.97, &["a", "b"]), found(0.5, &["c"])];
        let named = named(&found);
        assert_eq!(named.iter().map(|(s, r)| (*s, r.id.as_str())).collect::<Vec<_>>(), [(0.97, "a"), (0.97, "b"), (0.5, "c")]);
    }

    /// SKR1.1: AcoustID is asked for its recordings with their titles, lengths and release groups, and each answer's recording
    /// carries them; one it gives no title or length for has none.
    #[tokio::test]
    async fn acoustid_is_asked_for_what_the_twin_rule_needs() {
        let body = r#"{"status":"ok","results":[{"id":"t1","score":0.95,"recordings":[
            {"id":"rec-twin","title":"Daisies","duration":215,"releasegroups":[{"id":"rg-1","title":"Move 78"},{"id":"rg-2"}]},
            {"id":"rec-bare"}]}]}"#;
        let (by, fake) = faked(move |_| (200, body.to_string()));
        let found = lookup("key", &a_print(), by).await.unwrap();
        let form: Vec<Vec<(String, String)>> = fake.asked().iter().map(crate::app::fake::Asked::form).collect();
        assert_eq!(form.len(), 1, "one lookup per file");
        assert!(form[0].contains(&("meta".to_string(), "recordings releasegroups".to_string())), "{:?}", form[0]);
        let twin = &found[0].recordings[0];
        assert_eq!((twin.id.as_str(), twin.title.as_deref(), twin.length_ms(), twin.groups()), ("rec-twin", Some("Daisies"), Some(215_000), vec!["rg-1".to_string(), "rg-2".to_string()]));
        let bare = &found[0].recordings[1];
        assert_eq!((bare.title.as_deref(), bare.length_ms(), bare.groups().len()), (None, None, 0), "nothing read is nothing known");
    }

    /// SKR1.5: whether a recording has fingerprints: `track/list_by_mbid` with its mbid and the key; none listed is none.
    #[tokio::test]
    async fn acoustid_says_whether_a_recording_has_fingerprints() {
        for (body, has) in [(r#"{"status":"ok","tracks":[{"id":"t1"}]}"#, true), (r#"{"status":"ok","tracks":[]}"#, false)] {
            let (by, fake) = faked(move |_| (200, body.to_string()));
            assert_eq!(has_prints("key", "rec-asked", by).await.unwrap(), has, "{body}");
            let asked: Vec<(String, Vec<(String, String)>)> = fake.asked().iter().map(|a| (a.path.clone(), a.form())).collect();
            assert_eq!(asked, [("/v2/track/list_by_mbid".to_string(), vec![("client".to_string(), "key".to_string()), ("mbid".to_string(), "rec-asked".to_string())])]);
        }
    }

    fn a_print() -> Print {
        Print { fingerprint: "AQAAT0mUaEkSRZEGAA".into(), duration_secs: 241.0, damaged: 0, flaws: Default::default() }
    }

    /// TN.1: AcoustID over its limit (its code 14, whatever the HTTP status; the body a stand-in until a real one is seen) is a pause
    /// until its Retry-After, else its default, and holds its turn: never AcoustID away, nor the file's. Its key goes in the form
    /// alone, and only the lookup is asked.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn acoustid_over_its_limit_is_a_pause() {
        use crate::app::turn::{Pinned, class};
        use cratarr_domain::failures::Failure;
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let pinned = Pinned::now();
        let t0 = pinned.0;
        let limit = r#"{"status":"error","error":{"code":14,"message":"rate limit exceeded"}}"#;
        for (status, said, until) in [(429, None, t0 + 60), (200, None, t0 + 60), (429, Some("120"), t0 + 120), (400, Some("30"), t0 + 30)] {
            let violations = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
            let wrong = violations.clone();
            // The App's fake (G4): the limit answer, its Retry-After where said; anything but the lookup with the key and the meta noted.
            let fake = crate::app::fake::Fake::new(std::sync::Arc::new(move |a: &crate::app::fake::Asked| {
                let form = a.form();
                let field = |k: &str| form.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
                if a.path != "/v2/lookup" || !a.query.is_empty() || field("client").as_deref() != Some("key") || field("meta").as_deref() != Some("recordings releasegroups") {
                    wrong.lock().unwrap().push(format!("asked {}?{} with {}", a.path, a.query, a.body));
                }
                Some((status, said.map_or_else(|| limit.to_string(), |s| format!("Retry-After: {s}\n{limit}"))))
            }));
            let by = crate::app::outside::By::faked(&fake);
            let e = lookup("key", &a_print(), by.clone()).await.unwrap_err();
            assert_eq!(class(&e), Failure::Paused { until }, "{status} {said:?}: {e:#}");
            assert!(!e.is::<Problem>(), "never its own error answer");
            let held = by.outside().turn(crate::app::outside::Source::AcoustId).paused_until();
            assert_eq!(held, Some(until), "its App's turn held until then");
            assert!(violations.lock().unwrap().is_empty(), "{:?}", violations.lock().unwrap());
        }
    }

    /// O6b: AcoustID busy (its code 14) makes the background's lookup late, never failed: each refusal's hold waited out and asked
    /// again in its turn, up to 5 in a row, as every service's (`outside::waited_out`). A person's is told at once, asked once.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn acoustid_busy_makes_a_background_lookup_late_never_failed() {
        use cratarr_store::app::switches::{ACOUSTID, BACKGROUND, set_for_tests};
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let (on, reading) = (set_for_tests(ACOUSTID, true), set_for_tests(BACKGROUND, true));
        let print = a_print();
        let busy = r#"{"status":"error","error":{"code":14,"message":"rate limit exceeded"}}"#;
        let asked = std::sync::atomic::AtomicUsize::new(0);
        // The first two asks answered busy (code 14, status 200), every later one ok.
        let send = |_: Vec<(&'static str, String)>| {
            let n = asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let body = if n < 2 { busy } else { r#"{"status":"ok","results":[]}"# };
            std::future::ready(Ok(Heard { status: reqwest::StatusCode::OK, headers: Default::default(), body: body.into() }))
        };
        let background = lookup_in(&Turn::new(crate::app::turn::ACOUSTID), send, "key", &print, &crate::app::outside::By::background_for_tests()).await;
        let background_asked = asked.swap(0, std::sync::atomic::Ordering::SeqCst);
        let person = lookup_in(&Turn::new(crate::app::turn::ACOUSTID), send, "key", &print, &crate::app::outside::By::for_tests()).await;
        let person_asked = asked.load(std::sync::atomic::Ordering::SeqCst);
        set_for_tests(ACOUSTID, on);
        set_for_tests(BACKGROUND, reading);
        assert!(background.is_ok(), "the background's lookup answered after two refusals: {background:?}");
        assert_eq!(background_asked, 3, "asked again after each hold");
        assert!(person.is_err_and(|e| e.downcast_ref::<crate::app::turn::Paused>().is_some()), "a person's is told at once");
        assert_eq!(person_asked, 1, "a person's asks once");
    }

    /// O6 (a pin): AcoustID's turn spaces every asker's lookups a third of a second apart, the gate's and a card's alike.
    #[tokio::test(start_paused = true)]
    async fn acoustid_is_asked_a_third_of_a_second_apart() {
        let turn = Turn::new(crate::app::turn::ACOUSTID);
        let at = std::sync::Mutex::new(Vec::new());
        let print = a_print();
        let send = |_: Vec<(&'static str, String)>| {
            at.lock().unwrap().push(tokio::time::Instant::now());
            let ok = Heard { status: reqwest::StatusCode::OK, headers: Default::default(), body: r#"{"status":"ok","results":[]}"#.into() };
            std::future::ready(Ok(ok))
        };
        let by = crate::app::outside::By::for_tests();
        let ask = || lookup_in(&turn, send, "key", &print, &by);
        let (a, b, c, d, e) = tokio::join!(ask(), ask(), ask(), ask(), ask());
        assert!([a, b, c, d, e].iter().all(Result::is_ok));
        let mut at = at.into_inner().unwrap();
        at.sort();
        assert_eq!(at.len(), 5);
        assert!(at.windows(2).all(|w| w[1] - w[0] >= Duration::from_millis(350)), "{at:?}");
    }

    #[test]
    fn a_file_is_fingerprinted_in_chromaprints_own_form() {
        let dir = std::env::temp_dir().join(format!("cratarr-print-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tone.wav");
        // Ten seconds of a falling and rising tone, stereo, 44.1 kHz.
        let rate = 44_100u32;
        let samples: Vec<i16> = (0..rate * 10)
            .flat_map(|i| {
                let t = f64::from(i) / f64::from(rate);
                let v = ((t * (440.0 + 200.0 * (t * 0.7).sin()) * std::f64::consts::TAU).sin() * 12_000.0) as i16;
                [v, v]
            })
            .collect();
        let mut wav = Vec::new();
        let data = (samples.len() * 2) as u32;
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&rate.to_le_bytes());
        wav.extend_from_slice(&(rate * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data.to_le_bytes());
        for s in &samples {
            wav.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(&path, wav).unwrap();
        let p = print(&path).unwrap();
        assert!(p.fingerprint.starts_with("AQAA"), "algorithm 1 and a length, as fpcalc writes: {}", &p.fingerprint[..8.min(p.fingerprint.len())]);
        assert!((p.duration_secs - 10.0).abs() < 0.01, "{}", p.duration_secs);
        assert_eq!(p.damaged, 0);
        std::fs::remove_dir_all(&dir).ok();
    }
}
