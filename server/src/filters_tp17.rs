//! TP17, SCENARIOS-DC1b UG1: 0.17's stored filters reach 0.18's places at the step, through the whole router's app: the part
//! `filters` (`app::core::upgrade`), by the rules' one rule (`lists::filters_018`) the 0.18 page reads a device's copy by too.

use cratarr_domain::ids::AccountId;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::app::core::upgrade;
use crate::artists_dc3a2::accounts;
use crate::artists_dc3a3::step;
use crate::artists_upg::stores;
use crate::whole_router::Whole;
use cratarr_rules::{crates::Condition, crates::Value as Cv};

fn condition(axis: &str, values: &[&str]) -> Value {
    serde_json::to_value(Condition::new(axis, false, Cv::AnyOf { values: values.iter().map(|v| v.to_string()).collect() })).unwrap()
}

/// UG1: alice's 0.17 `filters` (the Library with Type rows from the picker, a condition naming album ids and Favourites only and
/// Available offline on; the Playlists page with Mine only; a playlist with Unplayed only; Discover leaving out Monitored and
/// Artists you have; Spotify leaving out In the library and Partly here; a stale `crate` key), bob's with a stale `crate` too, and
/// alice's pins. When 0.18's step runs: each choice lands under its place's key by its key, the conditions as written (the pin),
/// the stale keys dropped and named in the part's report and nothing else; each changed row changed now, so a device's copy from
/// before never wins the 0.17 keys back; every other preference untouched; the part marked, run once. Never a filter set on the
/// Library narrowing another place. Red first: the rows as 0.17 left them, nothing named.
#[tokio::test]
async fn the_017_filters_reach_018s_kinds() {
    let w = Whole::open_own_with_data("tp17-ug1").await;
    let stand_ins = cratarr_store::app::reach::stand_ins::StandIns::set(Arc::new(|_: &cratarr_store::app::reach::stand_ins::Asked| None)).await;
    accounts(&w);
    let ud = &w.served.userdata;
    let (types, records) = (condition("type", &["album", "ep"]), condition("album", &["al-12", "al-14"]));
    let alices = json!({
        "library": { "conditions": [types, records], "on": ["favourites", "here"] },
        "playlists": { "conditions": [], "on": ["mine"] },
        "playlist": { "conditions": [], "on": ["unplayed"] },
        "discover": { "conditions": [], "on": ["no-monitored", "no-library-artists"] },
        "spotify": { "conditions": [], "on": ["no-in", "no-partly"] },
        "crate": { "conditions": [types], "on": [] },
    });
    ud.set_preference(&AccountId::from_raw("alice"), "filters", &alices, 1_000).unwrap();
    ud.set_preference(&AccountId::from_raw("bob"), "filters", &json!({ "library": { "conditions": [], "on": ["unplayed"] }, "crate": { "conditions": [], "on": [] } }), 1_000).unwrap();
    let pins = json!(["pl-1", "like:ar-3"]);
    ud.set_preference(&AccountId::from_raw("alice"), "pinned", &pins, 1_500).unwrap();
    step(&w);
    let report = stores(&w).await.expect("the step's parts");
    let kept = |who: &str| ud.preferences(&AccountId::from_raw(who) /* I2: server next */).unwrap();
    let filters = kept("alice")["filters"].clone();
    let places: Vec<&str> = filters.value.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(places, ["discover", "library", "playlist", "playlists", "spotify"], "each on its place, the stale crate gone: {}", filters.value);
    let on = |place: &str| filters.value[place]["on"].clone();
    assert_eq!(on("library"), json!(["favourites", "here"]), "the Library's by their keys");
    assert_eq!(filters.value["library"]["conditions"], json!([types, records]), "the conditions as written (move_filters' pin)");
    assert_eq!((on("playlists"), on("playlist")), (json!(["mine"]), json!(["unplayed"])));
    assert_eq!(on("discover"), json!(["no-monitored", "no-library-artists"]), "Discover's keys as kept (LK4's words, not its keys)");
    assert_eq!(on("spotify"), json!(["no-in", "no-partly"]));
    assert!(["artist_records", "label", "artist_tracks", "album", "crate"].iter().all(|p| filters.value.get(*p).is_none()), "the Library's never another place's");
    assert_eq!(kept("bob")["filters"].value, json!({ "library": { "conditions": [], "on": ["unplayed"] } }), "bob's too");
    assert_eq!(report["filters"], json!({ "dropped": [{ "key": "crate", "account": "alice" }, { "key": "crate", "account": "bob" }] }), "the stale keys named, nothing else");
    assert!(filters.changed > 1_000, "changed now: {}", filters.changed);
    assert_eq!((kept("alice")["pinned"].value.clone(), kept("alice")["pinned"].changed), (pins, 1_500), "every other preference untouched");
    // A device's copy from before the step never wins the 0.17 keys back: the latest change wins.
    ud.set_preference(&AccountId::from_raw("alice"), "filters", &alices, 2_000).unwrap();
    assert_eq!(kept("alice")["filters"].value, filters.value, "the step's change is the later");
    // Once: marked, and a second run passes over it.
    assert!(ud.migration_part(upgrade::FILTERS).unwrap().is_some(), "its mark");
    assert!(stores(&w).await.is_none(), "run once");
    assert!(stand_ins.asked().is_empty(), "no service asked");
}
