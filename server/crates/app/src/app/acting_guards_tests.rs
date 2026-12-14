//! A4.5 (0.19's changes): who acts is handed by name (A2), so a reader gets the account it is given, from a request or from a task
//! the request spawned, never another's. These passed when written; each guards against falling back (an account read from the task,
//! or none read as everyone).

use std::time::Duration;

use cratarr_domain::ids::AccountId;

use super::App;
use super::filter_builds_tests::fixture_app;
use cratarr_core::serve::who::{Acting, Scope};
use cratarr_store::userdata::Kind;

/// Long enough on a slow machine; reached only when a test fails.
const LONG: Duration = Duration::from_secs(60);

/// An account as its request acts.
fn acting(name: &str) -> Acting {
    Acting::Account { account: AccountId::from_raw(name), admin: false, scope: Scope::Full, home: true }
}

/// Every song of Cratarr's own library, at least two.
fn songs(app: &App) -> Vec<String> {
    let songs = app.served.as_ref().expect("Cratarr's own library").library.all_song_ids().unwrap();
    assert!(songs.len() >= 2, "the fixture library has two songs at least");
    songs
}

/// A4.5: Insights' plays and stars, asked by bob from a task his request spawned, are his: alice starred every song, bob one.
#[tokio::test]
async fn insights_from_a_spawned_task_are_the_askers() {
    let app = fixture_app("a45-insights").await;
    let ud = app.served.as_ref().unwrap().userdata.clone();
    let songs = songs(&app);
    ud.set_starred(&AccountId::from_raw("alice"), Kind::Song, &songs, true).unwrap();
    ud.set_starred(&AccountId::from_raw("bob"), Kind::Song, &songs[..1], true).unwrap();
    let favourites = |who: &'static str| {
        let app = app.clone();
        async move {
            let report = cratarr_core::run::spawn(async move { app.insights.get(None, &[], cratarr_base::app::history::Period::All, &acting(who)).await }).await.unwrap().unwrap();
            report.overview.as_ref().expect("Cratarr's own library is open").favourites
        }
    };
    let (bobs, alices) = (favourites("bob").await, favourites("alice").await);
    assert!(bobs <= 1, "bob starred one song: {bobs}");
    assert!(bobs < alices, "bob's are not alice's: {bobs} of {alices}");
}

/// A4.5: Radio's recent plays and favourites, asked by bob from a task his request spawned, are his alone.
#[tokio::test]
async fn radios_recent_and_starred_from_a_spawned_task_are_the_askers() {
    let app = fixture_app("a45-radio").await;
    let served = app.served.clone().unwrap();
    let ud = served.userdata.clone();
    let songs = songs(&app);
    let albums = served.library.albums_of(&songs).unwrap();
    let now = cratarr_store::app::moment::now_secs();
    let played = |who: &str, song: &str| ud.count_play(&AccountId::from_raw(who), (song, song), &albums[song], &[], now - 60).unwrap();
    ud.set_starred(&AccountId::from_raw("alice"), Kind::Song, &songs[..1], true).unwrap();
    played("alice", &songs[0]);
    ud.set_starred(&AccountId::from_raw("bob"), Kind::Song, &songs[1..2], true).unwrap();
    played("bob", &songs[1]);
    let (index, recent) = tokio::time::timeout(LONG, cratarr_core::run::spawn(async move { cratarr_playing::app::radio::ready(&served, &acting("bob")).await }))
        .await
        .expect("radio was ready")
        .unwrap()
        .unwrap();
    let favourites: Vec<&str> = index.songs.iter().filter(|s| s.favourite).map(|s| s.id.as_str()).collect();
    assert_eq!(favourites, [songs[1].as_str()], "bob's favourite alone");
    assert_eq!(recent.keys().collect::<Vec<_>>(), [&songs[1]], "bob's recent play alone");
}

/// A4.5: a page's events task carries its account to what it reads: bob's page is told of his players alone.
#[tokio::test]
async fn an_events_task_reads_as_its_account() {
    let app = fixture_app("a45-events").await;
    let (_den, _kitchen) = (app.play_on.connect("Den", &Acting::Cratarr).unwrap(), app.play_on.connect("Kitchen", &Acting::Cratarr).unwrap());
    app.play_on.own("Den", "bob");
    app.play_on.own("Kitchen", "alice");
    let mut told = super::events(&app, None, &acting("bob"));
    let players = tokio::time::timeout(LONG, async {
        loop {
            let m = told.recv().await.expect("the channel stays open");
            if m.name == "players" {
                return m;
            }
        }
    })
    .await
    .expect("told of its players");
    let listed: Vec<serde_json::Value> = serde_json::from_str(&players.data).unwrap();
    let names: Vec<&str> = listed.iter().filter_map(|p| p["name"].as_str()).collect();
    assert_eq!(names, ["Den"], "bob's player alone");
}
