//! MusicBrainz as Settings shows it (0.9.6, the owner: Connections › Discovery and metadata, no key): when Cratarr
//! last reached it, the last time it could not, and how far the background pass (original years and release types) has
//! come. Every question to MusicBrainz notes its answer (`reach`).

use std::time::Duration;

use anyhow::Result;
use serde::Serialize;

use super::outside::By;
use super::turn::Turn;

/// How long a question waits out a hold before it is told until when instead (OQ-T1 (a), TN.13): a page's, so it never hangs for
/// minutes, and the background asker's alike, so its loop takes other work.
pub const PATIENCE: Duration = Duration::from_secs(10);


/// `get`, its question made by the caller and asked in `turn` (the tests' own): through the outside sources' gate (OS1), as `by` asks (OS2). Its answer heard there (O5, TN.3, RN2.4): its limit (a 503, a 429) holds the turn, 5 s doubling in a row to a
/// minute or as its Retry-After says; unreachable three times in a row within two minutes holds it the same way.
pub async fn asked_in(turn: &Turn, req: reqwest::RequestBuilder, by: By) -> Result<reqwest::Response> {
    super::outside::ask_in(Some(turn), super::outside::Source::MusicBrainz, by, req).await
}

/// A GET of MusicBrainz's through the gate (OS1), on its service's kept client (O5), as `by` asks (OS2): refused while it is
/// switched off (0.9.6), asked in the server's one turn (`TURN`), its answer noted. Every question to MusicBrainz goes through this,
/// so no caller paces itself. The background's (`By::background`) is refused while background reading is paused (Y7), so a running
/// pass stops at its next question, and goes behind any other; a page's still goes. Its limit answer (a 503, a 429) is the pause it
/// asks for (TN.1), and a hold past `PATIENCE` is told at once, not waited out (OQ-T1 (a)).
pub async fn get(url: impl reqwest::IntoUrl + Send, by: By) -> Result<reqwest::Response> {
    super::outside::ask(super::outside::Source::MusicBrainz, by, |c| c.get(url)).await
}

/// An artist's name at MusicBrainz, by its id (SCENARIOS-NAMES NAMES.14, a job's read): the name it gives; none where it has no such
/// artist (its id merged away, or gone: "asked, none"). A busy, unreachable or switched-off MusicBrainz is an error, never "none".
pub async fn artist_name(mbid: &str, by: By) -> Result<Option<String>> {
    if mbid.is_empty() || !mbid.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        anyhow::bail!("not a MusicBrainz id: {mbid}");
    }
    let r = get(format!("https://musicbrainz.org/ws/2/artist/{mbid}?fmt=json"), by).await?;
    if r.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let answer: serde_json::Value = r.error_for_status()?.json().await?;
    Ok(answer["name"].as_str().map(str::trim).filter(|n| !n.is_empty()).map(str::to_string))
}

#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "MusicBrainzFailure"))]
pub struct Failed {
    pub at: i64,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "MusicBrainzPass"))]
pub struct Pass {
    pub name: &'static str,
    pub done: usize,
    pub total: usize,
    pub running: bool,
    pub next_at: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "MusicBrainzStatus"))]
#[cfg_attr(test, ts(export))]
pub struct Status {
    /// Switched on (0.9.6): off, Cratarr asks it nothing.
    pub enabled: bool,
    pub last_ok: Option<i64>,
    pub last_error: Option<Failed>,
    pub pace_secs: u64,
    pub passes: Vec<Pass>,
    /// The library's albums with a MusicBrainz release asked about, of all of them.
    pub asked: usize,
    pub of: usize,
}

