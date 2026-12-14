//! A test run leaves the page's generated types alone (TY2): every `ts(export)` a test run makes goes to a scratch folder,
//! and `web/src/lib/generated` is written by one named step, `scripts/generated-types.sh`. The gates that compare the types
//! written afresh with the committed ones then read a folder no test of the same run can have written.

use std::path::{Path, PathBuf};

/// The page's generated types, as committed.
fn committed() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../web/src/lib/generated").canonicalize().unwrap()
}

/// The folder's files, each with its length and last write: what an export there would change.
fn files(dir: &Path) -> Vec<(String, u64, std::time::SystemTime)> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let meta = entry.metadata().unwrap();
            (entry.file_name().to_string_lossy().into_owned(), meta.len(), meta.modified().unwrap())
        })
        .collect();
    files.sort();
    files
}

/// A type of the test's own, exported as every `ts(export)` is: to `TS_RS_EXPORT_DIR`.
#[derive(ts_rs::TS)]
#[allow(dead_code)]
struct ScratchProbe {
    written: bool,
}

#[test]
fn a_test_export_leaves_the_committed_types_alone() {
    use ts_rs::TS;
    let cfg = ts_rs::Config::from_env();
    std::fs::create_dir_all(cfg.out_dir()).unwrap();
    let out = cfg.out_dir().canonicalize().unwrap();
    assert!(!out.starts_with(committed()), "a test run exports to a scratch folder, not web/src/lib/generated: {}", out.display());
    let before = files(&committed());
    ScratchProbe::export_all(&cfg).unwrap();
    assert!(out.join("ScratchProbe.ts").exists(), "the export is written to the scratch folder");
    assert_eq!(files(&committed()), before, "web/src/lib/generated is untouched by a test's export");
}
