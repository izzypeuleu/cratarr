//! The records' artists (SE2): an artist given, their number (C55), the one holding a name as an alias. Every statement made as the
//! records; the catalogue's code calls into it.

use cratarr_domain::ids::ArtistId;
use anyhow::Result;
use rusqlite::{Connection, params};

/// An artist given their number (C55): the next their key ever gave, never one given before.
pub fn number(db: &Connection, artist: ArtistId, key: &str) -> Result<()> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let n = next_number(db, key)?;
    db.prepare_cached("INSERT INTO artist_numbers (artist, key, number) VALUES (?1, ?2, ?3)")?.execute(params![artist.number(), key, n])?;
    db.prepare_cached("INSERT OR IGNORE INTO artist_numbers_given (key, number, artist) VALUES (?1, ?2, ?3)")?.execute(params![key, n, artist.number()])?;
    Ok(())
}

/// The next number `key` gives: above every one it gave (C55).
pub fn next_number(db: &Connection, key: &str) -> Result<i64> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    Ok(db
        .prepare_cached("SELECT max(COALESCE((SELECT max(number) FROM artist_numbers_given WHERE key = ?1), 0), COALESCE((SELECT max(number) FROM artist_numbers WHERE key = ?1), 0)) + 1")?
        .query_row([key], |r| r.get(0))?)
}

/// A new artist of a name, keyed by it (identity's key), with their number (C55).
pub fn give_artist(db: &Connection, name: &str, born: i64) -> Result<i64> {
    // SE2: the records' tables written here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let key = cratarr_domain::identity::artist_key(name);
    db.prepare_cached("INSERT INTO artists (born, name, key) VALUES (?1, ?2, ?3)")?.execute(params![born, name, key])?;
    let artist = db.last_insert_rowid();
    number(db, ArtistId::from_raw(artist), &key)?;
    Ok(artist)
}

/// The one live artist holding `key` as an alias (T-DC3-6: a bare name no artist's shown name has); none where none or several do.
pub fn alias_holder(db: &Connection, key: &str) -> Result<Option<i64>> {
    // SE2: the records' tables read here, made as the records.
    let _records = cratarr_core::db::owned::acting::<crate::Mark>();
    let holders: Vec<i64> = db
        .prepare_cached("SELECT DISTINCT r.artist FROM artist_relations r JOIN artists a ON a.id = r.artist WHERE r.kind = 'alias' AND r.ref = 'name:' || ?1 AND a.merged_into IS NULL")?
        .query_map([key], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(match holders.as_slice() {
        [one] => Some(*one),
        _ => None,
    })
}
