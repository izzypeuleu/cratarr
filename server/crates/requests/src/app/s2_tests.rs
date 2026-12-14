//! SCENARIOS-S2: no loop of background reads. On staging after 0.18's first start, every library build began an arrival job and a
//! record's own reads for every record held in Incoming (1,197); their writes built the library again, and the reads MusicBrainz
//! refused recorded nothing, so every round read them all again: 6,023 `record:reads` jobs and 173 matchings in ~25 minutes at 100%
//! CPU. Here MusicBrainz refuses with a 403 (out of reach: no turn held, so the tests run at its pace, 1.1 s an ask). Folder 1 is the
//! Incoming library; each test's catalogue numbers its records above a floor of its own.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use cratarr_store::{app::reach::stand_ins::Asked, app::reach::stand_ins::StandIns};
use cratarr_store::catalogue::identity::Ref;
use cratarr_library::ids;

const IN2: i64 = 1;

fn served(floor: i64) -> Arc<cratarr_served::serve::Serve> {
    let serve = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
    let cat = Arc::new(cratarr_store::catalogue::Catalogue::open(None, Vec::new()).unwrap());
    cat.number_above(floor).unwrap();
    serve.attach_catalogue(cat);
    serve.library.set_kinds(vec![(0, cratarr_store::settings::LibraryKind::Main), (IN2, cratarr_store::settings::LibraryKind::Incoming)]);
    serve
}

fn release_id(n: u32) -> String {
    format!("5d2e2b3c-0000-4000-8000-{n:012}")
}

/// A record `title` held in Incoming by one file; its files naming `release` where given (a sure reference: no arrival job, its
/// own reads due), else nothing sure (its arrival job due: MusicBrainz' search by its names).
fn arrival(served: &cratarr_served::serve::Serve, title: &str, release: Option<&str>) -> i64 {
    let cat = served.catalogue();
    let record = cat.record_for_tests(title, 0);
    let track = cat.track_for_tests(record, 1);
    cat.file_for_tests(cratarr_domain::ids::FolderKey::of_row(IN2), &format!("{title}/01 Part.flac"), track, 200_000, &[("title", "Part"), ("tracknumber", "1")]);
    if let Some(r) = release {
        assert!(cat.set_reference(&ids::record(record), &Ref::new("musicbrainz", "release", r), "files").unwrap());
    }
    record
}

/// MusicBrainz refusing every ask (403: out of reach), Discogs answering nothing; every ask counted.
async fn refusing() -> StandIns {
    StandIns::set(Arc::new(|a: &Asked| Some(if a.source == "musicbrainz" { (403, String::new()) } else { (404, String::new()) }))).await
}

fn reads_job(record: i64) -> Option<cratarr_runner::Task> {
    cratarr_runner::runner().follow(cratarr_records::app::references::READS_KIND, &ids::record(record), "")
}

fn arrival_job(record: i64) -> Option<cratarr_runner::Task> {
    cratarr_runner::runner().follow(super::arrival_job::KIND, &ids::record(record), "")
}

/// Until every job of these records has ended (two minutes at most).
async fn settled(records: &[i64]) {
    for _ in 0..1200 {
        let running = records.iter().any(|r| reads_job(*r).is_some_and(|t| t.finished.is_none()) || arrival_job(*r).is_some_and(|t| t.finished.is_none()));
        if !running {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the jobs of {records:?} never ended");
}

fn musicbrainz_asks(s: &StandIns) -> usize {
    s.asked().iter().filter(|a| a.source == "musicbrainz").count()
}

/// S2.1 (red first): records already seen as arrivals, their jobs run (refused); the library built again begins no arrival job and
/// no `record:reads` job for them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_build_with_no_new_arrival_begins_nothing() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, false);
    let stand_ins = refusing().await;
    let served = served(81_000);
    let named = arrival(&served, "Unnamed Tapes", None);
    let held = arrival(&served, "Held Release", Some(&release_id(1)));
    let mut arrivals = super::arrival_job::Arrivals::default();
    arrivals.found(served.clone()).await;
    let first = (arrival_job(named).map(|t| t.id), reads_job(held).map(|t| t.id));
    assert!(first.0.is_some() && first.1.is_some(), "its first build begins the arrival's job and the reads: {first:?}");
    settled(&[named, held]).await;
    let asked = musicbrainz_asks(&stand_ins);
    arrivals.found(served.clone()).await;
    settled(&[named, held]).await;
    assert_eq!((arrival_job(named).map(|t| t.id), reads_job(held).map(|t| t.id)), first, "built again: no job begun for records already seen");
    assert_eq!(musicbrainz_asks(&stand_ins), asked, "nothing asked again");
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, was);
}

