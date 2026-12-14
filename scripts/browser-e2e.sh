#!/bin/sh
# The browser end-to-end tests (decision 0093's end-to-end suite, its page side; 2026-11-03): the page under
# development, in a real browser, against a real server that is thrown away after the run. Not a gate for previews.
#
#   scripts/browser-e2e.sh [image]        (from web/: npm run e2e:browser)
#
# In a temporary folder: the fixture library (`--make-fixtures`) and a fresh data folder; the image (cratarr:dev unless
# named) started on them in docker on a free port; two invented accounts made through /api/users, their passwords kept
# in that folder and never printed; the page served by Vite against it; the tests in web/e2e run; then the server, the
# page and the folder go.
#
# CHROMIUM: a Chromium (or Playwright's headless shell) already on the machine; playwright-core downloads none.
# HEAVY_LOCK: a lock file to hold while it runs (the server and a browser are heavy on a small machine); waits for it.
set -eu
IMAGE=${1:-cratarr:dev}
REPO=$(cd "$(dirname "$0")/.." && pwd)
export MSYS_NO_PATHCONV=1
NAME=cratarr-browser-e2e-$$

# A folder as the docker daemon sees it: from Git Bash on Windows the daemon is Docker CE inside WSL, where C:/x is
# /mnt/c/x; elsewhere the folder itself.
host() {
  case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*)
      w=$(cd "$1" && pwd -W)
      d=$(printf %s "$w" | cut -c1 | tr 'A-Z' 'a-z')
      echo "/mnt/$d/$(printf %s "$w" | cut -c4-)"
      ;;
    *) (cd "$1" && pwd) ;;
  esac
}
# A folder as Node sees it: from Git Bash on Windows, C:/x rather than /c/x.
native() {
  case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*) (cd "$1" && pwd -W) ;;
    *) (cd "$1" && pwd) ;;
  esac
}
free_port() { node -e "const s=require('net').createServer().listen(0,'127.0.0.1',()=>{console.log(s.address().port);s.close()})"; }

if [ -n "${HEAVY_LOCK:-}" ]; then
  while [ -e "$HEAVY_LOCK" ]; do echo "waiting for $HEAVY_LOCK: $(cat "$HEAVY_LOCK" 2>/dev/null)"; sleep 30; done
  echo "browser e2e ($IMAGE), $(date -u +%FT%TZ)" > "$HEAVY_LOCK"
fi
TMP=$(mktemp -d "${TMPDIR:-/tmp}/cratarr-browser-e2e.XXXXXX")
VITE=
# A run that fails keeps what the page's proxy and the server said, before both go (0.19.4): in .gate/browser-e2e/<when>
# (BROWSER_E2E_LOGS for another folder), never the accounts' passwords.
keep_logs() {
  KEPT=${BROWSER_E2E_LOGS:-$REPO/.gate/browser-e2e}/$(date -u +%Y%m%dT%H%M%SZ)
  mkdir -p "$KEPT"
  [ -f "$TMP/vite.log" ] && cp "$TMP/vite.log" "$KEPT/vite.log"
  docker logs "$NAME" > "$KEPT/server.log" 2>&1 || true
  echo "browser e2e failed (exit $1): the page's and the server's logs are in $KEPT"
}
cleanup() {
  rc=$?
  [ "$rc" -ne 0 ] && keep_logs "$rc"
  [ -n "$VITE" ] && kill "$VITE" 2> /dev/null || true
  [ -n "${HOLD:-}" ] && kill "$HOLD" 2> /dev/null || true
  docker rm -f "$NAME" > /dev/null 2>&1 || true
  rm -rf "$TMP"
  [ -n "${HEAVY_LOCK:-}" ] && rm -f "$HEAVY_LOCK" || true
}
trap cleanup EXIT INT TERM

