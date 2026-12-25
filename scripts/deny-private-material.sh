#!/bin/sh
# Nothing that belongs to this machine or this person reaches the public repository.
#
# The repository is public, and GitHub's secret-scanning push protection is already on: it refuses a push carrying a
# credential it recognises, server-side, and nothing here can weaken that. What it cannot see is what identifies us
# rather than authenticates us -- a LAN address, an absolute home path, an internal hostname. A secret scanner reports
# none of those, and they are exactly what leaked into ios/project.yml before it was ever pushed.
#
# So this is the second layer, and it runs in both places it can:
#   scripts/hooks/pre-commit   fast feedback, before the commit exists
#   the `guard` job in CI      cannot be skipped with --no-verify, and evaluates the pushed range
#
# Usage:
#   deny-private-material.sh staged          what is staged right now
#   deny-private-material.sh range <base>    what <base>..HEAD changed
#
# A file may be exempted in scripts/private-material-allow.txt when the material is legitimately upstream's (its own
# test fixtures name LAN addresses), never when it is ours.
set -eu

mode="${1:-staged}"
case "$mode" in
staged) range="" ;;
range) range="${2:?a base commit is required}" ;;
*)
	echo "deny-private-material: unknown mode '$mode'" >&2
	exit 2
	;;
esac

root=$(git rev-parse --show-toplevel)
allow_file="$root/scripts/private-material-allow.txt"

# Paths that may contain what the patterns below look for, and why.
allowed() {
	[ -f "$allow_file" ] || return 1
	while IFS= read -r pattern; do
		case "$pattern" in '' | '#'*) continue ;; esac
		# shellcheck disable=SC2254 # the pattern is a glob on purpose
		case "$1" in $pattern) return 0 ;; esac
	done <"$allow_file"
	return 1
}

# Only the lines a change ADDS. Flagging a file's whole content would fail every touch of an upstream file that
# already names a LAN address, which teaches people to disable the check.
if [ -n "$range" ]; then
	diff=$(git diff -U0 --no-color --diff-filter=AMR "$range"...HEAD)
else
	diff=$(git diff -U0 --no-color --cached --diff-filter=AMR)
fi

added=$(printf '%s\n' "$diff" | awk '
	/^\+\+\+ b\// { file = substr($0, 7); next }
	/^\+/ && !/^\+\+\+/ { print file "\t" substr($0, 2) }
')

[ -n "$added" ] || exit 0

# awk because Extended_regexp_interval_expressions are not in every grep on macOS. The line and the file are split on the
# FIRST tab only: `awk -F'	'` with `$2` would read only the field after the first tab, so a tab-indented line (a Makefile
# recipe, a Go or TypeScript block) puts its real content in `$3` and everything past the first tab was never scanned at
# all -- a checker that reports nothing about exactly the lines most likely to hold a host address.
found=$(printf '%s\n' "$added" | awk -v OFS='	' '
	BEGIN {
		n = 0
		# A credential, in the shapes GitHub also watches for -- cheap to repeat here, so the pre-commit hook catches
		# it before the push rather than after.
		p[n++] = "-----BEGIN [A-Z ]*PRIVATE KEY-----"
		p[n++] = "(ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}"
		p[n++] = "github_pat_[A-Za-z0-9_]{20,}"
		p[n++] = "AKIA[0-9A-Z]{16}"
		p[n++] = "xox[baprs]-"
		# Where we live: RFC 1918 addresses, and absolute home directories.
		p[n++] = "(^|[^0-9.])(10\\.[0-9]+\\.[0-9]+|192\\.168\\.[0-9]+|172\\.(1[6-9]|2[0-9]|3[01])\\.[0-9]+)\\.[0-9]+"
		p[n++] = "/Users/[A-Za-z0-9._-]+/"
		p[n++] = "/home/[A-Za-z0-9._-]+/"
	}
	{
		tab = index($0, "	")
		if (tab == 0) next
		file = substr($0, 1, tab - 1)
		line = substr($0, tab + 1)
		for (i = 0; i < n; i++) {
			if (line ~ p[i]) { print file, line; next }
		}
	}
')

[ -n "$found" ] || exit 0

reported=""
printf '%s\n' "$found" | while IFS='	' read -r file line; do
	allowed "$file" && continue
	printf '%s\t%s\n' "$file" "$line"
done >"${TMPDIR:-/tmp}/deny-private-material.$$"

if [ -s "${TMPDIR:-/tmp}/deny-private-material.$$" ]; then
	echo "deny-private-material: this would publish what belongs to this machine:" >&2
	cut -f1 "${TMPDIR:-/tmp}/deny-private-material.$$" | sort -u | sed 's/^/  /' >&2
	echo "" >&2
	echo "  This repository is public. Replace the value with a placeholder, read it from configuration, or move it" >&2
	echo "  outside the tree (~/.hermes/notes/) -- and if it is genuinely upstream's own fixture, add the path to" >&2
	echo "  scripts/private-material-allow.txt with the reason." >&2
	rm -f "${TMPDIR:-/tmp}/deny-private-material.$$"
	exit 1
fi

rm -f "${TMPDIR:-/tmp}/deny-private-material.$$"
exit 0