/// S2.2 (red first): a record newly held begins its jobs once; the next build (nothing new) nothing more. A record that leaves
/// Incoming and comes back is an arrival again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_new_arrival_begins_its_jobs_once() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, false);
    let _stand_ins = refusing().await;
    let served = served(82_000);
    let first = arrival(&served, "Already Here", Some(&release_id(2)));
    let mut arrivals = super::arrival_job::Arrivals::default();
    arrivals.found(served.clone()).await;
    settled(&[first]).await;
    let new = arrival(&served, "Newly Here", Some(&release_id(3)));
    arrivals.found(served.clone()).await;
    let begun = reads_job(new).map(|t| t.id);
    assert!(begun.is_some(), "the new arrival's reads begun");
    settled(&[first, new]).await;
    arrivals.found(served.clone()).await;
    settled(&[first, new]).await;
    assert_eq!(reads_job(new).map(|t| t.id), begun, "the next build, nothing new: nothing more");
    // What is an arrival, build by build: the first build all of them; then only those newly held; one gone and back is new again.
    let mut seen = super::arrival_job::Arrivals::default();
    assert_eq!(seen.newly(vec![1, 2]), [1, 2], "the first build: every record held");
    assert_eq!(seen.newly(vec![1, 2]), Vec::<i64>::new(), "built again: none");
    assert_eq!(seen.newly(vec![1, 2, 3]), [3], "a record newly held");
    assert_eq!(seen.newly(vec![1, 3]), Vec::<i64>::new(), "one leaves: nothing begins");
    assert_eq!(seen.newly(vec![1, 2, 3]), [2], "it comes back: an arrival again");
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, was);
}

/// S2.3 (red first), the server: a record's reads refused by MusicBrainz keep their refusal, and the record's next event within the
/// backoff begins nothing and asks nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_record_is_not_read_again_at_once() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, false);
    let stand_ins = refusing().await;
    let served = served(83_000);
    let r = release_id(4);
    let record = arrival(&served, "Refused Release", Some(&r));
    let first = cratarr_records::app::references::event_reads(served.clone(), record, cratarr_domain::event_reads::Event::Arrival).await.map(|t| t.id);
    assert!(first.is_some(), "its reads begun");
    settled(&[record]).await;
    let asked = musicbrainz_asks(&stand_ins);
    assert!(asked > 0, "MusicBrainz was asked, and refused");
    use cratarr_domain::event_reads::Read;
    for read in [Read::Facts(r.clone()), Read::Group(r.clone())] {
        let kept = served.userdata.refusal(&cratarr_records::app::references::refusal_key(record, &read)).unwrap();
        assert_eq!(kept.map(|(_, times)| times), Some(1), "{read:?}: its refusal kept, once");
    }
    for event in [cratarr_domain::event_reads::Event::Arrival, cratarr_domain::event_reads::Event::Open, cratarr_domain::event_reads::Event::Kept] {
        let again = cratarr_records::app::references::event_reads(served.clone(), record, event).await.map(|t| t.id);
        assert_eq!(again, None, "{event:?} within the backoff: nothing due, no job begun");
        assert_eq!(reads_job(record).map(|t| t.id), first, "{event:?}: its job is still the first");
    }
    settled(&[record]).await;
    assert_eq!(musicbrainz_asks(&stand_ins), asked, "nothing asked again within the backoff");
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, was);
}