/// The pass's rows and the background's pace as Settings shows them: its counts (`asked` typed, `works` read, `of` releases), its
/// schedule as the runner holds it (`schedule`: running, its next round unless held), and the background's gap in its turn now
/// (`pace`, whole seconds). Pure.
pub fn report(asked: usize, works: usize, of: usize, schedule: Option<&cratarr_domain::waits::Schedule>, pace: Duration) -> (u64, Vec<Pass>) {
    let running = schedule.is_some_and(|s| s.running);
    let next_at = schedule.filter(|s| s.held == cratarr_domain::waits::Held::No).map(|s| s.next);
    (
        pace.as_secs_f64().round() as u64,
        vec![
            Pass { name: "Release types and years", done: asked, total: of, running, next_at },
            // The works and their composers (0.10, `works`): in turn with the release types, in the same round.
            Pass { name: "Works and composers", done: works, total: of, running, next_at },
        ],
    )
}

/// How MusicBrainz stands now, its counts of `served`'s library; its pass as the runner holds its `schedule`; its pace as its App's
/// turn of it, `outside`'s, holds it.
pub async fn status(served: Option<&dyn cratarr_store::serve::view::ServeView>, schedule: Option<cratarr_domain::waits::Schedule>, outside: &super::outside::Outside) -> Result<Status> {
    let (asked, works, of) = match served {
        Some(s) => {
            let (lib, ud) = (s.library().clone(), s.userdata().clone());
            cratarr_core::run::spawn_blocking(move || -> Result<(usize, usize, usize)> {
                let releases = lib.album_releases()?;
                let typed = ud.release_types_asked("mb:", 0)?;
                let read = ud.mb_releases_asked(0, 0)?;
                Ok((releases.iter().filter(|r| typed.contains(*r)).count(), releases.iter().filter(|r| read.contains(*r)).count(), releases.len()))
            })
            .await??
        }
        None => (0, 0, 0),
    };
    let (pace_secs, passes) = report(asked, works, of, schedule.as_ref(), outside.turn(super::outside::Source::MusicBrainz).background_apart_now());
    let reach = cratarr_store::app::reach::state("musicbrainz");
    Ok(Status {
        enabled: cratarr_store::app::switches::is_on(cratarr_store::app::switches::MUSICBRAINZ),
        last_ok: Some(reach.last_ok).filter(|t| *t > 0),
        last_error: reach.last_error.map(|(at, message)| Failed { at, message }),
        pace_secs,
        passes,
        asked,
        of,
    })
}

#[cfg(test)]
mod tests {
    use tokio::time::Instant;

    use super::super::turn::MUSICBRAINZ;

    /// The pass's rows from the one home of each fact: running and its next round from the runner's schedule (none while it is
    /// held, or not scheduled), the pace from the turn's background gap now, never a gap of MusicBrainz's own.
    #[test]
    fn settings_reads_the_pass_from_the_runner_and_the_pace_from_the_turn() {
        use cratarr_domain::waits::{Held, Schedule};
        let at = |running, held, next| Schedule { running, polls: false, held, holds: None, next, last: None };
        let rows = |s: Option<Schedule>| super::report(3, 2, 9, s.as_ref(), MUSICBRAINZ.apart).1.into_iter().map(|p| (p.running, p.next_at)).collect::<Vec<_>>();
        assert_eq!(rows(Some(at(true, Held::No, 5_000))), [(true, Some(5_000)); 2], "a round runs");
        assert_eq!(rows(Some(at(false, Held::No, 6_000))), [(false, Some(6_000)); 2], "between rounds: its next");
        assert_eq!(rows(Some(at(false, Held::Background, 6_000))), [(false, None); 2], "held: no next time");
        assert_eq!(rows(None), [(false, None); 2], "not scheduled");
        assert_eq!(super::report(0, 0, 0, None, Duration::from_millis(1_100)).0, 1, "the turn's background gap at its floor, 1.1 s");
        assert_eq!(super::report(0, 0, 0, None, Duration::from_millis(4_400)).0, 4, "widened by refusals (O8)");
    }

    /// An answer heard by its status and Retry-After alone (O5, TN.3), as `asked_in` hears it: the wait, after its limit.
    fn answered(turn: &Turn, status: reqwest::StatusCode, retry_after: Option<u64>) -> Option<Duration> {
        turn.heard(MUSICBRAINZ.limits.contains(&status.as_u16()), retry_after.map(Duration::from_secs))
    }

