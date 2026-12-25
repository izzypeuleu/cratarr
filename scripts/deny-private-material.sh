#!/bin/sh
# Nothing that belongs to this machine or this person reaches the public repository.
#
# The repository is public, and GitHub's secret-scanning push protection is already on: it refuses a push carrying a
# credential it recognises, server-side, and nothing here can weaken that. What it cannot see is what identifies us
# rather than authenticates us -- a LAN address, an absolute home path, an internal hostname. A secret scanner reports
# none of those, and they are exactly what leaked into ios/project.yml before it was ever pushed.
#
# So this is the second layer, and today it runs in exactly ONE place:
#   scripts/hooks/pre-commit   fast feedback, before the commit exists -- and it fails closed: no script, no commit
#
# Not in `scripts/hooks/pre-push`, which only refuses a direct push to main, and not in CI, whose
# `.github/workflows/ci.yml` runs `scripts/deny-test-edits.sh` and nothing else. So the pre-commit hook
# is the whole gate: `--no-verify` walks past it, and a clone that never ran `scripts/install-hooks.sh`
# has no check at all. Wiring it into pre-push or CI is a follow-up, not something this file may claim.
#
# Usage:
#   deny-private-material.sh staged          what is staged right now
#   deny-private-material.sh range <base>    what <base>..HEAD changed
#
# What it reads -- and the two shapes it used to miss:
#
#   * the ADDED lines of the text diff; and
#   * the CONTENT of every changed file git calls binary. A `Binary files ... differ` diff carries no lines at all, so a
#     scanner that read only `+` lines read nothing of a PNG, a compiled blob or an asset-catalog payload -- a hole
#     wide enough to carry an address or a key through a check that then says "nothing found".
#
# Patterns: RFC 1918 and the CGNAT range 100.64/10 (where a Tailscale address sits, which is what an agent pasting
# `tailscale ip` output brings along), IPv6 ULA and link-local, `.local` hostnames, macOS/Linux/Windows home
# directories, and the credential shapes GitHub also watches for. Deliberately not every IPv6 address: the loose shape
# that would match one also matches ordinary hex-and-colon runs inside a compiled file, and a checker that cries wolf
# on a build product is a checker people switch off.
#
# A file may be exempted in scripts/private-material-allow.txt when the material is legitimately upstream's (its own
# test fixtures name LAN addresses), never when it is ours.
set -eu

mode="${1:-staged}"
case "$mode" in
staged)
	diffarg="--cached"
	# A changed file's content is read from the index, which is what would be committed.
	rev=":"
	;;
range)
	diffarg="${2:?a base commit is required}...HEAD"
	rev="HEAD:"
	;;
*)
	echo "deny-private-material: unknown mode '$mode'" >&2
	exit 2
	;;
esac

root=$(git rev-parse --show-toplevel)
allow_file="$root/scripts/private-material-allow.txt"
tab=$(printf '\t')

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

# Renames are read as an add plus a delete (`--no-renames`): a new path's whole content is then scanned as added lines,
# which is stricter than following the move, and `--numstat` below names each binary file with no `=>` to unpick.
# Only the lines a change ADDS. Flagging a file's whole content would fail every touch of an upstream file that already
# names a LAN address, which teaches people to disable the check.
# shellcheck disable=SC2086 # $diffarg is a flag word, deliberately split
diff=$(git diff -U0 --no-color --no-renames --diff-filter=AM $diffarg)