/// S2.4 (red first): an album's matching refused by MusicBrainz keeps its attempt; asked again within the backoff, no matching
/// begins for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
async fn a_refused_matching_waits_its_backoff() {
    use cratarr_records::app::references_door::References;
    use cratarr_store::{
        app::switches::BACKGROUND, app::switches::MUSICBRAINZ, app::switches::set_for_tests, app::switches::TEST_STATE,
    };
    static AT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    static WENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    fn refused(_: Arc<cratarr_served::serve::Serve>, _: Arc<dyn References>, _: String, _: cratarr_outside::app::outside::By) -> std::pin::Pin<Box<dyn std::future::Future<Output = anyhow::Result<Option<super::matching::Found>>> + Send>> {
        Box::pin(async {
            WENT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let at = AT.lock().unwrap().clone();
            cratarr_outside::app::musicbrainz::get(at, cratarr_outside::app::outside::By::for_tests()).await?.error_for_status()?;
            anyhow::Ok(None)
        })
    }
    let _one = TEST_STATE.write().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    *AT.lock().unwrap() = format!("http://{}/ws/2/release", listener.local_addr().unwrap());
    let refuse = axum::routing::get(|| async { (axum::http::StatusCode::FORBIDDEN, "") });
    cratarr_core::run::spawn(async move { axum::serve(listener, axum::Router::new().route("/ws/2/release", refuse)).await.unwrap() });
    let serve = served(84_000);
    const ACCOUNT: &str = "matching-refused";
    let who = cratarr_core::serve::who::Who { user: ACCOUNT.into(), admin: true, scope: cratarr_core::serve::who::Scope::Full, home: true };
    let (musicbrainz, background) = (set_for_tests(MUSICBRAINZ, true), set_for_tests(BACKGROUND, false));
    let album = "al-84001".to_string();
    for round in 0..3 {
        super::matching::kept_or_find_for_tests(&serve, vec![album.clone()], refused, &cratarr_core::serve::who::Acting::of(&who)).await.unwrap();
        for _ in 0..500 {
            if !super::matching::running(ACCOUNT) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(WENT.load(std::sync::atomic::Ordering::SeqCst), 1, "round {round}: one matching asked, none again within its backoff");
    }
    let kept = serve.userdata.refusal(&super::matching::refusal_key(&album)).unwrap();
    set_for_tests(BACKGROUND, background);
    set_for_tests(MUSICBRAINZ, musicbrainz);
    assert_eq!(kept.map(|(_, times)| times), Some(1), "its refusal kept, once");
}

/// S2.5 (red first): the stall's own shape at the tests' scale. Twelve records in Incoming, MusicBrainz refusing every ask, the
/// library built ten times, each round's jobs left to finish refused between builds (as on staging): one `record:reads` job per
/// record in all, where today each build begins them all again (about 120). Twelve, not 1,197: every ask waits MusicBrainz' turn
/// (1.1 s), so a round of 1,197 refused reads takes ~22 minutes, and while its jobs still run a build only follows them; the
/// backoff's cap is S2.3's domain table's.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refusing_source_and_ten_builds_cost_one_round() {
    let _state = cratarr_records::app::references::TestState::set().await;
    let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, false);
    let _stand_ins = refusing().await;
    let served = served(85_000);
    let records: Vec<i64> = (1..=12).map(|n| arrival(&served, &format!("Stalled {n}"), Some(&release_id(100 + n)))).collect();
    let mut arrivals = super::arrival_job::Arrivals::default();
    let mut jobs: HashMap<i64, BTreeSet<u64>> = HashMap::new();
    for _ in 0..10 {
        arrivals.found(served.clone()).await;
        for r in &records {
            if let Some(t) = reads_job(*r) {
                jobs.entry(*r).or_default().insert(t.id);
            }
        }
        settled(&records).await;
    }
    let total: usize = jobs.values().map(BTreeSet::len).sum();
    assert_eq!(total, records.len(), "one record:reads job per record in all: {jobs:?}");
    assert!(records.iter().all(|r| arrival_job(*r).is_none()), "no arrival job: each record's files name its release");
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, was);
}

