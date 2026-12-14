//! Health › Activity (RN item 6; SCENARIOS-RN AC1, AC5, AC6): every job from the runner alone, with what it does now, how far and
//! whose; AudioMuse's row said to be AudioMuse's.

use std::sync::Arc;
use std::time::Duration;

use cratarr_runner::{Priority, Resource, Row, Runner, State};

fn fresh() -> &'static Runner {
    Box::leak(Box::new(Runner::new()))
}

fn words(r: &Row) -> String {
    r.words(&|_| "14:05".to_string())
}

/// AC1: running at once: the pass on a file's band waves (catching up), a Soulseek check of "Tide Tables" at 4 of 9, alice's
/// Last.fm import at page 120 of 400, Discogs' typing paused until 14:05, root's Renumber of `al-42` at 3 of 10 files, and a decode
/// waiting for its turn. One row per job, its words from the table, whose (alice's, or Cratarr's own), what a waiting job waits for
/// and until when; the rows come from the runner and follow the live channel, a step's count at most four times a second. Never a
/// running job missing, an ended job shown as running, nor the same work in two rows.
#[tokio::test(start_paused = true)]
async fn activity_lists_every_job_with_what_it_does_and_how_far() {
    static ONE: Resource = Resource::new("decode", "decode", 1);
    let r = fresh();
    let mut told = r.subscribe_activity();
    let pass = Arc::new(r.begin_keyed("analysis", "analysis", None).unwrap());
    pass.detail(Some("Glass Harbour/Night Ferry/03 Neap.flac · catching up".into()), None);
    pass.step("Band waves", 1_204, Some(3_580));
    let check = r.begin_keyed("soulseek:check", "ss-11", None).unwrap();
    check.detail(None, Some("files"));
    check.step("Checking Glass Harbour – Tide Tables", 4, Some(9));
    let import = r.begin("import:lastfm", "alice", false).unwrap();
    import.step("Reading scrobbles", 120, Some(400));
    let typing = r.begin_keyed("discogs:type", "discogs:type", None).unwrap();
    typing.step("Typing records", 30, Some(300));
    typing.wait_for("", Some(1_800_000_000));
    let renumber = r.begin("renumber:al-42", "root", false).unwrap();
    renumber.detail(None, Some("files"));
    renumber.step("Renumbering Night Ferry", 3, Some(10));
    let held = ONE.take(Priority::Background).await;
    let (p, waiter) = (pass.clone(), tokio::spawn(async move { ONE.take(Priority::Background).await }));
    let decode = tokio::spawn(async move { drop(ONE.take_for(Priority::Background, Some(p.as_ref()), None).await) });
    tokio::time::sleep(Duration::from_millis(10)).await;
    let rows = r.rows();
    let said: Vec<(String, Option<String>)> = rows.iter().map(|x| (words(x), x.whose.clone())).collect();
    assert_eq!(said, [
        ("Band waves · Glass Harbour/Night Ferry/03 Neap.flac · catching up · 1,204 of 3,580 · Waits for its turn to decode".to_string(), None),
        ("Checking Glass Harbour – Tide Tables · 4 of 9 files".to_string(), None),
        ("Reading scrobbles · 120 of 400".to_string(), Some("alice".to_string())),
        ("Typing records · 30 of 300 · Paused until 14:05".to_string(), None),
        ("Renumbering Night Ferry · 3 of 10 files".to_string(), Some("root".to_string())),
    ], "one row per job, the pass once though it waits again");
    assert_eq!(rows.iter().filter(|x| x.state == State::Waiting).count(), 2, "the decode waiting, Discogs paused");
    drop(held);
    drop(waiter.await.unwrap());
    decode.await.unwrap();
    // The live channel: a patch per change; a step's count at most four a second.
    while told.try_recv().is_ok() {}
    for n in 0..100 {
        import.step("Reading scrobbles", 121 + n, Some(400));
    }
    let mut patches = 0;
    while let Ok(row) = told.try_recv() {
        patches += usize::from(row.kind == "import:lastfm");
    }
    assert!(patches <= 2, "a hundred steps at once told {patches} times");
    // An ended job leaves, at its end event.
    renumber.finish(Ok::<_, anyhow::Error>(()));
    let mut ended = false;
    while let Ok(row) = told.try_recv() {
        ended |= row.kind.starts_with("renumber") && row.finished.is_some();
    }
    assert!(ended, "its end told");
    assert!(r.rows().iter().all(|x| !x.kind.starts_with("renumber")), "no ended job shown");
    drop((check, import, typing, pass));
}

