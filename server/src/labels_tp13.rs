//! TP13, DC3b.2 (lane D's D1 report, "What remains"; SCENARIOS-DC3 LBL.2, LBL.1's sections, DEL.5), through the whole router (TS
//! item 5's in-process harness): the label's sheet offers what `decide()` answers, Out everywhere and Take back among them (LBL.7);
//! Start radio and Autoplay from a label stay inside its records (`Within::Label`, L6); the label's two sections are the one record
//! list (LISTS), each row in the record row's shape.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use cratarr_playing::app::radio::AsCollection;
use crate::artists_dc3a2::{accounts, ask};
use crate::artists_dc3a3::songs_in;
use crate::credits_dc3a::{File, plant};
use crate::labels_fixture::{by, entity, la, labelled, ties, way};
use crate::whole_router::Whole;

/// The names of the actions an entity offers.
fn offered(v: &Value) -> Vec<String> {
    v["actions"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str().map(str::to_string)).collect()
}

/// LBL.7's records: `al-331` (files "Warp"), `al-332` (files "Warp Records"), `al-391` (files "Warp; Leaving Records") and `al-303`
/// (files "Ninja Tune").
const WARP: [&str; 3] = ["Aphex Twin/SAW", "AFX/Analord", "Boards of Canada/Geogaddi"];
const NINJA: &str = "Bonobo/Black Sands";

fn files() -> Vec<File> {
    [
        labelled(WARP[0], "Selected Ambient Works 85-92", "Aphex Twin", "Warp", 2),
        labelled(WARP[1], "Analord 10", "AFX", "Warp Records", 2),
        labelled(WARP[2], "Geogaddi", "Boards of Canada", "Warp; Leaving Records", 2),
        labelled(NINJA, "Black Sands", "Bonobo", "Ninja Tune", 2),
    ]
    .concat()
}

/// SCENARIOS-DC3 LBL.2 (OQ-DC3-2 (b)), with LBL.7: the label's sheet is decided by the server, its actions what `decide()` answers. bob
/// (any signed-in account) is offered Start radio and Out everywhere; once Warp is out for him, Take back in its place; the reading
/// key neither, nor Start radio (a key that only reads changes no queue). Never a heart or an Out row offered to the reading key.
/// Red first: no Start radio, Out everywhere or Take back on the sheet.
#[tokio::test]
async fn the_label_sheet_offers_out_take_back_and_start_radio() {
    let w = Whole::open_own("tp13-lbl-2").await;
    let who = accounts(&w);
    let (bob, key) = (way(&who, "bob"), way(&who, "key"));
    plant(&w, &files());
    let warp = ties(&w, WARP[0])[0];
    let sheet = offered(&entity(&w, by(&bob), warp).await);
    for name in ["play", "shuffle", "add_to_queue", "start_radio", "add_to_playlist", "favourite", "out_everywhere"] {
        assert!(sheet.contains(&name.to_string()), "bob: {name} on the sheet: {sheet:?}");
    }
    assert!(!sheet.contains(&"take_back".to_string()), "bob: not out yet, no Take back: {sheet:?}");
    let (status, v) = ask(&w, by(&bob), Method::PUT, &format!("/api/me/excluded-labels/{}", la(warp)), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "Given: bob puts Warp out: {v}");
    let sheet = offered(&entity(&w, by(&bob), warp).await);
    assert!(sheet.contains(&"take_back".to_string()) && !sheet.contains(&"out_everywhere".to_string()), "bob: out, Take back in its place: {sheet:?}");
    let keys = offered(&entity(&w, by(&key), warp).await);
    for never in ["favourite", "out_everywhere", "take_back", "start_radio", "add_to_playlist"] {
        assert!(!keys.contains(&never.to_string()), "the reading key: never {never}: {keys:?}");
    }
    assert!(keys.contains(&"play".to_string()), "the reading key still plays: {keys:?}");
}

