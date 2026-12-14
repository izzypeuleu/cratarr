//! SCENARIOS-SD wired: a Discogs release's list (`references::list_of_discogs`) and the places its credits are put on
//! (`positions_of`) take each track's disc from its side (two sides a disc, by the format's quantity), counted along the disc.

use super::*;
use serde_json::json;

/// A 2× vinyl release: sides A–D, a heading between, the format's quantity as Discogs writes it (a string).
fn double_lp() -> Value {
    json!({ "formats": [{ "name": "Vinyl", "qty": "2" }], "tracklist": [
        { "position": "A1", "type_": "track", "title": "One", "duration": "3:00" },
        { "position": "A2", "type_": "track", "title": "Two", "duration": "3:00" },
        { "position": "B1", "type_": "track", "title": "Three", "duration": "3:00" },
        { "position": "", "type_": "heading", "title": "Part Two" },
        { "position": "C1", "type_": "track", "title": "Four", "duration": "3:00" },
        { "position": "D1", "type_": "track", "title": "Five", "duration": "3:00" }
    ] })
}

#[test]
fn a_double_lps_list_is_two_discs() {
    let list = crate::app::references::list_of_discogs(&double_lp());
    assert_eq!(
        list.iter().map(|t| (t.disc, t.position, t.title.as_str())).collect::<Vec<_>>(),
        [(1, 1, "One"), (1, 2, "Two"), (1, 3, "Three"), (2, 1, "Four"), (2, 2, "Five")],
        "never one disc a side"
    );
}

#[test]
fn a_credits_places_are_the_lists() {
    let v = double_lp();
    let list = crate::app::references::list_of_discogs(&v);
    let positions = positions_of(&v);
    assert_eq!(positions.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(), ["A1", "A2", "B1", "C1", "D1"]);
    assert_eq!(positions.iter().map(|(_, at)| *at).collect::<Vec<_>>(), list.iter().map(|t| (t.disc, t.position)).collect::<Vec<_>>(), "one placing for both");
}

#[test]
fn a_cds_list_is_as_before() {
    let v = json!({ "formats": [{ "name": "CD", "qty": "2" }], "tracklist": [
        { "position": "1-1", "type_": "track", "title": "One" },
        { "position": "1-2", "type_": "track", "title": "Two" },
        { "position": "2-1", "type_": "track", "title": "Three" }
    ] });
    let list = crate::app::references::list_of_discogs(&v);
    assert_eq!(list.iter().map(|t| (t.disc, t.position)).collect::<Vec<_>>(), [(1, 1), (1, 2), (2, 1)]);
    let single = json!({ "formats": [{ "name": "CD", "qty": "1" }], "tracklist": [
        { "position": "1", "type_": "track", "title": "One", "duration": "4:00" },
        { "position": "2", "type_": "track", "title": "Two" }
    ] });
    let list = crate::app::references::list_of_discogs(&single);
    assert_eq!(list.iter().map(|t| (t.disc, t.position, t.length_ms)).collect::<Vec<_>>(), [(1, 1, Some(240_000)), (1, 2, None)]);
}

/// SD side headings (0.19.1): each track of the list names its side, where its position names one; a CD's names none.
#[test]
fn a_double_lps_list_names_its_sides() {
    let list = crate::app::references::list_of_discogs(&double_lp());
    assert_eq!(list.iter().map(|t| t.side.as_deref()).collect::<Vec<_>>(), [Some("A"), Some("A"), Some("B"), Some("C"), Some("D")]);
    let cd = json!({ "formats": [{ "name": "CD", "qty": "1" }], "tracklist": [{ "position": "1", "type_": "track", "title": "One" }] });
    assert_eq!(crate::app::references::list_of_discogs(&cd)[0].side, None);
}
