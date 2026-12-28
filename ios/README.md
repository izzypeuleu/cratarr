# Cratarr for iPhone

The server's own web UI in a `WKWebView`, plus a native audio backend so playback survives the screen
locking. The page keeps doing what it already does; the app supplies the audio, the storage and the
phone-side edges.

**Read `SPEC.md` and `PLAN.md` before touching anything.** `SPEC.md` is the contract, one row per message kind
with the test that proves it; `PLAN.md` is what comes next and in what order. The older phase plan,
`ROADMAP.md`, is history: its gate commands are still worth grepping, and nothing new is planned there.
This file is only the mechanical part: how to build, run, test, and the traps that cost us hours.

## Honest status

| | |
|---|---|
| works, merged | contract conformance (TypeScript, Swift, Kotlin), `CratarrApp` bridge with an origin gate, both addresses + first-run entry, Application Support store, ranged resumable fetch, gapless queue player, player ops state machine, reporter, durable ETag-guarded downloads, `AudioController`, **and the wiring that makes them an app that plays**: the page's `player` messages reach the audio one turn at a time with the session activated once (S1), the phone's session events and the lock-screen tile (S2), an MP3 seek that lands where asked and Cratarr's own level at each track's start, a refused play reported as `NotStarted` (S3), the track boundary and a tile published on change only (P3.2), levelling through the shared rules crate (P6.1), the page's sign-in carried on the app's own three requests (P2.3), **and the clock the page is shown**: the position, the length and a pause's held frame belong to the item that plays, not to the queue (#64) |
| plays in the simulator | the wiring is merged: a queue the page sends is fetched with the page's sign-in and played gaplessly through `AVAudioEngine`. Whether it *sounds* right is the ear test in **`QA.md`** — its rows are the owner's and stay unsigned until someone listens |
| not started | modes and shuffle, the disk guard |
| device-only | background survival, lock screen, car display, the local-network permission prompt, background download handoff |

## Prerequisites

- **Xcode** (26 or later) — `xcode-select` deliberately stays on **Command Line Tools**, because git
  needs them. Point at Xcode per command instead:

  ```sh
  export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
  ```

- **xcodegen** — `Cratarr.xcodeproj` and the generated `Info.plist` are gitignored. `project.yml` is the
  only source of truth for the project, so **generate before building**:

  ```sh
  cd ios && xcodegen generate
  ```

- **the rules library** — the app links `cratarr_rules_ffi`, which is not kept in git. A pre-build phase
  compares the archive against `server/rules{,-ffi}` and rebuilds a missing or stale one itself, so a clean
  checkout's first build does not fail with `ld: library 'cratarr_rules_ffi' not found`. Running the script
  by hand is still the fastest way to read the Rust build's own errors:

  ```sh
  bash scripts/rules-ios.sh
  ```

## Build, run, test

Raw `xcodebuild` works. `mobilebuildmcp` (MIT, `npm i -g mobilebuildmcp`) is faster for repeat work and
gives failures back instead of hanging:

```sh
# build once into portable test products (~7 s here, ~7 MB)
mobilebuildmcp simulator build --scheme CratarrTests --project-path Cratarr.xcodeproj \
  --simulator-name "iPhone 17" --build-for-testing --test-products-path build/tests.xctestproducts

# run them, no rebuild
mobilebuildmcp simulator test --test-products-path build/tests.xctestproducts --simulator-name "iPhone 17"
```

**Give every rebuild its own products path** (`build/t2.xctestproducts`, …), or delete the old one first.
Reusing a path keeps the bundle that was already there, so a test you just edited still runs as the old
binary and fails with the old message — ten minutes lost to a "regression" that was a stale artefact.

The plain route:

```sh
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
xcodebuild test -project Cratarr.xcodeproj -scheme CratarrTests \
  -destination 'platform=iOS Simulator,name=iPhone 17' -derivedDataPath build/tests CODE_SIGNING_ALLOWED=NO
```

