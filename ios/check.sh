#!/bin/sh
# The whole check, one command: the app's two suites and the guard that holds the contract.
#
# Why this exists: the numbers that say "the app is finished" were four commands in three places
# (`xcodebuild` for the unit suite, again for the UI suite, `pnpm test` for the spec guard), and a
# person had to remember the destination, the node pin and the derived-data path each time. A check
# nobody can run in one line is a check that gets skipped.
#
# Usage: bash ios/check.sh            (all of it)
#        bash ios/check.sh unit       (the unit suite only)
#
# Exit status is the answer: 0 = every suite green, 1 = at least one failed, 2 = a prerequisite is
# missing. The counts it prints come from the `.xcresult` bundles, not from the log — four parallel
# UI clones interleave their lines and a grep undercounts them.
set -eu

cd "$(dirname "$0")"

SCHEME_DEST="${CRATARR_DESTINATION:-platform=iOS Simulator,name=iPhone 17}"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
# The web guard runs on the pinned node: 24 is the only version that satisfies the test harness's
# loader hook (22.15 rejects `null`, 26 rejects `mode: 'transform'`).
NODE_DIR=/opt/homebrew/opt/node@24/bin
WHAT="${1:-all}"

if ! command -v xcodegen >/dev/null 2>&1; then
  echo "check: xcodegen is missing — brew install xcodegen" >&2
  exit 2
fi
if [ ! -d "$NODE_DIR" ]; then
  echo "check: $NODE_DIR is missing — brew install node@24 (the suite needs the pinned node)" >&2
  exit 2
fi

# `Cratarr.xcodeproj` and the Info.plists are generated and not kept, so the project is built first.
xcodegen generate

fail=0

# One suite: build once, then run the products without rebuilding. `run_suite <scheme> [extra args]`.
run_suite() {
  scheme="$1"
  shift
  bundle="build/check-$scheme.xcresult"
  rm -rf "$bundle"
  echo "== $scheme"
  if ! xcodebuild build-for-testing -project Cratarr.xcodeproj -scheme "$scheme" \
      -destination "$SCHEME_DEST" -derivedDataPath "build/check-$scheme" \
      CODE_SIGNING_ALLOWED=NO >"build/check-$scheme.log" 2>&1; then
    echo "check: $scheme did not build — see build/check-$scheme.log" >&2
    fail=1
    return 0
  fi
  # Run in the background and say we are alive: the UI suite takes minutes and xcodebuild writes
  # nothing to this script's stdout while it does, so a healthy run looks exactly like a hang — a
  # wall-clock or stall wrapper around this script (runbounded, CI, a person watching) then kills a
  # run that was working. Measured 2026-12-27: killed at 482 s mid-suite, which reports the test that
  # was in flight as failed.
  xcodebuild test-without-building -project Cratarr.xcodeproj -scheme "$scheme" \
    -destination "$SCHEME_DEST" -derivedDataPath "build/check-$scheme" \
    -resultBundlePath "$bundle" CODE_SIGNING_ALLOWED=NO "$@" >"build/check-$scheme.run.log" 2>&1 &
  pid=$!
  while kill -0 "$pid" 2>/dev/null; do
    sleep 15
    kill -0 "$pid" 2>/dev/null || break
    # Four clones interleave their lines, so this is a progress count, not the verdict; the verdict
    # is the `.xcresult` summary printed below.
    count=$(grep -cE "passed on |Test Case .* passed" "build/check-$scheme.run.log" 2>/dev/null) || count=0
    printf '   running (%s, %s bodies finished)\n' "$(date +%H:%M:%S)" "$count"
  done
  wait "$pid" || fail=1
  xcrun xcresulttool get test-results summary --path "$bundle" 2>/dev/null \
    | grep -E '"(result|passedTests|failedTests|skippedTests)"' | sed 's/^ */    /' || true
}

if [ "$WHAT" = all ] || [ "$WHAT" = unit ]; then
  run_suite CratarrTests
fi

if [ "$WHAT" = all ] || [ "$WHAT" = ui ]; then
  # Serial by default. Four clones are faster but they starve each other: measured 2026-12-27, with
  # four workers one clone-failed launch ("Critical process Cratarr crashed"), one app that was not
  # running, and the wind body travelling 7.0 s of tape against a 7.35 s bar on a 3.35 s hold — the
  # audio-timing bodies need a quiet CPU, and a check that reports them red is worse than a slow one.
  # `CRATARR_UI_WORKERS=4` opts back in when the machine is otherwise idle.
  if [ "${CRATARR_UI_WORKERS:-1}" -gt 1 ]; then
    run_suite CratarrUITests -parallel-testing-enabled YES \
      -maximum-parallel-testing-workers "$CRATARR_UI_WORKERS"
  else
    run_suite CratarrUITests
  fi
fi

if [ "$WHAT" = all ]; then
  echo "== the contract guard (ios/SPEC.md, ios/PLAN.md, ios/QA.md, ios/README.md)"
  if ! (cd ../web && PATH="$NODE_DIR:$PATH" node --experimental-strip-types \
      --experimental-test-isolation=none --import ./tests/ts-resolve.mjs \
      --test tests/ios-spec.test.ts tests/ios-docs.test.ts tests/ios-ship.test.ts >../ios/build/check-guard.log 2>&1); then
    fail=1
  fi
  grep -E '^# (pass|fail|tests)' ../ios/build/check-guard.log | sed -n 's/^/    /p' || true
fi

if [ "$fail" -ne 0 ]; then
  echo "check: FAILED — the logs are ios/build/check-*.log and the bundles ios/build/check-*.xcresult"
  exit 1
fi
echo "check: every suite green"
