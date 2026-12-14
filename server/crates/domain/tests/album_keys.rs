//! An album's key to match by is a type of its own (0.19's first half, SCENARIOS-S3 I6): `AlbumKey`, its release group, else its
//! artist's and its title's keys (`key(artist)|key(title)`): what a request, a Discover suggestion and its answer, and a Bandcamp
//! find are kept by. One maker gives it (`ids.rs`): no crate writes the names' form by hand, and none names one as text: no field,
//! parameter or binding called `album_key` or `album_keys` typed `String` or `&str`, alone, optional or in a list.

use std::path::Path;

/// A key's names, as code calls one.
const NAMES: [&str; 2] = ["album_key", "album_keys"];

fn sources() -> Vec<std::path::PathBuf> {
    cratarr_test_utils::code::server_sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..")).unwrap()
}

/// Whether `line` writes an album's names' key by hand: the two keys joined by `|`.
fn hand_made(line: &str) -> bool {
    line.contains(r#"format!("{}|{}", "#) && line.contains("key(")
}

#[test]
fn no_crate_names_an_album_key_as_text() {
    for src in sources() {
        let files = cratarr_test_utils::code::walk(&src).unwrap();
        let left: Vec<String> = files
            .iter()
            .flat_map(|(file, code)| cratarr_test_utils::code::bare_strings(code, &NAMES).into_iter().map(move |b| format!("{}: {b}", file.display())))
            .collect();
        assert!(left.is_empty(), "{} names an album key as text:\n{}", src.display(), left.join("\n"));
    }
}

#[test]
fn one_maker_writes_an_album_key() {
    let all = sources();
    assert!(all.len() > 20, "the crates' sources: {all:?}");
    let mut left = Vec::new();
    for src in all {
        for (file, code) in cratarr_test_utils::code::walk(&src).unwrap() {
            if file.ends_with("domain/src/ids.rs") {
                continue;
            }
            left.extend(code.lines().filter(|l| hand_made(l)).map(|l| format!("{}: {}", file.display(), l.trim())));
        }
    }
    assert!(left.is_empty(), "an album key written by hand, not by AlbumKey's maker:\n{}", left.join("\n"));
}

#[test]
fn a_hand_made_key_is_read() {
    assert!(hand_made(r#"    format!("{}|{}", cratarr_rules::names::key(artist), cratarr_rules::names::key(album))"#));
    assert!(!hand_made(r#"    format!("{}|{}", p.name, p.online)"#));
}
