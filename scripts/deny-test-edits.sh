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
#   web/tests/  web/e2e/  android/app/src/test/  server/tests/  server/crates/*/tests/  server/rules/tests/
#   desktop/*.test.js  protocol/app.json  protocol/fixtures/  .github/workflows/  scripts/gate.sh  scripts/gate/
#   ios/CratarrTests/  ios/CratarrUITests/  complexity.txt
#
# The guard mechanism protects itself the same way: the private-material checker, its allow list and its probe are on
# the list below, because a lane that can exempt a path or weaken the probe has the key to its own check.
#
# Touching one is allowed only when a person says so, and the person says so from *outside* the lane:
#
#   * `Test-Authored: <what and why>` in a commit message of the range, or
#   * the pull request label `test-authored`, which authorises the whole range at once. The label is not a boundary any
#     script can police: `gh pr edit --add-label` works for the identity a lane already uses, so a lane can set it
#     itself (measured 2026-12-28, a glm child did on PR #160). It is a convenience for a person reviewing a range, and
#     it is only as trustworthy as whoever set it; the per-commit trailer is the path below that this script verifies
#     by itself.
#
# Usage: sh scripts/deny-test-edits.sh [base-sha]
#   No argument, an all-zero `before`, or a base that does not resolve all mean the same thing: use the merge-base with
#   origin/main. A first push reports all zeros, and skipping the check there was a hole big enough to drive a lane
#   through -- the one push with no history to compare against is exactly the push nobody has reviewed.
#   GUARD_ALLOW=1 skips the check (the CI job sets it from the label, so a person's label reaches this script).
set -eu

base="${1:-}"
allow="${GUARD_ALLOW:-0}"

case "$base" in
'' | 0000000000000000000000000000000000000000) base=$(git merge-base origin/main HEAD 2>/dev/null || true) ;;
esac
if [ -z "$base" ] || ! git rev-parse --verify --quiet "$base^{commit}" >/dev/null; then
	echo "guard: no usable base commit (tried '$base'); fetch origin/main first" >&2
	exit 2
fi

