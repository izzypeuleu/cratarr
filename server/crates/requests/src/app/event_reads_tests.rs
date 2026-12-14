//! SCENARIOS-RN2 RN2.2, events first, rounds as backfill: an arrival whose files name its MusicBrainz release begins its record's own
//! reads at once, one job a record (`references::event_reads`), every question on MusicBrainz' turn; the global rounds read the same
//! stores, so they skip what the event read within its freshness. Folder 0 is the Music library and folder 1 an Incoming one, as
//! `main` sets the kinds; each test's catalogue numbers its records above a floor of its own, so its records are its alone.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cratarr_store::catalogue::identity::Ref;
use cratarr_library::ids;

const IN2: i64 = 1;
const DAY: i64 = 86_400;

/// A server of the tests' own, its catalogue in memory with ids above `floor`, folder 1 its Incoming library.
pub(super) fn served(floor: i64) -> Arc<cratarr_served::serve::Serve> {
    served_in(floor, Vec::new())
}

/// `served`, its catalogue knowing its libraries' folders (`folders`, by their numbers), so Cratarr's own library built from it holds
/// a record whose files lie in one (as retention's tests open theirs).
pub(super) fn served_in(floor: i64, folders: Vec<std::path::PathBuf>) -> Arc<cratarr_served::serve::Serve> {
    let serve = cratarr_served::serve::Serve::open(None, cratarr_domain::list_values::Rules::default(), &|_| None).unwrap();
    let cat = Arc::new(cratarr_store::catalogue::Catalogue::open(None, folders).unwrap());
    cat.number_above(floor).unwrap();
    serve.attach_catalogue(cat);
    serve.library.set_kinds(vec![(0, cratarr_store::settings::LibraryKind::Main), (IN2, cratarr_store::settings::LibraryKind::Incoming)]);
    serve
}

/// A release's id of the test's own (MusicBrainz' shape).
pub(super) fn release_id(n: u32) -> String {
    format!("7c1a2b3c-0000-4000-8000-{n:012}")
}

/// An arrival: a record `title` with `files` files in Incoming, its files naming release `release` (a reference by its files).
pub(super) fn arrival(served: &cratarr_served::serve::Serve, title: &str, files: u32, release: &str) -> i64 {
    let cat = served.catalogue();
    let record = cat.record_for_tests(title, 0);
    for n in 1..=files {
        let track = cat.track_for_tests(record, n);
        let number = n.to_string();
        cat.file_for_tests(cratarr_domain::ids::FolderKey::of_row(IN2), &format!("{title}/{n:02} Part {n}.flac"), track, 200_000, &[("title", "Part"), ("tracknumber", number.as_str())]);
    }
    assert!(cat.set_reference(&ids::record(record), &Ref::new("musicbrainz", "release", release), "files").unwrap(), "{title}'s release by its files");
    record
}

/// MusicBrainz' release `id`: one track, its recording a performance of a work whose composer is named (what the classical
/// confirmation reads), and its group an album of 2019.
pub(super) fn release_json(id: &str) -> String {
    serde_json::json!({
        "id": id,
        "title": "Nightfall",
        "media": [{ "position": 1, "tracks": [{ "position": 1, "recording": { "id": format!("{id}-rec"), "title": "Nightfall, op. 3",
            "relations": [{ "type": "performance", "work": { "id": format!("{id}-work"), "title": "Nightfall, op. 3",
                "relations": [{ "type": "composer", "artist": { "id": "5a0e5c3c-0000-4000-8000-000000000001", "name": "Ada Composer", "sort-name": "Composer, Ada" } }] } }] } }] }],
        "release-group": { "id": format!("{id}-group"), "primary-type": "Album", "first-release-date": "2019-03-01" },
    })
    .to_string()
}

/// The runner's job of the record's own reads, begun or kept its hour; none where none was begun.
pub(super) fn reads_job(record: i64) -> Option<cratarr_runner::Task> {
    cratarr_runner::runner().follow(cratarr_records::app::references::READS_KIND, &ids::record(record), "")
}

