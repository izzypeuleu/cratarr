//! A crate's lines followed to where their tracks are now (`Catalogue::lines_now`): the crates' facts are a version built by
//! their job (SCENARIOS-S3.1), and a file moved since names a place that holds nothing; its track, as that version has it, says
//! where it lies now, so a crate never shows a row with no track after a move.

use super::Catalogue;

/// A catalogue of one album, "A", of two files, read and identified: (catalogue, its roots).
fn album(name: &str) -> (Catalogue, Vec<std::path::PathBuf>) {
    let root = |n: u8| std::env::temp_dir().join(format!("cratarr-lines-now-{name}-{n}-{}", std::process::id()));
    let roots = vec![root(0), root(1)];
    for r in &roots {
        std::fs::remove_dir_all(r).ok();
        std::fs::create_dir_all(r.join("A")).unwrap();
    }
    for n in 0..2 {
        std::fs::write(roots[0].join(format!("A/{n:02}.flac")), format!("file {n}")).unwrap();
    }
    let cat = Catalogue::open(None, roots.clone()).unwrap();
    cat.walk_all();
    cat.pretend_read_for_tests();
    cat.identify().unwrap();
    (cat, roots)
}

fn gone(roots: &[std::path::PathBuf]) {
    for r in roots {
        std::fs::remove_dir_all(r).ok();
    }
}

/// A file still where its line says: the line as it is.
#[test]
fn a_line_whose_file_is_there_is_itself() {
    let (cat, roots) = album("there");
    let line = cat.line_of(cratarr_domain::ids::FolderKey::of_row(0), "A/00.flac").unwrap();
    let track = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/00.flac");
    assert_eq!(cat.lines_now(&[(line.clone(), track)]).unwrap(), [line]);
    gone(&roots);
}

/// Moved by Cratarr (Keep, Move: its rows follow in place): the line where the track lies now.
#[test]
fn a_line_whose_file_cratarr_moved_follows_it() {
    let (cat, roots) = album("moved");
    let (line, track) = (cat.line_of(cratarr_domain::ids::FolderKey::of_row(0), "A/00.flac").unwrap(), cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/00.flac"));
    assert!(track.is_some());
    cat.move_files(0, "A", 1, "B").unwrap();
    assert_eq!(cat.lines_now(&[(line, track)]).unwrap(), [cat.line_of(cratarr_domain::ids::FolderKey::of_row(1), "B/00.flac").unwrap()]);
    gone(&roots);
}

/// Its track taken by another (`track_moved`, a take): the line of the track that took it.
#[test]
fn a_line_whose_track_was_taken_follows_the_track_that_took_it() {
    let (cat, roots) = album("taken");
    let (line, goes) = (cat.line_of(cratarr_domain::ids::FolderKey::of_row(0), "A/00.flac").unwrap(), cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/00.flac").unwrap());
    let stays = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/01.flac").unwrap();
    std::fs::remove_file(roots[0].join("A/00.flac")).unwrap();
    cat.walk_all();
    cat.execute_for_tests(&format!("INSERT OR REPLACE INTO track_moved (old, id, followed) VALUES ({goes}, {stays}, 0)"));
    assert_eq!(cat.lines_now(&[(line, Some(goes))]).unwrap(), [cat.line_of(cratarr_domain::ids::FolderKey::of_row(0), "A/01.flac").unwrap()]);
    gone(&roots);
}

/// Nothing to follow (a file with no track yet, or a track with no file now): the line as it is, its row as today's.
#[test]
fn a_line_with_nothing_to_follow_is_itself() {
    let (cat, roots) = album("nothing");
    let line = cat.line_of(cratarr_domain::ids::FolderKey::of_row(0), "A/00.flac").unwrap();
    let track = cat.track_of(cratarr_domain::ids::FolderKey::of_row(0), "A/00.flac");
    std::fs::remove_file(roots[0].join("A/00.flac")).unwrap();
    cat.walk_all();
    assert_eq!(cat.lines_now(&[(line.clone(), None), (line.clone(), track)]).unwrap(), [line.clone(), line]);
    gone(&roots);
}
