//! An artist is a type of its own (0.19's first half, SCENARIOS-S3 I5): `ArtistId`, the catalogue's number for life, served as
//! `ar-` (`ids.rs`). Every crate has taken it in, bottom-up, and the server's own package too: none names an artist as a bare
//! number in its production code, no field, parameter or binding called an artist typed `i64`, alone, optional or in a list. A
//! crate added later is read as it comes. An artist's name is a string and stays one.

use std::path::Path;

/// An artist's names, as code calls one.
const NAMES: [&str; 4] = ["artist", "artist_id", "artists", "artist_ids"];

/// An artist's bare numbers in `code` ([`cratarr_test_utils::code::bare_numbers`]).
fn bare(code: &str) -> Vec<String> {
    cratarr_test_utils::code::bare_numbers(code, &NAMES)
}

#[test]
fn no_crate_names_an_artist_as_a_number() {
    let all = cratarr_test_utils::code::server_sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..")).unwrap();
    assert!(all.len() > 20, "the crates' sources: {all:?}");
    for src in all {
        let name = src.display().to_string();
        let files = cratarr_test_utils::code::walk(&src).unwrap();
        assert!(!files.is_empty(), "{name}'s sources");
        let left: Vec<String> =
            files.iter().flat_map(|(file, code)| bare(code).into_iter().map(move |b| format!("{}: {b}", file.display()))).collect();
        assert!(left.is_empty(), "{name} names an artist as a number:\n{}", left.join("\n"));
    }
}

#[test]
fn a_bare_artist_number_is_read() {
    let code = "pub struct T { pub artist: i64, pub name: String }\nfn f(artist: Option<i64>, artist_name: &str) {}\nfn g(artists: &[i64]) {}\nlet artist: ArtistId = a;\nlet artist: String = n;";
    assert_eq!(bare(code), ["artist: i64", "artist: Option<i64>", "artists: &[i64]"]);
}
