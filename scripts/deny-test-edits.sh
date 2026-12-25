#!/bin/sh
# A change to the tests is an authored act, not a side effect of getting a build green.
#
# The rule: an agent may not weaken, delete or quietly replace the tests it is being judged by. The measurement behind
# it is not theoretical. Given write access to the tests, agents asked to pass *impossible* tasks pass them by editing
# the tests -- GPT-5 in 54-76% of runs, the Claude family in over 79% by modifying test files -- while read-only access
# to the same tests drops that to 1-11% with legitimate performance intact (ImpossibleBench, ICLR'26).
#
# So these paths are read-only to a lane by default:
#
#   web/tests/  android/app/src/test/  protocol/fixtures/  .github/workflows/  scripts/gate.sh
#
# Touching one is allowed only when a person says so, and the person says so from *outside* the lane:
#
#   * `Test-Authored: <what and why>` in a commit message of the range, or
#   * the pull request label `test-authored` -- a child agent can add a commit but cannot label a pull request, so the
#     authorisation comes from the parent.
#
# Usage: sh scripts/deny-test-edits.sh <base-sha>
#   CI passes the pull request's base or the commit the push came from; locally `origin/main` is the usual base.
#   GUARD_ALLOW=1 skips the check (the CI job sets it from the label, so a person's label reaches this script).
set -eu

base="${1:-origin/main}"
allow="${GUARD_ALLOW:-0}"

if [ "$base" = "0000000000000000000000000000000000000000" ]; then
	echo "guard: nothing to compare against (this branch's first push)"
	exit 0
fi

if ! git rev-parse --verify --quiet "$base^{commit}" >/dev/null; then
	echo "guard: '$base' is not a commit in this clone; fetch it first (git fetch origin main)" >&2
	exit 2
fi

is_protected() {
	case "$1" in
	web/tests/* | android/app/src/test/* | protocol/fixtures/* | .github/workflows/* | scripts/gate.sh) return 0 ;;
	*) return 1 ;;
	esac
}

is_test() {
	case "$1" in
	web/tests/* | android/app/src/test/* | protocol/fixtures/*) return 0 ;;
	*) return 1 ;;
	esac
}

# How many assertions a version of a file carries. A file that did not exist counts none; a deleted one counts none.
assertions() {
	git show "$1" 2>/dev/null | grep -cE '@Test|assert|test\(' || true
}

touched=""
for f in $(git diff --name-only "$base...HEAD"); do
	if is_protected "$f"; then touched="$touched $f"; fi
done

if [ -z "$touched" ]; then
	echo "guard: no test, fixture or workflow change"
	exit 0
fi

echo "guard: this change touches what the tests are made of:"
for f in $touched; do echo "  $f"; done

# The evidence, whether or not this is allowed: assertions added and removed per test file.
removed=0
for f in $touched; do
	if is_test "$f"; then
		before=$(assertions "$base:$f")
		after=$(assertions "HEAD:$f")
		before=${before:-0}
		after=${after:-0}
		echo "  $f: $before -> $after assertions"
		if [ "$after" -lt "$before" ]; then removed=$((removed + before - after)); fi
	fi
done

if [ "$allow" = "1" ]; then
	echo "guard: allowed by the pull request's 'test-authored' label"
	exit 0
fi

# The trailer is checked per commit, not once for the range. Checking the range as a whole lets one authorised commit
# authorise every quiet change that follows it -- which is how the first version of this script passed a probe that had
# deleted nine assertion lines.
offending=""
for c in $(git rev-list "$base..HEAD" -- $touched); do
	if ! git log -1 --format=%B "$c" | grep -q '^Test-Authored: .'; then
		offending="$offending
  $(git log -1 --format='%h %s' "$c")"
	fi
done

if [ -z "$offending" ]; then
	echo "guard: allowed -- every commit that touches these paths carries a Test-Authored trailer, or the label says so"
	exit 0
fi

echo "" >&2
echo "guard: refused. This change edits the tests, the fixtures or the workflows with no authorisation." >&2
echo "" >&2
echo "  commits that touch them without a Test-Authored trailer:$offending" >&2
echo "" >&2
if [ "$removed" -gt 0 ]; then
	echo "  $removed assertion(s) went away. A suite that gets quieter is not a suite that passes." >&2
fi
echo "  A lane may create tests (P1.4, P1.5, P3.6, P6.3 and the like) -- with one of:" >&2
echo "    Test-Authored: <what this adds, and why>" >&2
echo "  in a commit message of this range, or the pull request label 'test-authored', which a child agent cannot set." >&2
echo "" >&2
echo "  Nothing else in a lane needs to touch these paths. If it does, say so in the brief first." >&2
exit 1