    use super::*;

    /// O5 (red first): two questions to MusicBrainz take no client of their own, its service's kept one asked (at most one built,
    /// on its first use); a client built per question builds two. Answered by the stand-ins; the clients counted on the test's
    /// thread (`reach::built_for_tests`), so no other test's count in it.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn two_questions_to_musicbrainz_build_no_client_each() {
        use cratarr_store::app::reach::{built_for_tests, stand_ins};
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let answer = |a: &stand_ins::Asked| (a.source == "musicbrainz").then(|| (200, r#"{"name":"Kite Theory"}"#.to_string()));
        let _stand = stand_ins::StandIns::set(std::sync::Arc::new(answer)).await;
        super::super::outside::Outside::for_tests().turn(super::super::outside::Source::MusicBrainz).lift(None);
        let before = built_for_tests();
        for _ in 0..2 {
            let name = artist_name("00000000-0000-4000-8000-000000000a01", By::for_tests()).await.unwrap();
            assert_eq!(name.as_deref(), Some("Kite Theory"));
        }
        assert!(built_for_tests() - before <= 1, "two questions built {} clients", built_for_tests() - before);
    }

    /// Y7: while background reading is paused the background asker's question is refused, saying so, so a running pass stops at its
    /// next question; a page's still goes. Unpaused, the pass's goes again.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_running_pass_stops_at_the_pause() {
        use cratarr_store::{
            app::switches::BACKGROUND, app::switches::PAUSED, app::switches::set_for_tests, app::switches::TEST_STATE,
        };
        let _one = TEST_STATE.write().await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/ws/2/release", listener.local_addr().unwrap());
        cratarr_core::run::spawn(async move { axum::serve(listener, axum::Router::new().route("/ws/2/release", axum::routing::get(|| async { "{}" }))).await.unwrap() });
        let ask = |by: By| get(&url, by);
        let was = set_for_tests(BACKGROUND, false);
        let pass = ask(By::background_for_tests()).await;
        let page = ask(By::for_tests()).await;
        set_for_tests(BACKGROUND, true);
        let again = ask(By::background_for_tests()).await;
        set_for_tests(BACKGROUND, was);
        assert!(pass.is_err_and(|e| e.to_string() == PAUSED), "a pass's question refused");
        assert!(page.is_ok_and(|r| r.status().is_success()), "a page's question still goes");
        assert!(again.is_ok(), "unpaused, the pass's goes again");
    }

    /// O5: a 503 pushes the turn's next question out, 5 s doubling to a minute in a row, never shorter than a Retry-After says (O4);
    /// any other answer steps the run down a rung, and answers enough end it (PC1).
    #[tokio::test]
    async fn a_503_pushes_musicbrainz_back() {
        let t = Turn::new(MUSICBRAINZ);
        let busy = reqwest::StatusCode::SERVICE_UNAVAILABLE;
        let secs = |d: Option<Duration>| d.map(|d| d.as_secs());
        assert_eq!(secs(answered(&t, busy, None)), Some(5));
        assert_eq!(secs(answered(&t, busy, None)), Some(10));
        assert_eq!(secs(answered(&t, busy, None)), Some(20));
        assert_eq!(secs(answered(&t, busy, Some(7))), Some(40), "a Retry-After shorter than the run's doubled wait holds that (O4)");
        for _ in 0..4 {
            answered(&t, busy, None);
        }
        assert_eq!(secs(answered(&t, busy, None)), Some(60), "at most a minute");
        let held = t.held_at().unwrap();
        assert!(held > Instant::now() + Duration::from_secs(50), "the next question waits");
        assert_eq!(answered(&t, reqwest::StatusCode::OK, None), None);
        assert_eq!(secs(answered(&t, busy, None)), Some(60), "an answer steps the run down a rung (PC1): 30 s, doubled");
        for _ in 0..4 {
            answered(&t, reqwest::StatusCode::OK, None);
        }
        assert_eq!(secs(answered(&t, busy, None)), Some(5), "answers enough end the run (PC1): 30, 15, 7, then none");
    }

