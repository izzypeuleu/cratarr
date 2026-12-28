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
#        bash ios/check.sh ui         (the UI suite only)
#        bash ios/check.sh verdict <summary.json>   (one suite's verdict, from its summary)
#        bash ios/check.sh counts <log>             (one node test log's counts, either reporter)
#
# Exit status is the answer: 0 = every suite green, 1 = at least one failed, 2 = a prerequisite is
# missing or the argument is not one of the five above. The counts it prints come from the
# `.xcresult` bundles, not from the log — parallel UI clones interleave their lines and a grep
# undercounts them.
set -eu

cd "$(dirname "$0")"

# `verdict <summary.json>` — the one question the counts cannot answer: did every body actually run?
#
# `xcodebuild` exits 0 and prints `** TEST EXECUTE SUCCEEDED **` for a run in which a body skipped, and a
# *partially* skipped run's summary says `"result":"Passed"` — measured 2026-12-27 with a probe body that
# throws `XCTSkip` beside one that passes: `{"result":"Passed","passedTests":1,"failedTests":0,
# "skippedTests":1}`, exit 0. A skip is no proof (`ios/SPEC.md`), and the sign-in skip puts the whole UI
# suite in that state when the simulator's session is gone, so this script printed `every suite green` over
# a run that proved nothing. The counts are still printed, but this decides.
#
# The summary is JSON and is parsed as JSON: grepping it is what let the skip count be read and ignored.
verdict() {
  python3 - "$1" <<'PY'
import json
import sys

path = sys.argv[1]
try:
    with open(path) as f:
        summary = json.load(f)
except (OSError, ValueError) as e:
    print(f"verdict: not green — the summary at {path} could not be read ({e})")
    sys.exit(1)

# Fail closed on the shape, not by accident: a list here used to raise `AttributeError`, whose exit 1 made the
# run red for the wrong reason with nothing a person could read.
if not isinstance(summary, dict):
    print(f"verdict: not green — the summary at {path} is a {type(summary).__name__}, not an object")
    sys.exit(1)

result = summary.get("result")
counts = {key: summary.get(key) for key in ("passedTests", "failedTests", "skippedTests")}

# A count that is absent is not a count of zero: `{"result":"Passed"}` answered `green — 0 passed, 0 failed`
# before this, so a summary of nothing passed the check. `bool` is a subclass of `int` and a negative is truthy,
# so the test is the exact type and a floor of zero, not `isinstance`.
bad = [key for key, value in counts.items() if type(value) is not int or value < 0]
if bad:
    print(f"verdict: not green — {'/'.join(bad)} is not a whole number of bodies, so the run cannot be counted")
    sys.exit(1)

passed = counts["passedTests"]
failed = counts["failedTests"]
skipped = counts["skippedTests"]

if failed:
    print(f"verdict: not green — {failed} body(ies) failed, {passed} passed, {skipped} skipped")
    sys.exit(1)
if skipped:
    # Deliberately one line and not one cause: `XCTSkip` also guards a missing record and a missing count line,
    # and this runs for the unit suite as well as the UI one.
    print(
        f"verdict: not green — {skipped} body(ies) skipped and a skip is no proof ({passed} passed);"
        " sign in once in this simulator if the page showed its sign-in form (ios/QA.md), then re-run"
    )
    sys.exit(1)
if not passed:
    print(f"verdict: not green — the run executed no body at all ({failed} failed, {skipped} skipped)")
    sys.exit(1)
if result != "Passed":
    print(f"verdict: not green — the run's own result is {result!r}, {passed} passed, {skipped} skipped")
    sys.exit(1)
print(f"verdict: green — {passed} passed, 0 failed, 0 skipped")
PY
}

