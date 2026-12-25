#!/bin/sh
# Turns the hooks in scripts/hooks on for this clone.
#
# They are copied into git's *common* hooks directory, not activated through core.hooksPath. Two reasons:
#   * the common directory is shared by the main checkout and every worktree, so one install covers all the lanes; and
#   * core.hooksPath points at a working tree, and a branch switch would take the hooks away with the branch. A file in
#     .git/hooks is there whatever is checked out.
#
# Re-run this after changing anything in scripts/hooks.
set -eu

root=$(git rev-parse --show-toplevel)
src="$root/scripts/hooks"

if [ ! -d "$src" ]; then
	echo "install-hooks: $src is missing; run this from the repository" >&2
	exit 1
fi

dest="$(git rev-parse --path-format=absolute --git-common-dir)/hooks"
mkdir -p "$dest"

for hook in "$src"/*; do
	name=$(basename "$hook")
	cp "$hook" "$dest/$name"
	chmod +x "$dest/$name"
	echo "  installed $name"
done

echo "hooks installed in $dest"
echo "  pre-commit  -- no commit on main"
echo "  commit-msg  -- a change to the tests says Test-Authored: in its message"
echo "  pre-push    -- no direct push to main (ALLOW_MAIN_PUSH=1 for the owner)"
echo ""
echo "Prove they do what they say (21 cases, a throwaway repository each):"
echo "  sh scripts/guard-probe.sh"
