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

owner=${repo%%/*}

head=$(gh api "repos/$repo/pulls/$pr" --jq .head.sha)
short=$(printf %s "$head" | cut -c1-8)

# The newest comment that names this exact head, from someone entitled to approve it.
#
# The repository is public, so without the author filter any GitHub account on the internet could post
# `Review: **Approved (LGTM)**` with a marker naming the head and open the merge door by itself. Only the owner and
# collaborators count; the reviewer posts with the owner's token, so the owner is enough.
#
# `--slurp` because `--paginate` runs the jq filter once per page: asking for "the newest match" per page returns the
# newest on *each* page, not across all of them.
comments=$(gh api "repos/$repo/issues/$pr/comments" --paginate --slurp)

# No `|| echo ""` fallback: a rate limit or a network failure must not read as "no approval" and quietly close the door,
# nor as an error shown as a verdict. `set -eu` aborts, which is the honest outcome.
body=$(printf '%s' "$comments" | jq -r --arg head "$head" --arg owner "$owner" '
	[ .[][]
	  | select(.body | contains("agy-pr-review: " + $head))
	  | select(.user.login == $owner)
	  | select(.author_association == "OWNER" or .author_association == "COLLABORATOR" or .author_association == "MEMBER")
	] | if length == 0 then "" else .[-1].body end')

if printf '%s' "$body" | grep -q '^Review: \*\*Approved (LGTM)\*\*'; then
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

# The exit status matters as a second, independent signal. The job in approval.yml must NOT be named `approval-gate` --
# when it was, GitHub created a job check run with the same name, and that one was green because this script always
# exited 0. A required check would then have been satisfied by the job's own success while the head was unapproved,
# which is the exact failure mode this whole mechanism exists to prevent.
[ "$conclusion" = "success" ] || exit 1
