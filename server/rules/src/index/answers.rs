//! What a device's index answers, as types: the rows `read` and `find` write by hand (the rules take no JSON crate), for the page's
//! generated types (lib/deviceReads) and for a test that reads every answer back with no field left over (`find`'s tests). Nothing
//! that plays builds them: the index writes its JSON itself, and these only say its shape.

use serde::Deserialize;

/// A library as the index names it.
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "IndexLibrary"))]
#[serde(deny_unknown_fields)]
pub struct LibraryRow {
    pub id: f64,
    pub key: String,
    pub name: String,
    #[cfg_attr(feature = "ts", ts(type = "\"main\" | \"own\" | \"incoming\""))]
    pub kind: String,
    pub order: f64,
    pub colour: Option<String>,
    pub owner: Option<String>,
}

/// A copy of a record, its library by key.
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "IndexCopy"))]
#[serde(deny_unknown_fields)]
pub struct CopyRow {
    pub library: String,
    pub dir: String,
    pub format: Option<String>,
    pub kbps: Option<f64>,
    pub bits: Option<f64>,
    pub rate: Option<f64>,
    pub size: Option<f64>,
    pub added: Option<f64>,
    pub tracks: f64,
}

/// A record as a list holds it: its artists by name, each copy's library by key, and what its tracks come to.
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "IndexRecord"))]
#[serde(deny_unknown_fields)]
pub struct RecordRow {
    pub id: String,
    pub title: String,
    pub sort: String,
    pub artist: String,
    pub artists: Vec<String>,
    pub year: Option<f64>,
    pub original_year: Option<f64>,
    pub added: Option<f64>,
    pub kind: Option<String>,
    pub secondary: Vec<String>,
    pub genres: Vec<String>,
    pub whole_tracks: Option<f64>,
    pub tracks: f64,
    pub seconds: Option<f64>,
    pub copies: Vec<CopyRow>,
}

/// A track's own fields (`Packed::track_fields`).
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "IndexTrack"))]
#[serde(deny_unknown_fields)]
pub struct TrackRow {
    pub id: String,
    pub disc: Option<f64>,
    pub number: Option<f64>,
    pub title: String,
    pub artist: Option<String>,
    pub line: String,
    pub seconds: Option<f64>,
    pub year: Option<f64>,
    pub bpm: Option<f64>,
    pub born: Option<f64>,
}

/// A track listed without its record: its fields, and its record's id and title. Written out, as serde reads no flattened
/// fields with none left over.
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "IndexTrackOfRecord"))]
#[serde(deny_unknown_fields)]
pub struct TrackOfRecord {
    pub id: String,
    pub disc: Option<f64>,
    pub number: Option<f64>,
    pub title: String,
    pub artist: Option<String>,
    pub line: String,
    pub seconds: Option<f64>,
    pub year: Option<f64>,
    pub bpm: Option<f64>,
    pub born: Option<f64>,
    pub record: String,
    pub album: String,
}

/// An artist's picture as the server's one field says it (PIC.2): its address, or the stand-in.
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct IndexPicture {
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub url: Option<String>,
    pub stand_in: bool,
}

/// Every library and record (`Index::list_json`).
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(all(test, feature = "ts"), ts(export))]
#[serde(deny_unknown_fields)]
pub struct ListRows {
    pub rev: f64,
    pub libraries: Vec<LibraryRow>,
    pub records: Vec<RecordRow>,
}

/// A record and its tracks in the order they play (`Index::record_json`).
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(all(test, feature = "ts"), ts(export))]
#[serde(deny_unknown_fields)]
pub struct RecordRows {
    pub record: RecordRow,
    pub tracks: Vec<TrackRow>,
}

/// An artist's panel (`Index::artist_json`): who they are, their records and those they appear on, their tracks.
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(all(test, feature = "ts"), ts(export))]
#[serde(deny_unknown_fields)]
pub struct ArtistRows {
    pub id: String,
    pub name: String,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub picture: IndexPicture,
    pub albums: Vec<RecordRow>,
    pub appears_on: Vec<RecordRow>,
    pub tracks: Vec<TrackOfRecord>,
}

/// An artist found.
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "IndexFoundArtist"))]
#[serde(deny_unknown_fields)]
pub struct FoundArtist {
    pub id: String,
    pub name: String,
    pub records: f64,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub picture: IndexPicture,
    pub score: f64,
}

/// A record found, and what found it: its own name, or what else it goes under.
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "IndexFoundRecord"))]
#[serde(deny_unknown_fields)]
pub struct FoundRecord {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub year: Option<f64>,
    pub score: f64,
    #[cfg_attr(feature = "ts", ts(type = "\"name\" | \"artist\""))]
    pub on: String,
}

/// A track found, with its record, and what found it.
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "IndexFoundTrack"))]
#[serde(deny_unknown_fields)]
pub struct FoundTrack {
    pub id: String,
    pub disc: Option<f64>,
    pub number: Option<f64>,
    pub title: String,
    pub artist: Option<String>,
    pub line: String,
    pub seconds: Option<f64>,
    pub year: Option<f64>,
    pub bpm: Option<f64>,
    pub born: Option<f64>,
    pub record: String,
    pub album: String,
    pub score: f64,
    #[cfg_attr(feature = "ts", ts(type = "\"name\" | \"artist\""))]
    pub on: String,
}

/// One kind's hits: how many in all, and the rows of them asked for.
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "IndexFound"))]
#[serde(deny_unknown_fields)]
pub struct Found<T> {
    pub total: f64,
    pub rows: Vec<T>,
}

/// What the words find (`Index::found_json`), of each kind asked only.
#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(all(test, feature = "ts"), ts(export))]
#[serde(deny_unknown_fields)]
pub struct FoundRows {
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub artists: Option<Found<FoundArtist>>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub records: Option<Found<FoundRecord>>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub tracks: Option<Found<FoundTrack>>,
}
