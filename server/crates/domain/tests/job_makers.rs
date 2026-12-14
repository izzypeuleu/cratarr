//! SCENARIOS-S3 H2 (SRV-1: a request never waits on background work): who makes what may wait on it. A `Job` is made by the runner
//! for the work it runs and by `run::job::background` for a task nothing awaits, never by a request; a `ByHand` only by the hand
//! edits that rebuild the library before they answer (the owner 2026-12-03, until J2). The types keep a request without one from
//! the waits (`run::job`'s `compile_fail`s); this pins who makes one. The server's production code only (`code::walk`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Where a `Job` is made: the runner's `run` (a job's work, a schedule's round), `run::job::background`, and the sizing tool (no
/// request: it measures the builds as a job runs them).
const JOB_MAKERS: [&str; 3] = ["crates/core/src/run/job.rs", "crates/runner/src/jobs.rs", "src/sizes.rs"];

/// Where a `ByHand` is made: the hand edits that rebuild the library before they answer.
const BY_HAND_MAKERS: [&str; 9] = [
    "crates/api/src/api/library.rs",
    "crates/api/src/api/records.rs",
    "crates/app/src/app/core/artists.rs",
    "crates/app/src/app/core/credit_hand.rs",
    "crates/app/src/app/core/labels.rs",
    "crates/incoming/src/app/covers.rs",
    "crates/incoming/src/app/file_runs.rs",
    "crates/records/src/app/references.rs",
    "crates/requests/src/app/track_fetch.rs",
];

fn server() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Each production file of the server that calls `call`, by its path from the server's root.
fn makers(call: &str) -> BTreeSet<String> {
    let root = server();
    let mut files = cratarr_test_utils::code::walk(root.join("crates")).unwrap();
    files.extend(cratarr_test_utils::code::walk(root.join("src")).unwrap());
    files
        .into_iter()
        .filter(|(_, text)| text.contains(call))
        .map(|(f, _)| f.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/"))
        .collect()
}

#[test]
fn only_background_work_makes_a_job() {
    assert_eq!(makers("Job::of_the_runner("), JOB_MAKERS.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>(), "a Job made outside the runner and `background`");
}

#[test]
fn only_the_hand_edits_make_a_by_hand() {
    assert_eq!(makers("ByHand::hand_edit("), BY_HAND_MAKERS.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>(), "a ByHand made outside the hand edits");
}