/// AC6 (kind 3): Activity open on alice's import and root's Renumber. The Renumber ends: its row leaves. alice's account is deleted:
/// her import is asked to stop with it, ends, and its row leaves; the pruner later takes both rows. Never a row stuck running, nor a
/// job of a deleted account going on.
#[tokio::test]
async fn activity_follows_jobs_that_end_or_lose_their_account() {
    let r = fresh();
    let journal = Arc::new(cratarr_store::journal::Journal::open(None).unwrap());
    r.attach(journal.clone()).unwrap();
    let import = r.begin("import:lastfm", "alice", false).unwrap();
    let renumber = r.begin("renumber:al-42", "root", false).unwrap();
    renumber.finish(Ok::<_, anyhow::Error>(()));
    assert_eq!(r.rows().iter().map(|x| x.kind.as_str()).collect::<Vec<_>>(), ["import:lastfm"], "the Renumber's row left");
    // Her account goes: her work, which looks before each step, ends.
    assert_eq!(r.stop_account("alice"), 1);
    assert!(import.stopped(), "asked to stop");
    import.finish(Ok::<_, anyhow::Error>(()));
    assert!(r.rows().is_empty(), "no row stuck running");
    let now = cratarr_store::app::moment::now_secs();
    assert_eq!(journal.jobs().unwrap().len(), 2, "kept their hour");
    r.prune(now + 2 * 3600).unwrap();
    assert!(journal.jobs().unwrap().is_empty(), "the pruner takes both");
}

/// AC5: AudioMuse's row reads "31,639 of 34,790 tracks analysed", said to be AudioMuse's, imported from the PC: no job of Cratarr's,
/// nothing of its pass. Never that count shown as Cratarr's own analysis.
#[test]
fn audiomuses_row_is_audiomuses() {
    use cratarr_base::app::health_findings::label_of;
    assert_eq!(cratarr_base::app::health_base::name_of("analysis:audiomuse"), "AudioMuse");
    assert_eq!(label_of("analysis:audiomuse"), Some(("AudioMuse", "to do")));
    assert!(super::health::AUDIOMUSE.contains("AudioMuse's analysis, imported from the PC"));
    let r = fresh();
    let pass = r.begin_keyed("analysis", "analysis", None).unwrap();
    pass.step("Band waves", 1, Some(2));
    assert!(r.rows().iter().all(|x| !words(x).contains("tracks analysed")), "the pass's row is the pass's");
    drop(pass);
}

/// The one row of `kind` among `rows`.
fn one<'a>(rows: &'a [Row], kind: &str) -> &'a Row {
    let found: Vec<&Row> = rows.iter().filter(|x| x.kind == kind).collect();
    assert_eq!(found.len(), 1, "{kind}: one row: {rows:#?}");
    found[0]
}

