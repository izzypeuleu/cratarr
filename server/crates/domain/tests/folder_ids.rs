//! A library folder is a type of its own (0.19's first half, SCENARIOS-S3 I4): `FolderId` for its id for life, `FolderKey` for
//! where its rows lie now (`ids.rs`). Every crate has taken them in, bottom-up, and the server's own package too: none names a
//! folder as a bare number in its production code, no field, parameter or binding called a folder typed `i64`, alone, optional or in
//! a list. A crate added later is read as it comes.

use std::path::Path;

/// A folder's names, as code calls one.
const NAMES: [&str; 5] = ["folder", "folder_id", "folders", "home", "own_folder"];

/// A folder's bare numbers in `code` ([`cratarr_test_utils::code::bare_numbers`]).
fn bare(code: &str) -> Vec<String> {
    cratarr_test_utils::code::bare_numbers(code, &NAMES)
}

/// Each crate's sources, and the server package's own ([`cratarr_test_utils::code::server_sources`]).
fn sources() -> Vec<std::path::PathBuf> {
    cratarr_test_utils::code::server_sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..")).unwrap()
}

#[test]
fn no_crate_names_a_folder_as_a_number() {
    let all = sources();
    assert!(all.len() > 20, "the crates' sources: {all:?}");
    for src in all {
        let name = src.display().to_string();
        let files = cratarr_test_utils::code::walk(&src).unwrap();
        assert!(!files.is_empty(), "{name}'s sources");
        let left: Vec<String> =
            files.iter().flat_map(|(file, code)| bare(code).into_iter().map(move |b| format!("{}: {b}", file.display()))).collect();
        assert!(left.is_empty(), "{name} names a folder as a number:\n{}", left.join("\n"));
    }
}

#[test]
fn a_bare_folder_number_is_read() {
    let code = "pub struct T { pub folder: i64, pub library: L }\nfn f(folder: Option<i64>, x: i64) {}\nfn g(folders: &[i64]) {}\nlet folder: FolderId = a;\nfolder::x();";
    assert_eq!(bare(code), ["folder: i64", "folder: Option<i64>", "folders: &[i64]"]);
}
