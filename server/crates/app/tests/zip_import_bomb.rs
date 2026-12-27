//! A zip posted to `/api/import/file` is inflated by the import reader; its own size is no promise of what it unpacks to.
//!
//! `listenbrainz-bomb.zip` is 1 MiB of deflate that unpacks to 1 GiB (built from 1 GiB of `0`), and
//! `listenbrainz-bomb-liar.zip` is the same archive with its size fields zeroed, as a crafted one would be.
//! `listenbrainz-export.zip` is a real, small export with three listens and one feedback file to skip.

use cratarr_app::app::import_files::{read, ImportedFrom, Read};

const BOMB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/listenbrainz-bomb.zip");
const LIAR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/listenbrainz-bomb-liar.zip");
const EXPORT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/listenbrainz-export.zip");

fn fixture(path: &str) -> Vec<u8> {
    std::fs::read(path).expect("the fixture is in the tree")
}

/// The invariant: an import never unpacks past the size it allows, whatever the archive claims — and the
/// refusal names the ceiling, so a corrupt archive or a wrong path cannot pass as a refusal (review round 1).
#[test]
fn a_megabyte_zip_that_unpacks_to_a_gigabyte_is_refused() {
    for (name, path) in [("listenbrainz-bomb.zip", BOMB), ("listenbrainz-bomb-liar.zip", LIAR)] {
        let bytes = fixture(path);
        assert!(bytes.len() < 2 * 1024 * 1024, "{name} is about a megabyte: {}", bytes.len());
        match read(name, &bytes) {
            Ok(_) => panic!("{name} unpacks a megabyte into a gigabyte and was read anyway"),
            Err(e) => {
                let said = e.to_string();
                eprintln!("{name} refused: {said}");
                assert!(said.contains("unpacks past the 256 MB an import holds"), "{name} was refused for another reason: {said}");
            }
        }
    }
}

/// The behaviour a ceiling must keep: a real export still comes in, with its feedback files skipped.
#[test]
fn a_real_export_still_imports_its_listens() {
    let bytes = fixture(EXPORT);
    let outcome = read("listenbrainz-export.zip", &bytes).expect("a real export is read");
    match outcome {
        Read::History { from, listens } => {
            assert_eq!(from, ImportedFrom::ListenBrainz, "the export names its service");
            assert_eq!(listens.len(), 3, "three listens: {}", listens.len());
        }
        _ => panic!("a zip of .jsonl is a history import"),
    }
}