/// SCENARIOS-RN2 RN2.3 (red first; CHECK-RN2 M2): Activity lists, besides what runs, what waits and why, each in its kind's words:
/// Discogs' round, its last round having left records due (its due set asked again as it ended), at its next round, the runner's
/// time; the artists' round, something due, held by background reading's pause, with no time; MusicBrainz' round at work, seen as
/// its one row; the analysis pass waiting for its turn to decode; a record's own reads on MusicBrainz' turn while it holds, paused for
/// MusicBrainz until the hold's end (`paused_until`). Never a round with nothing due shown (harvest's), a time the runner does not
/// hold, a running schedule hidden, the same work in two rows.
#[tokio::test(start_paused = true)]
#[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it; and the tests of a turn: one at a time by design")]
async fn activity_shows_what_waits_and_why() {
    use cratarr_store::{
        app::switches::BACKGROUND, app::switches::background_paused, app::switches::set_for_tests, app::switches::TEST_STATE,
    };
    use cratarr_outside::{app::turn::MUSICBRAINZ, app::turn::Turn};
    use cratarr_runner::When;
    static TURN: Turn = Turn::new(MUSICBRAINZ);
    static ONE: Resource = Resource::new("decode", "decode", 1);
    const HOUR: Duration = Duration::from_secs(3600);
    let _one = TEST_STATE.write().await;
    let was = set_for_tests(BACKGROUND, true);
    let r = fresh();
    let soon = Duration::from_secs(1);
    let quick = |(), _| async { Ok(()) };
    r.every_with("discogs:records", When::every(6 * HOUR).first(soon).asks_again(), || async { Some(("discogs:records".to_string(), ())) }, quick).unwrap();
    r.every_with("harvest", When::every(HOUR).first(soon).asks_again(), || async { None::<(String, ())> }, quick).unwrap();
    let artists = When::every(Duration::from_secs(6)).first(soon).paused(background_paused).background().asks_again();
    r.every_with("artists", artists, || async { Some(("artists".to_string(), ())) }, quick).unwrap();
    let (go, wait) = tokio::sync::oneshot::channel::<()>();
    let wait = Arc::new(tokio::sync::Mutex::new(Some(wait)));
    let working = move |(), job: Arc<cratarr_runner::Running>| {
        let wait = wait.clone();
        async move {
            job.step("Reading MusicBrainz", 12, Some(43));
            if let Some(w) = wait.lock().await.take() {
                let _ = w.await;
            }
            Ok(())
        }
    };
    r.every_with("musicbrainz", When::every(HOUR).first(soon), || async { Some(("musicbrainz".to_string(), ())) }, working).unwrap();
    tokio::time::sleep(2 * soon).await;
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    // Background reading paused after the artists' first round.
    set_for_tests(BACKGROUND, false);
    let pass = Arc::new(r.begin_keyed("analysis", "analysis", None).unwrap());
    pass.step("Band waves", 1_204, Some(3_580));
    let held = ONE.take(Priority::Background).await;
    let p = pass.clone();
    let decode = tokio::spawn(async move { drop(ONE.take_for(Priority::Background, Some(p.as_ref()), None).await) });
    TURN.hold_for(Duration::from_secs(600));
    let reads = r.begin_keyed("record:reads", "al-7", None).unwrap();
    cratarr_records::app::discogs::on_turn(&reads, &TURN);
    tokio::time::sleep(Duration::from_millis(10)).await;
    let (before, rows) = (cratarr_store::app::moment::now_secs(), r.rows());
    let discogs = one(&rows, "discogs:records");
    // Changed by the owner's word of 2026-12-08 (a due row says when it last looked too): its first round has looked.
    assert_eq!((discogs.id.as_str(), discogs.state, words(discogs).as_str()), ("schedule:discogs:records", State::Scheduled, "Reading Discogs · Due at 14:05 · Last looked at 14:05"), "records left: its next round, and its last look");
    let at = discogs.at.expect("at its next round");
    assert_eq!(Some(at), r.schedule_now("discogs:records").map(|s| s.next), "the runner's own time, never another");
    assert!(at <= before + 6 * 3600 && at > before, "its next round a period on: {at} from {before}");
    assert!(rows.iter().all(|x| x.kind != "harvest"), "nothing due: not shown");
    let artists = one(&rows, "artists");
    assert_eq!((artists.state, artists.at, words(artists).as_str()), (State::Waiting, None, "Reading artists · Background reading is paused"), "held by a switch: no time");
    let mb = one(&rows, "musicbrainz");
    assert_eq!((mb.id.as_str(), mb.state, words(mb).as_str()), ("schedule:musicbrainz", State::Running, "Reading MusicBrainz · 12 of 43"), "a running schedule seen while it works");
    assert_eq!(words(one(&rows, "analysis")), "Band waves · 1,204 of 3,580 · Waits for its turn to decode");
    let paused = one(&rows, "record:reads");
    assert_eq!((paused.state, words(paused).as_str()), (State::Waiting, "Reading the record's sources · Paused for MusicBrainz until 14:05"));
    assert_eq!(paused.waits.as_ref().and_then(|w| w.until), TURN.paused_until(), "until its turn's hold ends, as the turn holds it");
    let mut ids: Vec<&str> = rows.iter().map(|x| x.id.as_str()).collect();
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), n, "no work in two rows: {rows:#?}");
    let _ = go.send(());
    drop(held);
    decode.await.unwrap();
    set_for_tests(BACKGROUND, was);
    drop((reads, pass));
}