mkdir -p "$TMP/data" "$TMP/fixtures"
H=$(host "$TMP")
# On a Windows folder (WSL's drvfs) only root may set a file's permissions: there the server runs as root.
case "$H" in /mnt/*) AS="--user 0:0" ;; *) AS="" ;; esac
docker run --rm $AS -v "$H/fixtures:/fixtures" --entrypoint /cratarr-server "$IMAGE" --make-fixtures /fixtures/library > /dev/null
cat > "$TMP/data/settings.json" << 'JSON'
{
  "version": 3,
  "music_folder": "/fixtures/library",
  "sources": [
    {
      "id": "cratarr",
      "kind": "cratarr",
      "enabled": true,
      "libraries": { "music": ["/fixtures/library"], "incoming": [] },
      "values": { "folders": ["/fixtures/library"] }
    }
  ]
}
JSON
# The docker daemon held for the run: where docker runs inside WSL (this script's Windows machines), WSL ends its distro,
# dockerd and every container with it, ~15 s after the last client leaves, and between two docker calls (the accounts, the
# page's start) none is open; the server stopped that way three times on 2026-12-11. A reader of its events, ended in the
# cleanup, is a client for as long as the run lasts; elsewhere it costs nothing.
docker events > /dev/null 2>&1 &
HOLD=$!
SERVER_PORT=$(free_port)
docker run -d --name "$NAME" --memory 768m $AS -p "127.0.0.1:$SERVER_PORT:8080" -v "$H/data:/data" -v "$H/fixtures:/fixtures" "$IMAGE" > /dev/null
SERVER=http://127.0.0.1:$SERVER_PORT
i=0
until curl -fsS -m 3 "$SERVER/api/albums" > /dev/null 2>&1; do
  i=$((i + 1))
  [ "$i" -gt 90 ] && { echo "the server did not answer"; docker logs --tail 30 "$NAME"; exit 1; }
  sleep 1
done
# Its crate facts built (SCENARIOS-S3.1): until then the crates and Radio answer "being prepared", which a test would read as nothing.
i=0
until curl -fsS -m 3 "$SERVER/api/health" 2>/dev/null | grep -q '"facts":true'; do
  i=$((i + 1))
  [ "$i" -gt 120 ] && { echo "the crate facts were not built"; docker logs --tail 30 "$NAME"; exit 1; }
  sleep 1
done

# The fixture library seen: a word it holds finds its album (with none, every test's search reads "nothing found", as
# 0.18.10 and 0.18.11's did, and a test fails far from the cause). Asked before the accounts, while any caller may. Asked
# until it is, for a minute: the crate facts are built first on the library as it stands, which is empty while the first
# folder pass still reads (2026-12-08: a second on a Windows folder through WSL, where the one ask came too soon).
i=0
until curl -fsS -m 10 "$SERVER/api/search?q=kite&kinds=album" 2>/dev/null | node -e 'let s="";process.stdin.on("data",(c)=>(s+=c)).on("end",()=>process.exit(JSON.parse(s).groups?.album?.items?.length?0:1))'; do
  i=$((i + 1))
  [ "$i" -gt 60 ] && { echo "the fixture library's albums cannot be seen: a search for kite (Kite Theory) found none in a minute"; docker logs --tail 30 "$NAME"; exit 1; }
  sleep 1
done

# Three invented accounts: the first an administrator (with none yet, every caller is one), the others made by it. From
# the first, sign-in is asked of everyone.
ACCOUNTS=$(native "$TMP")/accounts
(umask 077 && cd "$REPO/web" && node e2e/accounts.mjs "$SERVER" "$ACCOUNTS")

PAGE_PORT=$(free_port)
(cd "$REPO/web" && CRATARR_URL=$SERVER exec node node_modules/vite/bin/vite.js --host 127.0.0.1 --port "$PAGE_PORT" --strictPort > "$TMP/vite.log" 2>&1) &
VITE=$!
i=0
until curl -fsS -m 3 "http://127.0.0.1:$PAGE_PORT/" > /dev/null 2>&1; do
  i=$((i + 1))
  [ "$i" -gt 60 ] && { echo "the page did not answer"; cat "$TMP/vite.log"; exit 1; }
  sleep 1
done
# Cratarr reached through the page's proxy, as the tests will meet it (0.19.4): its sign-in asked for at the page's own address
# within a minute, else one line saying what came instead, and the run ends here rather than in a timeout per test.
(cd "$REPO/web" && node e2e/ready.mjs "http://127.0.0.1:$PAGE_PORT" 60) || exit 1

cd "$REPO/web"
# The real server's files: every one but those that drive the stand-in through its own address (e2e/standinFiles.mjs).
# E2E_FILES: those alone (a file looked into by itself).
FILES=${E2E_FILES:-$(node -e "import('./e2e/standinFiles.mjs').then((m) => console.log(m.realServerFiles().join(' ')))")}
# shellcheck disable=SC2086
E2E_PAGE=http://127.0.0.1:$PAGE_PORT E2E_ACCOUNTS=$ACCOUNTS node --test --test-concurrency=1 $FILES
