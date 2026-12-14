//! The dependencies checked and each package built alone (0.19, docs/versions/0.19.md: the gaps modern practice names, closed).
//! `cargo deny` checks the advisories, the licences against the server's own (AGPL-3.0-or-later), duplicate versions (each
//! skipped one with its reason) and where crates come from (crates.io alone), from `server/deny.toml`; `cargo hack` checks each
//! package on its own, so a package that builds only beside another's features is caught. Both run with the server's tests
//! (`scripts/server-tests.sh`, the image's test stage's),
//! their release binaries pinned and checked against their digests as nextest's are, and cargo-deny in CI as a job of its own.

use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repo().join(path)).unwrap_or_default().replace('\r', "")
}

/// A stage's text, from its `FROM … AS <name>` to the next `FROM`.
fn stage<'a>(dockerfile: &'a str, name: &str) -> &'a str {
    let head = format!(" AS {name}\n");
    let Some(at) = dockerfile.find(&head) else { return "" };
    let rest = &dockerfile[at + head.len()..];
    &rest[..rest.find("\nFROM ").unwrap_or(rest.len())]
}

/// A TOML table's text, from its `[name]` to the next table.
fn table<'a>(toml: &'a str, name: &str) -> &'a str {
    let head = format!("[{name}]\n");
    let Some(at) = toml.find(&head) else { return "" };
    let rest = &toml[at + head.len()..];
    &rest[..rest.find("\n[").unwrap_or(rest.len())]
}

#[test]
fn the_dependencies_are_checked_by_cargo_deny() {
    let deny = read("server/deny.toml");
    assert!(table(&deny, "advisories").contains("version = 2"), "advisories checked");
    let licenses = table(&deny, "licenses");
    assert!(licenses.contains("\"AGPL-3.0-or-later\""), "the licences allowed are those the server's own may carry");
    let bans = table(&deny, "bans");
    assert!(bans.contains("multiple-versions = \"deny\""), "a second version of a crate is refused");
    let skips: Vec<&str> = bans.lines().filter(|l| l.trim_start().starts_with("{ crate = ")).collect();
    assert!(skips.iter().all(|l| l.contains("reason = \"")), "each duplicate skipped has its reason: {skips:#?}");
    let sources = table(&deny, "sources");
    assert!(sources.contains("unknown-registry = \"deny\"") && sources.contains("unknown-git = \"deny\""), "crates.io alone");
    let dockerfile = read("Dockerfile");
    let source = stage(&dockerfile, "source");
    for tool in ["cargo-deny-", "cargo-hack-"] {
        let fetched = source.lines().find(|l| l.starts_with("ADD ") && l.contains(tool));
        assert!(fetched.is_some_and(|l| l.contains("--checksum=sha256:")), "{tool} fetched from its release, its digest checked");
    }
    assert!(read("scripts/server-tests.sh").contains("cargo deny --locked check"), "the server's tests check the dependencies");
    assert!(stage(&dockerfile, "deny").contains("cargo deny --locked check"), "a stage of its own for CI");
    assert!(read(".github/workflows/ci.yml").contains("target: deny"), "CI checks the dependencies as a job of its own");
}

#[test]
fn each_package_builds_alone() {
    assert!(read("scripts/server-tests.sh").contains("cargo hack check --locked --workspace"), "each package checked on its own");
}