/// RN2.3 (red first; the reading of the polling rounds, 2026-11-23 00:11): `sync` looks every 30 s, its look always due
/// and finding nothing. Activity reads it as one row for its kind through its rounds: running while a round works (never hidden),
/// "Keeping in step · Last looked at …" between them. Never a new row each round, never told as gone between its rounds.
#[tokio::test(start_paused = true)]
async fn a_poll_reads_as_one_row_per_kind() {
    use cratarr_runner::When;
    let r = fresh();
    let mut told = r.subscribe_activity();
    let when = When::every(Duration::from_secs(30)).first(Duration::ZERO).polls();
    r.every_with("sync", when, || async { Some(("sync".to_string(), ())) }, |(), _| async { Ok(()) }).unwrap();
    for _ in 0..3 {
        tokio::time::sleep(Duration::from_secs(30)).await;
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
    }
    let rows = r.rows();
    let row = one(&rows, "sync");
    assert_eq!((row.id.as_str(), row.state, words(row).as_str()), ("schedule:sync", State::Scheduled, "Keeping in step · Last looked at 14:05"), "between its rounds");
    assert!(row.last.is_some_and(|l| l <= cratarr_store::app::moment::now_secs()), "when it last looked, as held: {row:?}");
    let (mut ids, mut rounds, mut gone) = (std::collections::BTreeSet::new(), 0, false);
    while let Ok(x) = told.try_recv() {
        if x.kind == "sync" {
            ids.insert(x.id.clone());
            rounds += usize::from(x.state == State::Running);
            gone |= x.finished.is_some() || x.state.is_final();
        }
    }
    assert!(rounds >= 3, "each round seen while it works: {rounds}");
    assert_eq!(ids.into_iter().collect::<Vec<_>>(), ["schedule:sync"], "never a new row each round");
    assert!(!gone, "never told as gone between its rounds");
}

/// SCENARIOS-AN1 AN1.6 (red first): between its items the pass shows as waiting, its kind's name and the rule's reason in the table's
/// words: "Analysis · Waits for its pace until 14:05" until the rule's time, "… · Waits for requests" and "… · Waits for memory" with no
/// time (it looks again); as it goes on, running. The library's tag reads, with no job of their own, show as their own row from the pace's gate: "Reading tags · Waits
/// for its pace until 14:05" while held, "Reading tags" while they read. Never the pass shown as running while it waits, a time the rule
/// didn't give, nor a wait without its reason.
#[tokio::test(start_paused = true)]
async fn the_pass_shows_what_it_waits_for_and_until_when() {
    use cratarr_domain::pace::{Pace, Why};

    use cratarr_incoming::{app::analysis_pass::held, app::analysis_pass::KIND};
    use cratarr_core::{run::pace::Gate, run::pace::Held};
    let r = fresh();
    let job = r.begin_keyed(KIND, KIND, None).unwrap();
    job.detail(Some("Glass Harbour/Night Ferry/03 Neap.flac · catching up".into()), None);
    job.step("Band waves", 1, Some(3));
    let at = 1_800_000_000;
    let cases: [(Held, &str, Option<i64>); 3] = [
        (Held { why: Why::Pace, until: Some(at) }, "Analysis · Waits for its pace until 14:05", Some(at)),
        (Held { why: Why::Requests, until: None }, "Analysis · Waits for requests", None),
        (Held { why: Why::Memory, until: None }, "Analysis · Waits for memory", None),
    ];
    for (h, said, until) in cases {
        held(Some(&job), Some(h));
        let rows = r.rows();
        let row = one(&rows, KIND);
        assert_eq!(row.state, State::Waiting, "{said}: waiting, never running while it waits");
        assert_eq!(words(row), said, "the rule's reason in its words");
        assert_eq!(row.waits.as_ref().and_then(|w| w.until), until, "{said}: a time only where the rule gave one");
    }
    held(Some(&job), None);
    job.detail(Some("Glass Harbour/Night Ferry/03 Neap.flac · catching up".into()), None);
    job.step("Band waves", 2, Some(3));
    let rows = r.rows();
    assert_eq!((one(&rows, KIND).state, words(one(&rows, KIND)).as_str()), (State::Running, "Band waves · Glass Harbour/Night Ferry/03 Neap.flac · catching up · 2 of 3"), "it goes on");

    // The library's tag reads: one reads, the next waits for its pace, each its gate's row.
    let gate = Gate::leaked(Pace { budget: 1_000, ..cratarr_domain::pace::BACKGROUND });
    let mut first = gate.turn_seen("library", "Reading tags", None).await.expect("a tag read needs no room");
    let reading: Vec<String> = cratarr_runner::paced_rows(gate).iter().map(words).collect();
    assert_eq!(reading, ["Reading tags"], "reading: its row");
    first.read(60_000);
    drop(first);
    let next = tokio::spawn(async move { drop(gate.turn_seen("library", "Reading tags", None).await) });
    tokio::time::sleep(Duration::from_secs(1)).await;
    let rows = cratarr_runner::paced_rows(gate);
    let said: Vec<String> = rows.iter().map(words).collect();
    assert_eq!(said, ["Reading tags · Waits for its pace until 14:05"], "held by its pace: 60 KB at 1 KB/s");
    assert!(rows.iter().all(|x| x.state == State::Waiting && x.waits.as_ref().is_some_and(|w| w.until.is_some())), "{rows:?}");
    tokio::time::sleep(Duration::from_secs(60)).await;
    next.await.unwrap();
    assert!(cratarr_runner::paced_rows(gate).is_empty(), "read and gone: no row");
    drop(job);
}