Put a wall-clock bound on anything that can run long — a hung `xcodebuild test` never returns on its own,
and none of these commands has a timeout of its own. Whatever you use (`timeout`, a wrapper, CI's job
limit), decide it before you start rather than watching a terminal.

## One command

`bash ios/check.sh` does the whole check: it generates the project, builds and runs both suites
(`CratarrTests`, and `CratarrUITests` one body at a time — four clones starve the audio-timing
bodies, so they are opt-in with `CRATARR_UI_WORKERS=4`) and runs the contract guard
(`ios/SPEC.md`, `ios/PLAN.md`, `ios/QA.md`, this file), prints each suite's counts from its own
`.xcresult`, and exits non-zero on any failure. `bash ios/check.sh unit` runs the unit suite alone.
It needs `xcodegen` and node 24 (`/opt/homebrew/opt/node@24/bin`) and says which one is missing.
It also reads the app's own unified log for each suite's window (`ios/applog.py`, `process == "Cratarr"`).

**A parallel-clone failure in an audio-timing body is not a defect: re-run it serially before
believing it.** Measured 2026-12-27 on `26d9b43c`: the 21 bodies serial are `21 tests, 0 failures` in
820.9 s with `log-scan: 0 signal(s)`; the **whole suite** at `-maximum-parallel-testing-workers 4`
failed `QueueAreaUITests.testPreviousPastTheThresholdRestartsTheTrack`, its wave reading **15.0 s**
where the body wants under 2 s; the **same class** at 4 clones (6 bodies) passed, so it takes the
whole suite's load, not merely four workers; and that body alone answers the press in 0.38 s
(`4.0 s -> 0.0 s`). The readout is why it looks like a product fault: the page runs its own position
clock (`web/src/lib/remote.svelte.ts:187`) and the body waits through `waitForPosition`, which returns
**the last position it saw** (`PageHandles.swift:149`) — so a starved app that reports nothing reads
as a position still climbing, not as no answer. Widen the window and you hide a real no-answer; run it
serially instead.

## The trap that costs the most time

**A failing assertion in this suite does not print a red line — it hangs**, because XCTest tries to
symbolicate the source context and stalls for ten minutes in `CoreSymbolication`. So:

- never `throw`, `XCTUnwrap` or force-unwrap in a test body — use `guard … else { print(…); XCTFail(); return }`;
- never `await fulfillment` on the main queue;
- make every assertion provably satisfiable **before** running, and treat a stall as *a failure you have
  not read yet*, not as flakiness;
- prefer deterministic seams (`scheduledOffsets`, `heldFrame`) over timing windows.

Two more, learned the hard way: a `Double → Int64` conversion **traps** on `NaN`/`∞` (`seek` is guarded for
that reason), and `JSONSerialization` **aborts the process** on a non-finite number — `try?` cannot catch it,
so sanitise at the boundary.

**A console line that is not ours.** `Message send exceeds rate-limit threshold and will be dropped.
{ reporterID=0, rateLimit=32hz }` is `com.apple.audioanalytics`: one burst of ~32 at each `AVAudioEngine`
start, from the Core Audio analytics reporter failing to reach `audioanalyticsd` in the simulator
(`Invalidation handler: Connection cannot be formed`). It is not the bridge and nothing of the page's is lost —
in the same log the app's report to the page is 1.001 s apart. Do not "fix" it by throttling the bridge.

**A big queue means a long silence, and a deaf app while it lasts.** `scheduleFromCurrentAndReport` fetches
the whole queue before the first note: a 200-track playlist measured 26 s of `pos=0 dur=nil` and 3 GB on disk,
and a pause pressed meanwhile produced no op at all. Use an album; the fix is named in `ROADMAP.md`.

## The stand-in iPad (iOS 16.7)

`build-and-install.sh` is the one-command device loop. The iPad's port is broken, so an iPad stands in
for the phone until a new one arrives — and it runs **iOS 16.7**, while the product's deployment target
is **18.0** (`project.yml`). Do not lower the committed target: the iPad is the stand-in, the product
runs on a modern phone. Pass the target for one build instead — a command-line setting beats the
generated project:

