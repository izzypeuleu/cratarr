#!/bin/sh
# P6.1 — the players' rules for the iOS app: `server/rules-ffi` built for the simulator and the
# device (`aarch64-apple-ios-sim`, `aarch64-apple-ios`) as static libraries under `ios/build/rules`,
# with the Swift from the crate's own metadata written into `ios/Cratarr/Rules/`.
#
# The Android twin is `scripts/rules-android.sh`, and the two differ only where the platforms do:
# that one runs in Docker because the NDK's tools want glibc, this one needs no container at all —
# `rustc` already speaks Mach-O, so the two Rust targets and Xcode are the whole toolchain.
#
# The Swift is KEPT in the repository, as the Kotlin is (`android/app/src/main/java/app/cratarr/
# rules/`): the generated file and the library only work as a pair, so a change in the rules crate
# rewrites the file here and exits non-zero with a message saying to build again, rather than
# linking a header that says one thing and a library that does another. Build output (the `.a`
# files) is never kept: `ios/build` is ignored.
#
# The crate is a `staticlib` as well as a `cdylib` (`Cargo.toml`): Xcode links a static library, and
# a dylib would have to be signed and embedded as a framework. `rules-android.sh` drops the `.a`
# from the app's jniLibs for the same reason it drops the page's `.so`.
set -eu
cd "$(dirname "$0")/.."
root=$(pwd)
out="$root/ios/build/rules"
kept="$root/ios/Cratarr/Rules"
kept_include="$kept/include/cratarr_rules_ffiFFI"
tmp="$out/generated"

for target in aarch64-apple-ios-sim aarch64-apple-ios; do
  if [ ! -d "$(rustc --print sysroot)/lib/rustlib/$target" ]; then
    echo "rules-ios: adding the Rust target $target" >&2
    rustup target add "$target" >/dev/null
  fi
done

cd server/rules-ffi
export CARGO_TARGET_DIR="$out/target"

for target in aarch64-apple-ios-sim aarch64-apple-ios; do
  cargo build --release --target "$target" --lib
  mkdir -p "$out/$target"
  cp "$CARGO_TARGET_DIR/$target/release/libcratarr_rules_ffi.a" "$out/$target/"
done

# The bindings come from the crate's metadata, read out of a HOST build — the same command the iOS targets
# above run, minus `--target`, so it needs no simulator and no device SDK to exist. `--release` is right even
# though `server/rules-ffi/Cargo.toml` sets `strip = true` under `[profile.release]`: what bundgen reads is
# uniffi's metadata, a set of `_UNIFFI_META_<CRATE>_*` statics that the library EXPORTS, and a dylib keeps the
# symbols it exports — stripping removes debug information and local symbols, not the export table. Nothing here
# reads a `.dSYM`. Measured on the artifact this script produces:
#   nm -gU ios/build/rules/target/release/libcratarr_rules_ffi.dylib | grep -c UNIFFI_META   # 53
#   nm    ios/build/rules/target/release/libcratarr_rules_ffi.dylib | wc -l                 # 3161 symbols
#   nm -gU ios/build/rules/target/release/libcratarr_rules_ffi.dylib | wc -l                 # 182 exported
cargo build --release --lib
cargo run --release --bin uniffi-bindgen -- generate \
  --library "$CARGO_TARGET_DIR/release/libcratarr_rules_ffi.dylib" \
  --language swift --out-dir "$tmp"

mkdir -p "$kept" "$kept_include"
changed=0
if ! cmp -s "$tmp/cratarr_rules_ffi.swift" "$kept/cratarr_rules_ffi.swift"; then
  cp "$tmp/cratarr_rules_ffi.swift" "$kept/cratarr_rules_ffi.swift"
  changed=1
fi
if ! cmp -s "$tmp/cratarr_rules_ffiFFI.h" "$kept_include/cratarr_rules_ffiFFI.h"; then
  cp "$tmp/cratarr_rules_ffiFFI.h" "$kept_include/cratarr_rules_ffiFFI.h"
  changed=1
fi
# Swift finds the C half through a modulemap NAMED `module.modulemap` in a directory named after
# the module (which is what `SWIFT_INCLUDE_PATHS` points at); uniffi writes it under the module's
# own name, so it is renamed here.
if ! cmp -s "$tmp/cratarr_rules_ffiFFI.modulemap" "$kept_include/module.modulemap"; then
  cp "$tmp/cratarr_rules_ffiFFI.modulemap" "$kept_include/module.modulemap"
  changed=1
fi

if [ "$changed" = 1 ]; then
  echo "The rules bridge changed, so its Swift is written anew: ios/Cratarr/Rules/. Build again (this exit 1 is expected: it stops a build that already read the old header)." >&2
  exit 1
fi

ls -l "$out"/aarch64-apple-ios*/libcratarr_rules_ffi.a
