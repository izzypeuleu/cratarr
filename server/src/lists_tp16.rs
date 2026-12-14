//! TP16, SCENARIOS-DC1b LK4's server doors, through the whole router: Discover's answer, the Crates list and (in requests' spotify
//! module) Spotify's lists leave out by the one engine (`lists::judge`, `lists::leaves_out`) what the page left out alone after the
//! answer (W/Discover.svelte:130-136, W/Crates.svelte:48-49, L/spotify.svelte.ts:29-34). The switches on come as `switch` (repeated,
//! as `without`); a key the door's kind has not is refused in words. None on: the answer as before.

use cratarr_domain::ids::AccountId;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::artists_dc3a2::{accounts, ask};
use crate::whole_router::Whole;

fn cookie<'a>(who: &'a [(&'static str, (String, String))], name: &str) -> (&'static str, &'a str) {
    let (_, (_, v)) = who.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{name}"));
    ("cookie", v.as_str())
}

/// A Discover card as a look keeps it.
fn suggestion(key: &str, artist: &str, new_artist: bool, sources: &[&str]) -> Value {
    json!({
        "key": key, "album": format!("{key} album"), "artist": artist, "artist_key": artist.to_lowercase(), "year": 2001,
        "release_group": null, "cover": null, "links": [], "new_artist": new_artist, "why": ["because"], "sources": sources,
    })
}

/// The keys of the cards Discover answers `by`, with `query` after `/api/discover`.
async fn cards(w: &Whole, by: (&str, &str), query: &str) -> (StatusCode, Vec<String>, Value) {
    let (status, v) = ask(w, by, Method::GET, &format!("/api/discover{query}"), Value::Null).await;
    let keys = v["found"]["albums"].as_array().into_iter().flatten().filter_map(|c| c["key"].as_str().map(str::to_string)).collect();
    (status, keys, v)
}

/// LK4, Discover's door: alice's last look holds a card of an artist her library has (suggested by ListenBrainz alone), one new to it
/// suggested by ListenBrainz and Last.fm, and one new suggested by ListenBrainz alone. With "In your library" left out, Discover's
/// answer leaves out the first; with ListenBrainz left out, what only ListenBrainz suggested; none on, all three; a Spotify key
/// refused. Red first: the server answers every card whatever the switches (the page left them out alone).
#[tokio::test]
async fn discovers_answer_leaves_out_by_the_engine() {
    let w = Whole::open_own("tp16-lk4-discover").await;
    let who = accounts(&w);
    let alice = cookie(&who, "alice");
    let found = json!({
        "at": cratarr_store::app::moment::now_secs(),
        "albums": [suggestion("had", "Kelpe", false, &["ListenBrainz"]), suggestion("both", "Fresh", true, &["ListenBrainz", "Last.fm"]), suggestion("lb", "Newer", true, &["ListenBrainz"])],
        "notes": [],
    });
    w.served.userdata.set_discover_found(&AccountId::from_raw("alice"), cratarr_store::app::moment::now_secs(), &found.to_string()).unwrap();
    let (status, all, v) = cards(&w, alice, "").await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(all, ["had", "both", "lb"], "Given: none on, every card");
    let (status, keys, v) = cards(&w, alice, "?switch=no-library-artists").await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(keys, ["both", "lb"], "In your library left out: the card of an artist the library has leaves");
    let (_, keys, _) = cards(&w, alice, "?switch=no-source%3AListenBrainz").await;
    assert_eq!(keys, ["both"], "ListenBrainz left out: what it alone suggested leaves, what Last.fm suggested too stays");
    let (_, keys, _) = cards(&w, alice, "?switch=no-source%3AListenBrainz&switch=no-source%3ALast.fm").await;
    assert!(keys.is_empty(), "both left out: {keys:?}");
    let (status, _, v) = cards(&w, alice, "?switch=no-in").await;
    assert!(status.is_client_error() && v["error"].as_str().is_some_and(|e| e.contains("no-in")), "a Spotify key on Discover, refused in words: {status} {v}");
}

/// The crates alice's Crates page lists, (id, built in), with `query` after `/api/crates?source=cratarr`.
async fn crates(w: &Whole, by: (&str, &str), query: &str) -> (StatusCode, Vec<(String, bool)>, Value) {
    let (status, v) = ask(w, by, Method::GET, &format!("/api/crates?source=cratarr{query}"), Value::Null).await;
    let list = v.as_array().into_iter().flatten().map(|c| (c["id"].as_str().unwrap_or_default().to_string(), c["permanent"].as_bool().unwrap_or_default())).collect();
    (status, list, v)
}

/// LK4, the Crates page's door: Hide built-in crates. alice made "Mine"; the list holds the built-in crates beside it. With the switch
/// on, the server lists her own alone; off, both; a Discover key refused. Red first: the server lists the built-in crates whatever the
/// switch (the page hid them alone).
#[tokio::test]
async fn the_crates_list_hides_built_in_crates_by_the_engine() {
    let w = Whole::open_own("tp16-lk4-crates").await;
    let who = accounts(&w);
    let alice = cookie(&who, "alice");
    let (status, made) = ask(&w, alice, Method::POST, "/api/crates", json!({ "name": "Mine", "conditions": [] })).await;
    assert!(status.is_success(), "{made}");
    let mine = made["id"].as_str().unwrap_or_default().to_string();
    let (status, all, v) = crates(&w, alice, "").await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert!(all.iter().any(|(_, built_in)| *built_in) && all.iter().any(|(id, b)| *id == mine && !b), "Given: built-in crates beside hers: {all:?}");
    let (status, hidden, v) = crates(&w, alice, "&switch=no-built-in").await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(hidden, [(mine, false)], "Hide built-in crates: her own alone");
    let (status, _, v) = crates(&w, alice, "&switch=no-monitored").await;
    assert!(status.is_client_error() && v["error"].as_str().is_some_and(|e| e.contains("no-monitored")), "a Discover key on the Crates list, refused in words: {status} {v}");
}
