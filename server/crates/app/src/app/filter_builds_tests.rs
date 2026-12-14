//! FB1-FB3 (0.19's changes; production's memory): the filter's builds, an account's one at a time, a newer ask from the same place
//! stopping the older at its next stage. Each test holds the first build at a stage (`Builds::hold_at_for_tests`), asks again
//! meanwhile, and reads which stages each build reached (`stages_for_tests`: the builds numbered from 0 as they began).

use std::sync::Arc;
use std::time::Duration;

use super::filter::{Filtered, Request, filter};
use super::App;
use cratarr_store::app::error::ToggleError;

/// Long enough for any of these on a slow machine; reached only when a test fails.
const LONG: Duration = Duration::from_secs(60);

/// An account as its request acts.
fn acting(name: &str) -> cratarr_core::serve::who::Acting {
    cratarr_core::serve::who::Acting::Account { account: cratarr_domain::ids::AccountId::from_raw(name), admin: false, scope: cratarr_core::serve::who::Scope::Full, home: true }
}

/// The Library's records filtered from `place`: no conditions, so every record is judged.
fn library(place: &str) -> Request {
    serde_json::from_value(serde_json::json!({ "list": { "kind": "library" }, "place": place })).unwrap()
}

/// `who`'s ask from `place`, on its own task.
fn ask(app: &Arc<App>, who: &str, place: &str) -> tokio::task::JoinHandle<Result<Filtered, ToggleError>> {
    let (app, who, r) = (Arc::clone(app), acting(who), library(place));
    tokio::spawn(async move { filter(&app, None, r, &who).await })
}

/// Its answer, within `LONG`.
async fn answer(task: tokio::task::JoinHandle<Result<Filtered, ToggleError>>) -> Result<Filtered, ToggleError> {
    tokio::time::timeout(LONG, task).await.expect("it answered").expect("its task ended")
}

/// Until `n` asks have begun: each one's place its own, the older from it stopped.
async fn begun(app: &App, n: usize) {
    let all = async {
        while app.builds.begun_for_tests() < n {
            tokio::task::yield_now().await;
        }
    };
    tokio::time::timeout(LONG, all).await.expect("the asks began");
}

/// The stages build `n` reached, and whether it went on at each.
fn stages(app: &App, n: usize) -> Vec<(&'static str, bool)> {
    app.builds.stages_for_tests().into_iter().filter(|s| s.build == n).map(|s| (s.at, s.went_on)).collect()
}

/// The app on the fixture library (`fixtures::make`: tagged files, so records every account sees), in a folder of its own, read and
/// built as a first start reads it (as the radio proof's).
pub(super) async fn fixture_app(name: &str) -> Arc<App> {
    let root = cratarr_catalogue::tags::fixtures::dir(name);
    let (music, data) = (root.join("music"), root.join("data"));
    crate::fixtures::make(&music).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    cratarr_base::folders::add_test_root(&root);
    let folder = music.to_string_lossy().into_owned();
    let own = cratarr_base::source::cratarr::KIND.id;
    let settings = serde_json::json!({
        "version": 4,
        "music_folder": folder,
        "sources": [{ "id": own, "kind": own, "enabled": true, "libraries": [{ "id": folder, "kind": "main" }], "values": { "folders": [folder] } }],
    });
    std::fs::write(data.join("settings.json"), serde_json::to_vec_pretty(&settings).unwrap()).unwrap();
    let dir = data.to_string_lossy().into_owned();
    let env = |k: &str| (k == "CRATARR_DATA_DIR").then(|| dir.clone());
    let cfg = cratarr_core::config::Config::from_lookup(env).unwrap();
    let mut saved = cratarr_store::settings::load(&data.join("settings.json"), &env).unwrap().expect("its settings");
    let served = cratarr_served::serve::Serve::open(Some(&data), saved.tag_rules.clone(), &env).unwrap();
    cratarr_store::catalogue::library_ids::convert(&data, &mut saved, &served.userdata, 0, &|_| Ok(())).unwrap();
    cratarr_store::app::switches::read_from(served.userdata.clone());
    let app = App::new(cfg, saved, cratarr_store::settings::Origin::File, Some(served.clone())).await.unwrap();
    served.attach_catalogue(app.library.catalogue());
    served.set_playlists(app.crates.clone());
    let cat = app.library.catalogue();
    tokio::task::spawn_blocking(move || {
        assert_eq!(cat.walk_all(), Vec::<String>::new());
        while cat.read_tags_batch(100).unwrap() > 0 {}
        cat.identify().unwrap();
    })
    .await
    .unwrap();
    let s = served.clone();
    tokio::task::spawn_blocking(move || s.refresh(cratarr_core::run::job::Builder::Job(cratarr_core::run::job::Job::for_tests()))).await.unwrap().unwrap();
    for (id, source) in app.library.connected_sources() {
        cratarr_store::catalogue::link_source(&app.library.catalogue(), &id, &source).await.unwrap();
    }
    app
}

