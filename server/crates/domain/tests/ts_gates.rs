//! PK10's generated types: one Rust type gives one TypeScript file, whichever crates a run builds. A type whose TS derive another
//! crate's tests turn on (`any(test, feature = "test-utils")`, a `ts` feature) is derived there without its own `cfg(test)`: a
//! `ts(...)` gated on `test` alone (a rename, an optional, a type) then holds in its own crate's run and not in the other's, and
//! the two runs write different files (a rename gone writes a second file under the Rust name). Only `ts(export)` may be
//! test-only: where a file is written, never what it says.
//!
//! What is scanned: every .rs file of the server's packages, as written (`cratarr_test_utils::code::rust_files`, `code::whole`).

use std::path::{Path, PathBuf};

fn server() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Each `ts(...)` gated on `test` alone, other than `ts(export)`, inside a type whose TS derive is gated wider, as
/// `file:line attribute`. An item runs from its derive to the next one in its file: a type without the derive has no `ts(...)`.
fn test_only_shapes(rel: &str, code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut wide = false;
    for (i, line) in code.lines().enumerate() {
        let s = line.trim();
        if s.contains("derive(ts_rs::TS)") {
            wide = !s.starts_with("#[cfg_attr(test,");
        } else if wide && s.starts_with("#[cfg_attr(test, ts(") && s != "#[cfg_attr(test, ts(export))]" {
            out.push(format!("{rel}:{} {s}", i + 1));
        }
    }
    out
}

/// Each TS derive's TypeScript name, with `file:line` of its type: its `ts(rename)`, else its container's `serde(rename)` (ts-rs
/// takes it, serde-compat), else its Rust name. A derive's attributes run from it to its `struct` or `enum` line.
fn ts_names(rel: &str, code: &str) -> Vec<(String, String)> {
    let item = |s: &str| -> Option<String> {
        let s = s.strip_prefix("pub(crate) ").or_else(|| s.strip_prefix("pub(super) ")).or_else(|| s.strip_prefix("pub ")).unwrap_or(s);
        let rest = s.strip_prefix("struct ").or_else(|| s.strip_prefix("enum "))?;
        Some(rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect())
    };
    let lines: Vec<&str> = code.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if !lines[i].contains("derive(ts_rs::TS)") {
            i += 1;
            continue;
        }
        let (mut ts, mut serde) = (None, None);
        let mut j = i;
        while j < lines.len() && item(lines[j].trim()).is_none() {
            let l = lines[j];
            for (at, _) in l.match_indices("rename = \"") {
                let name: String = l[at + 10..].chars().take_while(|c| *c != '"').collect();
                if l[..at].rfind("ts(") > l[..at].rfind("serde(") { ts = Some(name) } else { serde = Some(name) }
            }
            j += 1;
        }
        if let Some(ident) = lines.get(j).and_then(|l| item(l.trim())) {
            out.push((ts.or(serde).unwrap_or(ident), format!("{rel}:{}", j + 1)));
        }
        i = j + 1;
    }
    out
}

/// Two Rust types under one TypeScript name write one file: whichever run writes last is the page's type.
#[test]
fn every_typescript_name_is_one_types() {
    let root = server();
    let mut by_name: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for dir in ["crates", "rules/src", "src"] {
        for path in cratarr_test_utils::code::rust_files(root.join(dir)).unwrap() {
            let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            for (name, at) in ts_names(&rel, &cratarr_test_utils::code::whole(&path).unwrap()) {
                by_name.entry(name).or_default().push(at);
            }
        }
    }
    let shared: Vec<String> = by_name.iter().filter(|(_, at)| at.len() > 1).map(|(name, at)| format!("{name}: {}", at.join(", "))).collect();
    assert!(shared.is_empty(), "a TypeScript name two types write; rename one:\n{}", shared.join("\n"));
}

#[test]
fn a_types_typescript_name_is_its_ts_rename_else_its_serde_rename_else_its_own() {
    let code = "#[derive(Serialize)]\n#[cfg_attr(test, derive(ts_rs::TS))]\n#[serde(rename = \"S\")]\n#[cfg_attr(test, ts(rename = \"T\"))]\npub struct A {}\n\
                #[cfg_attr(test, derive(ts_rs::TS))]\n#[serde(rename = \"S\", rename_all = \"lowercase\")]\npub(crate) enum B {}\n\
                #[cfg_attr(test, derive(ts_rs::TS), ts(export))]\nstruct C<T> {}\n";
    assert_eq!(ts_names("x.rs", code), [("T".to_string(), "x.rs:5".to_string()), ("S".into(), "x.rs:8".into()), ("C".into(), "x.rs:10".into())]);
}

#[test]
fn a_types_typescript_is_the_same_whatever_is_built() {
    let root = server();
    let mut found = Vec::new();
    for dir in ["crates", "rules/src", "src"] {
        for path in cratarr_test_utils::code::rust_files(root.join(dir)).unwrap() {
            let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            found.extend(test_only_shapes(&rel, &cratarr_test_utils::code::whole(&path).unwrap()));
        }
    }
    assert!(found.is_empty(), "a type's TypeScript shaped in its own crate's tests alone; gate it as its derive is:\n{}", found.join("\n"));
}

#[test]
fn a_test_only_shape_is_found_and_export_is_not() {
    let code = "#[cfg_attr(any(test, feature = \"test-utils\"), derive(ts_rs::TS))]\n#[cfg_attr(test, ts(export))]\n#[cfg_attr(test, ts(rename = \"B\"))]\npub struct A {}\n#[cfg_attr(test, derive(ts_rs::TS))]\n#[cfg_attr(test, ts(rename = \"D\"))]\npub struct C {}\n";
    assert_eq!(test_only_shapes("x.rs", code), ["x.rs:3 #[cfg_attr(test, ts(rename = \"B\"))]"]);
}
