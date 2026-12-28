#!/bin/sh
# guard-probe — proves that the guards refuse what they claim to, and pass what they must.
#
# The guards here are the ones this fork added on top of upstream's tree (scripts/deny-private-material.sh,
# scripts/deny-test-edits.sh, scripts/hooks/*). They are not in upstream's repository and upstream's CI cannot run them
# for us, so their proof has to be a thing we can run ourselves, in seconds, with nothing installed:
#
#   sh scripts/guard-probe.sh          # exits 0 when every case behaves
#
# Each case builds a throwaway repository in $TMPDIR and runs the real script against it: a probe that tested a copy of
# the logic would prove nothing about the logic that ships.
#
# The addresses, paths and hostnames below are assembled from fragments at run time, never written whole -- this file is
# committed to a public repository, and a proof that carries what the guard forbids would need an exemption from the
# very check it is proving.
set -eu

root=$(git rev-parse --show-toplevel)
work=$(mktemp -d "${TMPDIR:-/tmp}/guard-probe.XXXXXX")
trap 'rm -rf "$work"' EXIT

ok=0
bad=0

note() { printf '%s\n' "$*"; }
pass() { ok=$((ok + 1)); printf '  ok   %s\n' "$1"; }
fail() { bad=$((bad + 1)); printf '  FAIL %s\n' "$1"; sed 's/^/         /' "$work/last.out"; }

# expect <exit-code> <name> <command...>: run it, compare the code, show its output when it disagrees.
expect() {
	want=$1
	name=$2
	shift 2
	got=0
	"$@" >"$work/last.out" 2>&1 || got=$?
	if [ "$got" = "$want" ]; then pass "$name"; else fail "$name: exit $got, wanted $want"; fi
}

# The guard reads the repository of the working directory it is run from, so a probe runs it inside the throwaway one.
mat() {
	d=$1
	shift
	(cd "$d" && sh scripts/deny-private-material.sh "$@")
}

