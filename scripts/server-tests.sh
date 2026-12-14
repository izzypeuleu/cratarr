#!/bin/sh
# The server's tests, their one list (0.19, decision 0114): the image's test-run and e2e stages and the gate's tiers
# (scripts/gate.sh) run it, from server/, in the Dockerfile's source image.
#
#   scripts/server-tests.sh all|e2e|pure
#
# all: the rules crate for the page (check-wasm), the dependencies (cargo-deny), each package on its own with its tests
#   (cargo-hack: each member its own `cargo check`, its own features, its dev-dependencies' too), every
#   test on nextest's ci profile, the ignored suites by name (the fixtures' and end-to-end tests; LK.S1's schedules guard, which
#   begins the server's loops; LK.0 and LK.0b's scans, each route in a child process of its own (`lookups_scan::no_`, not the
#   chunk they start): each runs ignored, and nextest gives it a process of its own as it gives every test; in the suites'
#   run, none needs a build of its own), and the doctests last (nextest runs none).
# e2e: the end-to-end suite alone. pure: the pure core's tests, the rules crate's and the domain's (the gate's fast tier).
#
# Every step runs, so one report holds them all; the list's status is the first step's that failed. REPORT, where set: a folder
# each nextest run's JUnit report is copied into (junit-<step>.xml) and each step's line written to (steps: its name, its exit
# status, its seconds).
set -u
what=${1:?all, e2e or pure}
status=0

step() {
  name=$1
  shift
  start=$(date +%s)
  rm -f target/nextest/ci/junit.xml
  "$@"
  s=$?
  if [ -n "${REPORT:-}" ]; then
    echo "$name $s $(($(date +%s) - start))" >>"$REPORT/steps"
    if [ -f target/nextest/ci/junit.xml ]; then cp target/nextest/ci/junit.xml "$REPORT/junit-$name.xml"; fi
  fi
  if [ "$s" -ne 0 ] && [ "$status" -eq 0 ]; then status=$s; fi
}

case "$what" in
all)
  step wasm cargo check-wasm
  step deny cargo deny --locked check
  step hack cargo hack check --locked --workspace --all-targets
  step tests cargo nextest run --profile ci --locked --workspace
  step suites cargo nextest run --profile ci --locked --workspace --run-ignored only fixtures:: end_to_end lookups_schedules lookups_scan::no_
  step doctests cargo test --locked --workspace --doc
  ;;
e2e)
  step e2e cargo nextest run --profile ci --locked --workspace --run-ignored only fixtures:: end_to_end
  ;;
pure)
  step pure cargo nextest run --profile ci --locked -p cratarr-rules -p cratarr-domain
  ;;
*)
  echo "all, e2e or pure, not $what" >&2
  exit 2
  ;;
esac
exit "$status"
