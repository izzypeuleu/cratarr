//! The turn's tests that reach the app's areas (its class over Soulseek's, the gate's and the list's errors, and the switches
//! over a record's list), moved up from the turn's module in the clients crate with the turn's placing.

/// From the turn's tests (`turn::tests`, clients' app/turn.rs).
#[cfg(test)]
mod turn {
    use std::sync::Arc;
    use std::time::Duration;

    use reqwest::StatusCode;
    use reqwest::header::HeaderMap;

    use cratarr_outside::{app::turn::fakes, app::turn::fakes::headers, app::turn::fakes::kind, app::turn::fakes::print};
    use cratarr_outside::{
        app::turn::ACOUSTID, app::turn::class, app::turn::DISCOGS, app::turn::GITHUB, app::turn::MUSICBRAINZ, app::turn::Paused,
        app::turn::Pinned, app::turn::Refused, app::turn::Stuck, app::turn::Turn,
    };
    use cratarr_domain::failures::Failure;

    /// A slskd at a local address whose batches answer `status`, Retry-After `said`, `body`; its own state `state`.
    async fn slskd(status: u16, said: Option<&'static str>, body: serde_json::Value, state: serde_json::Value) -> cratarr_fetchers::slskd::Slskd {
        use axum::response::IntoResponse;
        let code = axum::http::StatusCode::from_u16(status).unwrap();
        let app = axum::Router::new()
            .route(
                "/api/v0/transfers/downloads/batches",
                axum::routing::post(move || {
                    let mut r = (code, axum::Json(body.clone())).into_response();
                    if let Some(said) = said {
                        r.headers_mut().insert(axum::http::header::RETRY_AFTER, said.parse().unwrap());
                    }
                    std::future::ready(r)
                }),
            )
            .route("/api/v0/application", axum::routing::get(move || std::future::ready(axum::Json(state.clone()))));
        cratarr_fetchers::slskd::Slskd::new(&fakes::serve(app).await, "key").unwrap()
    }

    /// slskd's error fetching a folder of one file from `peer-a`.
    async fn slskd_says(s: &cratarr_fetchers::slskd::Slskd) -> anyhow::Error {
        let one = cratarr_fetchers::slskd::Offered { filename: "d\\01.flac".into(), size: 1, extension: None, bit_rate: None, bit_depth: None, sample_rate: None, length: None, is_locked: false };
        s.fetch_many(&cratarr_fetchers::slskd::new_batch(), "peer-a", &[one], || true).await.unwrap_err()
    }

    /// MusicBrainz asked in a turn of its own (`asked_in`) through `http`: the error its asker meets.
    async fn musicbrainz_says(http: &reqwest::Client, url: String) -> anyhow::Error {
        musicbrainz_says_by(http, url, cratarr_outside::app::outside::By::for_tests()).await
    }

    /// `musicbrainz_says`, asked as `by`.
    async fn musicbrainz_says_by(http: &reqwest::Client, url: String, by: cratarr_outside::app::outside::By) -> anyhow::Error {
        let turn = Turn::new(MUSICBRAINZ);
        match cratarr_outside::app::musicbrainz::asked_in(&turn, http.get(url), by).await {
            Ok(r) => r.error_for_status().unwrap_err().into(),
            Err(e) => e,
        }
    }

    /// AcoustID, an App's fake of its own (G4), answering `status` and `body`: the error its lookup meets.
    async fn acoustid_says(status: u16, body: String) -> anyhow::Error {
        let (by, _fake) = cratarr_outside::acoustid::faked(move |_| (status, body.clone()));
        cratarr_outside::acoustid::lookup("key", &print(), by).await.unwrap_err()
    }

    /// TN.1: every service's failures, as each gives them, have their class: a user's, the file's, nothing there, away (no deadline),
    /// paused until when (Retry-After where given, else the source's default), or stuck. Never a 429 or MusicBrainz's 503 away or a
    /// user's; never a deadline before now, nor past a quarter hour but Bandcamp's day and GitHub's reset, each to its own cap.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn every_failure_has_its_class() {
        use cratarr_store::{
            app::switches::BACKGROUND, app::switches::MUSICBRAINZ as MUSICBRAINZ_ON, app::switches::set_for_tests,
            app::switches::TEST_STATE,
        };
        let _one = TEST_STATE.write().await;
        let pinned = Pinned::now();
        let t0 = pinned.0;
        let null = serde_json::Value::Null;
        let (on, off) = (serde_json::json!({ "server": { "isLoggedIn": true } }), serde_json::json!({ "server": { "isLoggedIn": false } }));
        let paused = |secs: i64| Failure::Paused { until: t0 + secs };
        let away = Failure::Away(String::new());
        let mut cases: Vec<(&str, anyhow::Error, Failure)> = Vec::new();

