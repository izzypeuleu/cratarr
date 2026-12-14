#!/bin/sh
# The page's generated types (web/src/lib/generated): the one step that writes them. ts-rs's own way to export, `cargo test
# export_bindings` (each `ts(export)` type a test of that name, writing the type and the types it uses), run in the server's
# own build image (the Dockerfile's source stage: its Rust and the packages the build needs) into a fresh folder; the committed folder then becomes exactly
# that folder, a type gone taking its file with it. A test run alone writes a scratch folder under the build's
# (.cargo/config.toml), never this one.
#   scripts/generated-types.sh          write web/src/lib/generated, naming each file written or deleted
#   scripts/generated-types.sh --check  exit 1, naming the files, where the committed folder is not what the step writes
set -eu
cd "$(dirname "$0")/.."

# The fresh folder: the one mktemp made, checked before anything is written to it or deleted with it.
fresh=$(mktemp -d)
made() {
  [ -n "$fresh" ] && [ -d "$fresh" ] && case "$fresh" in */tmp.*) true ;; *) false ;; esac
}
made || { echo "mktemp -d made no folder to export into: '$fresh'" >&2; exit 1; }
trap 'made && rm -rf -- "$fresh"' EXIT

# On cargo test, not nextest: ts-rs keeps which types it wrote into a shared file per process, and nextest gives each test
# its own.
image=$(docker build -q --target source .)
docker run --rm -v "$(pwd):/src" -v "$fresh:/fresh" -w /src/server -e CARGO_TARGET_DIR=/tmp/t -e TS_RS_EXPORT_DIR=/fresh \
  -e OWNER="$(id -u):$(id -g)" "$image" sh -c '
  set -e
  cargo test --locked --workspace --quiet export_bindings >/dev/null
  chown -R "$OWNER" /fresh
'

# Each committed file, by its name alone, under the one fixed folder.
for path in "$fresh"/*.ts web/src/lib/generated/*.ts; do
  name=$(basename "$path")
  if ! tr -d '\r' < "web/src/lib/generated/$name" 2>/dev/null | cmp -s - "$fresh/$name"; then
    echo "$name"
  fi
done | sort -u > "$fresh/differ"

if [ "${1:-}" = "--check" ]; then
  if [ -s "$fresh/differ" ]; then
    echo "Not what scripts/generated-types.sh writes, in web/src/lib/generated:" >&2
    cat "$fresh/differ" >&2
    exit 1
  fi
  exit 0
fi

while read -r name; do
  case "$name" in
    */* | .* | '') echo "not a generated file's name: '$name'" >&2; exit 1 ;;
    *.ts) ;;
    *) echo "not a generated file's name: '$name'" >&2; exit 1 ;;
  esac
  if [ -e "$fresh/$name" ]; then
    cp -- "$fresh/$name" "web/src/lib/generated/$name"
    echo "written web/src/lib/generated/$name"
  else
    rm -- "web/src/lib/generated/$name"
    echo "deleted web/src/lib/generated/$name"
  fi
done < "$fresh/differ"
