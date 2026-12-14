//! Lane E's run 4: HS01's leftovers through the whole router. GEN.23 (IS.2): a hand genre list is final, so the record's own page
//! shows it the moment it is saved.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::artists_dc3a2::{accounts, ask, by_id};
use crate::credits_dc3a::{album, plant, view};
use crate::whole_router::Whole;

/// IS.2's second Then and GEN.23 (a hand list is final; HS01 run 3's "Not done"): Bare Room has no genre; root's Edit saves
/// Electronic at its Genres step (`PUT /api/albums/overrides`). At once, before any later rebuild of the words store, the record's
/// own page reads it: its entity's Go to is Electronic's. Never a page still showing no genre after the save's answer. (The album
/// view's genres read the same rule, `record::genres_now`; its read needs the running server's library, so the domain's table pins
/// it.) Red first: the page reads the genres of the last words build.
#[tokio::test]
#[ignore = "0.22: a hand genre at once on the record page moved there by the runway re-cut (the owner, 2026-11-26 09:10); red until that run"]
async fn a_hand_genre_shows_at_once_on_the_records_page() {
    let w = Whole::open_own("e4-gen-23").await;
    let who = accounts(&w);
    let root = (who[0].1.0.as_str(), who[0].1.1.as_str());
    plant(&w, &by_id("Archive Unit/Bare Room", "Bare Room", "Archive Unit", None, 2));
    let bare = album(&w, "Archive Unit/Bare Room");
    let go = |e: &Value| -> Vec<String> { e["links"].as_array().into_iter().flatten().filter(|l| l["name"] == "go_genre").filter_map(|l| l["href"].as_str().map(str::to_string)).collect() };
    assert_eq!(go(&view(&w, root, &bare).await), Vec::<String>::new(), "Given: no genre");
    let (status, set) = ask(&w, root, Method::PUT, "/api/albums/overrides", json!({ "albums": [bare], "set": { "genres": ["Electronic"] } })).await;
    assert_eq!(status, StatusCode::OK, "{set}");
    assert_eq!(go(&view(&w, root, &bare).await), ["crate:genre:Electronic"], "the hand's genre, at once");
}
