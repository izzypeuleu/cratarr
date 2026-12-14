//! SCENARIOS-LOOKUPS LK.S1: every schedule a moved lookup hangs on is started at the server's start, on the runner. It begins every
//! loop the server's start begins, so it runs in a process of its own, by name (`--ignored lookups_schedules`), as LK.0's scan does.

use std::path::Path;
use std::sync::Arc;

use crate::app::App;
use cratarr_served::serve::Serve;

/// A server on `data` as `main` opens one, its settings file read; the process's server and journal set, as the boot sets them.
async fn open(data: &Path) -> (Arc<App>, Arc<Serve>) {
    let dir = data.to_string_lossy().into_owned();
    let env = |k: &str| (k == "CRATARR_DATA_DIR").then(|| dir.clone());
    let cfg = cratarr_core::config::Config::from_lookup(env).unwrap();
    let mut saved = cratarr_store::settings::load(&data.join("settings.json"), &env).unwrap().expect("its settings");
    let served = Serve::open(Some(data), saved.tag_rules.clone(), &env).unwrap();
    // 0.18's step, as a start runs it (main): every library of Cratarr's own named by its folder's id before anything places one.
    cratarr_store::catalogue::library_ids::convert(data, &mut saved, &served.userdata, 0, &|_| Ok(())).unwrap();
    cratarr_store::app::switches::read_from(served.userdata.clone());
    let app = App::new(cfg, saved, cratarr_store::settings::Origin::File, Some(served.clone())).await.unwrap();
    served.attach_catalogue(app.library.catalogue());
    served.library.set_kinds(app.library.folder_kinds());
    (app, served)
}

/// The start function's own text, between its first line and its end.
fn loops_text() -> &'static str {
    let text: &'static str = cratarr_test_utils::code::production(include_str!("start.rs")).leak();
    let from = text.find("pub fn loops(").expect("the start function");
    let to = text[from..].find("\n}\n").map_or(text.len(), |n| from + n);
    &text[from..to]
}

