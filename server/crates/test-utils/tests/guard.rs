//! No check reads Cratarr's sources but through this crate (the owner, 2026-12-02: "robust architecture, no fragility"). Over
//! every .rs file of the server's workspace, read through this crate (`rust_files`, `whole`), this crate's own included:
//! - no hand cut: a test gate or the tests module as what a text is cut or searched at (`.split("#[cfg(test)]")`, a find of
//!   `mod tests`), which a gated item above the production code cuts short and a test's own text stands in for;
//! - no other way in: an `include_str!` of a .rs not handed to `cratarr_test_utils::code::production`, a `read_to_string` of a source
//!   path, a walk of .rs files by their extension, the old per-crate readers (`read_source`, `without_test_items`).
//!
//! This crate's own `src` reads files (its `read`, `walk`, `files`, `whole`): the second rule spares it, never the first. A data
//! file a scan reads is no source: `DATA` names each such read with its reason. Red while any place does either, each named with
//! its line.

use std::path::Path;

/// Pieces, so this file's own text names none of what it looks for.
const GATES: [&str; 3] = [concat!("cfg", "(test"), concat!("cfg", "(any(test"), concat!("mod ", "tests")];
const CUTS: [&str; 8] = [".split(", ".find(", ".rfind(", ".split_once(", ".rsplit_once(", ".rsplit(", ".split_terminator(", ".match_indices("];
/// The reads of a data file, not code, a scan makes beside the code: (its file, its read's own words, why).
const DATA: [(&str, &str, &str); 1] =
    [("src/lookups_scan.rs", concat!(".join(\"tests\")", ".join(file)"), "LK.0's lists of routes, tests/get_lookups.txt and tests/write_lookups.txt")];

#[test]
fn no_check_reads_the_sources_but_through_this_crate() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    // Canonical, no `..` left: `starts_with` and `strip_prefix` compare part by part, and `rust_files` names each file under the
    // root as it is given.
    let server = here.join("../..").canonicalize().unwrap();
    let own = here.join("src").canonicalize().unwrap();
    let include = concat!("include", "_str!(\"");
    let produced = concat!("production(", "include", "_str!(");
    let old = [concat!("read", "_source("), concat!("without", "_test_items(")];
    let (read, manifest) = (concat!("read", "_to_string("), concat!("CARGO", "_MANIFEST_DIR"));
    let mut found = Vec::new();
    for path in cratarr_test_utils::code::rust_files(&server).unwrap() {
        // The rules' FFI crate is its own workspace (scripts/rules-android.sh), never a check's.
        if path.components().any(|c| c.as_os_str() == "rules-ffi") {
            continue;
        }
        let text = cratarr_test_utils::code::whole(&path).unwrap();
        let helper = path.starts_with(&own);
        let name = path.strip_prefix(&server).unwrap_or(&path).display().to_string().replace('\\', "/");
        for (n, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            let at = format!("{name}:{}", n + 1);
            // A hand cut: the first string a cut is handed names a test gate or the tests module.
            let cut = CUTS.iter().any(|c| {
                line.split(c).skip(1).any(|arg| arg.trim_start().starts_with('"') && arg.split('"').nth(1).is_some_and(|s| GATES.iter().any(|g| s.contains(g))))
            });
            if cut {
                found.push(format!("{at}: cut at a test gate by hand: {code}"));
            }
            if helper {
                continue;
            }
            let rs = |s: &str| s.contains(".rs\"") || s.contains(".rs\")");
            if line.contains(include) && rs(line) && !line.contains(produced) {
                found.push(format!("{at}: a source included as it is, not as its production code: {code}"));
            }
            if old.iter().any(|o| line.contains(o)) {
                found.push(format!("{at}: an old reader of the sources: {code}"));
            }
            let data = DATA.iter().any(|(file, words, _)| name == *file && line.contains(words));
            if line.contains(read) && (line.contains(manifest) || rs(line) || line.contains("/src")) && !data {
                found.push(format!("{at}: a source read as it is: {code}"));
            }
            let extension = (line.contains("extension()") && line.contains("\"rs\"")) || line.contains("ends_with(\".rs\")");
            if extension {
                found.push(format!("{at}: a walk of the sources by hand: {code}"));
            }
        }
    }
    assert!(found.is_empty(), "{} places read the code another way than cratarr_test_utils::code (production, file, module, walk):\n{}", found.len(), found.join("\n"));
}