        // slskd.
        cases.push(("slskd 404", slskd_says(&slskd(404, None, null.clone(), on.clone()).await).await, Failure::User));
        let full = serde_json::json!({ "batch": null, "failures": [{ "message": "queue full" }] });
        cases.push(("slskd queue full", slskd_says(&slskd(200, None, full, on.clone()).await).await, Failure::User));
        cases.push(("slskd 500 signed in", slskd_says(&slskd(500, None, null.clone(), on.clone()).await).await, Failure::User));
        for status in [401, 403, 502, 503, 504] {
            cases.push(("slskd refusing or not up", slskd_says(&slskd(status, None, null.clone(), on.clone()).await).await, away.clone()));
        }
        cases.push(("slskd 500 not signed in", slskd_says(&slskd(500, None, null.clone(), off.clone()).await).await, away.clone()));
        let gone = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
        cases.push(("slskd not listening", slskd_says(&cratarr_fetchers::slskd::Slskd::new(&format!("http://{gone}"), "key").unwrap()).await, away.clone()));
        // slskd's 429 is no limit answer: its lane asks again until slskd takes it (0.17's round 1.3), so it is no one's failure.

        // MusicBrainz, its 503s the captured one (`fakes::musicbrainz_busy`).
        let mb = axum::Router::new()
            .route("/ws/2/release/busy", axum::routing::get(|| async { fakes::musicbrainz_busy(Some(None)) }))
            .route("/ws/2/release/busy7", axum::routing::get(|| async { fakes::musicbrainz_busy(Some(Some("7"))) }))
            .route("/ws/2/release/global", axum::routing::get(|| async { fakes::musicbrainz_busy(None) }))
            .route("/ws/2/release/limit", axum::routing::get(|| async { axum::http::StatusCode::TOO_MANY_REQUESTS }))
            .route("/ws/2/release/gone", axum::routing::get(|| async { axum::http::StatusCode::NOT_FOUND }))
            .route("/ws/2/release/refused", axum::routing::get(|| async { axum::http::StatusCode::BAD_REQUEST }))
            .route("/ws/2/release/broken", axum::routing::get(|| async { axum::http::StatusCode::INTERNAL_SERVER_ERROR }))
            .route(
                "/ws/2/release/slow",
                axum::routing::get(|| async {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    "{}"
                }),
            );
        let at = fakes::serve(mb).await;
        let http = reqwest::Client::builder().user_agent(cratarr_store::app::reach::USER_AGENT).timeout(Duration::from_millis(300)).build().unwrap();
        let mb = |path: &str| format!("{at}/ws/2/release/{path}");
        cases.push(("MusicBrainz 503", musicbrainz_says(&http, mb("busy")).await, paused(5)));
        cases.push(("MusicBrainz 503 Retry-After 7", musicbrainz_says(&http, mb("busy7")).await, paused(7)));
        cases.push(("MusicBrainz's global limiter as captured", musicbrainz_says(&http, mb("global")).await, paused(1)));
        cases.push(("MusicBrainz 429", musicbrainz_says(&http, mb("limit")).await, paused(5)));
        cases.push(("MusicBrainz 404", musicbrainz_says(&http, mb("gone")).await, Failure::NotFound));
        cases.push(("MusicBrainz 400", musicbrainz_says(&http, mb("refused")).await, Failure::NotFound));
        cases.push(("MusicBrainz 500", musicbrainz_says(&http, mb("broken")).await, away.clone()));
        cases.push(("MusicBrainz too slow", musicbrainz_says(&http, mb("slow")).await, away.clone()));
        let was = set_for_tests(MUSICBRAINZ_ON, false);
        cases.push(("MusicBrainz switched off", musicbrainz_says(&http, mb("gone")).await, away.clone()));
        set_for_tests(MUSICBRAINZ_ON, was);
        let was = set_for_tests(BACKGROUND, false);
        cases.push(("background reading paused", musicbrainz_says_by(&http, mb("gone"), cratarr_outside::app::outside::By::background_for_tests()).await, away.clone()));
        set_for_tests(BACKGROUND, was);

