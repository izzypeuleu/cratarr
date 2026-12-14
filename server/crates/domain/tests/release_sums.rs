//! The release's SHA256SUMS step on a release with no files (0.19, docs/versions/0.19.md, the gate's fixed-first): the step
//! asked GitHub for every file of the release and failed when it held none (`gh release download`: "no assets to download"; the
//! sum of a glob matching nothing). The step is a script (`scripts/release-sums.sh`), run here against a stand-in for `gh`:
//! a release with no files ends well and uploads nothing; one with files gets the sums of each, its old SHA256SUMS left out.
//! POSIX sh, as the proof's image (Alpine) has no bash; the proof stage copies the script and the workflow.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// A stand-in for `gh`: a release's files are those in `$FAKE_ASSETS`; `release view` lists their names, `release download`
/// copies them into `--dir` or fails as GitHub's does when there are none, `release upload` keeps what it was given in
/// `$FAKE_UPLOADED`. Every call is logged to `$FAKE_LOG`.
const GH: &str = r#"#!/bin/sh
echo "$*" >> "$FAKE_LOG"
case "$1 $2" in
  "release view")
    for f in "$FAKE_ASSETS"/*; do [ -e "$f" ] && basename "$f"; done
    exit 0 ;;
  "release download")
    dir=""
    while [ $# -gt 0 ]; do [ "$1" = "--dir" ] && dir="$2"; shift; done
    if [ -z "$(ls -A "$FAKE_ASSETS")" ]; then echo "no assets to download" >&2; exit 1; fi
    mkdir -p "$dir" && cp "$FAKE_ASSETS"/* "$dir"/
    exit 0 ;;
  "release upload")
    shift 3
    for f in "$@"; do [ -f "$f" ] && cp "$f" "$FAKE_UPLOADED"/; done
    exit 0 ;;
esac
echo "unknown: $*" >&2
exit 2
"#;

struct Run {
    ok: bool,
    said: String,
    uploaded: Option<String>,
}

/// The script run on a release holding `files` (name, content), in a place of its own.
fn sums_of(name: &str, files: &[(&str, &str)]) -> Run {
    let at = std::env::temp_dir().join(format!("cratarr-release-sums-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&at);
    let (bin, assets, uploaded) = (at.join("bin"), at.join("assets"), at.join("uploaded"));
    for d in [&bin, &assets, &uploaded] {
        std::fs::create_dir_all(d).unwrap();
    }
    let gh = bin.join("gh");
    std::fs::write(&gh, GH).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    for (f, content) in files {
        std::fs::write(assets.join(f), content).unwrap();
    }
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let out = Command::new("sh")
        .arg(repo().join("scripts/release-sums.sh"))
        .args(["v0.19.0", "owner/cratarr"])
        .current_dir(&at)
        .env("PATH", path)
        .env("FAKE_ASSETS", &assets)
        .env("FAKE_UPLOADED", &uploaded)
        .env("FAKE_LOG", at.join("log"))
        .output()
        .unwrap();
    let run = Run {
        ok: out.status.success(),
        said: format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
        uploaded: std::fs::read_to_string(uploaded.join("SHA256SUMS")).ok(),
    };
    let _ = std::fs::remove_dir_all(&at);
    run
}

#[test]
fn a_release_with_no_files_ends_well_and_uploads_no_sums() {
    let run = sums_of("none", &[]);
    assert!(run.ok, "no files is no failure: {}", run.said);
    assert_eq!(run.uploaded, None, "nothing to sum, nothing uploaded");
}

#[test]
fn a_release_with_only_its_old_sums_is_one_with_no_files() {
    let run = sums_of("old", &[("SHA256SUMS", "x  gone.apk\n")]);
    assert!(run.ok, "{}", run.said);
    assert_eq!(run.uploaded, None);
}

#[test]
fn a_release_with_files_gets_the_sums_of_each_its_old_sums_left_out() {
    let run = sums_of("some", &[("cratarr.apk", "app"), ("notes.txt", "notes"), ("SHA256SUMS", "stale\n")]);
    assert!(run.ok, "{}", run.said);
    let sums = run.uploaded.expect("the sums uploaded");
    let names: Vec<&str> = sums.lines().filter_map(|l| l.split_whitespace().nth(1)).collect();
    assert_eq!(names, ["cratarr.apk", "notes.txt"], "each file once, the old sums not among them");
    for line in sums.lines() {
        let (hash, rest) = line.split_at(64);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()) && rest.starts_with("  "), "sha256sum's own lines: {line}");
    }
}

#[test]
fn the_release_workflow_runs_the_script() {
    let wf = std::fs::read_to_string(repo().join(".github/workflows/release.yml")).unwrap();
    assert!(wf.contains("scripts/release-sums.sh \"$GITHUB_REF_NAME\" \"$GITHUB_REPOSITORY\""), "the sums job runs the one script");
    assert!(!wf.contains("sha256sum -- *"), "no copy of the step beside it");
}