# `counts <log>` — the counts a node test log carries, whatever shape its reporter wrote them in.
#
# Node 24's default reporter writes `ℹ tests 60 / ℹ pass 60 / …` while the TAP reporter writes
# `# tests 60 / # pass 60 / …`. The contract guard's counts were read with a `#`-only grep, so under
# the default reporter the evidence line printed nothing (measured 2026-12-28: 0 matching lines)
# while the guard was green. One regex accepts both shapes. Every matching line overwrites its key:
# node writes its summary at the END of the log, and a test's own output can quote a count line
# earlier, so the reporter's last block must win over any earlier line that merely looks like one.
counts() {
  python3 - "$1" <<'PY'
import re
import sys

path = sys.argv[1]
try:
    with open(path, encoding="utf-8", errors="replace") as f:
        log = f.read()
except OSError as e:
    print(f"counts: not counted — {path} could not be read ({e})")
    sys.exit(1)

found = {}
for line in log.splitlines():
    m = re.match(r"^(?:#|ℹ)\s+(tests|pass|fail|cancelled|skipped)\s+(\d+)\s*$", line)
    if m:
        found[m.group(1)] = int(m.group(2))

missing = [key for key in ("tests", "pass", "fail") if key not in found]
if missing:
    print(f"counts: not counted — {path} carries no {'/'.join(missing)} line; a summary nobody can count cannot read as green")
    sys.exit(1)

tests = found["tests"]
passed = found["pass"]
failed = found["fail"]
skipped = found.get("skipped", 0)
cancelled = found.get("cancelled", 0)
print(f"counts: {tests} tests, {passed} pass, {failed} fail, {skipped} skipped, {cancelled} cancelled")

if tests == 0:
    print("counts: not green — the run executed no body at all, and a summary of nothing is not a summary")
    sys.exit(1)
not_green = [f"{failed} failed"] if failed else []
if skipped:
    not_green.append(f"{skipped} skipped")
if cancelled:
    not_green.append(f"{cancelled} cancelled")
if not_green:
    print(f"counts: not green — {', '.join(not_green)}")
    sys.exit(1)
PY
}

SCHEME_DEST="${CRATARR_DESTINATION:-platform=iOS Simulator,name=iPhone 17}"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
# The web guard runs on the pinned node: 24 is the only version that satisfies the test harness's
# loader hook (22.15 rejects `null`, 26 rejects `mode: 'transform'`). Only the guard needs it, so only
# `all` checks for it, and the path is overridable for a node 24 that lives somewhere else.
NODE_DIR="${CRATARR_NODE_DIR:-/opt/homebrew/opt/node@24/bin}"
WHAT="${1:-all}"

# An unknown argument must not be a green no-op: `bash ios/check.sh unti` would otherwise skip every
# suite and print "every suite green" — a check that answers for work it never did.
case "$WHAT" in
  all | unit | ui | verdict | counts) ;;
  *)
    echo "check: unknown argument '$WHAT' — use all (default), unit, ui, verdict <summary.json> or counts <log>" >&2
    exit 2
    ;;
esac

# The verdict needs no project, no node and no simulator: it reads one summary file.
if [ "$WHAT" = verdict ]; then
  shift
  if [ "$#" -ne 1 ]; then
    echo "check: verdict takes exactly one summary JSON path" >&2
    exit 2
  fi
  if verdict "$1"; then exit 0; else exit 1; fi
fi

# The counts need no project, no node and no simulator: they read one node test log.
if [ "$WHAT" = counts ]; then
  shift
  if [ "$#" -ne 1 ]; then
    echo "check: counts takes exactly one node test log path" >&2
    exit 2
  fi
  if counts "$1"; then exit 0; else exit 1; fi
fi

# `ios/build/` is gitignored and absent in a clean checkout, and every log redirection below writes
# into it: the redirect fails before xcodebuild could create the directory.
mkdir -p build

if ! command -v xcodegen >/dev/null 2>&1; then
  echo "check: xcodegen is missing — brew install xcodegen" >&2
  exit 2