/// Waits for the record's reads to end (a minute at most).
pub(super) async fn settled(record: i64) {
    for _ in 0..600 {
        if reads_job(record).is_some_and(|t| t.finished.is_some()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the reads of al-{record} never ended");
}

/// RN2.2 (red first): "Nightfall" arrives in Incoming, its files naming its MusicBrainz release. The record pass's arrivals
/// (`arrival_job::arrivals_found`) begin its own reads at once, one job keyed by the record: its release's facts and works (so its
/// composer, what confirms it classical, is kept within minutes of its arrival, not at the next global pass) and its group's types,
/// each asked of MusicBrainz once. The global rounds read the same stores: the works round's and the originals round's sets hold it,
/// so they skip it within its freshness; the next arrival pass begins nothing for it. Never a read twice within its freshness; never
/// a source switched off asked (Discogs is off here: nothing of it asked).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_arrival_reads_its_own_release_at_once() {
    use cratarr_store::{app::reach::stand_ins::Asked, app::reach::stand_ins::StandIns};
    let _state = cratarr_records::app::references::TestState::set().await;
    let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, false);
    let r = release_id(1);
    let answer = {
        let r = r.clone();
        move |a: &Asked| (a.source == "musicbrainz" && a.path == format!("/ws/2/release/{r}")).then(|| (200, release_json(&r)))
    };
    let stand_ins = StandIns::set(Arc::new(move |a: &Asked| answer(a).or(Some((404, String::new()))))).await;
    let served = served(71_000);
    let nightfall = arrival(&served, "Nightfall", 3, &r);
    super::arrival_job::arrivals_found(served.clone()).await;
    assert!(reads_job(nightfall).is_some(), "the arrival begins its record's own reads at once, as a job keyed by it");
    settled(nightfall).await;
    let asked: Vec<Asked> = stand_ins.asked().into_iter().filter(|a| a.source == "musicbrainz").collect();
    assert_eq!(asked.len(), 1, "its release asked once, its facts and its group's types from the one answer (O7): {asked:#?}; the job: {:?}", reads_job(nightfall));
    assert!(asked.iter().all(|a| a.path == format!("/ws/2/release/{r}")), "{asked:#?}");
    assert!(stand_ins.asked().iter().all(|a| a.source != "discogs"), "Discogs switched off: asked nothing");
    let ud = served.userdata.clone();
    assert!(ud.mb_release(&r).unwrap().is_some(), "its release's facts kept");
    let works = ud.mb_works().unwrap();
    let work = works.get(&format!("{r}-work")).expect("its work kept: what confirms it classical");
    assert!(work.1.contains("Ada Composer"), "with its composer: {work:?}");
    let now = cratarr_store::app::moment::now_secs();
    assert!(ud.mb_releases_asked(now - 180 * DAY, now - 30 * DAY).unwrap().contains(&r), "the works round skips it within its freshness");
    assert!(ud.release_types_asked("mb:", now - 90 * DAY).unwrap().contains(&r), "the originals round skips it within its freshness");
    let id = reads_job(nightfall).map(|t| t.id);
    super::arrival_job::arrivals_found(served.clone()).await;
    assert_eq!(reads_job(nightfall).map(|t| t.id), id, "the next arrival pass begins nothing: read within its freshness");
    assert_eq!(stand_ins.asked().iter().filter(|a| a.source == "musicbrainz").count(), 1, "nothing asked twice");
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, was);
}