    /// Y8: a 503 holds the questions already waiting for the turn, not only the next: three wait while the first's answer is a 503,
    /// and none goes before its back-off is out (moved on by this server's jitter, PC4), each a turn after the one before: a
    /// person's turn, never widened by the 503 (O8: the background's gap widens, a person's keeps `apart`).
    #[tokio::test(start_paused = true)]
    async fn a_503_holds_the_questions_already_waiting() {
        let (turn, start) = (Turn::new(MUSICBRAINZ), Instant::now());
        turn.take(false).await;
        let busy = async {
            tokio::task::yield_now().await;
            answered(&turn, reqwest::StatusCode::SERVICE_UNAVAILABLE, None)
        };
        let (a, b, c, wait) = tokio::join!(went(&turn, start), went(&turn, start), went(&turn, start), busy);
        assert_eq!(wait, Some(MUSICBRAINZ.first));
        let mut at = [a, b, c];
        at.sort();
        let (out, apart) = (MUSICBRAINZ.first + crate::app::turn::late_for_tests(&MUSICBRAINZ, MUSICBRAINZ.first), MUSICBRAINZ.apart);
        assert_eq!(at, [out, out + apart, out + apart * 2]);
    }

    /// When a question asked at `start` went.
    async fn went(turn: &Turn, start: Instant) -> Duration {
        turn.take(false).await;
        Instant::now() - start
    }

    /// A page, a pass and a fetch asking at once: one goes, the next a turn after it, the third a turn after that (S10).
    #[tokio::test(start_paused = true)]
    async fn two_asks_at_once_are_a_turn_apart() {
        let (turn, start) = (Turn::new(MUSICBRAINZ), Instant::now());
        let (a, b, c) = tokio::join!(went(&turn, start), went(&turn, start), went(&turn, start));
        let mut at = [a, b, c];
        at.sort();
        assert_eq!(at, [Duration::ZERO, MUSICBRAINZ.apart, MUSICBRAINZ.apart * 2]);
    }

    /// The wait is for the question before: one asked after a quiet while goes at once.
    #[tokio::test(start_paused = true)]
    async fn an_ask_after_a_quiet_while_goes_at_once() {
        let turn = Turn::new(MUSICBRAINZ);
        turn.take(false).await;
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert_eq!(went(&turn, Instant::now()).await, Duration::ZERO);
    }

    /// R3: the background asker's question waits while a page's waits: the page goes first, though it came after it, and the
    /// background's a turn later; with none waiting it goes at its turn as any other.
    #[tokio::test(start_paused = true)]
    async fn a_page_asks_before_the_background() {
        let (turn, start) = (Turn::new(MUSICBRAINZ), Instant::now());
        turn.take(false).await;
        let background = async {
            turn.take(true).await;
            Instant::now() - start
        };
        let page = async {
            tokio::task::yield_now().await;
            went(&turn, start).await
        };
        let (background, page) = tokio::join!(background, page);
        assert_eq!((page, background), (MUSICBRAINZ.apart, MUSICBRAINZ.apart * 2));
        tokio::time::sleep(Duration::from_secs(5)).await;
        let quiet = Instant::now();
        turn.take(true).await;
        assert_eq!(Instant::now() - quiet, Duration::ZERO);
    }

