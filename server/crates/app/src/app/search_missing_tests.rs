//! 0.18.1, the production stall of 2026-12-02: the first searches after a start, at once, each made search's missing albums
//! (`missing_everywhere`) inside itself; each making held one of the catalogue's two readers for six minutes, and every read waited
//! (the player states, health, Play On). Now one making at a time: a search that finds it being made answers at once, without it.

use std::sync::Arc;
use std::time::Duration;

use super::App;
use cratarr_search::app::search;

/// An app with a server (search's missing albums are Cratarr's own library's), its catalogue fresh: nothing made or kept yet. The
/// copies' fixture with it, kept for as long as the test runs.
async fn served_app(tag: &str) -> (super::every_copy::Copies, Arc<App>) {
    let c = super::every_copy::two_copies(tag, false);
    let d = cratarr_catalogue::tags::fixtures::dir(&format!("{tag}-app"));
    std::fs::create_dir_all(d.join(cratarr_store::playlists::PLAYLIST_DIR)).unwrap();
    let cfg = cratarr_core::config::Config::from_lookup(|_| None).unwrap();
    let saved = cratarr_store::settings::Saved { music_folder: Some(d.to_string_lossy().into_owned()), ..Default::default() };
    let app = App::new(cfg, saved, cratarr_store::settings::Origin::Env, Some(c.serve.clone())).await.unwrap();
    (c, app)
}

fn missing() -> Vec<String> {
    vec!["missing".to_string()]
}

/// Eight searches at once on a fresh start make the missing albums once: the first makes them (held here inside its making), the
/// seven others answer while it is held, without them, and make none; once made, they are kept, and the next search serves them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn searches_at_once_after_a_start_make_the_missing_albums_once_and_never_wait_on_it() {
    let (_copies, app) = served_app("missing-once").await;
    let cat = app.library.catalogue();
    let release = cat.hold_missing_for_tests();
    let first = {
        let app = app.clone();
        tokio::spawn(async move { search::search(&app, "harbour", &missing(), 10, 0, &[], &cratarr_core::serve::who::Acting::Cratarr).await })
    };
    tokio::time::timeout(Duration::from_secs(60), async {
        while cat.missing_makings_for_tests() == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the first search began making the missing albums");
    let mut others = Vec::new();
    for i in 0..7 {
        let app = app.clone();
        others.push(tokio::spawn(async move { search::search(&app, &format!("harbour {i}"), &missing(), 10, 0, &[], &cratarr_core::serve::who::Acting::Cratarr).await }));
    }
    for other in others {
        tokio::time::timeout(Duration::from_secs(60), other)
            .await
            .expect("a search while the missing albums are made answers at once, never waiting on the making")
            .unwrap()
            .unwrap();
    }
    assert_eq!(cat.missing_makings_for_tests(), 1, "eight searches at once: one making, not one each");
    release.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(60), first).await.expect("the first search ends once let go").unwrap().unwrap();
    search::search(&app, "harbour", &missing(), 10, 0, &[], &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    assert_eq!(cat.missing_makings_for_tests(), 1, "made once and kept: the next search serves them");
}

/// Made once after a start, before any search (`warm_missing`, which the start calls once the first pass has read the files): the
/// first search finds them kept, and makes none.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_missing_albums_are_made_after_a_start_before_any_search() {
    let (_copies, app) = served_app("missing-warm").await;
    let cat = app.library.catalogue();
    search::warm_missing(&*app).await;
    assert_eq!(cat.missing_makings_for_tests(), 1, "made after the start, without a search");
    search::search(&app, "harbour", &missing(), 10, 0, &[], &cratarr_core::serve::who::Acting::Cratarr).await.unwrap();
    assert_eq!(cat.missing_makings_for_tests(), 1, "the first search finds them kept");
}