/// RN2.2 (red first; kind 8, M3): Lidarr's "rename all" brings arrivals in one pass, several files each. The arrivals begin one job a
/// record, keyed by it, never one a file; a second pass while they run begins none. Every question goes through MusicBrainz' turn:
/// the asks come at its pace, never closer than the turn's own spacing (read from its policy), however many jobs wait on it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_burst_of_arrivals_is_one_job_a_record_at_the_turns_pace() {
    use cratarr_store::{app::reach::stand_ins::Asked, app::reach::stand_ins::StandIns};
    let _state = cratarr_records::app::references::TestState::set().await;
    let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, false);
    let times: Arc<Mutex<Vec<Instant>>> = Arc::default();
    let answer = {
        let times = times.clone();
        move |a: &Asked| {
            if a.source != "musicbrainz" {
                return Some((404, String::new()));
            }
            times.lock().unwrap().push(Instant::now());
            let id = a.path.trim_start_matches("/ws/2/release/").to_string();
            Some((200, release_json(&id)))
        }
    };
    let stand_ins = StandIns::set(Arc::new(answer)).await;
    let served = served(72_000);
    let records: Vec<i64> = (1..=5).map(|n| arrival(&served, &format!("Renamed {n}"), 4, &release_id(100 + n))).collect();
    super::arrival_job::arrivals_found(served.clone()).await;
    let jobs: Vec<Option<u64>> = records.iter().map(|r| reads_job(*r).map(|t| t.id)).collect();
    if !jobs.iter().all(Option::is_some) {
        let mut due = Vec::new();
        for r in &records {
            due.push(format!("{:?}", cratarr_records::app::references::reads_due(&served, *r, cratarr_domain::event_reads::Event::Arrival).await));
        }
        panic!("each arrival's reads begun: {jobs:?}; what each would read now: {due:?}");
    }
    let mut ids: Vec<u64> = jobs.iter().flatten().copied().collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), records.len(), "one job a record, never one a file: {jobs:?}");
    super::arrival_job::arrivals_found(served.clone()).await;
    let again: Vec<Option<u64>> = records.iter().map(|r| reads_job(*r).map(|t| t.id)).collect();
    assert_eq!(again, jobs, "a second pass while they run begins none: each followed");
    for r in &records {
        settled(*r).await;
    }
    let asked = stand_ins.asked().into_iter().filter(|a| a.source == "musicbrainz").count();
    assert_eq!(asked, records.len(), "each record's release once, its group from the same answer (O7)");
    let mut at = times.lock().unwrap().clone();
    at.sort();
    let apart = cratarr_outside::app::turn::MUSICBRAINZ.apart;
    for w in at.windows(2) {
        assert!(w[1] - w[0] + Duration::from_millis(20) >= apart, "two asks {:?} apart, closer than the turn's {apart:?}", w[1] - w[0]);
    }
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::DISCOGS, was);
}

/// Cratarr's own library built from its catalogue, as a start's check builds it (`Library::change`, `build_from`).
fn build(served: &cratarr_served::serve::Serve) {
    let rules = cratarr_store::catalogue::FolderRules::default();
    let (_, print) = served.library.change(served.catalogue(), &rules).unwrap();
    served.library.build_from(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()), served.catalogue(), &rules, &print).unwrap();
}

/// A record had in the Music library: `files` files naming release `release` by their tags (the library's release, as MusicBrainz'
/// rounds read it), the library built.
fn had(served: &cratarr_served::serve::Serve, title: &str, files: u32, release: &str) -> i64 {
    let cat = served.catalogue();
    let record = cat.record_for_tests(title, 0);
    for n in 1..=files {
        let track = cat.track_for_tests(record, n);
        let number = n.to_string();
        let tags = [("title", "Part"), ("tracknumber", number.as_str()), ("album", title), ("albumartist", "Glass Harbour"), ("artist", "Glass Harbour"), ("musicbrainz_albumid", release)];
        cat.file_for_tests(cratarr_domain::ids::FolderKey::of_row(0), &format!("{title}/{n:02} Part {n}.flac"), track, 200_000, &tags);
    }
    assert!(cat.set_reference(&ids::record(record), &Ref::new("musicbrainz", "release", release), "files").unwrap(), "{title}'s release by its files");
    build(served);
    record
}