added=$(printf '%s\n' "$diff" | awk '
	/^\+\+\+ b\// { file = substr($0, 7); next }
	/^\+/ && !/^\+\+\+/ { print file "\t" substr($0, 2) }
')

# The pattern block, written once and used by both scans: a second copy would be a second thing to forget.
# awk because Extended_regexp_interval_expressions are not in every grep on macOS. The line and the file are split on the
# FIRST tab only: `awk -F'\t'` with `$2` would read only the field after the first tab, so a tab-indented line (a Makefile
# recipe, a Go or TypeScript block) puts its real content in `$3` and everything past the first tab was never scanned at
# all -- a checker that reports nothing about exactly the lines most likely to hold a host address.
scan='BEGIN {
	n = 0
	# A credential, in the shapes GitHub also watches for -- cheap to repeat here, so the pre-commit hook catches it
	# before the push rather than after.
	p[n++] = "-----BEGIN [A-Z ]*PRIVATE KEY-----"
	p[n++] = "(ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}"
	p[n++] = "github_pat_[A-Za-z0-9_]{20,}"
	p[n++] = "AKIA[0-9A-Z]{16}"
	p[n++] = "xox[baprs]-"
	# Where we live. RFC 1918, then the 100.64/10 CGNAT block, anchored so a version string or a port range is not a
	# finding.
	p[n++] = "(^|[^0-9.])(10\\.[0-9]+\\.[0-9]+|192\\.168\\.[0-9]+|172\\.(1[6-9]|2[0-9]|3[01])\\.[0-9]+|100\\.(6[4-9]|[7-9][0-9]|1[01][0-9]|12[0-7]))\\.[0-9]+"
	# IPv6, only the shapes that identify rather than incidental hex: ULA (fc00::/7, where a Tailscale address
	# sits) and the link-local block. Two colon-separated groups after the prefix, so a run of hex in a compiled file
	# does not match by accident.
	p[n++] = "(^|[^0-9A-Fa-f:])[Ff][CcDd][0-9A-Fa-f]{2}:[0-9A-Fa-f]{0,4}:[0-9A-Fa-f]{0,4}:"
	p[n++] = "(^|[^0-9A-Fa-f:])[Ff][Ee]80:[0-9A-Fa-f]{0,4}:"
	# mDNS names carry the machine name; `cratarr.home` and `*.example` do not.
	p[n++] = "(^|[^A-Za-z0-9.-])[A-Za-z0-9][A-Za-z0-9-]*\\.local([^A-Za-z0-9-]|$)"
	# Absolute home directories -- at the end of a path as well as in the middle. A home path with nothing after the user
	# name used to pass, because the pattern demanded a trailing slash, which is exactly how it appears in a shell command.
	p[n++] = "/Users/[A-Za-z0-9._-]+"
	p[n++] = "/home/[A-Za-z0-9._-]+"
	p[n++] = "[A-Za-z]:[\\\\/]+(Users|Documents and Settings)[\\\\/]"
}
{
	if (binary) {
		for (i = 0; i < n; i++) {
			if ($0 ~ p[i]) { print onlyfile; exit }
		}
		next
	}
	tab = index($0, "\t")
	if (tab == 0) next
	file = substr($0, 1, tab - 1)
	line = substr($0, tab + 1)
	for (i = 0; i < n; i++) {
		if (line ~ p[i]) { print file "\t" line; next }
	}
}'

found=""
if [ -n "$added" ]; then
	found=$(printf '%s\n' "$added" | awk "$scan")
fi

# The binaries: git counts no lines for them, so the changed ones are read whole. Bounded at 8 MiB per file -- a build
# product larger than that is not where a hand-typed address hides, and reading it would make the hook slow enough to
# skip. Folded into 60 KB records so one regex never runs over a multi-megabyte line.
# shellcheck disable=SC2086 # $diffarg is a flag word, deliberately split
# `core.quotepath=false` because git quotes a path holding a non-ASCII byte, and `git show` of a
# quoted path fails silently -- which would skip that file's content without saying so.
binaries=$(git -c core.quotepath=false diff --numstat --no-color --no-renames --diff-filter=AM $diffarg |
	awk -F'\t' '$1 == "-" { print substr($0, length($1) + length($2) + 3) }')
if [ -n "$binaries" ]; then
	while IFS= read -r path; do
		[ -n "$path" ] || continue
		# Every record carries the last 256 bytes of the one before it: a shape longer than that is not
		# one of the shapes here (the longest is an IPv6 address), and without the overlap one straddling
		# a 60 KB seam was read as two halves and reported as nothing.
		hit=$(git show "$rev$path" 2>/dev/null | head -c 8388608 | tr -d '\000' | fold -w 60000 |
			awk -v overlap=256 '{
				line = carry $0
				print line
				carry = length(line) > overlap ? substr(line, length(line) - overlap) : line
			}' |
			awk -v binary=1 -v onlyfile="$path${tab}(binary: read whole, there are no lines to quote)" "$scan") || true
		if [ -n "$hit" ]; then
			found="$found
$hit"
		fi
	done <<EOF
$binaries
EOF
fi

found=$(printf '%s\n' "$found" | sed '/^[[:space:]]*$/d')
[ -n "$found" ] || exit 0

printf '%s\n' "$found" | while IFS="$tab" read -r file line; do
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