        // AcoustID, its error bodies stand-ins until a real one is seen.
        let error = |code: u32, message: &str| format!(r#"{{"status":"error","error":{{"code":{code},"message":"{message}"}}}}"#);
        cases.push(("AcoustID 429 code 14", acoustid_says(429, error(14, "rate limit exceeded")).await, paused(60)));
        cases.push(("AcoustID code 4", acoustid_says(400, error(4, "invalid API key")).await, away.clone()));
        cases.push(("AcoustID 503 code 13", acoustid_says(503, error(13, "service is temporary unavailable")).await, away.clone()));
        cases.push(("AcoustID code 3", acoustid_says(400, error(3, "invalid fingerprint")).await, Failure::File));
        let slow = fakes::serve(axum::Router::new().route(
            "/v2/lookup",
            axum::routing::post(|| async {
                tokio::time::sleep(Duration::from_secs(2)).await;
                "{}"
            }),
        ))
        .await;
        let timed = cratarr_outside::acoustid::lookup_in(&Turn::new(ACOUSTID), |form| {
            let req = http.post(format!("{slow}/v2/lookup")).form(&form);
            async move { cratarr_outside::acoustid::heard(req.send().await?).await }
        }, "key", &print(), &cratarr_outside::app::outside::By::for_tests()).await;
        cases.push(("AcoustID too slow", timed.unwrap_err(), away.clone()));

        // Discogs.
        let said = |v: &str| headers(&[("retry-after", v.to_string())]);
        // As Discogs' turn hears it (TN-a2): the pause a person is told.
        let discogs = |h: HeaderMap| -> anyhow::Error { Turn::new(DISCOGS).heard_answer(StatusCode::TOO_MANY_REQUESTS, &h).unwrap_err().into() };
        cases.push(("Discogs 429", discogs(HeaderMap::new()), paused(60)));
        cases.push(("Discogs 429 Retry-After 30", discogs(said("30")), paused(30)));
        cases.push(("Discogs 404", reqwest::get(mb("gone")).await.unwrap().error_for_status().unwrap_err().into(), Failure::NotFound));

        // Bandcamp.
        cases.push(("Bandcamp's bot check", cratarr_outside::bandcamp::NotRead.into(), paused(86_400)));
        for status in [StatusCode::TOO_MANY_REQUESTS, StatusCode::SERVICE_UNAVAILABLE] {
            cases.push(("Bandcamp busy", cratarr_outside::bandcamp::refusal(status, &HeaderMap::new(), t0), paused(60)));
            cases.push(("Bandcamp busy Retry-After 90", cratarr_outside::bandcamp::refusal(status, &said("90"), t0), paused(90)));
        }
        cases.push(("Bandcamp 404", cratarr_outside::bandcamp::refusal(StatusCode::NOT_FOUND, &HeaderMap::new(), t0), Failure::NotFound));

        // GitHub.
        let spent = |reset: i64| headers(&[("x-ratelimit-remaining", "0".into()), ("x-ratelimit-reset", reset.to_string())]);
        let github = |status: StatusCode, h: HeaderMap| -> anyhow::Error {
            match Turn::new(GITHUB).heard_answer(status, &h) {
                Err(p) => p.into(),
                Ok(()) => Refused::new("github", status, format!("GitHub answered {status}")).into(),
            }
        };
        cases.push(("GitHub's limit spent", github(StatusCode::FORBIDDEN, spent(t0 + 1800)), paused(1800)));
        cases.push(("GitHub's limit spent, its reset far off", github(StatusCode::FORBIDDEN, spent(t0 + 7200)), paused(3600)));
        cases.push(("GitHub 403", github(StatusCode::FORBIDDEN, headers(&[("x-ratelimit-remaining", "12".into())])), away.clone()));
        cases.push(("GitHub 429", github(StatusCode::TOO_MANY_REQUESTS, HeaderMap::new()), paused(60)));

        // The gate.
        let p = |secs: f64, damaged: u32, pop: bool| cratarr_outside::acoustid::Print {
            fingerprint: String::new(),
            duration_secs: secs,
            damaged,
            flaws: cratarr_media::analysis::flaws::Findings { pop_at_end: pop, ..Default::default() },
        };
        use crate::app::track_fetch::{known_as, refused_for};
        cases.push(("frames that would not decode", refused_for(&p(240.0, 3, false), Some(240_000)).unwrap_err(), Failure::File));
        cases.push(("a length 4 s off", refused_for(&p(236.0, 0, false), Some(240_000)).unwrap_err(), Failure::File));
        cases.push(("a flaw", refused_for(&p(240.0, 0, true), Some(240_000)).unwrap_err(), Failure::File));
        let other = cratarr_domain::twin::Judgement::Another { recording: "another".into(), title: None };
        cases.push(("another recording", known_as(&other).unwrap_err(), Failure::File));

        // Soulseek.
        let cat = Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap());
        let record = cat.record_for_tests("Quiet Lanes", 0);
        let nothing = |_: cratarr_store::catalogue::records::Ref| std::future::ready(Ok::<Option<cratarr_records::app::references::Read>, anyhow::Error>(None));
        let why = cratarr_records::app::references::tracklist(&cat, record, nothing).await.unwrap().unwrap_err();
        assert_eq!(why, "No list to judge by");
        cases.push(("no list to judge by", Stuck(why).into(), Failure::Stuck));
        cases.push(("no library to put it in", crate::app::soulseek::taking(&cratarr_store::settings::Saved::default()).unwrap_err(), Failure::Stuck));

