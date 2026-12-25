#!/bin/sh
# The merge door is the reviewer's marker at the current head, and nothing else.
#
# GitHub refuses a formal approval from the account that authored the pull request, so the review arrives as a comment:
# a headline (`Review: **Approved (LGTM)**`) and a trailer naming the head it reviewed
# (`<!-- agy-pr-review: <sha> -->`). The merge gate reads that comment. Nothing else in the toolchain can read it --
# `gh pr merge`, the web button and any future tool all go straight to the API, which is how a merge happened by hand
# once already.
#
# This script turns the comment into a status check. Make that check required in the repository ruleset pinned to the
# GitHub Actions app, and every path to a merge requires the marker at the head it is merging. A push moves the head,
# the check goes red again, and the approval must be re-earned -- which is exactly the rule the gate already claimed.
#
# Usage: scripts/gate/approval-gate.sh <owner/repo> <pr number> [--check-run]
#   Without --check-run it only reports the verdict, which is how it can be tested against a real pull request.
set -eu

repo="${1:?owner/repo}"
pr="${2:?pull request number}"
mode="${3:-report}"

head=$(gh api "repos/$repo/pulls/$pr" --jq .head.sha)
short=$(printf %s "$head" | cut -c1-8)

# The newest comment that names this exact head. An older marker belongs to an older head and approves nothing --
# that is the whole point of naming a sha in it.
body=$(gh api "repos/$repo/issues/$pr/comments" --paginate \
	--jq "[.[] | select(.body | contains(\"agy-pr-review: \" + \"$head\"))] | if length == 0 then \"\" else .[-1].body end" \
	2>/dev/null || echo "")

if printf '%s' "$body" | grep -q 'Review: \*\*Approved (LGTM)\*\*'; then
	conclusion=success
	summary="A review approved $short. The marker names this exact head, so this head may merge."
else
	conclusion=failure
	summary="No Approved (LGTM) review names $short. A push since the last review leaves the earlier marker pointing at the old head, so the approval is not this head's."
fi

echo "approval-gate: $pr at $short -> $conclusion"
echo "  $summary"

if [ "$mode" = "--check-run" ]; then
	gh api --method POST "repos/$repo/check-runs" \
		-f name="approval-gate" \
		-f "head_sha=$head" \
		-f status=completed \
		-f "conclusion=$conclusion" \
		-f "output[title]=approval" \
		-f "output[summary]=$summary" >/dev/null
	echo "  check run recorded for $short"
fi
