//! SRC-5 (docs/reference/spec/outside-sources.md), the server's half: a record's links are read from its own references alone. Every
//! call in the server's production code that makes or shows an outside page is on `server/tests/link_sites.txt`, one line per file
//! and call with its count and why it may be: it reads a record's own references or makes one (`references:`), it is a source's
//! answer about no record (an artist, a card, a Bandcamp album's own view: `answer:`), it is BC-7's rule or a page's normal form
//! (`rule:`), a page a person pasted (`hand:`), or the Bandcamp client and its ids themselves (`client:`). A new site fails, and a
//! site gone fails until its line is lowered or taken off (as `raw_tags.txt`). The page's half: web/tests/record-links.test.ts.
//!
//! What is scanned: the production code of the server's packages (`cratarr_test_utils::code::walk`), its comments out and its
//! literals blanked (`code::blank`), the test-utils crate left out.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The functions that make or show an outside page: a page's normal form, a reference's address, Discover's links, an artist's own
/// page, BC-7's rule, a page a record holding a group holds. Each counted where its name stands alone (`uses`): called, or handed
/// on as a value (`.and_then(album_page)`), or re-exported.
const PATTERNS: [&str; 10] = ["album_page", "bandcamp::shown", "bandcamp::shown_all", "bandcamp::shown_each", "url_of", "listen_links", "own_bandcamp", "edition_page", "bandcamp_page_of", "bandcamp_page_held"];

/// How often `name` stands in `code` as a name of its own, never inside a longer one (`record_of_album_paged` is no `album_page`).
fn uses(code: &str, name: &str) -> usize {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(name).filter(|(i, _)| !code[..*i].chars().next_back().is_some_and(word) && !code[i + name.len()..].chars().next().is_some_and(word)).count()
}

/// A site's kind, as the list names it.
const KINDS: [&str; 5] = ["references:", "answer:", "rule:", "hand:", "client:"];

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
            if rel.starts_with("crates/test-utils/") {
                continue;
            }
            let code = cratarr_test_utils::code::blank(&code);
            for pattern in PATTERNS {
                let n = uses(&code, pattern);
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
    let text = std::fs::read_to_string(server().join("tests/link_sites.txt")).unwrap();
    let mut out = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split(" | ").collect();
        assert_eq!(parts.len(), 4, "link_sites.txt:{}: FILE | CALL | COUNT | WHY", n + 1);
        let kind = parts[3].trim().to_string();
        assert!(KINDS.iter().any(|k| kind.starts_with(k)), "link_sites.txt:{}: a kind is one of {KINDS:?}: {kind}", n + 1);
        let count: usize = parts[2].trim().parse().unwrap_or_else(|_| panic!("link_sites.txt:{}: a count", n + 1));
        assert!(out.insert((parts[0].trim().to_string(), parts[1].trim().to_string()), (count, kind)).is_none(), "link_sites.txt:{}: listed twice", n + 1);
    }
    out
}

/// Every use of a function that makes or shows an outside page is listed with why it may be; a new one fails; one gone fails until the list loses
/// it. Not red first (as `raw_tags.txt`): pinned at SRC-5's census, the one site it found (an open's card page) fixed in the same
/// change.
#[test]
fn every_outside_link_site_is_listed_with_why() {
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
    assert!(wrong.is_empty(), "the outside links' list (server/tests/link_sites.txt, {total} calls) and the sources disagree:\n{}", wrong.join("\n"));
}