    /// TN.13 (OQ-T1 (a)): MusicBrainz held a minute (its global limiter's 503 as captured, saying `Retry-After: 60`). A moment later
    /// a page's two questions (a record not had opened, an administrator's track search) and the background asker's are told until
    /// when at once, none held, and nothing is asked meanwhile. A hold shorter than a page's patience (`Retry-After: 4`) is waited out,
    /// and the page has its answer. The fake sees only Cratarr's User-Agent, its web service's paths, and nothing before a deadline.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_page_is_told_until_when_not_held() {
        use std::sync::{Arc, Mutex};
        use super::super::turn::{Pinned, class, fakes};
        use cratarr_domain::failures::Failure;
        let _one = cratarr_store::app::switches::TEST_STATE.write().await;
        let pinned = Pinned::now();
        let t0 = pinned.0;
        let asked = Arc::new(Mutex::new(Vec::<(std::time::Instant, String)>::new()));
        let violations = Arc::new(Mutex::new(Vec::<String>::new()));
        let (seen, wrong) = (asked.clone(), violations.clone());
        let answer = move |uri: axum::http::Uri, headers: axum::http::HeaderMap| {
            let path = uri.path().to_string();
            if !path.starts_with("/ws/2/") || headers.get(axum::http::header::USER_AGENT).is_none_or(|a| a.as_bytes() != cratarr_store::app::reach::USER_AGENT.as_bytes()) {
                wrong.lock().unwrap().push(format!("asked {path} as {headers:?}"));
            }
            seen.lock().unwrap().push((std::time::Instant::now(), path.clone()));
            std::future::ready(match path.as_str() {
                "/ws/2/release/held" => fakes::musicbrainz_busy(Some(Some("60"))),
                "/ws/2/release/short" => fakes::musicbrainz_busy(Some(Some("4"))),
                _ => axum::response::IntoResponse::into_response(axum::Json(serde_json::json!({ "id": "r1", "title": "Tide Tables" }))),
            })
        };
        let at = fakes::serve(axum::Router::new().fallback(answer)).await;
        let http = reqwest::Client::builder().user_agent(cratarr_store::app::reach::USER_AGENT).build().unwrap();
        let release = |id: &str| http.get(format!("{at}/ws/2/release/{id}"));

        let turn = Turn::new(MUSICBRAINZ);
        let held = asked_in(&turn, release("held"), By::for_tests()).await.unwrap_err();
        assert_eq!(class(&held), Failure::Paused { until: t0 + 60 });
        tokio::time::sleep(Duration::from_secs(1)).await;
        let before = Instant::now();
        let record_page = asked_in(&turn, release("r1"), By::for_tests()).await;
        let track_search = asked_in(&turn, release("r2"), By::for_tests()).await;
        let pass = asked_in(&turn, release("r3"), By::background_for_tests()).await;
        let took = Instant::now() - before;
        for (who, r) in [("a record's page", record_page), ("a track search", track_search), ("the background", pass)] {
            assert_eq!(class(&r.unwrap_err()), Failure::Paused { until: t0 + 60 }, "{who}: told until when");
        }
        assert!(took < Duration::from_secs(1) && took < PATIENCE, "never held: {took:?}");
        assert_eq!(turn.paused_until(), Some(t0 + 60), "every asker reads until when");

        // Shorter than a page's patience: waited out.
        tokio::time::sleep(Duration::from_millis(200)).await;
        let short = Turn::new(MUSICBRAINZ);
        let held = asked_in(&short, release("short"), By::for_tests()).await.unwrap_err();
        assert_eq!(class(&held), Failure::Paused { until: t0 + 4 });
        tokio::time::sleep(Duration::from_secs(1)).await;
        let before = Instant::now();
        let page = asked_in(&short, release("r1"), By::for_tests()).await.expect("waited out, and answered");
        let waited = Instant::now() - before;
        assert!(page.status().is_success(), "{}", page.status());
        assert_eq!(page.json::<serde_json::Value>().await.unwrap()["title"], "Tide Tables", "the page has its answer");
        assert!(waited >= Duration::from_millis(2900) && waited < PATIENCE, "{waited:?}");

        let asked = asked.lock().unwrap().clone();
        let paths: Vec<&str> = asked.iter().map(|(_, p)| p.as_str()).collect();
        assert_eq!(paths, ["/ws/2/release/held", "/ws/2/release/short", "/ws/2/release/r1"], "nothing asked while held");
        assert!(asked[2].0 - asked[1].0 >= Duration::from_secs(4) && asked[1].0 - asked[0].0 >= Duration::from_millis(1100), "none before a deadline");
        assert!(violations.lock().unwrap().is_empty(), "{:?}", violations.lock().unwrap());
    }
}
