//! SCENARIOS-DC3 MATCH.1: the matcher's inventory and its guard (MAP-DC3 §3's grep set, review M10). Every place outside
//! `identity.rs` that compares two names or keys of an artist or a label is on `server/tests/name_compares.txt`, one line per file
//! and pattern with its count and what becomes of it: moved into identity (`identity:`), deleted for an id (`goes:`), a named
//! exception with its reason (`exception:`), a fold that stays (`fold:`), or no name at all (`not a name:`). A new site fails, and a
//! site gone that the list still counts fails until the list loses it, so the count only falls (the OBJ guard's way). Search's own
//! matcher (`words::key`, rules/matcher.rs) is not counted in (DOMAIN-CORE §12).
//!
//! What is scanned: the server's and the rules crate's production code (`cratarr_test_utils::code::walk`: no test's, whatever its
//! file or gate), but comments. The named folds and
//! joins count wherever they are called; a case fold that is no name's own (`eq_ignore_ascii_case`, `COLLATE NOCASE`) counts where
//! its line or the function it is in speaks of an artist or a label (MAP §3: "on names").

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// MAP-DC3 §3's grep set: each fold or join of names called by its name (a whole word, so `x_artist_key(` is another; `loose(`
/// counts `names::loose(` and `import::loose(` alike).
const NAMED: [&str; 28] = [
    "artist_key(",
    "bare_key(",
    "names::key(",
    "import::key(",
    "excluded_artists::key(",
    "credit_names(",
    "credit_keys(",
    "credited(",
    "artists::key(",
    "words::key(",
    "title_key(",
    "credited_apart(",
    "clean_name(",
    "name_match(",
    "various(",
    "listless(",
    "artist_by_name(",
    "artist_of(",
    "artist_for(",
    "one_live_artist_in(",
    "one_of_name_in(",
    "library_artist_of(",
    "of_one_name(",
    "artist_by_key(",
    "main_artist(",
    "guests_in(",
    "loose(",
    "credit_parts(",
];

/// The case folds that compare names only where they speak of an artist or a label.
const FOLDS: [&str; 2] = ["eq_ignore_ascii_case", "COLLATE NOCASE"];

/// What becomes of a site, as the list names it.
const FATES: [&str; 5] = ["identity:", "goes:", "exception:", "fold:", "not a name:"];

fn server() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A whole word's count: `pattern` where the character before it is no identifier's (a path before it, `ids::artist_key(`, counts).
fn count(line: &str, pattern: &str) -> usize {
    line.match_indices(pattern).filter(|(i, _)| !line[..*i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_')).count()
}

/// Every site of each pattern in one file's production code, its comments out.
fn scan(text: &str, sites: &mut BTreeMap<String, usize>) {
    let mut function = String::new();
    for line in text.lines() {
        let s = line.trim();
        if let Some(at) = s.find("fn ") {
            let name: String = s[at + 3..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            if !name.is_empty() && (at == 0 || s[..at].ends_with(' ')) {
                function = name;
            }
        }
        if !s.starts_with("//") {
            for p in NAMED {
                let n = count(line, p);
                if n > 0 {
                    *sites.entry(p.to_string()).or_default() += n;
                }
            }
            let speaks = {
                let context = format!("{line} {function}").to_lowercase();
                context.contains("artist") || context.contains("label")
            };
            for p in FOLDS {
                let n = line.matches(p).count();
                if n > 0 && speaks {
                    *sites.entry(p.to_string()).or_default() += n;
                }
            }
        }
    }
}

/// Today's sites: (file, pattern) → count, the file relative to server/.
fn sites() -> BTreeMap<(String, String), usize> {
    let root = server();
    let mut out = BTreeMap::new();
    for dir in ["crates", "rules/src", "src"] {
        for (path, code) in cratarr_test_utils::code::walk(root.join(dir)).unwrap() {
            let mut sites = BTreeMap::new();
            scan(&code, &mut sites);
            let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            for (pattern, n) in sites {
                out.insert((rel.clone(), pattern), n);
            }
        }
    }
    out
}

/// The list: (file, pattern) → (count, fate).
fn listed() -> BTreeMap<(String, String), (usize, String)> {
    let text = std::fs::read_to_string(server().join("tests/name_compares.txt")).unwrap();
    let mut out = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split(" | ").collect();
        assert_eq!(parts.len(), 4, "name_compares.txt:{}: FILE | PATTERN | COUNT | FATE", n + 1);
        let fate = parts[3].trim().to_string();
        assert!(FATES.iter().any(|f| fate.starts_with(f)), "name_compares.txt:{}: a fate is one of {FATES:?}: {fate}", n + 1);
        let count: usize = parts[2].trim().parse().unwrap_or_else(|_| panic!("name_compares.txt:{}: a count", n + 1));
        assert!(out.insert((parts[0].trim().to_string(), parts[1].trim().to_string()), (count, fate)).is_none(), "name_compares.txt:{}: listed twice", n + 1);
    }
    out
}

/// MATCH.1: every name compare outside identity.rs is listed with what becomes of it; a new one fails; one gone fails until the list
/// loses it (the count only falls). Not red first: it starts at the inventory's count, pinned, and each DC3 step lowers it in its own
/// commit.
#[test]
fn no_name_compare_outside_identity() {
    let (now, list) = (sites(), listed());
    let mut wrong: Vec<String> = Vec::new();
    for ((file, pattern), n) in &now {
        if file.ends_with("domain/src/identity.rs") {
            continue;
        }
        match list.get(&(file.clone(), pattern.clone())) {
            None => wrong.push(format!("new: {file} | {pattern} | {n} (a name compare outside identity.rs: list it with its fate, or move it there)")),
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
    assert!(wrong.is_empty(), "the name compares' list (server/tests/name_compares.txt, {total} sites) and the sources disagree:\n{}", wrong.join("\n"));
}