fi
if [ "$WHAT" = all ] && ! PATH="$NODE_DIR:$PATH" node -e 'process.exit(process.versions.node.split(".")[0] === "24" ? 0 : 1)' 2>/dev/null; then
  echo "check: node 24 not found (looked in $NODE_DIR and on PATH) — brew install node@24, or set CRATARR_NODE_DIR" >&2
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
  # The app's own log window: the app's NSLog stream ([Cratarr page], [Cratarr audio],
  # [Cratarr bridge]) goes to the simulator's unified log, not to xcodebuild's output, and
  # 56 launch TypeErrors sat under green suites because nothing read it. In the simulator's own
  # clock, not UTC: `log show --start` parses local time, and a UTC string reads an hour off on
  # this Mac (measured 2026-12-28 — it still scans clean, about the wrong window).
  t0=$(date '+%Y-%m-%d %H:%M:%S')
  while kill -0 "$pid" 2>/dev/null; do
    sleep 15
    kill -0 "$pid" 2>/dev/null || break
    # Four clones interleave their lines, so this is a progress count, not the verdict; the verdict
    # is the `.xcresult` summary printed below.
    count=$(grep -cE "passed on |Test Case .* passed" "build/check-$scheme.run.log" 2>/dev/null) || count=0
    printf '   running (%s, %s bodies finished)\n' "$(date +%H:%M:%S)" "$count"
  done
  wait "$pid" || fail=1
  t1=$(date '+%Y-%m-%d %H:%M:%S')

  # The app's own log for this suite's own window. The destination name falls back to `booted`
  # when SCHEME_DEST carries no `name=`; a failed capture is a failed check, never a clean scan.
  applog_dest=$(printf '%s' "$SCHEME_DEST" | sed -n 's/.*name=\([^,]*\).*/\1/p')
  [ -n "$applog_dest" ] || applog_dest=booted
  echo "== app log ($scheme, $t0 .. $t1)"
  if ! python3 applog.py capture --dest "$applog_dest" --start "$t0" --end "$t1" \
      --out build/check-$scheme.app.log; then
    echo "check: $scheme's own app log could not be captured — see the applog line above" >&2
    fail=1
  elif python3 signal_scan.py build/check-$scheme.app.log; then
    : # a clean log: its log-scan line above is what a run quotes
  elif python3 signal-to-row.py --check --log build/check-$scheme.app.log; then
    : # a signal that is read and filed (or noise) is green; the ledger decided
  else
    echo "check: a signal in $scheme's own app log needs a row (file it, then fix it) — see signal-to-row above" >&2
    fail=1
  fi

  summary="build/check-$scheme.summary.json"
  rm -f "$summary"
  xcrun xcresulttool get test-results summary --path "$bundle" >"$summary" 2>/dev/null || true
  if [ -s "$summary" ]; then
    grep -E '"(result|passedTests|failedTests|skippedTests)"' "$summary" | sed 's/^ */    /' || true
    # The counts are printed; the verdict is what decides. A body that skipped proves nothing, and
    # `xcodebuild` reports the run as succeeded anyway (measured 2026-12-27).
    if ! verdict "$summary"; then
      fail=1
    fi
  else
    echo "check: $scheme left no readable summary — its result cannot be counted" >&2
    fail=1
  fi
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
  # `ios-check-verdict.test.ts` is in this list on purpose: it holds the `verdict` above to the summary shapes a
  # real run produces, so the one command that says "finished" also checks the way it says it.
  if ! (cd ../web && PATH="$NODE_DIR:$PATH" node --experimental-strip-types \
      --experimental-test-isolation=none --import ./tests/ts-resolve.mjs \
      --test tests/ios-applog.test.ts tests/ios-spec.test.ts tests/ios-docs.test.ts tests/ios-ship.test.ts tests/ios-check-verdict.test.ts tests/ios-signal-rows.test.ts >../ios/build/check-guard.log 2>&1); then
    fail=1
  fi
  # The counts come from the log that carries them, in either reporter shape (see `counts` above).
  # The indenting happens once and the failure is explicit: `counted=$(…) || counts_ok=0` keeps
  # `set -eu` from aborting, so an uncountable or not-green log is a failed check that still says why.
  counted=$(counts ../ios/build/check-guard.log) || counts_ok=0
  printf '%s\n' "$counted" | sed -n 's/^/    /p'
  if [ "${counts_ok:-1}" = 0 ]; then
    echo "check: the contract guard's counts are not green — see build/check-guard.log" >&2
    fail=1
  fi
fi

# A signal the UI logs carry becomes a ledger row, or the check fails (ios/SPEC.md, Logged signals).
# The log dir is the caller's to name: this script never invents a machine path.
if [ "$WHAT" = all ]; then
  if [ -n "${CRATARR_UITEST_LOGS:-}" ]; then
    echo "== signal-to-row (UI logs in CRATARR_UITEST_LOGS)"
    if ! command -v python3 >/dev/null 2>&1; then
      echo "check: python3 is missing — the UI logs cannot be scanned for signals" >&2
      fail=1
    elif ! python3 signal-to-row.py --check --logs "$CRATARR_UITEST_LOGS"; then
      fail=1
    fi
  else
    echo "signal-to-row: CRATARR_UITEST_LOGS not set, no UI logs scanned"
  fi
fi

if [ "$fail" -ne 0 ]; then
  echo "check: FAILED — the logs are ios/build/check-*.log and the bundles ios/build/check-*.xcresult"
  exit 1
fi
echo "check: every suite green"