        let mut wrong = Vec::new();
        for (name, e, want) in &cases {
            let got = class(e);
            if kind(got.clone()) != kind(want.clone()) {
                wrong.push(format!("{name}: {got:?}, not {want:?} ({e:#})"));
            }
            if let Failure::Paused { until } = got {
                let most = if name.starts_with("Bandcamp's bot check") { 86_400 } else if name.starts_with("GitHub's limit") { 3600 } else { 900 };
                assert!(until >= t0 && until <= t0 + most, "{name}: {until}");
            }
            if name.contains("429") || name.starts_with("MusicBrainz 503") {
                assert!(matches!(got, Failure::Paused { .. }), "{name}: never away or a user's");
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// TN.12, the turn's half: the switches and "Pause background reading" are no pauses. Discogs held until t0+300 (its 429 saying
    /// 300); then, each alone: background reading paused refuses the background's question, away with no deadline, and holds no page's
    /// (V6); MusicBrainz switched off is away (`SwitchedOff`), and a record's list passes to its next source (Y12); Bandcamp switched off
    /// is away, its bot check's hold kept, and switched on again lifts it through its one turn, in memory and in the user data (V8);
    /// slskd switched off and on again leaves Discogs' pause as it was. Never a switch read as a pause with a deadline; never a rate pause's
    /// deadline cleared by another switch.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn the_switches_are_not_pauses() {
        use cratarr_store::{
            app::switches::BACKGROUND, app::switches::BANDCAMP as BANDCAMP_ON, app::switches::MUSICBRAINZ as MUSICBRAINZ_ON,
            app::switches::PAUSED, app::switches::set_for_tests, app::switches::SLSKD as SLSKD_ON, app::switches::TEST_STATE,
        };
        use cratarr_store::catalogue::records::Ref;
        let _one = TEST_STATE.write().await;
        let t0 = Pinned::now();
        let t0 = t0.0;
        let discogs = Turn::new(DISCOGS);
        let rate = discogs.heard_answer(StatusCode::TOO_MANY_REQUESTS, &headers(&[("retry-after", "300".into())]));
        assert_eq!(rate, Err(Paused { source: "discogs", until: t0 + 300 }));
        let no_pause = |e: &anyhow::Error| matches!(class(e), Failure::Away(_));

        // Background reading paused: the background's question refused, away with no deadline; a page's goes (V6).
        let at = fakes::serve(axum::Router::new().route("/ws/2/release/r1", axum::routing::get(|| async { "{}" }))).await;
        let http = reqwest::Client::builder().user_agent(cratarr_store::app::reach::USER_AGENT).build().unwrap();
        let musicbrainz = Turn::new(MUSICBRAINZ);
        let ask = |by| cratarr_outside::app::musicbrainz::asked_in(&musicbrainz, http.get(format!("{at}/ws/2/release/r1")), by);
        let was = set_for_tests(BACKGROUND, false);
        let pass = ask(cratarr_outside::app::outside::By::background_for_tests()).await;
        let page = ask(cratarr_outside::app::outside::By::for_tests()).await;
        set_for_tests(BACKGROUND, was);
        assert!(pass.is_err_and(|e| e.to_string() == PAUSED && no_pause(&e)), "the background's: away, no deadline");
        assert!(page.is_ok_and(|r| r.status().is_success()), "a page's goes");
        assert_eq!((musicbrainz.paused_until(), discogs.paused_until()), (None, Some(t0 + 300)));

        // MusicBrainz switched off: away, and a record's list passes to its next source (Y12).
        let cat = Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap());
        let record = cat.record_for_tests("Tide Tables", 0);
        for (source, kind, value) in [("musicbrainz", "release", "r1"), ("discogs", "release", "2000013")] {
            assert!(cat.set_reference(&cratarr_library::ids::record(record), &Ref::new(source, kind, value), "link").unwrap());
        }
        let slack = vec![cratarr_domain::facts::RefTrack { side: None, disc: 1, position: 1, title: "Slack Water".into(), length_ms: Some(200_000), recording: None }];
        let read = |r: Ref| {
            let slack = slack.clone();
            async move { if r.source == "musicbrainz" { cratarr_records::app::references::read_reference(cratarr_records::app::discogs::Discogs::anonymous(), r, cratarr_outside::app::outside::By::for_tests()).await } else { Ok(Some((slack, None, Default::default()))) } }
        };
        let was = set_for_tests(MUSICBRAINZ_ON, false);
        let off = ask(cratarr_outside::app::outside::By::for_tests()).await;
        let judged = cratarr_records::app::references::tracklist(&cat, record, read).await;
        set_for_tests(MUSICBRAINZ_ON, was);
        assert!(off.is_err_and(|e| e.is::<cratarr_outside::app::references_turn::SwitchedOff>() && no_pause(&e)), "switched off: away, no deadline");
        assert_eq!(judged.unwrap().unwrap().timed.map(|(s, _)| s).as_deref(), Some("discogs"), "judged by its next list");
        assert_eq!((musicbrainz.paused_until(), discogs.paused_until()), (None, Some(t0 + 300)));

        // Bandcamp switched off: away, its bot check's hold kept; switched on again, lifted through its one turn (V8).
        let ud = cratarr_store::journal::Journal::open(None).unwrap();
        let was_held = cratarr_outside::app::outside::Outside::for_tests().turn(cratarr_outside::app::outside::Source::Bandcamp).as_held();
        cratarr_outside::bandcamp::hold_in(&cratarr_outside::app::outside::Outside::for_tests(), Some(&ud));
        let was = set_for_tests(BANDCAMP_ON, false);
        cratarr_outside::bandcamp::switched(&cratarr_outside::app::outside::Outside::for_tests(), Some(&ud), false);
        let off = cratarr_outside::bandcamp::Bandcamp::get().account_albums("https://glassharbour.bandcamp.com", cratarr_outside::app::outside::By::for_tests()).await;
        let held_off = cratarr_outside::bandcamp::held_until(&cratarr_outside::app::outside::Outside::for_tests(), t0);
        set_for_tests(BANDCAMP_ON, true);
        cratarr_outside::bandcamp::switched(&cratarr_outside::app::outside::Outside::for_tests(), Some(&ud), true);
        let lifted = (cratarr_outside::bandcamp::held_until(&cratarr_outside::app::outside::Outside::for_tests(), t0), cratarr_outside::app::outside::Outside::for_tests().turn(cratarr_outside::app::outside::Source::Bandcamp).paused_until(), ud.pause("bandcamp").unwrap());
        set_for_tests(BANDCAMP_ON, was);
        cratarr_outside::app::outside::Outside::for_tests().turn(cratarr_outside::app::outside::Source::Bandcamp).put_back(was_held);
        assert!(off.is_err_and(|e| e.to_string() == "Bandcamp is switched off" && no_pause(&e)), "switched off: away, no deadline");
        assert_eq!(held_off, Some(t0 + 86_400), "switched off, its hold stays");
        assert_eq!(lifted, (None, None, None), "switched on: lifted in memory and in its row (RN's R4)");
        assert_eq!(discogs.paused_until(), Some(t0 + 300), "another source's pause kept");

        // slskd switched off and on again: Discogs' pause as it was, nothing asked of it before t0+300.
        let was = set_for_tests(SLSKD_ON, false);
        let off = discogs.paused_until();
        set_for_tests(SLSKD_ON, true);
        let early = discogs.take_within(false, Duration::from_secs(1)).await;
        set_for_tests(SLSKD_ON, was);
        assert_eq!((off, early), (Some(t0 + 300), Err(Paused { source: "discogs", until: t0 + 300 })), "a switch is no pause, and clears none");
    }
}
