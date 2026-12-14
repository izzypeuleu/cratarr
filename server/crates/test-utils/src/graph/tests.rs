//! `name_of`, `uses_of`, `members_of` and `shape` by hand vectors.

use super::*;

fn package(name: &str, uses: &[&str], lines: usize) -> Package {
    Package { name: name.into(), uses: uses.iter().map(|u| u.to_string()).collect(), lines }
}

#[test]
fn a_manifest_names_its_package_in_its_package_section_alone() {
    let cases: [(&str, Option<&str>); 4] = [
        ("[package]\nname = \"cratarr-store\"\nversion.workspace = true\n", Some("cratarr-store")),
        ("[package]\nname = \"cratarr-rules\" # the rules\n", Some("cratarr-rules")),
        // A `name` of another section is not the package's.
        ("[lib]\nname = \"rules\"\n[package]\nname = \"cratarr-rules\"\n", Some("cratarr-rules")),
        ("[workspace]\nmembers = [\".\"]\n", None),
    ];
    for (manifest, want) in cases {
        assert_eq!(name_of(manifest).as_deref(), want, "{manifest}");
    }
}

#[test]
fn a_manifests_uses_are_its_dependencies_by_the_prefix_never_its_dev_or_build_ones() {
    let manifest = "[package]\nname = \"cratarr-records\"\n\n[dependencies]\ncratarr-core.workspace = true\nanyhow.workspace = true\n\
        cratarr-store = { workspace = true }\n# cratarr-old.workspace = true\ncratarr-ts = { workspace = true, optional = true }\n\
        cratarr-media = \"0.1\"\n\n[target.'cfg(unix)'.dependencies]\ncratarr-unix.workspace = true\n\n[dev-dependencies]\n\
        cratarr-test-utils.workspace = true\n\n[build-dependencies]\ncratarr-build.workspace = true\n";
    assert_eq!(uses_of(manifest, "cratarr-"), ["cratarr-core", "cratarr-store", "cratarr-ts", "cratarr-media", "cratarr-unix"]);
    assert_eq!(uses_of("[package]\nname = \"x\"\n", "cratarr-"), Vec::<String>::new());
}

#[test]
fn a_workspaces_members_are_its_list_on_one_line_or_many() {
    assert_eq!(members_of("[workspace]\nmembers = [\".\", \"rules\", \"crates/*\"]\nexclude = [\"rules-ffi\"]\n"), [".", "rules", "crates/*"]);
    assert_eq!(members_of("[workspace]\nmembers = [\n    \".\",\n    \"crates/*\", # every crate\n]\n"), [".", "crates/*"]);
    assert_eq!(members_of("[package]\nname = \"x\"\n"), Vec::<String>::new());
}

#[test]
fn the_shape_is_the_longest_chain_and_the_heaviest_one() {
    // top > mid > low > base is the longest (4 levels); top > big > base the heaviest (10 + 50 + 5 = 65 of 76 lines).
    let packages = [
        package("top", &["mid", "big", "serde"], 10),
        package("mid", &["low"], 3),
        package("low", &["base"], 2),
        package("big", &["base"], 50),
        package("base", &[], 5),
        package("alone", &[], 6),
    ];
    let shape = shape(&packages).unwrap();
    assert_eq!(shape.levels, 4);
    assert_eq!(shape.heaviest, ["top", "big", "base"]);
    assert_eq!((shape.heaviest_lines, shape.lines), (65, 76));
    assert_eq!(shape.heaviest_percent(), 85);
    // No packages: no levels, nothing heavy.
    assert_eq!(super::shape(&[]).unwrap(), Shape::default());
}

#[test]
fn a_cycle_is_named_not_measured() {
    let packages = [package("a", &["b"], 1), package("b", &["c"], 1), package("c", &["a"], 1)];
    let err = shape(&packages).unwrap_err();
    assert!(err.contains("a") && err.contains("b") && err.contains("c"), "{err}");
}
