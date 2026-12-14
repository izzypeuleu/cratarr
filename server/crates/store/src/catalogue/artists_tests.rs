//! The catalogue's artists, beyond C55's own tests: SCENARIOS-DC3 MATCH.6's store twin (today's joins asked beside identity's).

use std::collections::HashMap;

use serde_json::Value;

use super::Catalogue;
use crate::catalogue::records::Ref;
use cratarr_library::ids;

/// Which of the vectors' verdicts the catalogue's joins give: `today` until a join moves into identity, then `identity` (MATCH.6:
/// they agree but on the named rows).
const ASKED: &str = "identity";

fn vectors() -> Value {
    serde_json::from_str(include_str!("../../../domain/tests/vectors/artists.json")).unwrap()
}

/// The vectors' artists here, made in this catalogue: each one's id by its fixture id. A library artist is credited first on a had
/// record.
fn here(cat: &Catalogue, v: &Value) -> HashMap<i64, i64> {
    let mut made = HashMap::new();
    for a in v["here"].as_array().unwrap() {
        let artist = cat.artist_apart(a["name"].as_str().unwrap()).unwrap();
        for r in a["refs"].as_array().unwrap() {
            let (source, value) = (r[0].as_str().unwrap(), r[1].as_str().unwrap());
            assert!(cat.set_reference(&ids::artist(artist), &Ref::new(source, "artist", value), "files").unwrap());
        }
        if a["library"].as_bool().unwrap() {
            let record = cat.record_for_tests(&format!("{} {artist}", a["name"].as_str().unwrap()), 2);
            cat.db_for_tests().execute("INSERT INTO record_artists (record, artist, position, how) VALUES (?1, ?2, 0, 'files')", rusqlite::params![record, artist]).unwrap();
        }
        made.insert(a["id"].as_i64().unwrap(), artist);
    }
    made
}

/// MATCH.7 (RB10, T-DC3-16): an id found by a name search never takes another's. `ar-342` "Orb", credited on a had record, holds no
/// Discogs id; `ar-372` "The Orb" (2), opened from Beyond by its MusicBrainz id, credited on no had record, holds `dc:90` by `search`
/// with three `listing` records its Discogs list made. `ar-342`'s Discogs search by name finds `dc:90` (the loose fold makes "Orb" and
/// "The Orb" one), and `put_reference` is asked with `search`: `dc:90` stays on `ar-372` with its three records; `ar-342` keeps no
/// Discogs id. Never a Discogs or Bandcamp id, or the records its list made, moved by a name search. Red first: the give-way was any
/// source's artist id, and `one_name` stopped it only for artists of one key.
#[test]
fn a_name_searchs_discogs_id_takes_none_held() {
    let cat = Catalogue::open(None, Vec::new()).unwrap();
    let orb = cat.artist_apart("Orb").unwrap();
    let record = cat.record_for_tests("Orb's record", 2);
    cat.db_for_tests().execute("INSERT INTO record_artists (record, artist, position, how) VALUES (?1, ?2, 0, 'files')", rusqlite::params![record, orb]).unwrap();
    let the_orb = cat.artist_apart("The Orb").unwrap();
    assert!(cat.set_reference(&ids::artist(the_orb), &Ref::new("musicbrainz", "artist", "0b2b0b2b-0000-4000-8000-000000000372"), "open").unwrap());
    assert!(cat.set_reference(&ids::artist(the_orb), &Ref::new("discogs", "artist", "90"), "search").unwrap());
    let listed: Vec<i64> = (1..=3)
        .map(|n| {
            let r = cat.record_for_tests(&format!("The Orb's listing {n}"), 0);
            cat.db_for_tests().execute("INSERT INTO record_artists (record, artist, position, how) VALUES (?1, ?2, 0, 'listing')", rusqlite::params![r, the_orb]).unwrap();
            r
        })
        .collect();
    let kept = cat.set_reference(&ids::artist(orb), &Ref::new("discogs", "artist", "90"), "search").unwrap();
    assert!(!kept, "a name search's id held by another: not taken");
    let discogs = |artist: i64| cat.references_of(&ids::artist(artist)).unwrap().into_iter().filter(|(r, _)| r.source == "discogs").map(|(r, _)| r.value).collect::<Vec<_>>();
    assert_eq!((discogs(the_orb), discogs(orb)), (vec!["90".to_string()], Vec::new()), "dc:90 stays on The Orb (2); Orb keeps none");
    for r in listed {
        assert_eq!(cat.record_artists(r).unwrap(), [the_orb], "the records its list made stay");
    }
}

/// MATCH.6 (A9, A1.2): related's marks (`library_artist_of`) asked over the vectors' rows give the verdict `ASKED` names, row for row:
/// today's before the join moves (a characterization: no red), identity's after; the two differ only where a row is named.
#[test]
fn today_and_identity_agree_but_the_named_rows() {
    let cat = Catalogue::open(None, Vec::new()).unwrap();
    let v = vectors();
    let made = here(&cat, &v);
    for row in v["today"].as_array().unwrap().iter().filter(|r| r["join"] == "A9") {
        let want = row[ASKED].as_i64().map(|id| made[&id]);
        let got = cat.library_artist_of(row["mbid"].as_str(), row["name"].as_str().unwrap()).unwrap();
        assert_eq!(got, want, "A9, {}", row["case"]);
        assert!(row["named"].as_bool().unwrap_or(false) || row["today"] == row["identity"], "A9, {}: differs, unnamed", row["case"]);
    }
}