# A throwaway repository with the real guards in it, on a branch (the pre-commit hook refuses main), with one commit.
new_repo() {
	d="$work/$1"
	mkdir -p "$d/scripts/hooks" "$d/web/e2e" "$d/web/tests" "$d/android/app/src/test/java/app/cratarr"
	git -C "$d" init -q
	git -C "$d" config user.name probe
	git -C "$d" config user.email probe@example.invalid
	git -C "$d" config commit.gpgsign false
	cp "$root/scripts/deny-private-material.sh" "$d/scripts/"
	cp "$root/scripts/deny-test-edits.sh" "$d/scripts/"
	cp "$root/scripts/private-material-allow.txt" "$d/scripts/"
	for hook in "$root"/scripts/hooks/*; do cp "$hook" "$d/scripts/hooks/"; done
	printf 'nothing to see\n' >"$d/README.md"
	git -C "$d" add -A
	git -C "$d" commit -qm "base"
	git -C "$d" switch -q -c lane
	printf '%s' "$d"
}

# stage <repo> <path> <content>: write a file and stage it, creating its directories. The index is cleared first, so a
# case sees only what it staged -- an earlier case's address would otherwise still be sitting there and every later
# "passes" case would answer about the wrong file.
stage() {
	git -C "$1" reset -q
	mkdir -p "$1/$(dirname "$2")"
	printf '%s\n' "$3" >"$1/$2"
	git -C "$1" add -- "$2"
}

# The shapes, assembled. See the header: this file must not contain them whole.
v4() { printf '%s.%s.%s.%s' "$1" "$2" "$3" "$4"; }
v6_ula() { printf 'fd%s:%s:%s:%s::1' "7a" "115c" "a1e0" "0000"; }
v6_ll() { printf 'fe%s::%s' "80" "1c2b"; }
v6_ula_upper() { printf 'FD%s:%s:%s:%s::1' "7A" "115C" "A1E0" "0000"; }
mdns() { printf '%s.%s' "cratarr-mini" "local"; }
home_posix() { printf '/%s/%s/Music' "Users" "someone"; }
home_windows() { printf 'C:\\%s\\%s\\Music' "Users" "someone"; }
fake_token() { printf 'ghp_%s' "0123456789abcdefghijABCDEFGHIJ"; }

note "deny-private-material: addresses, hosts and paths"
repo=$(new_repo material)

stage "$repo" "notes/clean.md" "the server lives at cratarr.example:8082 and the page says hello"
expect 0 "a clean line passes" mat "$repo"

stage "$repo" "notes/lan.md" "the server answered from $(v4 192 168 1 10):8082"
expect 1 "an RFC 1918 address is refused" mat "$repo"

stage "$repo" "notes/cgnat.md" "tailscale gave this host $(v4 100 101 7 9)"
expect 1 "a CGNAT (100.64/10) address is refused" mat "$repo"

stage "$repo" "notes/v6ula.md" "the tailnet address is $(v6_ula)"
expect 1 "an IPv6 ULA address is refused" mat "$repo"

stage "$repo" "notes/v6ll.md" "the neighbour answered on $(v6_ll)"
expect 1 "an IPv6 link-local address is refused" mat "$repo"

stage "$repo" "notes/v6ula-upper.md" "the tailnet address is $(v6_ula_upper)"
expect 1 "an uppercase IPv6 ULA address is refused" mat "$repo"

stage "$repo" "notes/mdns.md" "curl http://$(mdns):8082/api/health"
expect 1 "a .local hostname is refused" mat "$repo"

stage "$repo" "notes/home.md" "cd $(home_posix)/cratarr && cargo test"
expect 1 "an absolute home path is refused" mat "$repo"

stage "$repo" "notes/home-tail.md" "see $(home_posix | sed 's#/Music##')"
expect 1 "a home path with nothing after the name is refused" mat "$repo"

stage "$repo" "notes/win.md" "dir $(home_windows)"
expect 1 "a Windows home path is refused" mat "$repo"

stage "$repo" "notes/token.md" "export GITHUB_TOKEN=$(fake_token)"
expect 1 "a credential shape is refused" mat "$repo"

note "deny-private-material: binary files carry no lines to scan"
# A NUL byte is what makes git call a file binary; the address rides in the middle of it, where the old checker, which
# read only added TEXT lines, saw nothing at all.
git -C "$repo" reset -q
{
	printf '\000\000\000blob\000\000'
	printf 'http://%s:8082/api/file/src/a' "$(v4 192 168 1 10)"
	printf '\000\000\000tail\000\000'
} >"$repo/assets.bin"
git -C "$repo" add -- assets.bin
expect 1 "an address inside a binary file is refused" mat "$repo"

git -C "$repo" reset -q
printf '\000\001\002\003plain payload, no addresses here\000\001' >"$repo/assets-clean.bin"
git -C "$repo" add -- assets-clean.bin
expect 0 "a binary file with nothing to find passes" mat "$repo"

# The scan folds a binary into 60 KB records, and the NULs go before folding, so this file is laid out
# to put its address across the seam (bytes 59 994 to 60 006 of the folded stream).
git -C "$repo" reset -q
{
	printf '\000\000\000'
	awk 'BEGIN { for (i = 0; i < 59994; i++) printf "x" }'
	printf '%s' "$(v4 192 168 1 10)"
	printf 'tail\000'
} >"$repo/assets-seam.bin"
git -C "$repo" add -- assets-seam.bin
expect 1 "an address straddling the 60 KB fold seam is refused" mat "$repo"

note "deny-private-material: the allow list still exempts its own fixtures"
allow_repo=$(new_repo allow)
printf 'web/tests/hosts.fixture.txt\n' >>"$allow_repo/scripts/private-material-allow.txt"
stage "$allow_repo" "web/tests/hosts.fixture.txt" "upstream's example server is $(v4 192 168 1 10)"
expect 0 "an allowed path is exempt" mat "$allow_repo"
stage "$allow_repo" "web/tests/other.txt" "and here is $(v4 192 168 1 10) again"
expect 1 "the exemption covers the path it names, not the whole tree" mat "$allow_repo"

note "hooks: pre-commit fails closed, commit-msg and deny-test-edits agree on what is protected"
hook_repo=$(new_repo hooks)
git -C "$hook_repo" config core.hooksPath "$hook_repo/scripts/hooks"
printf 'staged but harmless\n' >"$hook_repo/harmless.txt"
git -C "$hook_repo" add harmless.txt
expect 0 "the pre-commit hook lets a clean commit through" git -C "$hook_repo" commit -qm "a clean commit"

mv "$hook_repo/scripts/deny-private-material.sh" "$work/deny-private-material.sh.parked"
printf 'another harmless line\n' >"$hook_repo/harmless.txt"
git -C "$hook_repo" add harmless.txt
expect 1 "a missing guard script refuses the commit instead of passing it" git -C "$hook_repo" commit -qm "unchecked"
expect 0 "--no-verify walks past the hook: it is not a boundary against its own author" \
	sh -c "git -C '$hook_repo' commit -q --no-verify -m unchecked"
mv "$work/deny-private-material.sh.parked" "$hook_repo/scripts/deny-private-material.sh"

stage "$hook_repo" "web/e2e/player.e2e.mjs" "test('the player advances', async () => {});"
expect 1 "commit-msg refuses an unauthorised web/e2e edit" git -C "$hook_repo" commit -qm "edit a test"
expect 0 "commit-msg accepts it with a Test-Authored trailer" \
	git -C "$hook_repo" commit -qm "edit a test" -m "Test-Authored: the probe's own edit, to prove the hook fires"

base=$(git -C "$hook_repo" rev-parse HEAD~1)
expect 0 "deny-test-edits accepts the same commit, authorised" \
	sh -c "cd '$hook_repo' && sh scripts/deny-test-edits.sh '$base'"

stage "$hook_repo" "web/e2e/tape.e2e.mjs" "test('the tape winds', async () => {});"
git -C "$hook_repo" commit -qm "another test edit" --no-verify
expect 1 "deny-test-edits refuses an unauthorised web/e2e edit" \
	sh -c "cd '$hook_repo' && sh scripts/deny-test-edits.sh '$base'"

note "the iOS suites are protected like the page's"
stage "$hook_repo" "ios/CratarrUITests/PlayerBarUITests.swift" "func testX() { XCTAssertTrue(true) }"
expect 1 "commit-msg refuses an unauthorised ios/CratarrUITests edit" git -C "$hook_repo" commit -qm "edit an iOS UI test"
expect 0 "commit-msg accepts it with a Test-Authored trailer" \
	git -C "$hook_repo" commit -qm "edit an iOS UI test" -m "Test-Authored: the probe's own edit, to prove the hook fires"

stage "$hook_repo" "ios/CratarrTests/GaplessQueuePlayerTests.swift" "func testY() { XCTAssertEqual(1, 1) }"
git -C "$hook_repo" commit -qm "another iOS test edit" --no-verify
base=$(git -C "$hook_repo" rev-parse HEAD~1)
expect 1 "deny-test-edits refuses an unauthorised ios/CratarrTests edit" \
	sh -c "cd '$hook_repo' && sh scripts/deny-test-edits.sh '$base'"

note ""
if [ "$bad" = 0 ]; then
	note "guard-probe: $ok cases, all as expected"
	exit 0
fi
note "guard-probe: $bad of $((ok + bad)) cases wrong"
exit 1
