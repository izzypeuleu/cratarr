//! One test runner everywhere, nextest (0.19, docs/versions/0.19.md): the server's tests (`scripts/server-tests.sh`, which the
//! image's test and e2e stages and the gate run) run `cargo nextest run`, its release's own binary pinned and checked against its
//! digest as the rust image is, with the workspace's config (`server/.config/nextest.toml`) committed; `cargo test` runs only the
//! doctests nextest cannot.

use std::path::{Path, PathBuf};

/// The repository: the Dockerfile beside `server/`.
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// A stage's text, from its `FROM … AS <name>` to the next `FROM`.
fn stage<'a>(dockerfile: &'a str, name: &str) -> &'a str {
    let head = format!(" AS {name}\n");
    let at = dockerfile.find(&head).unwrap_or_else(|| panic!("the Dockerfile's {name} stage"));
    let rest = &dockerfile[at + head.len()..];
    &rest[..rest.find("\nFROM ").unwrap_or(rest.len())]
}

/// The server's tests' one list.
fn server_tests() -> String {
    std::fs::read_to_string(repo().join("scripts/server-tests.sh")).unwrap_or_default().replace('\r', "")
}

/// Each run of `cargo <what>` the list makes, as written to the end of its line.
fn runs<'a>(list: &'a str, what: &str) -> Vec<&'a str> {
    list.match_indices(what).map(|(at, _)| list[at..].lines().next().unwrap_or_default().trim()).collect()
}

#[test]
fn the_tests_run_on_nextest() {
    let dockerfile = std::fs::read_to_string(repo().join("Dockerfile")).unwrap().replace('\r', "");
    for name in ["test-run", "e2e"] {
        assert!(dockerfile.contains(&format!(" AS {name}\n")) && stage(&dockerfile, name).contains("scripts/server-tests.sh"), "the {name} stage runs the server's tests' list");
    }
    let list = server_tests();
    assert!(list.contains("cargo nextest run --profile ci --locked --workspace"), "the tests run on nextest");
    let tests = runs(&list, "cargo test");
    assert!(!tests.is_empty() && tests.iter().all(|r| r.ends_with("--doc")), "cargo test runs the doctests alone: {tests:#?}");
    let source = stage(&dockerfile, "source");
    let fetched = source.lines().find(|l| l.starts_with("ADD ") && l.contains("cargo-nextest-")).expect("nextest's release, fetched");
    assert!(fetched.contains("--checksum=sha256:"), "its digest checked: {fetched}");
    assert!(server().join(".config/nextest.toml").exists(), "the workspace's nextest config, committed");
}

fn server() -> PathBuf {
    repo().join("server")
}

/// Flakes tracked (0.19, the gaps modern practice names): every run uses nextest's `ci` profile, which tries a failed test twice
/// more and writes a JUnit report; a test that passes only on a retry is flaky there, and fails the run, never green.
#[test]
fn a_flaky_test_is_reported_not_passed() {
    let config = std::fs::read_to_string(server().join(".config/nextest.toml")).unwrap_or_default().replace('\r', "");
    let ci = config.split("[profile.ci]\n").nth(1).map(|t| t.split("\n[").next().unwrap_or_default()).unwrap_or_default();
    assert!(ci.contains("retries = 2"), "a failed test tried twice more");
    assert!(ci.contains("flaky-result = \"fail\""), "one that passes only on a retry fails the run");
    assert!(config.contains("[profile.ci.junit]\npath = \"junit.xml\""), "the JUnit report, its flaky tests marked");
    let list = server_tests();
    let nextest = runs(&list, "cargo nextest run");
    assert!(!nextest.is_empty() && nextest.iter().all(|r| r.contains("--profile ci")), "every run on the ci profile: {nextest:#?}");
}
