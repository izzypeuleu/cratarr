//! What gathers one folder's files of an album is a type of its own (0.19's first half, SCENARIOS-S3 I6): `AlbumGroup`, the hash of
//! its persistent id (`ids::album`, `album_at`: an album's id until 0.16) or a placed copy's folder, never a record's id though it
//! is written `al-` too (`ids.rs`). Its makers give the type, and no crate, the server's own package too, names one as text: no
//! field, parameter or binding called `album_base`, `old_id` or `old_base` typed `String` or `&str`, alone, optional or in a list.
//! (`group` names MusicBrainz's release groups too: the compiler follows that one from its makers.)

use std::path::Path;

/// A group's names, as code calls one.
const NAMES: [&str; 3] = ["album_base", "old_id", "old_base"];

/// A group written as text in `code` ([`cratarr_test_utils::code::bare_strings`]).
fn bare(code: &str) -> Vec<String> {
    cratarr_test_utils::code::bare_strings(code, &NAMES)
}

#[test]
fn no_crate_names_an_album_group_as_text() {
    let all = cratarr_test_utils::code::server_sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..")).unwrap();
    assert!(all.len() > 20, "the crates' sources: {all:?}");
    for src in all {
        let name = src.display().to_string();
        let files = cratarr_test_utils::code::walk(&src).unwrap();
        assert!(!files.is_empty(), "{name}'s sources");
        let left: Vec<String> =
            files.iter().flat_map(|(file, code)| bare(code).into_iter().map(move |b| format!("{}: {b}", file.display()))).collect();
        assert!(left.is_empty(), "{name} names an album group as text:\n{}", left.join("\n"));
    }
}

#[test]
fn an_album_groups_makers_give_the_type() {
    let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/src");
    let files = cratarr_test_utils::code::walk(&library).unwrap();
    let (_, ids) = files.iter().find(|(f, _)| f.ends_with("ids.rs")).expect("library's ids.rs");
    for maker in ["pub fn album<", "pub fn album_at("] {
        let line = ids.lines().find(|l| l.starts_with(maker)).unwrap_or_else(|| panic!("{maker}"));
        assert!(line.ends_with("-> AlbumGroup {"), "{maker} gives an AlbumGroup: {line}");
    }
}

#[test]
fn a_group_as_text_is_read() {
    let code = "pub struct T { pub old_id: String, pub title: String }\nfn f(album_base: &str, old_base: Option<String>) {}\nlet old_id: AlbumGroup = a;";
    assert_eq!(bare(code), ["old_id: String", "album_base: &str", "old_base: Option<String>"]);
}
