//! ENT.14 (e), run 3a-5: an artist's list rows, their own store. The 0.18 step's part `rows` carries every listing record an
//! artist's list alone made into rows once, with its mark and report, keeping one anything else made; the Discogs typing pass keeps a
//! row, never a record.

use std::collections::BTreeSet;

use rusqlite::params;

use super::Catalogue;
use super::artist_rows::ROWS;
use super::records::{Listing, Ref};

fn count(cat: &Catalogue, sql: &str) -> i64 {
    cat.db().query_row(sql, [], |r| r.get(0)).unwrap()
}

fn artist(cat: &Catalogue, name: &str) -> i64 {
    let db = cat.db();
    db.execute("INSERT INTO artists (born, name, key) VALUES (1, ?1, lower(?1))", [name]).unwrap();
    db.last_insert_rowid()
}

/// A record of `title` as 0.17's lists made it: credited `listing` to `artist`, holding `refs` found by a list (`link`).
fn listing(cat: &Catalogue, artist: i64, title: &str, refs: &[(&str, &str, &str)]) -> i64 {
    let db = cat.db();
    db.execute("INSERT INTO records (born, title, artist, year, kind, seen_at) VALUES (1, ?1, 'Kite Theory', 2019, 'album', 100)", [title]).unwrap();
    let id = db.last_insert_rowid();
    db.execute("INSERT INTO record_artists (record, artist, position, how) VALUES (?1, ?2, 0, 'listing')", params![id, artist]).unwrap();
    for (s, k, v) in refs {
        db.execute("INSERT INTO \"references\" (subject, source, kind, value, at, how) VALUES (?1, ?2, ?3, ?4, 1, 'link')", params![format!("al-{id}"), s, k, v]).unwrap();
    }
    id
}

