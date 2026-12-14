//! A track's cover answers as its record's (0.19.1, the owner, 2026-12-08): one rule for the track address, whole or sized.

use super::{CoverStep::*, cover_keep, cover_steps};

/// A file with no picture: whole, its own file then its record's; sized, its record's. Both end in the record's cover, never 404
/// while the record has one (staging, 2026-12-08: tr-53226 answered 404 whole, 200 at ?size=160).
#[test]
fn a_tracks_cover_whole_or_sized_falls_back_to_its_records() {
    assert_eq!(cover_steps(false, None, false), [OwnFile, Record]);
    assert_eq!(cover_steps(false, Some(160), false), [RecordSized(160)]);
    // COU.11: a cover chosen in Cratarr's store is the record's, never the file's.
    assert_eq!(cover_steps(false, None, true), [Record]);
}

/// A record's id on the track address honours ?size (staging: al-19118 sent its whole 660 KB to a list).
#[test]
fn a_records_id_on_the_track_address_honours_its_size() {
    assert_eq!(cover_steps(true, Some(320), false), [RecordSized(320)]);
    assert_eq!(cover_steps(true, None, false), [Record]);
}

/// Track covers are kept as record covers are (they were `no-cache`, asked again on every row drawn).
#[test]
fn a_tracks_cover_is_kept_as_a_records() {
    assert_eq!(cover_keep(None), "private, max-age=3600");
    assert_eq!(cover_keep(Some("ab12")), "private, max-age=31536000, immutable");
}
