//! FINDINGS-SF guard 1: every file read and write in the server's production code is on `server/tests/file_access.txt`, one line per
//! file and pattern with its count and its kind: a library file read (`music read:`) or one written, moved or removed (`music
//! write:`), Cratarr's own data (`state:`), the system's (`system:`), or the fixture library's (`fixtures:`), each with what it is
//! (the owner, 2026-12-03: "a clear distinction between database writing and reading and file writing and reading"). A new site
//! fails, and a site gone fails until its line is lowered or taken off (the name compares' way): a read or a write of a music file
//! comes in named, with its kind, or not at all.
//!
//! What is scanned: the production code of the server's packages (`cratarr_test_utils::code::walk`: no test's, whatever its file or
//! gate), its comments out and the contents of its string and char literals blanked, so a pattern a comment or a message names is
//! no call. The test-utils crate is not scanned: only tests depend on it, and it reads Cratarr's own sources.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The calls that open or read a file, then those that write, move or remove one.
const PATTERNS: [&str; 14] = [
    "File::open(",
    "open_for_parts(",
    "OpenOptions::new(",
    "fs::read(",
    "fs::read_to_string(",
    "Probe::open(",
    "read_from_path(",
    "::read_from(",
    "File::create(",
    "fs::write(",
    "fs::rename(",
    "fs::remove_file(",
    "fs::copy(",
    "fs::hard_link(",
];

/// A site's kind, as the list names it.
const KINDS: [&str; 5] = ["music read:", "music write:", "state:", "system:", "fixtures:"];

fn server() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Today's sites: (file, pattern) → count, the file relative to server/.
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
                let n = code.matches(pattern).count();
                if n > 0 {
                    out.insert((rel.clone(), pattern.to_string()), n);
                }
            }
        }
    }
    out
}

/// The list: (file, pattern) → (count, kind).
fn listed() -> BTreeMap<(String, String), (usize, String)> {
    let text = std::fs::read_to_string(server().join("tests/file_access.txt")).unwrap();
    let mut out = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split(" | ").collect();
        assert_eq!(parts.len(), 4, "file_access.txt:{}: FILE | PATTERN | COUNT | KIND", n + 1);
        let kind = parts[3].trim().to_string();
        assert!(KINDS.iter().any(|k| kind.starts_with(k)), "file_access.txt:{}: a kind is one of {KINDS:?}: {kind}", n + 1);
        let count: usize = parts[2].trim().parse().unwrap_or_else(|_| panic!("file_access.txt:{}: a count", n + 1));
        assert!(out.insert((parts[0].trim().to_string(), parts[1].trim().to_string()), (count, kind)).is_none(), "file_access.txt:{}: listed twice", n + 1);
    }
    out
}

/// FINDINGS-SF §6, guard 1: every file read and write is listed with its kind; a new one fails; one gone fails until the list
/// loses it. Not red first: it starts at the census's count, pinned, and a change that adds or takes away a read or a write changes
/// its line in the same commit.
#[test]
fn every_file_read_and_write_is_listed_with_its_kind() {
    let (now, list) = (sites(), listed());
    let mut wrong: Vec<String> = Vec::new();
    for ((file, pattern), n) in &now {
        match list.get(&(file.clone(), pattern.clone())) {
            None => wrong.push(format!("new: {file} | {pattern} | {n} (list it with its kind, one of {KINDS:?})")),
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
    assert!(wrong.is_empty(), "the file reads and writes' list (server/tests/file_access.txt, {total} calls) and the sources disagree:\n{}", wrong.join("\n"));
}

/// The scan's own reading: a comment's words and a message's are no call, a raw string's neither; a char literal holding a quote
/// opens no string; a lifetime is no char literal; its lines are kept.
#[test]
fn a_comment_or_a_string_names_no_call() {
    let code = "let a = File::open(p); // File::create(q)\nlet m = \"fs::write( failed\"; /* fs::rename( */ let r = r#\"fs::copy(\"#;\nlet q = '\"'; fn f<'a>(x: &'a str) { std::fs::remove_file(x) }";
    let blanked = cratarr_test_utils::code::blank(code);
    let calls: Vec<&str> = PATTERNS.iter().copied().filter(|p| blanked.contains(p)).collect();
    assert_eq!(calls, ["File::open(", "fs::remove_file("]);
    assert_eq!(blanked.lines().count(), 3, "its lines kept");
}