/// SCENARIOS-AN1 AN1.8 (AN1b): the library's row ("Reading tags") is told on the live channel as the other Activity rows are, not only
/// when Activity is read: as it reads, as its pace holds it (with the rule's time), as it reads again, and its leaving, once. The
/// process's own gate tells Cratarr's runner; a gate of the test's own, told the same way, holds by the owner's pace.
#[tokio::test(start_paused = true)]
async fn the_librarys_row_is_told_as_it_changes() {
    use cratarr_domain::pace::Pace;

    use cratarr_core::{run::pace::BACKGROUND, run::pace::Gate};
    let mut live = cratarr_runner::runner().subscribe_activity();
    let mut told = || {
        let mut out = Vec::new();
        while let Ok(row) = live.try_recv() {
            if row.kind == "library" {
                out.push(row);
            }
        }
        out
    };
    // The process's own gate: reading, then gone.
    let item = BACKGROUND.turn_seen("library", "Reading tags", None).await.expect("a tag read needs no room");
    let reading = told();
    assert_eq!(reading.iter().map(|x| (words(x), x.state)).collect::<Vec<_>>(), [("Reading tags".to_string(), State::Running)], "told as it reads");
    drop(item);
    let gone = told();
    assert!(gone.len() == 1 && gone[0].id == reading[0].id && gone[0].finished.is_some() && gone[0].state.is_final(), "its leaving told, once: {gone:?}");

    // A gate of the test's own: held by its pace, told with the rule's time; reading again; gone.
    let gate = Gate::leaked(Pace { budget: 1_000, ..cratarr_domain::pace::BACKGROUND });
    gate.tell_with(cratarr_runner::resource::tell_paced);
    let mut first = gate.turn_seen("library", "Reading tags", None).await.expect("a turn");
    first.read(60_000);
    drop(first);
    let _ = told();
    let next = tokio::spawn(async move { drop(gate.turn_seen("library", "Reading tags", None).await) });
    tokio::time::sleep(Duration::from_secs(1)).await;
    let held = told();
    assert_eq!(held.iter().map(words).collect::<Vec<_>>(), ["Reading tags · Waits for its pace until 14:05"], "told as its pace holds it");
    assert!(held[0].state == State::Waiting && held[0].waits.as_ref().is_some_and(|w| w.until.is_some()), "{held:?}");
    tokio::time::sleep(Duration::from_secs(60)).await;
    next.await.unwrap();
    let after: Vec<(String, State)> = told().iter().map(|x| (x.what.clone(), x.state)).collect();
    assert_eq!(after, [("Reading tags".to_string(), State::Running), ("Reading tags".to_string(), State::Done)], "told as it reads again, then its leaving");
}