/// SCENARIOS-DC3 LBL.2 (L6): Start radio and Autoplay from a label play the label's records, and only them: `within` names the label by
/// its id (`{ kind: "label", id: "la-<n>" }`), and what it stays inside is every track of a record tied to it, by any of its labels
/// (`al-391`, tied to Leaving Records too); `al-303` (Ninja Tune's) never; a label's name never stands for its id. Red first: no
/// `Within::Label` (the radio refuses the kind).
#[tokio::test]
async fn start_radio_from_a_label_plays_its_records() {
    let w = Whole::open_own("tp13-within-label").await;
    let _ = accounts(&w);
    plant(&w, &files());
    let warp = ties(&w, WARP[0])[0];
    let warped = songs_in(&w, &WARP);
    let asked = |within: Value| serde_json::from_value::<cratarr_playing::app::radio::NextRequest>(json!({ "mode": "radio", "within": within }));
    let req = asked(json!({ "kind": "label", "id": la(warp) })).expect("a radio within a label, by its id");
    let within = req.within.expect("within the label").collection();
    let mut inside = cratarr_playing::app::play::own_songs_with(&*w.app, &within, Some("bob"), &cratarr_core::serve::who::Acting::Cratarr).await.expect("its tracks");
    inside.sort();
    assert_eq!(inside, warped, "every track of a record tied to Warp, by any of its labels; none of Ninja Tune's");
    let by_name = asked(json!({ "kind": "label", "id": "Warp" })).expect("asked").within.expect("within").collection();
    let named = cratarr_playing::app::play::own_songs_with(&*w.app, &by_name, Some("bob"), &cratarr_core::serve::who::Acting::Cratarr).await;
    assert!(named.as_ref().is_ok_and(Vec::is_empty) || named.is_err(), "never by a label's name: {named:?}");
}

/// SCENARIOS-DC3 LBL.1's sections, DEL.5 (SB25), LISTS: the label's "In your library" and "Not in your library" are the one record
/// list, at its place in the lists' table (`label`, kind `record`: its filter, orders and views, shared/lists.json), each row in the
/// record row's shape: its record by `id` (`al-<n>`, where it has one), `title`, `credit`, `type`, `year`, `cover`, with the label's
/// own `catno`. Never a label's own row shape beside the record list's. Red first: the rows are `LabelEntry`'s (`record`, `artist`,
/// `kind`), the sections name no place.
#[tokio::test]
async fn a_labels_sections_are_the_one_record_list() {
    let w = Whole::open_own("tp13-lists").await;
    let who = accounts(&w);
    let bob = way(&who, "bob");
    plant(&w, &files());
    let warp = ties(&w, WARP[0])[0];
    let v = entity(&w, by(&bob), warp).await;
    let lists = v["lists"].as_array().cloned().unwrap_or_default();
    assert_eq!(lists.iter().map(|l| l["name"].as_str().unwrap_or_default()).collect::<Vec<_>>(), ["had", "not_had"], "{v}");
    for l in &lists {
        assert_eq!((l["place"].as_str(), l["kind"].as_str()), (Some("label"), Some("record")), "{}: the one record list's place: {l}", l["name"]);
    }
    let had = lists[0]["rows"].as_array().cloned().unwrap_or_default();
    assert_eq!(had.len(), 3, "Warp's three records, had: {v}");
    for row in &had {
        let id = row["id"].as_str().unwrap_or_default();
        assert!(id.starts_with("al-"), "a had row names its record by id: {row}");
        assert!(row["credit"].is_string() && row["title"].is_string(), "the record row's title and credit: {row}");
        for old in ["record", "artist", "kind"] {
            assert!(row.get(old).is_none(), "no label row of its own: {old} in {row}");
        }
    }
    let mut credits: Vec<&str> = had.iter().filter_map(|r| r["credit"].as_str()).collect();
    credits.sort_unstable();
    assert_eq!(credits, ["AFX", "Aphex Twin", "Boards of Canada"], "{v}");
}
