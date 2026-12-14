//! SCENARIOS-JA JA.2's backings as the catalogue keeps them (`join_backing_in`): (b) tied, a MusicBrainz or Discogs artist
//! reference that is no search hit; (c) credited whole on a record by more than a track's ARTISTS.

use super::*;

#[test]
fn a_join_is_backed_by_a_tied_reference_or_a_whole_credit() {
    let cat = Catalogue::open(None, Vec::new()).unwrap();
    let db = cat.db();
    let key = cratarr_domain::identity::artist_key;
    let artist = |name: &str| -> i64 {
        db.execute("INSERT INTO artists (born, name, key) VALUES (1, ?1, ?2)", params![name, key(name)]).unwrap();
        db.last_insert_rowid()
    };
    let reference = |artist: i64, source: &str, how: &str| {
        db.execute(
            "INSERT INTO \"references\" (subject, source, kind, value, at, how) VALUES (?1, ?2, 'artist', ?3, 1, ?4)",
            params![cratarr_library::ids::artist(artist), source, format!("{source}-{artist}"), how],
        )
        .unwrap();
    };
    let simon = artist("Simon & Garfunkel");
    reference(simon, "musicbrainz", "files");
    let linked = artist("Linked & Tied");
    reference(linked, "discogs", "link");
    let searched = artist("Searched & Only");
    reference(searched, "musicbrainz", "search");
    let bandcamp = artist("Bandcamp & Page");
    reference(bandcamp, "bandcamp", "hand");
    let listed = artist("Listed & Whole");
    db.execute("INSERT INTO record_artists (record, artist, position, how) VALUES (1, ?1, 0, 'listing')", [listed]).unwrap();
    let handed = artist("Kettel & Secede");
    db.execute("INSERT INTO record_credit_hand (record, position, artist, replaces, at) VALUES (2, 0, ?1, 'kettel & secede', 1)", [handed]).unwrap();
    let files = artist("Susumu Yokota & Rothko");
    db.execute("INSERT INTO record_artists (record, artist, position, how) VALUES (3, ?1, 0, 'files')", [files]).unwrap();
    drop(db);

    let (tied, own) = cat.join_backing().unwrap();
    assert_eq!(tied, [key("Simon & Garfunkel"), key("Linked & Tied")].into_iter().collect(), "tied: MusicBrainz or Discogs, never a search hit, never another source");
    assert_eq!(own, [key("Listed & Whole"), key("Kettel & Secede")].into_iter().collect(), "whole: a listing's or a hand's; the record pass's 'files' row is none");
}