/// S2.7 (red first): a source switched off is no refusal. Matching asked twice while MusicBrainz is off begins nothing, asks nothing
/// and keeps no refusal; switched on, the album is asked at once (no wait doubled by the days it was off).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
async fn a_switched_off_source_keeps_no_refusal() {
    use cratarr_records::app::references_door::References;
    use cratarr_store::{
        app::switches::BACKGROUND, app::switches::is_on, app::switches::MUSICBRAINZ, app::switches::set_for_tests,
        app::switches::TEST_STATE,
    };
    static WENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    /// As the door finds: switched off, it fails as MusicBrainz' own check says; on, it asks (counted) and finds nothing.
    fn finding(_: Arc<cratarr_served::serve::Serve>, _: Arc<dyn References>, _: String, _: cratarr_outside::app::outside::By) -> std::pin::Pin<Box<dyn std::future::Future<Output = anyhow::Result<Option<super::matching::Found>>> + Send>> {
        Box::pin(async {
            anyhow::ensure!(is_on(MUSICBRAINZ), "MusicBrainz is switched off");
            WENT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            anyhow::Ok(None)
        })
    }
    let _one = TEST_STATE.write().await;
    let serve = served(86_000);
    const ACCOUNT: &str = "matching-switched-off";
    let who = cratarr_core::serve::who::Who { user: ACCOUNT.into(), admin: true, scope: cratarr_core::serve::who::Scope::Full, home: true };
    let (musicbrainz, background) = (set_for_tests(MUSICBRAINZ, false), set_for_tests(BACKGROUND, false));
    let album = "al-86001".to_string();
    let acting = cratarr_core::serve::who::Acting::of(&who);
    let ask = || super::matching::kept_or_find_for_tests(&serve, vec![album.clone()], finding, &acting);
    let settle = || async {
        for _ in 0..500 {
            if !super::matching::running(ACCOUNT) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    for _ in 0..2 {
        ask().await.unwrap();
        settle().await;
    }
    let kept = serve.userdata.refusal(&super::matching::refusal_key(&album)).unwrap();
    let off_asked = WENT.load(std::sync::atomic::Ordering::SeqCst);
    set_for_tests(MUSICBRAINZ, true);
    ask().await.unwrap();
    settle().await;
    let on_asked = WENT.load(std::sync::atomic::Ordering::SeqCst);
    set_for_tests(BACKGROUND, background);
    set_for_tests(MUSICBRAINZ, musicbrainz);
    assert_eq!(kept, None, "switched off: no refusal kept");
    assert_eq!(off_asked, 0, "switched off: nothing asked");
    assert_eq!(on_asked, 1, "switched on: asked at once");
}

/// SCENARIOS-S4 S4.4 (red first): MusicBrainz held, seven records' reads begun: each job begun, at most `AT_ONCE` (4) reading, the
/// other three waiting for the other records' reads, saying so; let go, all seven end, each asked.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_a_few_records_read_at_once() {
    use cratarr_domain::event_reads::AT_ONCE;
    let _state = cratarr_records::app::references::TestState::set().await;
    let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, false);
    let stand_ins = refusing().await;
    stand_ins.hold("musicbrainz");
    let served = served(86_000);
    let records: Vec<i64> = (0..7).map(|n| arrival(&served, &format!("Queued Release {n}"), Some(&release_id(40 + n)))).collect();
    for r in &records {
        let begun = cratarr_records::app::references::event_reads(served.clone(), *r, cratarr_domain::event_reads::Event::Arrival).await;
        assert!(begun.is_some(), "{r}: its job begun at its event");
    }
    let waiting = || {
        records
            .iter()
            .filter(|r| {
                cratarr_runner::runner().running(cratarr_records::app::references::READS_KIND, &ids::record(**r)).and_then(|row| row.waits).is_some_and(|w| w.what == cratarr_records::app::references::WAITS_FOR_READS)
            })
            .count()
    };
    let mut seen = 0;
    for _ in 0..100 {
        seen = waiting();
        if seen == records.len() - AT_ONCE && musicbrainz_asks(&stand_ins) > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(seen, records.len() - AT_ONCE, "the ones past the first {AT_ONCE} wait for the other records' reads");
    let open = records.iter().filter(|r| reads_job(**r).is_some_and(|t| t.finished.is_none())).count();
    assert_eq!(open, records.len(), "every job still open: {AT_ONCE} reading, the rest waiting");
    stand_ins.let_go();
    settled(&records).await;
    assert!(musicbrainz_asks(&stand_ins) >= records.len(), "each record asked once let go");
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, was);
}
