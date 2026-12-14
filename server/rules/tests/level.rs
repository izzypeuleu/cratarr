//! Levelling against the players' one table (shared/rules.json's `level`, SCENARIOS-TP18's hand tables), as the app's and the
//! page's tests check theirs.

use cratarr_rules::level::{self, Downs, Neighbour, Unknown};
use serde_json::Value;

fn table() -> Value {
    let r: Value = serde_json::from_str(include_str!("../../../shared/rules.json")).unwrap();
    r["level"].clone()
}

#[test]
fn the_constants_are_the_tables() {
    let t = table();
    assert_eq!(t["unknown_db"].as_f64(), Some(level::UNKNOWN_DB));
    assert_eq!(t["switch_ms"].as_u64(), Some(u64::from(level::SWITCH_MS)));
}

/// L1–L11: the level a track plays at, decided at its start.
#[test]
fn a_tracks_level_is_the_tables() {
    for c in table()["level"].as_array().unwrap() {
        let row = c["row"].as_str().unwrap();
        let unknown = match c["unknown"].as_str().unwrap() {
            "typical" => Unknown::Typical,
            "untouched" => Unknown::Untouched,
            u => panic!("{row}: unknown choice {u}"),
        };
        let d = Downs { track: c["track"].as_f64(), album: c["album"].as_f64() };
        let l = level::level(d, c["album_wise"].as_bool().unwrap(), unknown);
        assert!((l.factor - c["factor"].as_f64().unwrap()).abs() < 1e-9, "{row}: factor {} vs {}", l.factor, c["factor"]);
        assert!(l.factor <= 1.0, "{row}: never above 1");
        assert_eq!(l.shown_db, c["shown_db"].as_f64().unwrap(), "{row}: shown dB");
        assert_eq!(l.known, c["known"].as_bool().unwrap(), "{row}: known");
    }
}

/// T1–T6: the dB the server's answer says a track is turned down by.
#[test]
fn turned_down_is_the_tables() {
    for c in table()["turned_down"].as_array().unwrap() {
        let row = c["row"].as_str().unwrap();
        assert_eq!(level::turned_down(c["gain"].as_f64(), c["peak"].as_f64()), c["down"].as_f64(), "{row}");
    }
}

/// A1–A6: whether an album plays in its own order.
#[test]
fn album_wise_is_the_tables() {
    fn nb(v: &Value) -> Option<Neighbour<'_>> {
        (!v.is_null()).then(|| Neighbour { album: v["album"].as_str(), lane: v["lane"].as_bool().unwrap() })
    }
    for c in table()["album_wise"].as_array().unwrap() {
        let row = c["row"].as_str().unwrap();
        let got = level::album_wise(c["album"].as_str(), nb(&c["prev"]), nb(&c["next"]), c["shuffled"].as_bool().unwrap());
        assert_eq!(got, c["in_order"].as_bool().unwrap(), "{row}");
    }
}