```sh
IPHONEOS_DEPLOYMENT_TARGET=16.7 CRATARR_SERVER_URL=http://your-server:8082 ios/build-and-install.sh
```

Measured here: with the target on the command line the device build **succeeds**
(`xcodebuild … -destination 'generic/platform=iOS' IPHONEOS_DEPLOYMENT_TARGET=16.7
CODE_SIGNING_ALLOWED=NO` → `BUILD SUCCEEDED`), and nothing in the app trips an availability error — so
the code path does not secretly require a newer iOS.

**What a 16.7 run can and cannot prove.** It proves the logic on hardware: the track boundary, a seek
inside an MP3, the level, gapless transitions. It cannot prove the version-specific device rows —
background survival, the lock screen tile, CarPlay, the local-network prompt — because those differ
between 16.7 and 18. Those rows need a modern device, and saying so is cheaper than misreading a
green run.

Two prerequisites only a human can do, and the script checks for both:

1. on the iPad: unlock, **Trust This Computer**, then Settings → Privacy & Security → **Developer
   Mode** on, and restart;
2. in Xcode: Settings → Accounts → `+` → **Apple ID**. A free Personal Team is enough. With no
   identity at all the script stops early and says so (`security find-identity -p codesigning`).

## One lane at a time

Two agents testing on the same simulator produce `Test crashed with signal kill before establishing
connection` — an environment condition that looks exactly like a code failure. Only one iOS job at a time.

## Where things live

```
Cratarr/App/        CratarrApp, CratarrConfig, ServerAddress, AppAddress, ServerAddressEntryView
Cratarr/Web/        WebShell — the WKWebView, user agent, http on the LAN
Cratarr/Bridge/     CratarrBridge — window.CratarrApp, origin gate, buffered delivery
Cratarr/Bridge/Kinds/  one file per message kind, registered in the generated KindTable.swift
Cratarr/Prefs/      Prefs — both addresses; trust is bound to the pair and dropped on any write
Cratarr/Store/      Store (Application Support, out of backup) and DownloadManager
Cratarr/Audio/      PlayerOps, TrackFetcher, GaplessQueuePlayer, PlayerReporter, AudioController
CratarrTests/       the suite: 100+ tests across bridge, prefs, store, audio, conformance
Probe/              the P0.6 gapless probe (fixtures supplied per run, none committed)
../protocol/        app.json, the fixtures, and the conformance guardrails
```

The bridge's two sides are `Cratarr/Bridge/CratarrBridge.swift` and, on the server side,
`protocol/app.json` (the kinds and their fields) with the page's own senders in
`web/src/lib/app.svelte.ts` and `web/src/lib/views/*`. A message the app sends is a key in `app.json`; a
message the page sends arrives as a `[String: Any]` the controller hands to `PlayerOps`.

**P8.4's file stays open past S9.** This file is written now because it is what the next person needs
first; S9 has landed — the app has its icon and `ios/check.sh` is the one command for the whole check —
so what is still open is the owner's own walk (S8) and the device-only checks in `ios/QA.md`.

## House rules for anyone working here

1. **No machine-identifying material in a committed file.** No LAN addresses, no usernames, no personal
   names, no machine paths. Test hosts are `*.example` / `*.home`. `scripts/deny-private-material.sh` is
   wired as a **pre-commit hook** (`scripts/hooks/pre-commit`) and checks what you commit; CI does not run
   it — it runs `scripts/deny-test-edits.sh` — so the hook is the gate, and `--no-verify` skips it.
2. **Prove the claim, not just the code.** A regression test must be shown failing against the old code; if
   a fix cannot go red, prove the guard in reverse (silence the setter, no-op the effect).
3. **Measure on the merged base.** A number taken before a merge describes a different repo.
4. **A test double must enforce the same invariant as the real implementation.** A fake with its own
   duration table hid a real index bug; the fake must index into what it was given.
5. **One task per pull request**, and the review's blockers are the fix brief — verbatim, in a comment body,
   not a summary.