/// FB1: alice's newer ask from the Library's list stops her older one, held before it read the facts. The older answers
/// superseded and never reads them; the newer answers as a lone ask does, reading them once.
#[tokio::test]
async fn a_newer_filter_ask_cancels_the_older_of_its_account() {
    let app = fixture_app("fb1-newer").await;
    let before = app.crates.facts_reads_for_tests();
    let lone = answer(ask(&app, "alice", "alone")).await.expect("a lone ask's answer");
    assert!(lone.total > 0, "the fixture library has records");
    let per_ask = app.crates.facts_reads_for_tests() - before;
    let hold = app.builds.hold_at_for_tests("library");
    let before = app.crates.facts_reads_for_tests();
    let older = ask(&app, "alice", "list");
    tokio::time::timeout(LONG, hold.reached()).await.expect("the older reached the library");
    let newer = ask(&app, "alice", "list");
    begun(&app, 3).await;
    hold.release();
    let older = answer(older).await;
    assert!(matches!(older, Err(ToggleError::Superseded)), "the older answers superseded, not {:?}", older.map(|f| f.total));
    let newer = answer(newer).await.expect("the newer's answer");
    assert_eq!((newer.passed, newer.total), (lone.passed, lone.total), "the newer answers as a lone ask");
    assert_eq!(app.crates.facts_reads_for_tests() - before, per_ask, "the facts read for the newer alone");
    assert_eq!(stages(&app, 1), [("turn", true), ("library", false)], "the older stopped where it waited, before the facts");
}

/// FB1.2: alice's ask from the Filter sheet stops none of hers from the list; it waits its turn, and builds once the list's ended.
#[tokio::test]
async fn an_accounts_asks_from_two_places_take_turns() {
    let app = fixture_app("fb1-turns").await;
    let hold = app.builds.hold_at_for_tests("library");
    let list = ask(&app, "alice", "list");
    tokio::time::timeout(LONG, hold.reached()).await.expect("the list's reached the library");
    let sheet = ask(&app, "alice", "sheet");
    begun(&app, 2).await;
    for _ in 0..200 {
        tokio::task::yield_now().await;
    }
    assert!(stages(&app, 1).is_empty(), "the sheet's waits its turn while the list's builds");
    hold.release();
    answer(list).await.expect("the list's answer: not stopped by another place's");
    answer(sheet).await.expect("the sheet's answer");
    let log = app.builds.stages_for_tests();
    let list_ended = log.iter().rposition(|s| s.build == 0).unwrap();
    let sheet_began = log.iter().position(|s| s.build == 1).unwrap();
    assert!(list_ended < sheet_began, "one build at a time: {log:?}");
}

/// FB2: bob's ask from the same place, while alice's waits, neither waits for hers nor stops it.
#[tokio::test]
async fn one_accounts_filter_never_cancels_anothers() {
    let app = fixture_app("fb2-accounts").await;
    let hold = app.builds.hold_at_for_tests("library");
    let alices = ask(&app, "alice", "list");
    tokio::time::timeout(LONG, hold.reached()).await.expect("alice's reached the library");
    let bobs = answer(ask(&app, "bob", "list")).await.expect("bob's answers while alice's waits");
    assert!(bobs.total > 0, "bob's judged the records");
    hold.release();
    answer(alices).await.expect("alice's answers too");
    assert!(stages(&app, 0).iter().all(|(_, on)| *on), "alice's went on at every stage: {:?}", stages(&app, 0));
}

/// FB3: a build stopped while it judges on the blocking pool ends at its next look at its stop: no axes counted, no answer.
#[tokio::test]
async fn a_cancelled_filters_blocking_work_stops_at_its_next_stage() {
    let app = fixture_app("fb3-blocking").await;
    let hold = app.builds.hold_at_for_tests("judged");
    let older = ask(&app, "alice", "list");
    tokio::time::timeout(LONG, hold.reached()).await.expect("the older is judging");
    let newer = ask(&app, "alice", "list");
    begun(&app, 2).await;
    hold.release();
    let older = answer(older).await;
    assert!(matches!(older, Err(ToggleError::Superseded)), "the older answers superseded, not {:?}", older.map(|f| f.total));
    answer(newer).await.expect("the newer's answer");
    let reached = stages(&app, 0);
    assert_eq!(reached.last(), Some(&("judged", false)), "stopped inside its blocking work: {reached:?}");
    assert!(!reached.iter().any(|(at, _)| *at == "axes"), "never counted its axes");
}
