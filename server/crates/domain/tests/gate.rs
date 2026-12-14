//! The gate (0.19, decision 0114: proof as code): one command the repository holds, `scripts/gate.sh fast|full`, from a clean
//! checkout of a commit. The fast tier: the versions, the page's and desktop's tests and checks, Android's unit tests, the pure
//! core's tests and the complexity ratchet; the full tier adds every server test (`scripts/server-tests.sh`, the image's test
//! stage's one list), the images, the browser suite and the commit's red run (its `Red-Test:` trailer). Its results stay on the
//! machine, in git notes (`refs/notes/gate`), never pushed.

use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repo().join(path)).unwrap_or_default().replace('\r', "")
}

#[test]
fn the_gate_is_one_command_in_the_repository() {
    let gate = read("scripts/gate.sh");
    for tier in ["fast)", "full)", "ratchet)"] {
        assert!(gate.contains(tier), "the gate's {tier}");
    }
    assert!(gate.contains("worktree add --quiet --detach"), "from a clean checkout of the commit");
    assert!(gate.contains("Red-Test"), "the commit's red run, by its trailer");
    assert!(gate.contains("notes --ref=gate append"), "its results kept in git notes");
    assert!(!gate.contains("git push"), "never pushed");
    let tests = read("scripts/server-tests.sh");
    assert!(tests.contains("cargo nextest run --profile ci --locked --workspace"), "every server test on nextest");
    let dockerfile = read("Dockerfile");
    for stage in [" AS test-report\n", " AS pure\n", " AS complexity-report\n"] {
        assert!(dockerfile.contains(stage), "the Dockerfile's{stage}");
    }
}

/// 0.19's two gaps modern practice names (0.19.md): every package building alone, its tests too (cargo-hack, each member its
/// own `cargo check` with its own features: a whole-workspace build's unified features hid the store's broken lone build), and
/// the supply chain (cargo-deny against server/deny.toml), in the gate: the deny stage in the fast tier (it compiles nothing),
/// both in the full tier's one list. Red first: the lone builds were checked without their tests, and the fast tier had no deny.
#[test]
fn every_package_builds_alone_and_the_supply_chain_is_checked() {
    let tests = read("scripts/server-tests.sh");
    assert!(tests.contains("step hack cargo hack check --locked --workspace --all-targets"), "each package alone, its tests too");
    assert!(tests.contains("step deny cargo deny --locked check"), "the dependencies, in the full tier");
    let gate = read("scripts/gate.sh");
    assert!(gate.contains("step deny deny"), "the dependencies, in the fast tier");
    assert!(read("Dockerfile").contains(" AS deny\n"), "the deny stage");
    let deny = read("server/deny.toml");
    for checked in ["[advisories]", "[licenses]", "\"AGPL-3.0-or-later\"", "[bans]", "multiple-versions = \"deny\"", "[sources]", "unknown-git = \"deny\""] {
        assert!(deny.contains(checked), "deny.toml: {checked}");
    }
}

#[test]
fn complexity_is_scored_and_ratcheted() {
    assert!(read("server/clippy.toml").contains("cognitive-complexity-threshold = 15"), "the server's limit, Sonar's 15");
    let eslint = read("web/eslint.config.js");
    assert!(eslint.contains("'sonarjs/cognitive-complexity': ['warn', 15]"), "the page's limit");
    assert!(read("android/detekt.yml").contains("CognitiveComplexMethod:\n    active: true\n    threshold: 15"), "Android's limit");
    assert!(read("complexity.txt").starts_with("# "), "the ratchet's list, its header first");
    assert!(read("scripts/gate/complexity.mjs").contains("only shrinks"), "the ratchet's check");
}

/// Timing kept as a series (the owner, 2026-12-06): every step's seconds and the crates it compiled in the commit's git note,
/// and at every landing November's one-line edits (decision 0106's, by the crate's height) timed under the same conditions,
/// one comparable line an edit: the full tier's edits step, the Dockerfile's edits stage on its own target, incremental and
/// with no compile cache between (a developer's edit loop, as 2026-12-06's measure was). Both tiers on the project's own
/// machines (the owner, 2026-12-07): GitHub's checks run neither.
#[test]
fn timing_is_kept_as_a_series() {
    let gate = read("scripts/gate.sh");
    assert!(gate.contains("$name $s $(($(date +%s) - start))s $crates crates compiled"), "a step's line: its seconds and crates");
    assert!(gate.contains("step edits edits"), "the edits timed at every landing (the full tier)");
    assert!(!gate.contains("GitHub's checks run it"), "the fast tier on the project's own machines");
    let edits = read("scripts/gate/edits.sh");
    for crate_file in ["rules/src/lib.rs", "crates/store/src/lib.rs", "crates/records/src/lib.rs", "crates/api/src/lib.rs"] {
        assert!(edits.contains(crate_file), "an edit at {crate_file}");
    }
    assert!(edits.contains("cargo build --workspace") && edits.contains("cargo test --workspace --no-run"), "each edit built, and its tests");
    let docker = read("Dockerfile");
    assert!(docker.contains(" AS edits-run\n") && docker.contains(" AS edits-report\n"), "the edits stage, its report taken out");
    assert!(docker.contains("id=cratarr-edits-target"), "its own target, so the other stages' builds never warm it");
    assert!(docker.contains("CARGO_INCREMENTAL=1 RUSTC_WRAPPER= sh /app/scripts/gate/edits.sh"), "incremental, no compile cache between");
}