/// LK.S1 (R-N1/N2, R-M5, T-LK-5), in step with SCENARIOS-RN2 RN2.1 (`loops()` begins schedules only): the server's start
/// (`start::loops`) begins each schedule a moved lookup or background pass hangs on. Every one is in `schedules()` once it ends,
/// named by its job kind with its period: the records' due read, Soulseek's round and its downloads followed, Spotify's look,
/// retention, the artist builder, MusicBrainz' pass, Discogs' round, harvest, the servers' albums, the analysis pass and its look
/// ahead, the players' leases, offline writes' prune, the background pass that keeps Cratarr in step, the requests' round, the
/// bulk queue's worker and carry-on; paused with background reading where their tick reads the outside world. Each call of the
/// start function is in its text (`BEGINS`), and each that begins a schedule begins its kind. The arrival's job, which has no
/// period, is begun by the record pass when it finds an arrival in an Incoming library. A second schedule of a kind is refused.
/// Never a moved lookup whose only start is a GET or nothing; never a second instance of a schedule; never a bare loop begun by the
/// start.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "LK.S1: begins every loop the server's start begins, in a process of its own (run by name)"]
async fn every_schedule_a_moved_lookup_hangs_on_is_started() {
    use cratarr_store::{app::reach::stand_ins::Asked, app::reach::stand_ins::StandIns};
    let _state = cratarr_records::app::references::TestState::set().await;
    // Every outside ask answered here, none sent: nothing found.
    let stand_ins = StandIns::set(Arc::new(|_: &Asked| Some((404, String::new())))).await;
    let root = std::env::temp_dir().join(format!("cratarr-lk-s1-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (music, incoming, data) = (root.join("music"), root.join("incoming"), root.join("data"));
    for d in [&music, &incoming, &data] {
        std::fs::create_dir_all(d).unwrap();
    }
    let (m, i) = (music.to_string_lossy().into_owned(), incoming.to_string_lossy().into_owned());
    let kind = cratarr_base::source::cratarr::KIND.id;
    let settings = serde_json::json!({
        "version": 4,
        "music_folder": m,
        "sources": [{ "id": kind, "kind": kind, "enabled": true,
            "libraries": [{ "id": m, "kind": "main" }, { "id": i, "kind": "incoming" }], "values": { "folders": [m, i] } }],
    });
    std::fs::write(data.join("settings.json"), serde_json::to_vec_pretty(&settings).unwrap()).unwrap();
    let (app, served) = open(&data).await;
    // The boot begins no schedule (LK.0's harness 3): only the start does.
    let before: Vec<String> = cratarr_runner::runner().schedules().into_iter().map(|s| s.kind).collect();
    crate::app::start::loops(&app);
    let schedules = cratarr_runner::runner().schedules();
    use cratarr_incoming::{app::analysis_pass, app::harvest, app::track_intake};
    use cratarr_records::{app::artists, app::discogs, app::discogs_facts, app::originals, app::references};
    use cratarr_base::app::collection;
    use cratarr_playing::app::playon;
    use cratarr_requests::{app::requests, app::retention, app::soulseek, app::spotify};
    let live = [
        (references::READ_KIND, references::DUE_EVERY),
        (soulseek::ROUND, soulseek::ROUND_EVERY),
        (soulseek::FOLLOW_KIND, soulseek::FOLLOW_EVERY),
        (spotify::LOOK_KIND, spotify::LOOK),
        (retention::KIND, retention::EVERY),
        (artists::KIND, artists::EVERY),
        (originals::KIND, originals::IDLE),
        (discogs_facts::PASS_KIND, discogs::ROUND_EVERY),
        (harvest::KIND, harvest::ROUND),
        (collection::KIND, collection::EVERY),
        (analysis_pass::KIND, analysis_pass::IDLE),
        (analysis_pass::AHEAD_KIND, analysis_pass::AHEAD_EVERY),
        (playon::WATCH_KIND, playon::WATCH_EVERY),
        (crate::app::start::OFFLINE_KIND, crate::app::start::OFFLINE_EVERY),
        (crate::app::start::SYNC_KIND, std::time::Duration::from_secs(crate::app::SYNC_SECS)),
        (requests::ROUND_KIND, requests::ROUND_EVERY),
        (track_intake::KIND, track_intake::WORKER_EVERY),
        (cratarr_incoming::app::incoming::CARRY_KIND, cratarr_incoming::app::incoming::CARRY_EVERY),
    ];
    for (kind, period) in live {
        assert!(!before.contains(&kind.to_string()), "{kind}: begun by the boot, not the start");
        let s = schedules.iter().find(|s| s.kind == kind).unwrap_or_else(|| panic!("{kind} not begun by the start as a schedule: {schedules:?}"));
        assert_eq!(s.period_secs, period.as_secs(), "{kind}'s period");
    }
    // Every call of the start function is in its text; each that begins a schedule begins its kind, so it begins nothing else.
    let text = loops_text();
    for (call, kind) in crate::app::start::BEGINS {
        assert!(text.contains(call), "{call} is not begun by the server's start");
        if let Some(kind) = kind {
            assert!(schedules.iter().any(|s| s.kind == kind), "{call} begins no schedule of {kind}: {schedules:?}");
        }
    }
    // One instance of a schedule.
    let again = cratarr_runner::runner().every(cratarr_requests::app::spotify::LOOK_KIND, std::time::Duration::from_secs(1), || false, || async { None::<(String, ())> }, |_| async { anyhow::Ok(()) });
    assert!(again.is_err(), "a second schedule of a kind is refused");
    // Paused with background reading, as Activity says it (AC4): the reads of the outside world.
    let was = cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BACKGROUND, false);
    let paused: Vec<(String, bool)> = cratarr_runner::runner().schedules().into_iter().map(|s| (s.kind, s.paused)).collect();
    cratarr_store::app::switches::set_for_tests(cratarr_store::app::switches::BACKGROUND, was);
    for kind in [references::READ_KIND, spotify::LOOK_KIND, harvest::KIND, artists::KIND, originals::KIND, discogs_facts::PASS_KIND] {
        assert!(paused.iter().any(|(k, p)| k == kind && *p), "{kind} paused with background reading: {paused:?}");
    }
    // The arrival's job: the record pass finds an arrival in Incoming, and its job begins.
    let dir = incoming.join("Kite Theory").join("Untitled Shore");
    std::fs::create_dir_all(&dir).unwrap();
    for n in 1..=3 {
        std::fs::write(dir.join(format!("{n:02} Shore {n}.flac")), format!("track {n}")).unwrap();
    }
    let cat = app.library.catalogue();
    let folder = cat.folders().id_of(&incoming).expect("the Incoming folder in use");
    cat.walk_all();
    cat.pretend_read_for_tests();
    for n in 1..=3 {
        let (title, number) = (format!("Shore {n}"), n.to_string());
        cat.tag_for_tests(folder, &format!("Kite Theory/Untitled Shore/{n:02} Shore {n}.flac"), &[("album", "Untitled Shore"), ("albumartist", "Kite Theory"), ("artist", "Kite Theory"), ("title", title.as_str()), ("tracknumber", number.as_str())]);
    }
    cat.identify().unwrap();
    let s = served.clone();
    cratarr_core::run::spawn_blocking(move || s.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()))).await.unwrap().unwrap();
    let record = served.library.album_in(folder, "Kite Theory/Untitled Shore").unwrap().expect("the arrival built");
    let mut begun = false;
    for _ in 0..1000 {
        if cratarr_runner::runner().follow(cratarr_requests::app::arrival_job::KIND, &record, "").is_some() {
            begun = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(begun, "the record pass's arrival begins its job");
    drop(stand_ins);
    let _ = std::fs::remove_dir_all(&root);
}
