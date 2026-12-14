//! The duplicates ratchet (SCENARIOS-TP18 §2): server/tests/player_copies.txt pins the player rules copied by one name between
//! the app, the page and the server; this scan fails on a new copy, on a copy gone without its line changed, and on a levelling
//! copy back where it was taken from. The rules crate (and its ffi) is the one home and is not scanned.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Whether `line` defines constant `name` in a file of this extension: Kotlin `val`/`const val`, TS `const`, Rust `const`/`static`.
fn defines(line: &str, name: &str, ext: &str) -> bool {
    let mut t = line.trim_start();
    let prefixes: &[&str] = match ext {
        "kt" => &["private ", "internal ", "public ", "const "],
        "rs" => &["pub(crate) ", "pub(super) ", "pub "],
        _ => &["export "],
    };
    loop {
        let before = t;
        for p in prefixes {
            t = t.strip_prefix(p).unwrap_or(t);
        }
        if t == before {
            break;
        }
    }
    let keyword: &[&str] = match ext {
        "kt" => &["val "],
        "rs" => &["const ", "static "],
        _ => &["const "],
    };
    keyword.iter().any(|k| {
        t.strip_prefix(k)
            .and_then(|r| r.strip_prefix(name))
            .is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'))
    })
}

/// Every scanned file, by its path from the repository's root: the server's production code (`code::walk`), the app's Kotlin and
/// the page's TypeScript and Svelte as they are.
fn files() -> Vec<(String, String)> {
    // The rules crate and its ffi are the one home, not copies.
    let (skip, home) = (["node_modules", "target", "generated", "build", ".git", ".svelte-kit"], ["server/rules", "server/rules-ffi"]);
    let server = root().join("server");
    let mut out: Vec<(String, String)> = cratarr_test_utils::code::walk(&server)
        .unwrap()
        .into_iter()
        .map(|(path, code)| (format!("server/{}", path.strip_prefix(&server).unwrap().to_string_lossy().replace('\\', "/")), format!("rs\n{code}")))
        .filter(|(rel, _)| !home.iter().any(|h| rel.starts_with(&format!("{h}/"))))
        .collect();
    let mut walk = vec![(root().join("android/app/src/main"), "android/app/src/main".to_string()), (root().join("web/src"), "web/src".to_string())];
    while let Some((dir, rel)) = walk.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let (path, rel) = (e.path(), format!("{rel}/{name}"));
            if path.is_dir() {
                if !skip.contains(&name.as_str()) {
                    walk.push((path, rel));
                }
            } else if let Some(ext) = path.extension().and_then(|x| x.to_str()).filter(|x| ["kt", "ts", "svelte"].contains(x)) {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    out.push((rel, format!("{ext}\n{text}")));
                }
            }
        }
    }
    out
}

fn defining(files: &[(String, String)], name: &str) -> BTreeSet<String> {
    files
        .iter()
        .filter(|(_, body)| {
            let (ext, text) = body.split_once('\n').unwrap();
            text.lines().any(|l| defines(l, name, ext))
        })
        .map(|(p, _)| p.clone())
        .collect()
}

#[test]
fn no_player_rule_is_copied_anew() {
    let list = std::fs::read_to_string(root().join("server/tests/player_copies.txt")).unwrap();
    let files = files();
    let (mut pinned, mut gone) = (BTreeMap::new(), BTreeMap::new());
    for line in list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (head, paths) = line.split_once('|').unwrap_or_else(|| panic!("no `|`: {line}"));
        let paths: BTreeSet<String> = paths.split(',').map(|p| p.trim().to_string()).collect();
        match head.trim().strip_prefix("gone ") {
            Some(name) => gone.insert(name.trim().to_string(), paths),
            None => pinned.insert(head.trim().to_string(), paths),
        };
    }
    let mut failures = Vec::new();
    for (name, want) in &pinned {
        let have = defining(&files, name);
        for p in have.difference(want) {
            failures.push(format!("{name}: a new copy in {p} (take it into the rules crate, or into shared/rules.json's table)"));
        }
        for p in want.difference(&have) {
            failures.push(format!("{name}: no longer in {p}: take it off server/tests/player_copies.txt (the list only shrinks)"));
        }
    }
    for (name, places) in &gone {
        for p in defining(&files, name).intersection(places) {
            failures.push(format!("{name}: back in {p}, taken into rules::level (SCENARIOS-TP18)"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_definition_is_read_as_one() {
    assert!(defines("    private const val DUCKED = 0.25f", "DUCKED", "kt"));
    assert!(defines("val GAMMA = 100", "GAMMA", "kt"));
    assert!(defines("export const PLAYED_AT = 0.9;", "PLAYED_AT", "ts"));
    assert!(defines("const TICK_MS = 12;", "TICK_MS", "svelte"));
    assert!(defines("pub(crate) const WIND_THROUGH: f64 = 64.0;", "WIND_THROUGH", "rs"));
    assert!(!defines("const DUCKED_AT = 1;", "DUCKED", "ts"), "a longer name is another");
    assert!(!defines("let x = DUCKED;", "DUCKED", "ts"), "a use is not a definition");
}
