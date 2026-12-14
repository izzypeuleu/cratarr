//! SCENARIOS-SR RS15 through the router `main` serves: several ticked records' actions in one ask (`POST /api/records/several
//! {ids}`), each record's copies' actions (its Library and Arrival sections: Move to, Save to, Add to, Replace in, Delete, Cancel
//! conversion) exactly as its own answer (`GET /api/records/{id}?from=library`) gives them to the same viewer; an id that names no
//! record left out; more than 500 ids refused with words. The world of entities_dc1b: MUSIC (main) and IN (Incoming); Night Ferry
//! in both, Signal in IN alone, Two Rooms in MUSIC alone. Red first: no route.

use axum::body::Body;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::entities_dc1b::world;
use crate::whole_router::Whole;

async fn send(w: &Whole, cookie: &str, method: Method, path: &str, body: Value) -> (StatusCode, Value) {
    let body = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
    w.send(("cookie", cookie), method, path, body).await
}

/// A record's copies' actions in an answer: its Library and Arrival sections'.
fn copies_actions(actions: &Value) -> Vec<Value> {
    actions.as_array().into_iter().flatten().filter(|a| matches!(a["section"].as_str(), Some("library" | "arrival"))).cloned().collect()
}

/// The served record of `dir` in `folder`'s library.
fn record_in(w: &Whole, folder: &std::path::Path, dir: &str) -> String {
    let id = w.app.library.catalogue().folders().id_of(folder).expect("its folder");
    w.served.library.album_in(id, dir).unwrap().unwrap_or_else(|| panic!("{dir} built"))
}

/// RS15. Given Signal (IN alone), Two Rooms (MUSIC alone) and Night Ferry (both), and an id of no record; When root and bob each ask
/// for the four at once; Then each known record once, in the order asked, with its title and its copies' actions equal to its own
/// answer's for that viewer (root's offering Add to for Signal; bob's what his rights give), the unknown one left out; 501 ids
/// refused with words, 500 taken.
#[tokio::test]
async fn several_records_get_each_ones_own_copies_actions() {
    let world = world("sr-rs15", &[]).await;
    let w = &world.w;
    let (music, inc) = (w.dir().to_path_buf(), w.incoming_dir());
    let signal = record_in(w, &inc, "Glass Harbour/Signal");
    let two = record_in(w, &music, "Kite Theory/Two Rooms");
    let night = record_in(w, &music, "Glass Harbour/Night Ferry");
    let ids = [signal.clone(), two.clone(), night.clone(), "al-999999".to_string()];
    let (root, bob) = (w.session("me"), w.session("bob"));
    for (who, cookie) in [("root", &root), ("bob", &bob)] {
        let (status, v) = send(w, cookie, Method::POST, "/api/records/several", json!({ "ids": ids })).await;
        assert_eq!(status, StatusCode::OK, "{who}: {v}");
        let records = v["records"].as_array().unwrap_or_else(|| panic!("{who}: records: {v}"));
        let got: Vec<&str> = records.iter().map(|r| r["id"].as_str().unwrap_or_default()).collect();
        assert_eq!(got, [signal.as_str(), two.as_str(), night.as_str()], "{who}: each known one, in the order asked");
        for r in records {
            let id = r["id"].as_str().unwrap();
            let (status, own) = send(w, cookie, Method::GET, &format!("/api/records/{id}?from=library"), Value::Null).await;
            assert_eq!(status, StatusCode::OK, "{who} {id}: {own}");
            assert_eq!(r["title"], own["properties"]["title"]["value"], "{who} {id}: its title");
            assert_eq!(copies_actions(&r["actions"]), copies_actions(&own["actions"]), "{who} {id}: its own answer's copies' actions");
            assert_eq!(r["actions"].as_array().map(Vec::len), Some(copies_actions(&r["actions"]).len()), "{who} {id}: its copies' alone");
        }
        if who == "root" {
            let names: Vec<&str> = records[0]["actions"].as_array().unwrap().iter().filter_map(|a| a["name"].as_str()).collect();
            assert!(names.contains(&"add_to"), "root may add Signal into MUSIC: {names:?}");
        }
    }
    let many: Vec<String> = (1..=501).map(|n| format!("al-{n}")).collect();
    let (status, v) = send(w, &root, Method::POST, "/api/records/several", json!({ "ids": many })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{v}");
    assert!(v["error"].as_str().is_some_and(|e| !e.is_empty()), "with words: {v}");
    let (status, v) = send(w, &root, Method::POST, "/api/records/several", json!({ "ids": &many[..500] })).await;
    assert_eq!(status, StatusCode::OK, "500 taken: {v}");
}
