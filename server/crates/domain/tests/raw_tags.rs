//! The 0.19 foundation's "List values split", its guard: a tag's value read raw outside the catalogue is on
//! `server/tests/raw_tags.txt`, one line per file and call with its count and why it may be: it plans what to write into the files
//! and must see the frames as they are (`writer:`), it names, compares or shows the text as written, or reads a field that lists
//! nothing (`as written:`), it hands what it read to the one rule (`splits:`: `list_values`, a library's `FolderRules`, an
//! encoding's `words_of`), a namesake of no catalogue read (`namesake:`), or the fixture library's (`fixtures:`). A new site fails,
//! and a site gone fails until its line is lowered or taken off (as `file_access.txt`): a reader of a list field outside the
//! catalogue comes in named, or splits by the one rule.
//!
//! What is scanned: the production code of the server's packages (`cratarr_test_utils::code::walk`), its comments out and its
//! literals blanked (`code::blank`), outside the catalogue (`crates/store/src/catalogue/`: raw is the catalogue's own) and the
//! test-utils crate.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The calls that hand out a file's tag values as written: the catalogue's readers of them, a row's tag, the tag reader.
const PATTERNS: [&str; 8] =
    ["tag_values(", "named_values(", "folder_tags(", "track_rows(", "album_facts(", "artist_tags_set_aside(", ".tag(", "tags::read("];

/// A site's kind, as the list names it.
const KINDS: [&str; 5] = ["writer:", "as written:", "splits:", "namesake:", "fixtures:"];

fn server() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Today's sites: (file, call) → count, the file relative to server/.
fn sites() -> BTreeMap<(String, String), usize> {
    let root = server();
    let mut out = BTreeMap::new();
    for dir in ["crates", "rules/src", "src"] {
        for (path, code) in cratarr_test_utils::code::walk(root.join(dir)).unwrap() {
            let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            if rel.starts_with("crates/test-utils/") || rel.starts_with("crates/store/src/catalogue/") {
                continue;
            }
            let code = cratarr_test_utils::code::blank(&code);
            for pattern in PATTERNS {
                let n = code.matches(pattern).count();
                if n > 0 {
                    out.insert((rel.clone(), pattern.to_string()), n);
                }
            }
        }
    }
    out
}

/// The list: (file, call) → (count, kind).
fn listed() -> BTreeMap<(String, String), (usize, String)> {
    let text = std::fs::read_to_string(server().join("tests/raw_tags.txt")).unwrap();
    let mut out = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split(" | ").collect();
        assert_eq!(parts.len(), 4, "raw_tags.txt:{}: FILE | CALL | COUNT | WHY", n + 1);
        let kind = parts[3].trim().to_string();
        assert!(KINDS.iter().any(|k| kind.starts_with(k)), "raw_tags.txt:{}: a kind is one of {KINDS:?}: {kind}", n + 1);
        let count: usize = parts[2].trim().parse().unwrap_or_else(|_| panic!("raw_tags.txt:{}: a count", n + 1));
        assert!(out.insert((parts[0].trim().to_string(), parts[1].trim().to_string()), (count, kind)).is_none(), "raw_tags.txt:{}: listed twice", n + 1);
    }
    out
}

/// Every raw read of a tag's value outside the catalogue is listed with why it may be; a new one fails; one gone fails until the
/// list loses it. Not red first (as `file_access.txt`): pinned at the census, with the readers it found fixed in the same change.
#[test]
fn every_raw_tag_read_outside_the_catalogue_is_listed_with_why() {
    let (now, list) = (sites(), listed());
    let mut wrong: Vec<String> = Vec::new();
    for ((file, pattern), n) in &now {
        match list.get(&(file.clone(), pattern.clone())) {
            None => wrong.push(format!("new: {file} | {pattern} | {n} | (one of {KINDS:?}, and why)")),
            Some((listed, _)) if listed < n => wrong.push(format!("more: {file} | {pattern} | {n}, listed {listed}")),
            Some((listed, _)) if listed > n => wrong.push(format!("fewer: {file} | {pattern} | {n}, listed {listed}: lower the list")),
            _ => {}
        }
    }
    for ((file, pattern), (listed, _)) in &list {
        if !now.contains_key(&(file.clone(), pattern.clone())) {
            wrong.push(format!("gone: {file} | {pattern}, listed {listed}: take it off the list"));
        }
    }
    let total: usize = list.values().map(|(n, _)| n).sum();
    assert!(wrong.is_empty(), "the raw tag reads' list (server/tests/raw_tags.txt, {total} calls) and the sources disagree:\n{}", wrong.join("\n"));
}

/// A `splits:` site's file calls the one rule: a library's `FolderRules` (or takes them, to hand its rows on), an encoding's words,
/// the core's parts or a credit line.
#[test]
fn a_site_that_splits_calls_the_one_rule() {
    let root = server();
    for ((file, pattern), (_, kind)) in listed() {
        if !kind.starts_with("splits:") {
            continue;
        }
        let code = cratarr_test_utils::code::blank(&cratarr_test_utils::code::file(root.join(&file)).unwrap());
        let calls = ["rules.values(", ".values(rules,", ".artists(rules,", "words_of(", "parts(", "credit_line(", "values_in(", "folder_rules("];
        assert!(calls.iter().any(|c| code.contains(c)), "{file} | {pattern}: listed as splitting, and calls none of {calls:?}");
    }
}
