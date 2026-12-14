#!/bin/sh
# SHA256SUMS of every file a release holds, uploaded to it (the release workflow's last job): `release-sums.sh <tag> <repo>`.
# A release with no files (the image alone, on ghcr.io; the Android app's job skipped without its key) has nothing to sum
# and ends well: GitHub's download of no files fails, so the files are listed first (0.19, the gate's fixed-first). Its old
# SHA256SUMS is never among what is summed. POSIX sh (the proof's image has no bash); tested in
# server/crates/domain/tests/release_sums.rs.
set -eu

tag=${1:?the release tag}
repo=${2:?the repository, owner/name}

listed=$(gh release view "$tag" --repo "$repo" --json assets --jq '.assets[].name')
files=$(printf '%s\n' "$listed" | grep -vx 'SHA256SUMS' || true)
if [ -z "$files" ]; then
  echo "Release $tag holds no files: no SHA256SUMS."
  exit 0
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
gh release download "$tag" --repo "$repo" --dir "$work/files"
rm -f "$work/files/SHA256SUMS"
(cd "$work/files" && sha256sum -- *) > "$work/SHA256SUMS"
gh release upload "$tag" --repo "$repo" "$work/SHA256SUMS" --clobber
