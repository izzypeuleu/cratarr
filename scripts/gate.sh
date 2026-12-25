#!/bin/sh
# The gate (0.19, decision 0114: proof as code): one command the repository holds, run from a clean checkout of a commit, so
# the answer is the commit's and no file of the machine's working tree is in it.
#
#   scripts/gate.sh fast [commit]                  the fast tier
#   scripts/gate.sh full [commit]                  the full tier
#   (both on the project's own machines, nothing pushed for them: the owner, 2026-12-07)
#   scripts/gate.sh ratchet start|shrink [commit]  complexity.txt written from the tools' scores, into this checkout
#
# fast: the version numbers; the server's dependencies (cargo-deny against server/deny.toml: advisories, licences, duplicate
#   versions, sources; the Dockerfile's deny stage, which compiles nothing); the page's unit tests, its check and its complexity report; the desktop app's tests and check;
#   Android's unit tests; the pure core's tests (the Dockerfile's pure stage); Clippy's complexity scores, which type-check
#   the server's every target, and detekt's (its complexity-report stage); the ratchet (scripts/gate/complexity.mjs).
# full: the fast tier, then every server test (scripts/server-tests.sh all, the Dockerfile's test-report stage: nextest's ci
#   profile, its JUnit reports and flaky tests counted), the image, the browser suite on it (scripts/browser-e2e.sh), the
#   one-line edits timed (scripts/gate/edits.sh, the Dockerfile's edits stage: a line each, kept in the note), and the
#   commit's red run: the test its `Red-Test:` trailer names (a test file or a cargo filter) must fail on the commit before
#   it, a test having run and failed (not a build, a load or a name that matches nothing), and pass on the commit.
#
# commit: HEAD unless named. Each step runs whatever the one before answered, its output in .gate/<step>.log of the checkout;
# a failed step's last lines are shown. The answer, one line a step (its name, its status, its seconds, the crates it
# compiled) and the tier's, is appended to the commit's git note (refs/notes/gate: `git notes --ref=gate show <commit>`),
# kept on this machine and never pushed. The checkout goes after the run; GATE_KEEP=1 keeps it and says where.
#
# Needs git, docker with buildx, Node 24 with corepack, a JDK 21 and the Android SDK; the full tier the browser suite's
# Chromium (CHROMIUM, see scripts/browser-e2e.sh). GATE_CACHE=gha: each docker build cached in GitHub's cache, a scope a
# target (CI); gha-read reads it and writes nothing (CI off main).
set -eu
# The repository's own path as its tools read it: on Git for Windows the drive form (C:/…), for MSYS_NO_PATHCONV below leaves
# a /c/… path untranslated and Windows' git cannot open it (the gate's first run on a Windows machine, 2026-12-07).
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*) REPO=$(cd "$(dirname "$0")/.." && pwd -W) ;;
  *) REPO=$(cd "$(dirname "$0")/.." && pwd) ;;
esac
export MSYS_NO_PATHCONV=1
# Node's tools as installed on Windows (fnm's and npm's shell launchers) find themselves through MSYS's path conversion: with
# it off they hand node a /c/… path it cannot open. They run with it back on.
js() { env -u MSYS_NO_PATHCONV "$@"; }

tier=${1:-}
case "$tier" in
fast)
  commit=${2:-HEAD}
  ;;
full)
  commit=${2:-HEAD}
  ;;
ratchet)
  how=${2:-}
  case "$how" in start | shrink) ;; *) echo "ratchet start|shrink [commit]" >&2 && exit 2 ;; esac
  commit=${3:-HEAD}
  ;;
*)
  echo "fast|full [commit], or ratchet start|shrink [commit]" >&2
  exit 2
  ;;
esac
sha=$(git -C "$REPO" rev-parse --verify "$commit^{commit}")

# A folder as Node and docker on Windows read it (C:/x); elsewhere the folder itself.
native() {
  case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) (cd "$1" && pwd -W) ;;
    *) (cd "$1" && pwd) ;;
  esac
}

WORK=$(native "$(mktemp -d)")  # drive form on Git for Windows: git and docker are handed the same place
TREE=$WORK/tree
RED=$WORK/red
OUT=$TREE/.gate
git -C "$REPO" worktree add --quiet --detach "$TREE" "$sha"
mkdir -p "$OUT/complexity"
finish() {
  if [ "${GATE_KEEP:-}" = 1 ]; then
    echo "the checkout, kept: $TREE"
    return
  fi
  for t in "$RED" "$TREE"; do
    if [ -d "$t" ]; then git -C "$REPO" worktree remove --force "$t"; fi
  done
  rmdir "$WORK"
}
trap finish EXIT