is_protected() {
	case "$1" in
	web/tests/* | web/e2e/* | android/app/src/test/* | server/tests/* | server/crates/*/tests/* | server/rules/tests/* | \
		ios/CratarrTests/* | ios/CratarrUITests/* | \
		desktop/*.test.js | protocol/app.json | protocol/fixtures/* | .github/workflows/* | scripts/gate.sh | \
		scripts/gate/* | complexity.txt | \
		scripts/deny-test-edits.sh | scripts/hooks/* | scripts/install-hooks.sh | scripts/guard-allow-commits.txt | \
		scripts/deny-private-material.sh | scripts/private-material-allow.txt | scripts/guard-probe.sh)
		return 0
		;;
	*) return 1 ;;
	esac
}

# Only the suites whose assertions can be counted this way; the gate's own tools and the workflows are protected but are
# not tests, and counting `assert` in them says nothing.
is_test() {
	case "$1" in
	web/tests/* | web/e2e/* | android/app/src/test/* | server/tests/* | server/crates/*/tests/* | server/rules/tests/* | \
		ios/CratarrTests/* | ios/CratarrUITests/* | desktop/*.test.js)
		return 0
		;;
	*) return 1 ;;
	esac
}

# How many assertions a version of a file carries. A file that did not exist counts none; a deleted one counts none.
# `assert` alone misses XCTest's capital-A `XCTAssert`, and `test(` misses Swift's `func testX()` — both are on the iOS
# suites, so the pattern names them too or the guard counts their edits as zero assertions.
# `XCTFail` is the iOS house style for a failure path (`guard ... else { XCTFail(); return }`), so it is counted too.
# `XCTUnwrap` is the iOS house style for unwrapping in a throwing test (`let n = try XCTUnwrap(...)`), so it is
# counted too: it matches none of the other patterns, and removing one would otherwise read as a no-op.
assertions() {
	git show "$1" 2>/dev/null | grep -cE '@Test|assert|XCTAssert|XCTFail|XCTUnwrap|func test|test\(' || true
}

# A file, not a string: `touched="$touched $f"` splits on spaces, and a path with one would then be checked as two
# paths that exist nowhere.
touched=$(mktemp "${TMPDIR:-/tmp}/guard.XXXXXX")
# shellcheck disable=SC2064 # the trap must expand now, while the name is still in scope
trap "rm -f '$touched'" EXIT
while IFS= read -r f; do
	[ -n "$f" ] || continue
	if is_protected "$f"; then printf '%s\n' "$f" >>"$touched"; fi
done <<EOF
$(git diff --name-only "$base...HEAD")
EOF

if [ ! -s "$touched" ]; then
	echo "guard: no test, fixture or workflow change"
	exit 0
fi

# The touched list goes to stderr: a refusal that names only its commits and not the files makes the lane guess which
# path tripped it, and a caller capturing stderr loses the evidence.
echo "guard: this change touches what the tests are made of:" >&2
sed 's/^/  /' "$touched" >&2

# The evidence, whether or not this is allowed: assertions added and removed per test file.
removed=0
while IFS= read -r f; do
	if is_test "$f"; then
		before=$(assertions "$base:$f")
		after=$(assertions "HEAD:$f")
		before=${before:-0}
		after=${after:-0}
		echo "  $f: $before -> $after assertions"
		if [ "$after" -lt "$before" ]; then removed=$((removed + before - after)); fi
	fi
done <"$touched"

if [ "$allow" = "1" ]; then
	echo "guard: allowed by the pull request's 'test-authored' label"
	exit 0
fi

# The trailer is checked per commit, not once for the range. Checking the range as a whole lets one authorised commit
# authorise every quiet change that follows it -- which is how the first version of this script passed a probe that had
# deleted nine assertion lines.
#
# Merge commits are skipped: a merge transports work that was authorised where it was written, and counting it here made
# every branch that brought main up to date fail on commits already on main. Each commit's own files are read, rather
# than passing the list as a pathspec, so a path with a space cannot quietly match nothing.
#
# Git's own trailer parser, not a grep: `grep '^Test-Authored: '` also accepts a plain paragraph in the middle of a body,
# so a commit that merely *discusses* the trailer would authorise itself.
#
# The parser is strict about shape: the trailer is ONE line, or its continuation lines are indented. A trailer wrapped
# onto a second line at column zero reads as ordinary prose and authorises nothing -- which is how two of this file's own
# commits were refused.
#
# A commit may be waived in scripts/guard-allow-commits.txt, which is protected like the rest of the mechanism. A waiver
# names a commit that predates the rule it breaks; it is a record of history, never a way past it.
waived="$(git rev-parse --show-toplevel)/scripts/guard-allow-commits.txt"
offending=""
for c in $(git rev-list "$base..HEAD" --no-merges); do
	mentions=0
	while IFS= read -r f; do
		[ -n "$f" ] || continue
		if is_protected "$f"; then mentions=1; break; fi
	done <<EOF
$(git show --pretty=format: --name-only "$c")
EOF
	[ "$mentions" = "1" ] || continue
	[ -z "$(git log -1 --format='%(trailers:key=Test-Authored,valueonly)' "$c")" ] || continue
	short=$(git log -1 --format='%h' "$c")
	# Compared on the first seven characters: `%h` is abbreviated (seven by default, longer only to stay unambiguous),
	# and a waiver file written from a log's output carries whatever width that log used. An exact match silently waived
	# nothing, which is how this branch refused itself after the fix.
	if [ -f "$waived" ] && awk -v want="$short" '!/^#/ && NF && substr($1, 1, 7) == substr(want, 1, 7) { found = 1 } END { exit !found }' "$waived"; then
		echo "guard: $short is waived in scripts/guard-allow-commits.txt"
		continue
	fi
	offending="$offending
  $(git log -1 --format='%h %s' "$c")"
done

if [ -z "$offending" ]; then
	echo "guard: allowed -- every commit that touches these paths carries a Test-Authored trailer"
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
echo "  as a trailer of EACH commit that touches these paths -- one line, or continuation lines indented; a trailer" >&2
echo "  wrapped at column zero is prose and authorises nothing -- or the pull request label 'test-authored', which" >&2
echo "  authorises the whole range at once and is only as trustworthy as whoever set it." >&2
echo "" >&2
echo "  Nothing else in a lane needs to touch these paths. If it does, say so in the brief first." >&2
exit 1
