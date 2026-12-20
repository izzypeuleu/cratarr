//! MTC-8's served half: a file Cratarr did not place that names no album or no artist is gathered by its folder (a disc
//! folder by its parent), never by what its tags leave out; where its folder's other files name an album, it has no vote.

use super::testing::*;
use super::*;

const STAMP: &str = "www.electronicfresh.com";

/// The albums a library of these files gives (each a path and its tags), in folder 2 as Soulseek's library is: each album's
/// title and its files' paths, sorted.
fn albums_of(files: &[(&str, &[(&str, &str)])]) -> Vec<(String, Vec<String>)> {
    let rows: Vec<ServedRow> = files.iter().zip(1..).map(|((rel, tags), track)| row(track, rel, tags)).collect();
    let mut albums: Vec<(String, Vec<String>)> = album_copies(&[in_folder(2, rows)], &FolderRules::default())
        .into_iter()
        .map(|a| {
            let mut files: Vec<String> = a.files.iter().map(|(_, rel)| rel.clone()).collect();
            files.sort();
            (a.title, files)
        })
        .collect();
    albums.sort_by(|a, b| a.1.cmp(&b.1));
    albums
}

/// MTC-8 (2026-12-18's "[Unknown Album]"): two folders with no tags are two records, a record's disc folders one by their
/// parent. Red first: the three folders one album of five.
#[test]
fn two_untagged_folders_are_two_records_and_disc_folders_one() {
    let albums = albums_of(&[
        ("Burgundy Grapes/Lagero (2009)/01 - Intro.mp3", &[]),
        ("Burgundy Grapes/Lagero (2009)/02 - Diminishing Scene.mp3", &[]),
        ("Krystian Zimerman/Debussy - Préludes/CD 1/01 Danseuses de Delphes.flac", &[]),
        ("Krystian Zimerman/Debussy - Préludes/CD 1/02 Voiles.flac", &[]),
        ("Krystian Zimerman/Debussy - Préludes/CD 2/01 Brouillards.flac", &[]),
    ]);
    let files: Vec<usize> = albums.iter().map(|(_, f)| f.len()).collect();
    assert_eq!(files, [2, 3], "Lagero, and the Préludes' two discs: {albums:?}");
    assert!(albums.iter().all(|(t, _)| t == "[Unknown Album]"), "named from its folder is not this rule");
}

/// MTC-8 (the owner: a file naming no artist by its folder too): two folders saying ALBUM "Greatest Hits" with no artist are
/// two records; so are two folders whose ALBUM is a site's stamp alone, though they name one artist. Red first: one album each.
#[test]
fn an_album_named_without_an_artist_or_a_stamp_alone_is_its_folders() {
    let hits: &[(&str, &str)] = &[("album", "Greatest Hits"), ("title", "Song")];
    assert_eq!(albums_of(&[("X/01.mp3", hits), ("Y/01.mp3", hits)]).len(), 2, "no artist: by folder");
    let stamped: &[(&str, &str)] = &[("album", STAMP), ("artist", "Band"), ("title", "Song")];
    assert_eq!(albums_of(&[("S1/01.mp3", stamped), ("S2/01.mp3", stamped)]).len(), 2, "a stamp alone: by folder");
}

/// MTC-8, guards: an album its files name, with an artist, over two disc folders stays one record, and so do two folders whose
/// files name one MusicBrainz album id and no ALBUM.
#[test]
fn an_album_named_with_its_artist_is_gathered_as_before() {
    let record: &[(&str, &str)] = &[("album", "Record"), ("artist", "Band"), ("albumartist", "Band"), ("title", "Song")];
    assert_eq!(albums_of(&[("Band/Record (2001)/CD 1/01.flac", record), ("Band/Record (2001)/CD 2/01.flac", record)]).len(), 1);
    let release: &[(&str, &str)] = &[("musicbrainz_albumid", "00000000-0000-4000-8000-000000000801"), ("artist", "Band"), ("title", "Song")];
    assert_eq!(albums_of(&[("M1/01.flac", release), ("M2/01.flac", release)]).len(), 1, "by its id, as before");
}

/// MTC-8: a file with no tags has no vote where its folder's other files name an album, so it never wins a tie, though it comes
/// first by path, and it joins theirs. Red first: the tie went to the silent file, and the record was "[Unknown Album]".
#[test]
fn an_untagged_file_has_no_vote_in_its_folder() {
    let c: &[(&str, &str)] = &[("album", "Record C"), ("artist", "Band C"), ("title", "Song")];
    let tie = albums_of(&[("Band C/Record C/01.mp3", &[]), ("Band C/Record C/02.mp3", c)]);
    assert_eq!(tie.iter().map(|(t, f)| (t.as_str(), f.len())).collect::<Vec<_>>(), [("Record C", 2)], "{tie:?}");
    let many = albums_of(&[("Band C/Record C/01.mp3", c), ("Band C/Record C/02.mp3", c), ("Band C/Record C/03.mp3", &[])]);
    assert_eq!(many.iter().map(|(t, f)| (t.as_str(), f.len())).collect::<Vec<_>>(), [("Record C", 3)]);
}