failed=0
: >"$OUT/summary"

# step <name> <command...>: the command in the checkout, its output in .gate/<name>.log, its line in the summary.
step() {
  name=$1
  shift
  start=$(date +%s)
  if (cd "$TREE" && "$@") >"$OUT/$name.log" 2>&1; then s=0; else s=$?; fi
  crates=$(grep -c ' Compiling ' "$OUT/$name.log" || true)
  line="$name $s $(($(date +%s) - start))s $crates crates compiled"
  echo "$line" | tee -a "$OUT/summary"
  if [ "$s" -ne 0 ]; then
    failed=1
    tail -n 40 "$OUT/$name.log"
  fi
}

# build <target> [args...]: one of the Dockerfile's stages, from the checkout (or the folder RED_FROM names).
build() {
  target=$1
  shift
  set -- --progress=plain --target "$target" "$@"
  case "${GATE_CACHE:-}" in
  gha) set -- "$@" --cache-from "type=gha,scope=gate-$target" --cache-to "type=gha,mode=max,scope=gate-$target,ignore-error=true" ;;
  gha-read) set -- "$@" --cache-from "type=gha,scope=gate-$target" ;;
  esac
  docker build "$@" -f "$(native "$TREE")/Dockerfile" "$(native "${RED_FROM:-$TREE}")"
}

# take <target> <folder>: a report stage's files, into .gate/<folder>.
take() {
  mkdir -p "$OUT/$2"
  build "$1" -o "type=local,dest=$(native "$OUT/$2")"
}

versions() { sh scripts/version.sh --check; }
deny() { build deny; }
# Each step's commands chained: a step runs in an `if`, where `set -e` stops nothing.
page() {
  cd web && js corepack pnpm install --frozen-lockfile || return 1
  js corepack pnpm check || return 1
  # The judge that decides whether a failure is new carries its own tests: a check that sets the gate's colour has to be
  # right, and "it worked when I tried it" is not a test.
  js node --test ../scripts/gate/no-new-failures.test.mjs || return 1
  # The tests are judged against web/tests/known-failures.txt rather than by their exit status: three failures predate
  # every change we make, and a gate that is red no matter what says nothing about the change being tested. The suite's
  # own exit code is deliberately not trusted -- the judge reads the results, and refuses a log that is incomplete.
  js corepack pnpm test:tap >"../.gate/page-tests.tap" 2>&1 || true
  js node ../scripts/gate/no-new-failures.mjs "../.gate/page-tests.tap" "../web/tests/known-failures.txt" 2
}
desktop() { cd desktop && js npm ci && js npm test && js npm run check; }
android() { cd android && ./gradlew --console=plain testDebugUnitTest; }
pure() { js node --test scripts/gate/no-new-rust-failures.test.mjs && take pure-report pure-tests && js node scripts/gate/no-new-rust-failures.mjs .gate/pure-tests server/tests/known-failures.txt; }
# The tools' scores: the server's and Android's from the image (first: their export fills the folder), the page's after.
complexity() { take complexity-report complexity && cd web && js corepack pnpm install --frozen-lockfile && js corepack pnpm complexity; }
ratchet() { js node scripts/gate/complexity.mjs "$1" .gate/complexity "$2"; }

# Every server test: the stage passes so its report can be taken out; the answer is the list's status.
server_tests() {
  take test-report server-tests && cat .gate/server-tests/steps &&
    echo "flaky: $(cat .gate/server-tests/junit-*.xml 2>/dev/null | grep -c '<flakyFailure' || true)" &&
    test "$(cat .gate/server-tests/status)" = 0
}
# The image: the Dockerfile's last stage, which has no name.
image() { docker build --progress=plain -t "cratarr:gate-$sha" -f "$(native "$TREE")/Dockerfile" "$(native "$TREE")"; }
browser() { sh scripts/browser-e2e.sh "cratarr:gate-$sha"; }
# The one-line edits, timed (timing as a series): each edit's line into the summary, so the commit's note keeps it.
edits() { take edits-report edits && sed 's/^/  /' .gate/edits/times | tee -a .gate/summary && test "$(cat .gate/edits/status)" = 0; }