/// UPG (ENT.14 (e)): `ar-1` Kite Theory's lists made six records not had in 0.17: "Undertow" (MusicBrainz's group and Discogs'
/// master), "Paper Kites" (Bandcamp's page alone), and four something else made or keeps: "Two Rooms" a request names, "Night Walks"
/// a hand linked, "Glass Harbour" a copy (a track holds it), "Lanterns" opened. Its MusicBrainz list was read at 500 (on its
/// reference). The step: "Undertow" and "Paper Kites" carried into Kite Theory's rows (three: one a source) and forgotten, their ids
/// tombstoned; the other four kept as records, each listed by why; the read time carried to the list's reads; its report says so,
/// and its mark holds it. A second run does nothing. Never a record anything else made carried; a row made twice.
#[test]
fn the_018_step_carries_list_only_records_into_rows_once() {
    let cat = Catalogue::open(None, Vec::new()).unwrap();
    let kite = artist(&cat, "Kite Theory");
    cat.db()
        .execute("INSERT INTO \"references\" (subject, source, kind, value, at, how, read_at) VALUES (?1, 'musicbrainz', 'artist', 'mb-kite', 1, 'files', 500)", [format!("ar-{kite}")])
        .unwrap();
    let undertow = listing(&cat, kite, "Undertow", &[("musicbrainz", "release-group", "g-under"), ("discogs", "master", "3001")]);
    let kites = listing(&cat, kite, "Paper Kites", &[("bandcamp", "album", "https://kitetheory.bandcamp.com/album/paper-kites")]);
    let rooms = listing(&cat, kite, "Two Rooms", &[("musicbrainz", "release-group", "g-rooms")]);
    let walks = listing(&cat, kite, "Night Walks", &[("musicbrainz", "release-group", "g-walks")]);
    cat.db().execute("UPDATE \"references\" SET how = 'hand' WHERE subject = ?1", [format!("al-{walks}")]).unwrap();
    let harbour = listing(&cat, kite, "Glass Harbour", &[("musicbrainz", "release-group", "g-harbour")]);
    cat.db().execute("INSERT INTO tracks (born, record, disc, number) VALUES (1, ?1, 1, 1)", [harbour]).unwrap();
    let lanterns = listing(&cat, kite, "Lanterns", &[("discogs", "master", "3005")]);
    cat.db().execute("UPDATE records SET opened_at = 200 WHERE id = ?1", [lanterns]).unwrap();
    let requested: BTreeSet<i64> = [rooms].into();

    let cut = cat.step_018_rows(&requested, &|| Err(anyhow::anyhow!("cut off")));
    assert!(cut.is_err(), "cut off before its mark");
    assert_eq!(count(&cat, "SELECT count(*) FROM artist_rows"), 0, "whole or nothing");
    let report = cat.step_018_rows(&requested, &|| Ok(())).unwrap().expect("the part ran");

    let counts = |line: &str| report.counts.get(line).copied().unwrap_or(0);
    assert_eq!(counts("listing records read"), 6, "{report:?}");
    assert_eq!(counts("carried as rows"), 2, "{report:?}");
    assert_eq!(counts("rows written"), 3, "{report:?}");
    assert_eq!(counts("kept as records"), 4, "{report:?}");
    assert_eq!(counts("list reads carried"), 1, "{report:?}");
    let listed = |why: &str| report.listed.get(why).cloned().unwrap_or_default();
    use cratarr_domain::artist_rows::kept;
    assert_eq!(listed(kept::NAMED), vec![format!("al-{rooms}")]);
    assert_eq!(listed(kept::HAND).len() + listed(kept::REFERENCES).len(), 1, "Night Walks, by hand: {report:?}");
    assert_eq!(listed(kept::COPY), vec![format!("al-{harbour}")]);
    assert_eq!(listed(kept::OPENED), vec![format!("al-{lanterns}")]);

    let rows: Vec<(String, String, String, String)> = cat.artist_rows(cratarr_domain::ids::ArtistId::from_raw(kite)).unwrap().into_iter().map(|r| (r.reference.source, r.reference.kind, r.reference.value, r.title)).collect();
    assert_eq!(
        rows,
        vec![
            ("musicbrainz".into(), "release-group".into(), "g-under".into(), "Undertow".into()),
            ("discogs".into(), "master".into(), "3001".into(), "Undertow".into()),
            ("bandcamp".into(), "album".into(), "https://kitetheory.bandcamp.com/album/paper-kites".into(), "Paper Kites".into()),
        ],
        "one row a source, in the lists' order"
    );
    for gone in [undertow, kites] {
        assert_eq!(count(&cat, &format!("SELECT count(*) FROM records WHERE id = {gone}")), 0, "al-{gone} carried");
        assert_eq!(count(&cat, &format!("SELECT count(*) FROM \"references\" WHERE subject = 'al-{gone}'")), 0, "its references with it");
        assert_eq!(count(&cat, &format!("SELECT count(*) FROM forgotten WHERE subject = 'al-{gone}'")), 1, "its id tombstoned");
    }
    for kept_record in [rooms, walks, harbour, lanterns] {
        assert_eq!(count(&cat, &format!("SELECT count(*) FROM record_artists WHERE record = {kept_record} AND how = 'listing'")), 1, "al-{kept_record} kept as it was");
    }
    let (name, refs) = cat.artist_known(cratarr_domain::ids::ArtistId::from_raw(kite)).unwrap().unwrap();
    assert_eq!(name, "Kite Theory");
    assert_eq!(refs.iter().find(|(r, _)| r.source == "musicbrainz").and_then(|(_, row)| row.read_at), Some(500), "its list's read time carried");
    assert!(cat.meta(ROWS).is_some(), "its mark");
    assert!(cat.step_018_rows(&requested, &|| Ok(())).unwrap().is_none(), "a second run does nothing");
    assert_eq!(cat.artist_rows(cratarr_domain::ids::ArtistId::from_raw(kite)).unwrap().len(), 3, "no row made twice");
}

/// A1.1.2 with ENT.14 (e): a Discogs master typed an album of the artist's own is a row of their Discogs list, never a record or a
/// credit; "Not in your library" lists it with no record.
#[test]
fn a_typed_master_is_a_row_not_a_record() {
    let cat = Catalogue::open(None, Vec::new()).unwrap();
    let kite = artist(&cat, "Kite Theory");
    let rows = vec![Listing { title: "Undertow".into(), artist: "Kite Theory".into(), year: Some(2019), refs: vec![Ref::new("discogs", "master", "3001")], ..Listing::default() }];
    assert!(cat.discogs_own(cratarr_domain::ids::ArtistId::from_raw(kite), rows, 1, &BTreeSet::new()).unwrap().is_empty(), "untyped: set aside");
    let before = (count(&cat, "SELECT count(*) FROM records"), count(&cat, "SELECT count(*) FROM record_artists"));
    cat.master_typed(3001, Some(Some("album".into())), 10).unwrap();
    assert_eq!((count(&cat, "SELECT count(*) FROM records"), count(&cat, "SELECT count(*) FROM record_artists")), before, "no record, no credit");
    let kept: Vec<(String, Option<String>)> = cat.artist_rows(cratarr_domain::ids::ArtistId::from_raw(kite)).unwrap().into_iter().map(|r| (r.title, r.kind)).collect();
    assert_eq!(kept, vec![("Undertow".to_string(), Some("album".to_string()))], "a row of their Discogs list");
}
