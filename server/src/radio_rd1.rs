//! SCENARIOS-RD1 RD1.5 through the router: Radio's empty answer says why (`rules::radio::nothing_why`), as data.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::artists_dc3a2::{accounts, ask, by_id};
use crate::artists_dc3a3::songs_in;
use crate::credits_dc3a::plant;
use crate::whole_router::Whole;

/// Kite Theory's only record, two tracks, both in the queue; Radio by artist from the first: nothing, because all of it is queued.
/// A third asks nothing excluded and gets the other track, with no why. Red first: the answer has no why.
#[tokio::test]
async fn an_empty_radio_answer_says_why() {
    let w = Whole::open_own_with_data("rd1-why").await;
    let who = accounts(&w);
    let root = (who[0].1.0.as_str(), who[0].1.1.as_str());
    plant(&w, &by_id("Kite Theory/Undertow", "Undertow", "Kite Theory", None, 2));
    let songs = songs_in(&w, &["Kite Theory/Undertow"]);
    assert_eq!(songs.len(), 2, "the fixture: two tracks");
    let radio = |exclude: &[String]| json!({ "mode": "radio", "by": "artist", "count": 1, "seed": [songs[0]], "last": songs[0], "exclude": exclude });
    let (status, v) = ask(&w, root, Method::POST, "/api/radio/next", radio(&songs)).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!((v["tracks"].clone(), v["why"].clone()), (json!([]), json!("all_queued")), "{v}");
    let (status, v) = ask(&w, root, Method::POST, "/api/radio/next", radio(&songs[..1])).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["tracks"].as_array().map(Vec::len), Some(1), "{v}");
    assert_eq!(v["why"], Value::Null, "tracks found: no why");
}
