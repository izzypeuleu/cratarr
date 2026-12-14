//! The crate's own rule (src/lib.rs): no I/O, no clock, no randomness of its own, and it builds for wasm32. The build
//! itself is `cargo check-wasm`, in the Dockerfile's test stage. It cannot see the rest: a file, a clock or a thread
//! compile for wasm32-unknown-unknown and only fail when a page runs them, so every test run reads here that none is
//! used. Which leaves making sure that compile reaches every module the page loads.

use std::path::Path;

/// What a server has and these rules may not: a file, the network, a clock, a thread, the process around them.
const NOT_HERE: [&str; 11] = ["std::fs", "std::net", "std::time", "std::thread", "std::env", "std::process", "SystemTime", "Instant", "tokio", "anyhow", "getrandom"];

#[test]
fn the_rules_read_no_file_no_clock_and_no_network() {
    // Its production code, the module tree's (`code::walk`): every module a build compiles, the page's WebAssembly ones too, and no
    // test's, which may read the shared cases and keep time.
    let files = cratarr_test_utils::code::walk(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")).unwrap();
    assert!(files.len() >= 8, "{} files", files.len());
    for (file, rules) in files {
        for word in NOT_HERE {
            assert!(!rules.contains(word), "{word} in {}", file.display());
        }
    }
}

#[test]
fn the_rules_take_no_dependency_a_player_could_not_build() {
    let manifest = include_str!("../Cargo.toml").replace('\r', "");
    let (_, rest) = manifest.split_once("[dependencies]\n").unwrap();
    let (dependencies, _) = rest.split_once("\n[").unwrap();
    // ts-rs only writes the page's types, in the server's tests: no build of the rules that plays turns `ts` on.
    let names: Vec<&str> = dependencies.lines().filter_map(|l| l.split_once(" = ")).map(|(name, _)| name).filter(|name| *name != "ts-rs").collect();
    // assign's crate (PAIR01, its solver) is beside the rules, not under them (the crate graph's ratchet): the domain and the store
    // name it, and check-wasm builds it with every module the page loads (SCENARIOS-PAIR01 C6).
    assert_eq!(
        names,
        ["rustc-hash", "serde", "serde_json", "unicode-normalization"],
        "a new one must build for wasm32-unknown-unknown first: cargo check-wasm"
    );
    assert!(manifest.contains("\ndefault = [\"nfkd\"]\n"), "the rules' default build stays without ts");
    let check = include_str!("../../.cargo/config.toml").lines().find(|l| l.starts_with("check-wasm = ")).unwrap();
    assert!(!check.split([' ', ',', '"']).any(|word| word == "ts"), "the page's build stays without ts");
}

#[test]
fn every_module_the_page_loads_is_in_the_wasm32_check() {
    let config = include_str!("../../.cargo/config.toml").replace('\r', "");
    let (_, rest) = config.split_once("check-wasm = ").unwrap();
    let check = rest.lines().next().unwrap();
    let manifest = include_str!("../Cargo.toml").replace('\r', "");
    let modules: Vec<&str> = manifest.lines().filter_map(|l| l.split_once(" = [")).map(|(name, _)| name).filter(|name| name.starts_with("wasm-")).collect();
    assert!(!modules.is_empty(), "the crate's wasm features are read from its manifest");
    for module in modules {
        assert!(check.contains(module), "{module} is left out of cargo check-wasm, so its exports compile for nobody until the page's build");
    }
}

/// The `[dependencies]` a manifest names, in its order.
fn dependencies(manifest: &str) -> Vec<String> {
    let manifest = manifest.replace('\r', "");
    let Some((_, rest)) = manifest.split_once("[dependencies]\n") else { return Vec::new() };
    let table = rest.split_once("\n[").map_or(rest, |(t, _)| t);
    table.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once(" = ")).map(|(name, _)| name.trim().to_string()).collect()
}

/// K3, PAIR01.8: `assign` is a crate of its own whose dependencies are the solver and serde alone, so Cargo refuses it a store, an
/// app, a database or a runtime; and it is the one crate the solver is a dependency of, so no second solver compiles beside it.
#[test]
fn assign_is_a_crate_of_the_solver_and_serde_alone() {
    let server = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let own = std::fs::read_to_string(server.join("rules/assign/Cargo.toml")).unwrap_or_default();
    assert_eq!(dependencies(&own), ["pathfinding", "serde"], "assign's crate: the solver and serde alone");
    let mut manifests = vec![server.join("Cargo.toml"), server.join("rules/Cargo.toml")];
    manifests.extend(std::fs::read_dir(server.join("crates")).unwrap().map(|d| d.unwrap().path().join("Cargo.toml")).filter(|m| m.is_file()));
    for manifest in manifests {
        let names = dependencies(&std::fs::read_to_string(&manifest).unwrap());
        assert!(!names.iter().any(|n| n == "pathfinding"), "a second solver's dependency in {}", manifest.display());
    }
}