# The red run's test, as nextest's arguments: a test file of a crate or of the server, or a cargo filter over the workspace.
red_args() {
  case "$1" in
    server/crates/*/tests/*.rs)
      c=${1#server/crates/}
      t=${1##*/}
      echo "-p cratarr-${c%%/*} --test ${t%.rs}"
      ;;
    server/tests/*.rs)
      t=${1##*/}
      echo "-p cratarr-server --test ${t%.rs}"
      ;;
    *.rs | */*)
      echo ""
      ;;
    *) echo "--workspace $1" ;;
  esac
}

# red <what>: the commit's red run. A page test runs in Node, on the checkout before and the checkout; a server test in the
# Dockerfile's red stage, the green's Dockerfile building both (the earlier commit's files, its context).
red() {
  test=$1
  case "$test" in
    web/tests/*.test.ts)
      git -C "$REPO" worktree add --quiet --detach "$RED" "$sha^" || return 1
      file=${test#web/}
      if [ ! -f "$RED/$test" ]; then echo "not a red: $test is not in the commit before" && return 1; fi
      if (cd "$RED/web" && js corepack pnpm install --frozen-lockfile && js node --experimental-strip-types --import ./tests/ts-resolve.mjs --test "$file") >"$OUT/red-before.log" 2>&1; then
        echo "not a red: $test passes without the change" && return 1
      fi
      grep -q AssertionError "$OUT/red-before.log" || { echo "not a red: $test failed, but on no assertion" && tail -n 20 "$OUT/red-before.log" && return 1; }
      cd web && js corepack pnpm install --frozen-lockfile && js node --experimental-strip-types --import ./tests/ts-resolve.mjs --test "$file"
      ;;
    *)
      args=$(red_args "$test")
      if [ -z "$args" ]; then echo "not a test file or a cargo filter: $test" && return 1; fi
      git -C "$REPO" worktree add --quiet --detach "$RED" "$sha^" || return 1
      mkdir -p "$OUT/red-before" "$OUT/red-after"
      RED_FROM=$RED build red-report --build-arg "RED_ARGS=$args" -o "type=local,dest=$(native "$OUT/red-before")" || return 1
      build red-report --build-arg "RED_ARGS=$args" -o "type=local,dest=$(native "$OUT/red-after")" || return 1
      before=$(cat "$OUT/red-before/status")
      case "$before" in
        100) grep -q 'panicked at' "$OUT/red-before/red.log" || { echo "not a red: no test failed by a panic" && return 1; } ;;
        0) echo "not a red: $test passes without the change" && return 1 ;;
        4) echo "not a red: no test by that name before the change" && return 1 ;;
        101) echo "not a red: it does not build without the change" && tail -n 30 "$OUT/red-before/red.log" && return 1 ;;
        *) echo "not a red: nextest's status $before" && tail -n 30 "$OUT/red-before/red.log" && return 1 ;;
      esac
      echo "red before: $before; after: $(cat "$OUT/red-after/status")"
      test "$(cat "$OUT/red-after/status")" = 0
      ;;
  esac
}

echo "gate $tier ${how:-} $sha"
case "$tier" in
ratchet)
  step complexity complexity
  if [ "$failed" = 0 ]; then step ratchet ratchet "$how" "$(native "$REPO")/complexity.txt"; fi
  exit "$failed"
  ;;
esac

step versions versions
step deny deny
step page page
step desktop desktop
step android android
step pure pure
step complexity complexity
step ratchet ratchet check complexity.txt
if [ "$tier" = full ]; then
  step server-tests server_tests
  step image image
  step browser browser
  step edits edits
  red_test=$(git -C "$REPO" log -1 --format='%(trailers:key=Red-Test,valueonly,separator=%x20)' "$sha" | tr -d '\n')
  if [ -n "$red_test" ]; then
    step red red "$red_test"
  else
    echo "red: no Red-Test trailer, no red run" | tee -a "$OUT/summary"
  fi
fi
echo "$tier: $([ "$failed" = 0 ] && echo passed || echo failed)" | tee -a "$OUT/summary"

{
  echo "$tier $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  cat "$OUT/summary"
} | git -C "$REPO" notes --ref=gate append -F - "$sha"
exit "$failed"