/// SCENARIOS-RN2 RN2.3 (red first; CHECK-RN2 M5): a record's entity carries its pending reads, its own. "Nightfall", had, its release
/// never read, is in MusicBrainz' works round's set and its types round's, not yet reached: its works and its types are due at the
/// round's next time, the runner's (three hours on). "Daybreak", not had, its release only matched, is in no round's set: nothing,
/// though an event would read it. Background reading paused: due with no time. Its own reads begun by an open, waiting on MusicBrainz'
/// turn while it holds: its own job's state, paused for MusicBrainz until the hold's end, and Activity says the same. Never a time the
/// runner or the store does not hold, a time for a record the round would skip, or a read of them changing what waits (nothing begun,
/// nothing asked).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_records_pending_reads_are_its_own() {
    use cratarr_domain::event_reads::Event;
    use cratarr_records::{
        app::references::pending_reads, app::references::pending_reads_on, app::references::reads_due,
        app::references::READS_KIND,
    };
    use cratarr_store::{
        app::switches::BACKGROUND, app::switches::background_paused, app::switches::DISCOGS, app::switches::set_for_tests,
    };
    use cratarr_store::{app::reach::stand_ins::Asked, app::reach::stand_ins::StandIns};
    use cratarr_domain::waits::{PendingHow, PendingOf, PendingRead};
    let _state = cratarr_records::app::references::TestState::set().await;
    let was = set_for_tests(DISCOGS, false);
    let stand_ins = StandIns::set(Arc::new(|_: &Asked| Some((404, String::new())))).await;
    // Its Music library (folder 0) and Incoming (folder 1) known, so "Nightfall" is had once the library is built.
    let served = served_in(73_000, vec!["/music".into(), "/incoming".into()]);
    let nightfall = had(&served, "Nightfall", 3, &release_id(201));
    assert!(served.library.album_names(&ids::record(nightfall)).unwrap().and_then(|(release, _, _)| release).is_some(), "Nightfall had, its release by its files");
    let daybreak = {
        let cat = served.catalogue();
        let record = cat.record_for_tests("Daybreak", 0);
        assert!(cat.set_reference(&ids::record(record), &Ref::new("musicbrainz", "release", &release_id(202)), "match").unwrap());
        record
    };
    // A runner of the test's own, MusicBrainz' round on it as `originals::start` begins it, its next round three hours on.
    let runner: &'static cratarr_runner::Runner = Box::leak(Box::new(cratarr_runner::Runner::new()));
    let when = cratarr_runner::When::every(Duration::from_secs(3600)).first(Duration::from_secs(3 * 3600)).paused(background_paused).background().asks_again();
    runner.every_with(cratarr_records::app::originals::KIND, when, || async { None::<(String, ())> }, |(), _| async { Ok(()) }).unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let next = runner.schedule_now(cratarr_records::app::originals::KIND).map(|s| s.next);
    let mb = || Some("MusicBrainz".to_string());
    let due = |read| PendingRead { read, how: PendingHow::Due, source: mb(), at: next };
    let rows = runner.rows();
    let pending = pending_reads_on(runner, &served, nightfall).await.unwrap();
    assert_eq!(pending, [due(PendingOf::Works), due(PendingOf::Types)], "in its rounds' sets, not reached: due at the round's next time, the runner's");
    assert!(next.is_some_and(|n| n > cratarr_store::app::moment::now_secs() + 3 * 3600 - 60), "three hours on: {next:?}");
    assert!(!reads_due(&served, daybreak, Event::Open).await.unwrap().is_empty(), "an event would read Daybreak's release");
    let skipped = pending_reads_on(runner, &served, daybreak).await.unwrap();
    assert!(skipped.is_empty(), "never a time for a record the round would skip: {skipped:?}");
    assert_eq!(runner.rows(), rows, "a read of them changes nothing that waits");
    assert!(runner.running(READS_KIND, &ids::record(nightfall)).is_none() && cratarr_runner::runner().running(READS_KIND, &ids::record(nightfall)).is_none(), "nothing begun");
    assert_eq!(stand_ins.count("musicbrainz"), 0, "nothing asked");
    set_for_tests(BACKGROUND, false);
    let off = |read| PendingRead { read, how: PendingHow::BackgroundOff, source: mb(), at: None };
    let paused_reads = pending_reads_on(runner, &served, nightfall).await.unwrap();
    set_for_tests(BACKGROUND, true);
    assert_eq!(paused_reads, [off(PendingOf::Works), off(PendingOf::Types)], "background reading paused: no time");
    // Its own reads, begun by an open, on MusicBrainz' turn while it holds.
    // Its server's turn (the seam: each server's outside services hold their own).
    let shared = served.outside();
    let turn = shared.turn(cratarr_outside::app::outside::Source::MusicBrainz);
    let held = turn.as_held();
    turn.hold_for(Duration::from_secs(3));
    let until = turn.paused_until();
    assert!(cratarr_records::app::references::event_reads(served.clone(), nightfall, Event::Open).await.is_some(), "its own reads begun");
    let key = ids::record(nightfall);
    let mut row = None;
    for _ in 0..200 {
        row = cratarr_runner::runner().running(READS_KIND, &key).filter(|r| r.waits.is_some());
        if row.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let own = pending_reads(&served, nightfall).await.unwrap();
    assert_eq!(own, [PendingRead { read: PendingOf::Own, how: PendingHow::Paused, source: mb(), at: until }], "its own job's state: paused for MusicBrainz until its turn's hold ends; its row: {row:?}");
    let row = row.expect("its job's row");
    assert_eq!(row.words(&|_| "14:05".to_string()), "Reading the record's sources · Paused for MusicBrainz until 14:05", "Activity says the same");
    settled(nightfall).await;
    turn.put_back(held);
    set_for_tests(DISCOGS, was);
}
