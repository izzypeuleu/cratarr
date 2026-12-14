//! The router harness's label fixture, built once so every label test reuses it (SCENARIOS-DC1b LC6; the shape TP12's and TP13's tests
//! wrote for themselves): a record's files with its label tag, the labels a record is tied to by id, the accounts' ways in, a label's
//! entity as a viewer asks it, and the titles of its lists' rows.

use axum::http::{Method, StatusCode};
use serde_json::Value;

use crate::artists_dc3a2::ask;
use crate::credits_dc3a::{File, album, record, record_files};
use crate::whole_router::Whole;

/// A record's files in Music: `n` tracks by `artist`, its label tag `label` (several in one value are several, "Warp; Leaving").
pub(crate) fn labelled(dir: &str, title: &str, artist: &str, label: &str, n: usize) -> Vec<File> {
    record_files(dir, title, &[("albumartist", artist), ("artist", artist), ("label", label)], &vec![Vec::new(); n])
}

/// The labels the record of `dir` is tied to, by id.
pub(crate) fn ties(w: &Whole, dir: &str) -> Vec<i64> {
    w.app.library.catalogue().record_labels(record(&album(w, dir))).unwrap().into_iter().map(|(l, _)| l.id).collect()
}

/// A label's id as the routes name it.
pub(crate) fn la(n: i64) -> String {
    format!("la-{n}")
}

/// An account's way in among `accounts`' (`artists_dc3a2::accounts`): its header and its value.
pub(crate) fn way(who: &[(&'static str, (String, String))], name: &str) -> (&'static str, String) {
    let (_, (h, v)) = who.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{name}"));
    (if h == "cookie" { "cookie" } else { "authorization" }, v.clone())
}

pub(crate) fn by<'a>(w: &'a (&'static str, String)) -> (&'static str, &'a str) {
    (w.0, w.1.as_str())
}

/// The label's entity for `by`, asked with `query` (`from=search`, `without=…`).
pub(crate) async fn entity_asked(w: &Whole, by: (&str, &str), label: i64, query: &str) -> Value {
    let (status, v) = ask(w, by, Method::GET, &format!("/api/labels/{}?{query}", la(label)), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{}: {v}", la(label));
    v
}

/// The label's entity for `by`, opened from search (TP12's and TP13's tests read it so).
pub(crate) async fn entity(w: &Whole, by: (&str, &str), label: i64) -> Value {
    entity_asked(w, by, label, "from=search").await
}

/// The titles of the rows of the label's list `name` (`had`: "In your library", `not_had`).
pub(crate) fn listed(v: &Value, name: &str) -> Vec<String> {
    v["lists"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| l["name"] == name)
        .flat_map(|l| l["rows"].as_array().cloned().unwrap_or_default())
        .filter_map(|r| r["title"].as_str().map(str::to_string))
        .collect()
}
