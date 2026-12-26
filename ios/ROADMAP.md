# Cratarr for iPhone — execution roadmap

**Order and proof only.** What the product is and why it is cheap: `docs/decisions/0031-android-app-and-play-on.md`
(the thin client). This file decides *what to do
next* and *when a phase is done*. It carries no calendar, no status, and no second copy of the design reasoning.

The spec for what an app must do is the repo's own: `docs/reference/spec/apps.md`, `docs/decisions/0055-android-auto.md`
(the car's tabs) and `docs/decisions/0031-android-app-and-play-on.md`.

**All of P1's contract files are on `main`.** `protocol/app.json`, `protocol/README.md` and
`web/tests/app-protocol.test.ts` landed with PR #19 (`6a735a72`), along with the top-level `ops` section, so no branch
has to be landed before this roadmap can be read or worked.

**Target, in the owner's words:** *"full cratarr functionality in an iphone app and it looks like cratarr 1:1."*

The "1:1" half is a property of the design, not a task: the app shows Cratarr's own page. The "full functionality"
half is countable, and `protocol/app.json` is the count — every message the page sends must be answered, every
message it waits for must arrive, every feature that depends on the device must work on the device.

## How to read the task tables

`ID | Work | Depends on | Actor | Touch | Done when`

- **Actor** is `Agent`, `Owner`, or `Both`. `Owner` means a hand: Apple ID, a phone, a cable, ears.
- **Done when** is observable from the repo or a command. If it cannot be verified from the repo or a command,
  it is a QA row (below), not a task.
- IDs are stable. Every dependency must resolve to an ID in this file.
- **A phase opens only when the previous phase's gate command was actually run.** Not when its tasks "look done".

## Build order: vertical slices, not phases

The phases below (P0–P8) define **what** must be true and how each item is proven. They are not the order to
build in. Build in **vertical slices**: each one ends with something a user can do, end to end.

Why this is written down rather than left to judgement: the walk-the-skeleton practice is old and unambiguous
(vertical slices deliver user value, horizontal layers don't; the first increment must establish the end-to-end
flow so integration risk is exposed on day one). This repo learned it the expensive way on 2026-12-25 — nine
tested modules and **zero wiring into the app**: contract, bridge, prefs, store, fetcher, gapless player,
reporter, download manager, audio controller, all green in isolation, `0` references from `CratarrApp`. The
integration defects that then appeared in review (queue index vs output slice index, `.removed` restarting the
playing track, failure paths leaving audio running) were exactly what a skeleton would have exposed in hour one.

| slice | ends with | rows it clears |
|---|---|---|
| **S1** | the app plays a track from the page; reports flow back; position advances from the audio clock | P3.3, and the wiring of P3.1/P3.2 |
| **S2** | audio survives backgrounding; Now Playing metadata exists | P0.7 (build), P4.1, P4.2 |
| **S3** | real library audio behaves: MP3 seek, levelling gain, `NotStarted` codes | P3.4, P3.5, P3.6 |
| **S4** | downloads and kept wired, refuse-to-fill-the-phone, then the offline index | P5.3, P5.6, P5.4 |
| **S5** | modes: repeat, radio, autoplay, sleep, skip-favourites, upcoming — **through the crate** | P6.1, P6.2, then P4.3 |
| **S6** | the deck (preview, wind, direction, mode) and export-save | the rest of P3.1's op list, P5.5 |
| **S7** | `ios/README.md` and close-out | P8.4, and the numbers in this file |

Two consequences worth stating, because they are easy to get wrong:

1. **S5 comes after the crate, not before.** The radio/repeat/autoplay/sleep/queue rules live in
   `server/rules-ffi` so Kotlin and Swift share them. Writing them by hand in Swift first means writing them
   twice, and the second version has to undo the first.
2. **A slice is not a phase.** Do not run the review loop once per phase and call a slice done; the slice's
   gate is the "ends with" column, run on the merged base, not the row's individual gate alone.

## How a phase runs: waves, not a swarm

A phase is one **wave**: up to four lanes, one review, one merge, then the next phase opens on a clean base. This is
not a standing team — a swarm needs a fleet, a hosted scheduler and depth-2 spawning, none of which exist here.

The evidence behind the shape, so nobody re-litigates it: the cost-performance leaders on SWE-bench Lite are
pipelines, not conversations (Agentless, 32.0% at $0.70/issue; MASAI, 28.33% with five *modular* subagents and no peer
chat). Simulated companies pay 20× the tokens for ~4 points (RTADev: 37.23% single vs 41.02% ChatDev). MAST
(NeurIPS'25) found inter-agent misalignment the largest multi-agent-specific failure bucket. What fan-out buys is
wall clock and breadth-first reading. What it never buys is listed below as the parent's own work.

| role | who | writes | may touch |
|---|---|---|---|
| **Surveyor** ×1–2 | read-only children (`free`) | no | anything, read-only; returns `file:line` and exact error strings |
| **Builder** ×1–3 | `glm` children | yes | only the files in its manifest, plus a written don't-touch list |
| **Fixer** | one `glm` child per review round | yes | only the files the blockers name |
| **Verifier, Integrator** | the parent | no | re-runs every gate; the one serial integration build |
| **Reviewer** | agy | no | the PR; never merges |

Rails, each mechanical rather than advisory:

1. **≥3 genuinely file-disjoint lanes, or one lane.** If a phase cannot be split that way, fan-out buys nothing
   measured: run one builder and spend the slots on a surveyor and a second candidate patch (parallel generation with
   serial selection is the one place extra lanes are measured to help).
2. **Tests are read-only to children.** A lane whose diff touches `web/tests`, `android/app/src/test`,
   `protocol/fixtures` or `.github/workflows` is rejected on sight — with one exception, below. The measurement is
   blunt: with write access to tests, agents pass *impossible* tasks by editing them (GPT-5 54–76%, Claude-family
   >79% via test-file edits); read-only access drops cheating to 1–11% with legitimate performance intact.
3. **The test-authored exception.** Where the test *is* the deliverable (P1.4, P1.5, P3.6, P6.3), the lane may create
   test files. The rule becomes **append-only**: the parent rejects any diff that changes or removes an assertion in a
   file the lane did not author.
4. **Nothing waits on another lane.** If B needs A's output, that is one lane, second. A blocked lane is a deadlock.
5. **A child returns a patch, a command and an exit code** — never the word "verified". The parent re-runs it.
6. **One PR open at a time.** The merge gate requires every open PR to carry an approval at its current head, so two
   open PRs must both be reviewed before either lands, and a push to one invalidates the other's marker.
7. **Give every lane its own DerivedData** (`-derivedDataPath build/<lane>`). Xcode serialises on a shared one exactly
   as cargo serialises on a shared target dir.

## Report progress by verified tasks

Count only tasks whose `Done when` you ran. Report `completed / total`, and separately `completed / applicable`
when a parked phase is skipped. A partial task is partial. A phase whose gate was not run is not complete.

## Baseline, measured (re-measure, do not trust this table forever)

| fact | value | how it was measured |
|---|---|---|
| `web` suite, correct Node | 1837 pass, 0 fail; isolated 793 tests, 790 pass, **3 fail** | `PATH=/opt/homebrew/opt/node@24/bin:$PATH pnpm test` in the main checkout |
| the 3 pre-existing failures | `tests/isolated/golden-frames.test.ts` — `points.flame.1.x` drift | `standard`, `standard-metered`, `example:fire`; the other nine goldens pass |
| wrong Node, for the record | Node 22 → ~30 fail + ~50 cancel; Node 26 → harness throws | `web/tests/harness/pageGlobals.ts` needs the pinned 24 (`.node-version`) |
| the page↔app contract | 46 message types, 60 direction×type kinds (36 page→app, 24 app→page) | `protocol/app.json`; the drift gate is `web/tests/app-protocol.test.ts`, 7 tests, both directions |
| the contract's known gaps | `address`, `open`, `settings`, `tape` carry a `needs-review` reason | `protocol/app.json`, its own top-level `needs-review` key — not `README.md`, which covers the D1–D5 decisions |
| `android/` for comparison | 130 Kotlin files, 25,622 lines, of which 3,453 are generated UniFFI bindings | the port target is the other 22,169 |
| `CI gate` on `main` | **green as of `aa396df5`**, and a red step now means a *new* failure | PR #21 pinned Node 24 and listed the three macOS-arm64 golden-frame failures in `web/tests/known-failures.txt` (CI on Linux passes them); PR #22 fixed `Standing::artist`, which was our own PR #7 regression and not upstream's, left `server/tests/known-failures.txt` empty and set the complexity floor from the tools' own scores. `scripts/gate/no-new-failures.mjs` and `no-new-rust-failures.mjs` fail on anything not listed, and on a listed failure that stops failing |

The gate for iOS work compares against `main`, which is green: a red step is red because of the change under test, not
because of a baseline nobody has fixed.

---

## P0 — Toolchain, and the five measurements that outrank any architecture

Everything after this phase is guesswork until these numbers exist. **No audio code is written before P0.6.**

| ID | Work | Depends on | Actor | Touch | Done when |
|---|---|---|---|---|---|
| P0.1 | Xcode 27.3 installed (App Store, Apple ID) | — | Owner | `/Applications` | `xcodebuild -version` prints 27.x |
| P0.2 | One iOS simulator runtime | P0.1 | Agent | Xcode | `xcrun simctl list devices available` lists an iPhone |
| P0.3 | `xcodegen` installed; `ios/project.yml` is the only project source | P0.1 | Agent | `ios/`, `brew` | `xcodegen generate` writes `ios/Cratarr.xcodeproj` |
| P0.4 | ~~`mobilebuildmcp` registered with Hermes (stdio)~~ — **superseded, see below** | P0.1, P0.3 | Agent | Hermes config | ~~its `list_schemes` returns the Cratarr scheme~~ |
| P0.5 | Hello app: one `WKWebView` showing the server's page | P0.3 | Agent | `ios/` | builds in the simulator and installs on the owner's iPhone |
| P0.6 | **Measure gapless**: MP3 with LAME headers and FLAC, across a track boundary | P0.5 | Both | `ios/SPIKE.md` | a number per format: samples of silence at the join, three albums each |
| P0.7 | **Measure background survival**: play, lock, 30 minutes | P0.5 | Owner | `ios/SPIKE.md` | still playing at +30 min, no gap in the log |
| P0.8 | **Measure Now Playing**: title, artist, artwork, transport on the lock screen and Control Center | P0.5 | Owner | `ios/SPIKE.md` | a screenshot with correct metadata |
| P0.9 | **Measure LAN http**: page over `http://cratarr.home:8082` (an example host — no real address in this repo), ATS exception, cookie shared with `URLSession` | P0.5 | Agent | `ios/SPIKE.md` | page loads, signs in, and a `URLSession` request is authenticated |
| P0.10 | **Measure the car**: what the Bluetooth adapter displays, and its AVRCP version | P0.5 | Owner | `ios/SPIKE.md` | one line: adapter model, what its screen shows |

**Gate P0**

```
xcodebuild -version | head -1            # prints Xcode 27.x
xcrun simctl list devices available | grep -c iPhone
test -f ios/SPIKE.md
grep -c "verdict:" ios/SPIKE.md          # 5 measurements, each with a verdict line
```

and `ios/SPIKE.md` states one decision in one line: **`AVQueuePlayer`** or **`AVAudioEngine` + own decoder**.
That decision binds P3. If the measurement is ambiguous, the phase is not done.

*Status (2026-12-25):* #27 (`36d4242a`) landed the spike shell (`ios/Cratarr/`), `ios/SPIKE.md`, and the
gapless probe (`ios/Probe/`): **P0.6 is answered in simulator** (**0 samples** of silence on both FLAC and
LAME-header MP3 via `AVAudioEngine` + `AVAudioFile`, no own decoder). **P0.9's user-agent half** and plain
HTTP LAN loading via `NSAllowsLocalNetworking` are verified in simulator. Hardware measurements (**P0.6
on device, P0.7, P0.8, P0.10**) remain open.

*P0.4, recorded so the graph stops lying:* the plan was to register `mobilebuildmcp` so builds came
through an MCP server, and nothing ever did — `manage_connections` reports **no MCP servers at all**.
Every build and test since P0.1 has gone straight through `xcodebuild` with
`DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`, which is what actually works here and is
what the ios skill documents. P0.4 is therefore **superseded, not pending**, and it is no longer a
dependency of anything: `P0.5` and `P1.5` are unblocked on their own merits. Left in the table rather
than deleted, because a phase that vanishes from the roadmap is a phase someone will re-plan.

## P1 — The contract, executable

The contract is the product's definition of done; it must be machine-checkable before a Swift line exists.

| ID | Work | Depends on | Actor | Touch | Done when |
|---|---|---|---|---|---|
| P1.3 | One request and one reply fixture per live kind | — (the contract is on `main`) | Agent | `protocol/fixtures/` | every live kind has both; each parses as JSON |
| P1.4 | Kotlin conformance against the same fixtures | P1.3 | Agent | `android/app/src/test` | `./gradlew testDebugUnitTest` green, fixtures decoded |
| P1.5 | Swift conformance against the same fixtures | P1.3 | Agent | `ios/CratarrTests/` | `xcodebuild test` green on the same files |

*Status (2026-12-25):* **P1.3 is merged** in #28 (`cd5711b4`): 55 fixtures (32 `page→app`, 23 `app→page`,
none for the 5 dead kinds) plus `web/tests/app-fixtures.test.ts` (top-level keys only). **P1.5 is merged**
in #40 (`624092d1`): `ios/CratarrTests/ProtocolConformanceTests.swift` mirrors the TypeScript guardrail
against the same 55 bundled fixtures (folder references in `ios/project.yml`, keeping the standalone root
`player.json` entry for `PlayerTests`), checking population, filing, `message.type`, direction, top-level
`fields`, and `ops` (71/71 tests green). **P1.5's `ops` follow-up is resolved** in #42 (`84c56935`):
`protocol/app.json` now lists `ops` for all 6 `op`-bearing kinds — adding `battery` (`settings`),
`location` (`ask`), and `player` (23 ops, `shuffle` excluded because nothing sends or handles it) — and
`protocol/fixtures/README.md` records the one-fixture-per-live-`(kind, direction)` rule. Remaining minor
follow-up: mirror the `ops` check in `web/tests/app-fixtures.test.ts` and fail instead of silently
skipping missing `ops` entries in `ProtocolConformanceTests.swift`. **P1.4 is merged** in #46
(`01b520a2`): `android/app/src/test/java/app/cratarr/ProtocolConformanceTest.kt` mirrors the TypeScript
and Swift conformance suites over the same 55 fixtures and passes the CI `gate` job.


**Lanes.** One lane first, then two in parallel.

- **Lane A, solo and first — P1.3.** `protocol/fixtures/`. No conformance test can be written before the fixtures
  exist, so this cannot be one of three; it is the wave.
- **Wave 2, two lanes with disjoint files — B: P1.4** in `android/app/src/test/java/app/cratarr/`; **C: P1.5** in
  `ios/CratarrTests/`. Neither may touch `protocol/app.json` or the other's tree.
- Both lanes are tests, so the read-only-tests rail applies as the **append-only** exception: create files, never
  change or remove an existing assertion.

**Gate P1**

```
cd web && PATH=/opt/homebrew/opt/node@24/bin:$PATH node --test tests/app-protocol.test.ts
cd android && ./gradlew --console=plain testDebugUnitTest
cd ios && xcodebuild test -scheme Cratarr -destination 'platform=iOS Simulator,name=iPhone 17' -derivedDataPath build/<lane>
```

A single fixture edited by hand must break both the Kotlin and the Swift test. Prove that once, record it in the PR.

## P2 — The shell and the bridge

| ID | Work | Depends on | Actor | Touch | Done when |
|---|---|---|---|---|---|
| P2.1 | App target, bundle id, team, `project.yml` | P0.3 | Agent | `ios/project.yml` | `xcodegen generate` then build succeeds |
| P2.2 | `WebShell`: the server's page, LAN http, UA carries `CratarrApp/<version>` | P2.1 | Agent | `ios/Cratarr/Web/` | page renders on device, and its Diagnostics names the app |
| P2.3 | Cookie mirror both ways per domain | P2.2 | Agent | `ios/Cratarr/Web/` | sign in once; `URLSession` request authenticates; survives relaunch |
| P2.4 | `window.CratarrApp` port: `hello` answered with `{type: app, version, player, stayReady}` | P2.2 | Agent | `ios/Cratarr/Bridge/` | `hello` round-trips; P1.5 tests cover the reply's fields |
| P2.5 | Origin trust gate on the bridge | P2.2 | Agent | `ios/Cratarr/Bridge/` | a page from another origin gets no port |
| P2.6 | Both addresses (public, local), switched as `Reach.kt` does | P2.1 | Agent | `ios/Cratarr/Prefs/` | both work; the preference survives relaunch |

*Status (2026-12-25):* **P2.4 and P2.5 are merged** in #30 (`c7af503b`). **P2.6's safe-default store is
merged** in #31 (`0685f94d`): `ios/Cratarr/Prefs/Prefs.swift`, shared `ServerAddress.normalize` (used by
both `Prefs` and `CratarrConfig`), and 13 tests in `ios/CratarrTests/PrefsTests.swift`. **P2.6's first-run
address entry is merged** in #37 (`8f18a201`): pure `AppAddress.resolve(stored:buildSetting:)`
(`ios/Cratarr/App/AppAddress.swift`), `ServerAddressEntryView` (`ios/Cratarr/App/ServerAddressEntryView.swift`),
`MissingAddressView` removed, `CRATARR_SERVER_URL` kept as a read-only fallback without seeding, and 7 tests
in `ios/CratarrTests/AppAddressTests.swift`. Local trust stays in-memory and pair-bound (`preferredAddress`
returns public until proven); editing a saved address, the `Reach.kt` challenge/proof half, and reading
`Prefs.playerName` from `Bridge` remain open.

**P2.3's read side is merged** in #61 (`a5d8ad7e`): `ios/Cratarr/Web/Cookies.swift` (`CookieProviding`,
`WebViewCookies` over `WKWebsiteDataStore.default().httpCookieStore` — the store `WebShell` gives its web view —
and the pure `CookieHeader.value(of:for:)` with RFC 6265's own domain/path/expiry/`Secure` rules and §5.4's
longer-path-first order). The three requests the app makes on its own carry it: a track's bytes
(`TrackFetcher`), a track's level (`HTTPGainSource`) and the tile's cover (`DeviceNowPlaying`). Why it was needed
at all: an ephemeral `URLSession` keeps a private cookie jar, so the page signed in and `/api/file/...` answered
`401 Sign in to Cratarr.` — the app fetched nothing and there was nothing to play. The other direction (a
`Set-Cookie` from one of our requests, written back into the web view's store) still has nothing to carry: none of
those three endpoints sets a cookie, and `Cookies.swift` says so. `DownloadManager`'s background
`/api/file/<source>/<id>` request has no sign-in seam yet and is S4's to wire.

**Lanes.** The shell interlinks through one bridge object, so most of this is serial.

- **Lane A — P2.1, P2.2** (`ios/project.yml`, `ios/Cratarr/Web/`).
- **Surveyor beside it, read-only:** map each page→app kind in `protocol/app.json` to the Android call site that
  answers it, so P2.4's brief is a list rather than an investigation.
- **Wave 2, two lanes with disjoint files — B: P2.3** (`ios/Cratarr/Web/Cookies.swift`); **C: P2.4, P2.5**
  (`ios/Cratarr/Bridge/`). P2.6 (`Prefs/`) joins whichever lands first: it is small and shares no file.

**Gate P2:** on the owner's phone, the real Cratarr page runs signed in, `hello` is answered, and a `URLSession`
byte-range fetch of a track authenticates. Recorded as the first signed row of `ios/QA.md`.

## P3 — The audio engine

Binding decision from P0. If P0 chose `AVAudioEngine`, P3.1 and P3.2 are a decoder and a PCM ring instead, and the
rest is unchanged.

| ID | Work | Depends on | Actor | Touch | Done when |
|---|---|---|---|---|---|
| P3.1 | Player ops: `queue`, `add`, `move`, `remove`, `jump`, `next`, `previous`, `seek`, `play`, `pause`, `toggle`, `stop` | P2.4 | Agent | `ios/Cratarr/Audio/` | the P1.3 fixtures for each op pass |
| P3.2 | Fetch `/api/file/<source>/<id>` with byte ranges; gapless across items | P3.1 | Agent | `ios/Cratarr/Audio/` | P0.6's measurement holds inside the app |
| P3.3 | Reports: index, position, duration, paused, error, queue; once a second while visible, on every change | P3.1 | Agent | `ios/Cratarr/Audio/` | the page's own player UI tracks the audio with no divergence over 30 minutes |
| P3.4 | `NotStarted` codes and holding on a failed item | P3.1 | Agent | `ios/Cratarr/Audio/` | a dead track is reported, not silently skipped |
| P3.5 | Levelling gain from `/api/track/<source>/<id>/gain`, album vs track, never above full | P3.2 | Agent | `ios/Cratarr/Audio/` | A/B against the web player's loudness |
| P3.6 | Seeks inside an MP3 do not pass the track over (the PR #15 lesson) | P3.1 | Agent | `ios/Cratarr/Audio/` | 25 seeks, 25 play |

*Status (2026-12-25):* **P3.1 is merged** in #35 (`b14cc622`): pure state machine in
`ios/Cratarr/Audio/PlayerOps.swift` covering all twelve ops (`queue`, `add`, `move`, `remove`,
`jump`, `next`, `previous`, `seek`, `play`, `pause`, `toggle`, `stop`), `ios/project.yml` bundling
`protocol/fixtures/page-to-app/player.json` into the test target, and 35 player tests in
`ios/CratarrTests/PlayerTests.swift` (60/60 total). Open follow-ups: switch `queue`'s `play` field
from `NSNumber.boolValue` to `flag(_:)`; and **eleven `player` ops surfaced by #42 (`84c56935`)** are
not yet implemented in `PlayerOps.swift` and return `.ignored`: `sleep`, `radio`, `repeat`, `mode`,
`preview`, `preview-end`, `skip_favourites`, `upcoming`, `wind`, `direction`, `autoplay` (tracked as
a dedicated follow-up lane; `sleep`, `radio`, `repeat`, and `autoplay` connect to P6.2's rules crate).
**P3.2's last gap is closed** (the track boundary): the schedule knew the order and nothing knew the
edge, so a three-track queue played track 2 while every report still said track 1 at its last frame.
`GaplessQueuePlayer` now passes Apple's own `completionCallbackType: .dataPlayedBack` on the segment it
already scheduled, with a schedule generation (`scheduleEpoch`) so a completion owed to a seeked,
paused or stopped schedule cannot move the index out from under the one that replaced it; the
controller turns that edge into one turn of its own — the state, the level (a level is decided at a
track's START, LV1) and the report — and the tile follows it. The last item's boundary holds the
player at its end instead of inventing a repeat (S5's) or a successor (there is none). Why P3.2 and not
a new row: gapless playback is what a boundary is — the join was made in the schedule, and the state
had simply never been told it happened.

**P3.2 is merged** in #44 (`0fa5d8da`): `ios/Cratarr/Audio/TrackFetcher.swift` (ranged `/api/file/<source>/<id>`
fetch with resume, `Store.fileURL` placement, validated `206 Content-Range` bounds, `416` already-complete
handling, `CancellationError`/`URLError(.cancelled)` flush), `ios/Cratarr/Audio/GaplessQueuePlayer.swift`
(`AVAudioEngine` + single `AVAudioPlayerNode` with offline-render seam), and
`ios/CratarrTests/AudioFetchTests.swift` (84/84 total; loopback HTTP seam gate unchanged at
`silenceAtSeam=1`, `interiorSilence=1`). Named follow-ups: `If-Range`/`ETag` on resume (P5.2), chunked
reads for large FLACs, fail-closed `206 Content-Range` parsing (and trimming `spec` before `dropFirst`),
removing unused `connected` in `GaplessQueuePlayer`, and a sample-rate-switching play test.
**P3.3 is merged** (as a unit) in #47 (`16439a0a`): `ios/Cratarr/Audio/PlayerReporter.swift` (injected
clock/sink, visibility gating with immediate sync restarting the 1 Hz tick clock, non-finite `positionMs`
sanitized to `0`, non-finite/non-positive `durationMs` omitted, strict `types.player.fields` key set)
and `ios/CratarrTests/PlayerReportTests.swift` (90/90 total, covering all 12 `PlayerOps`, non-finite
JSON serialization regression test, and the 30-minute cadence/conformance/round-trip test). Remaining
integration gaps (still open for wiring): nothing calls `PlayerReporter` yet (`PlayerOps` → `TrackFetcher`
→ `GaplessQueuePlayer` → `PlayerReporter` → bridge), `durationMs` stays absent until the wiring layer
supplies it, and real `AVFoundation` clock drift is not yet measured.
**P3.4, P3.5 and P3.6 are implemented** (173 tests on the branch; 150 on `main` after S1 and S2):

- **P3.4** — `ios/Cratarr/Audio/NotStarted.swift` holds the line Android's `NotStarted.kt` writes,
  `{seq, reason, why, track, name, record}`, carried in the report beside `error`; the codes are the
  page's own (`stream-refused`/`stream-unreached`/`player-error`/`app`). A failed fetch is a play
  that did not start: the item holds (not skipped, the queue does not advance) and the report says
  why. The fetch now starts at the item that plays, so a dead track can no longer wedge `next`.
  A cancelled play says nothing (nothing was refused). `NotStarted.alone()` has no counterpart: this
  app's controller always exists.
- **P3.5** — `ios/Cratarr/Audio/Levelling.swift`: `RulesLevel` is the shared rule
  (`server/rules/src/level.rs`) one for one and is held against `shared/rules.json`'s own rows L1–L11
  and A1–A6; `HTTPGainSource` asks `/api/track/<source>/<id>/gain` (4 s, never blocks a play);
  `Levelling` decides once per track (LV1) and applies the factor as the player node's volume, so it
  can only lower. **The P6.1 debt this file was written with is paid** (see P6 below): the Swift copy is
  gone, and `RulesLevel` asks `server/rules-ffi` through the committed bindings.
- **P3.6** — `ios/Cratarr/Audio/SeekPlacement.swift`: a seek never starts BELOW the place asked
  (the iPhone's negative-offset refusal, `ffe3f9d7`) and never at the item's end (a segment of no
  length, which passes the track over). 25 seeks proven inside the asked window, on a real VBR MP3
  (`CratarrTests/Fixtures/tone-vbr.mp3`, a 6 s sine; how it was made is in `SeekTests.swift`) and on
  PCM where the length is exact.

**S3 is merged** in #57 (`d2880144`) — P3.4, P3.5 and P3.6 above, plus the `NotStarted` report a refused play
carries. The slices around it, in the order they landed:

| slice / row | merge | what it closed |
|---|---|---|
| S1 | #54 (`0d9f3d0c`) | the page's `player` messages play, serialised one turn at a time, with the audio session activated once |
| S2 | #56 (`b529abc0`) | the lock screen's tile and the phone's own session events, through the same turnstile |
| S3 | #57 (`d2880144`) | an MP3 seek lands where asked, a track plays at Cratarr's level, a play that does not start says so |
| P6.1 | #58 (`c51ca5c2`) | levelling asks the shared rules crate instead of a second Swift copy |
| P0.x build path | #59 (`72015e58`) | the stand-in iPad can be built for without lowering the product's floor |
| P3.2 | #60 (`c16ace87`) | the track boundary, and a tile published on change instead of every second |
| P2.3 | #61 (`a5d8ad7e`) | the page's sign-in, carried on the app's own three requests |
| the app's own requests | #63 (`acf03e25`) | two main-actor traps around a play (the cookie read, the tile's artwork handler) and a UI test that presses play by itself |
| P3.3's clock | #64 (`6d96f956`) | the position, the length and a pause's held frame belong to the item that plays, not to the queue |

372 tests on `main`, all green. What is left of the engine is not code: the ear checks in `ios/QA.md` and the
device rows.

**Closed by S0 (2026-12-26).** `AudioController.scheduleFromCurrentAndReport` used to fetch EVERY track of the
queue before the first note (a 200-track playlist: 26 s of `pos=0 dur=nil` and 3 GB landing on disk), and while
that turn ran the app was deaf to the page — a pause pressed meanwhile produced no op at all. It now fetches the
item that plays and schedules it alone, and `PlaybackModel` prefetches the tail one item per turn and appends
each file onto the standing schedule. Measured on this Mac with a 200 ms loopback delay and five tracks: one
request before the first note, then the four remaining files appended in order; the suite went 202 → 210 tests.

Still the owner's, because they are measurements and not code: the 25/25 ear-check in `ios/QA.md`, the A/B
loudness check against the web player, and the device rows. The follow-up this paragraph used to name is closed: a
gapless transition used to keep the previous track's level until the next op rebuilt the schedule, and #60's
boundary now decides the level for the next track through S3's own start path (a level is decided at a track's
START, LV1) — check 1 of `ios/QA.md` is where you hear it.

**Lanes.** The engine is one object, so its core is one lane; the edges are not.

- **Wave 1 — Lane A: P3.1, P3.2, P3.3** (`ios/Cratarr/Audio/` core: queue, range fetch, reports). P0's verdict binds
  this lane, and it is the largest single package in the roadmap.
- **Wave 2, three lanes with disjoint files — B: P3.4** (`Audio/NotStarted.swift`); **C: P3.5**
  (`Audio/Levelling.swift`); **D: P3.6** (`CratarrTests/SeekTests.swift`, under the append-only test exception).
- Each lane gets its own `-derivedDataPath`; a shared one serialises every lane behind the first.

**Gate P3**

```
cd ios && xcodebuild test -only-testing:CratarrTests/PlayerOpTests
grep -n "seeks:" ios/QA.md        # the 25/25 measurement, signed by the Owner
```

## P4 — Now Playing and the phone's own edges

| ID | Work | Depends on | Actor | Touch | Done when |
|---|---|---|---|---|---|
| P4.1 | Metadata, artwork, transport in Control Center and on the lock screen | P3.3, P0.8 | Agent | `ios/Cratarr/NowPlaying/` | the tile is correct while the app is backgrounded and the phone is locked |
| P4.1 (follow-up, merged with P3.2's boundary) | The tile is published on a change it cannot extrapolate — item, pause, duration, artwork, seek — not on the 1 Hz clock; the page's own report stays at 1 Hz | P4.1 | Agent | `ios/Cratarr/App/PlaybackModel.swift` | five ticks that only move the position publish nothing; a pause, a seek and a track change each do |
| P4.2 | Audio session: interruptions, route change, ducking | P3.1 | Agent | `ios/Cratarr/Audio/` | a call pauses and resumes; unplugging headphones pauses |
| P4.3 | Sleep timer through the rules crate | P6.1 | Agent | `ios/Cratarr/Audio/` | playback stops at the end of the set |
| P4.4 | QA matrix 1: lock screen, hardware buttons, interruption, Bluetooth adapter | P4.1 | Owner | `ios/QA.md` | the rows are signed |

**Gate P4:** the tile behaves with the app backgrounded and the phone locked, and matrix 1 is signed.

## P5 — Storage

| ID | Work | Depends on | Actor | Touch | Done when |
|---|---|---|---|---|---|
| P5.1 | Container layout: `Application Support`, excluded from backup, never `Caches` | P2.1 | Agent | `ios/Cratarr/Store/` | files survive a relaunch and are not purged |
| P5.2 | Background `URLSession` downloads that resume after suspension | P5.1 | Agent | `ios/Cratarr/Store/` | a two-hour pause mid-download resumes |
| P5.3 | `kept-set`, `kept-sync`, `kept-start-again`, `download`, `download-remove`, `downloads`, `account-downloads-remove` | P5.2, P1.3 | Agent | `ios/Cratarr/Store/` | the page's Downloads screen drives the app end to end |
| P5.4 | Device index on disk, served to the page through `WKURLSchemeHandler` | P5.1 | Agent | `ios/Cratarr/Store/` | `index-look` answers; search works offline |
| P5.5 | `export-save` via `UIDocumentPickerViewController` | P5.1 | Agent | `ios/Cratarr/Store/` | an export lands in Files |
| P5.6 | Refuse rather than fill the phone | P5.2 | Agent | `ios/Cratarr/Store/` | a full disk is reported, not crashed |

*Status (2026-12-25):* **P5.1 is merged** in #33 (`4f42bc84`): `ios/Cratarr/Store/Store.swift`
(Application Support root, `isExcludedFromBackupKey` read back after setting with cache cleared,
pure `tracks/<source>/<id>` path builder refusing separators, `.`/`..`, empty segments and `\0`)
and 5 tests in `ios/CratarrTests/StoreTests.swift` (using a throwaway base directory via
`rootURL(base:)`). **P5.2 is merged** in #49 (`0c9017e9`): `ios/Cratarr/Store/DownloadManager.swift`
(durable `downloads.json` queue in the Store root with `.running` → `.pending` normalization on
relaunch, `ETag`/`If-Range` resume replacing from zero on `200` and clearing stale validators via
`ValidatorUpdate.set`, fail-closed `206 Content-Range` parsing, `416` already-complete handling matching
`serve/files.rs`, `runnerID` generation guard for `pause()`/`start()`, and traversal-safe
`remove(ids:)` via `Store.fileURL`) and `ios/CratarrTests/DownloadTests.swift` (97/97 total with fake
transport). Open follow-ups: real iPad out-of-process background `URLSession` handoff
(`urlSessionDidFinishEvents(forBackgroundURLSession:)` and `getTasksWithCompletionHandler` recovery),
cancelling/invalidating in-flight transfers during `remove(ids:)` (for P5.3), and bumping `runnerID`
in `pause()` so cancelled attempts do not record a spurious `lastError`. P5.3–P5.6 remain open.

**Lanes.** The store splits by file, which makes this the most parallel phase in the roadmap.

- **Wave 1 — Lane A: P5.1** (`Store/Store.swift`). Everything else needs the layout to exist.
- **Wave 2, three lanes with disjoint files — B: P5.2** (`Store/DownloadManager.swift`); **C: P5.4**
  (`Store/DeviceIndex.swift`); **D: P5.5** (`Store/ExportSave.swift`).
- **Wave 3, two lanes — E: P5.3** (the bridge messages, needs P5.2's behaviour) alongside **F: P5.6** (the space
  budget, also after P5.2). Both wait on P5.2, so neither may be pulled into wave 2.

**Gate P5:** aeroplane mode, cold start — kept tracks play and the page browses offline. Signed in `ios/QA.md`.

## P6 — The rules crate in Swift

| ID | Work | Depends on | Actor | Touch | Done when |
|---|---|---|---|---|---|
| P6.1 | `scripts/rules-ios.sh` mirrors `scripts/rules-android.sh` for `uniffi-bindgen --language swift` | P2.1 | Agent | `scripts/`, `ios/` | the bindings build for simulator and device |
| P6.2 | Radio, repeat, autoplay, sleep and queue rules through the crate | P6.1 | Agent | `ios/Cratarr/Rules/` | Swift holds no musical decision; a grep for such logic finds none |
| P6.3 | Parity: the same inputs through the Kotlin and Swift bindings agree | P6.2, P1.4 | Agent | both | identical decision output on the same fixtures |

*Status (2026-12-26):* **P6.1 is done.** `scripts/rules-ios.sh` is the Android twin without Docker (it
builds `server/rules-ffi` for `aarch64-apple-ios-sim` and `aarch64-apple-ios` as static libraries under
`ios/build/rules`, then generates the Swift from the crate's own metadata into `ios/Cratarr/Rules/` and
stops the build if the kept copy changed — the same contract as the Kotlin). The crate is a
`staticlib` as well as a `cdylib` for that, and `rules-android.sh` drops the `.a` from the app's
jniLibs the way it already drops the page's `.so`. `ios/project.yml` links it per SDK and carries the
module map through `SWIFT_INCLUDE_PATHS`, for the app and the test bundle.

Measured: the app **builds for the device** (`xcodebuild -destination 'generic/platform=iOS'
CODE_SIGNING_ALLOWED=NO`) and the crate's symbols are in the binary
(`_uniffi_cratarr_rules_ffi_checksum_func_level`), and **175 tests pass** on the simulator, five of them
new in `CratarrTests/RulesTests.swift`: the crate answers `shared/rules.json`'s L1–L11 and A1–A6 rows,
owns `switch_ms`, and — the one that matters for S5 — the app's own seam answers **exactly** what the
crate answers, bit for bit. Proven red by a second opinion in Swift (`+0.1 dB` at the seam): rows L4–L11
fail on "the same dB".

**The Swift copy of the rule is gone.** `RulesLevel` (S3's `LevellingRules`) now converts and asks the
crate; `TrackLevel`/`TrackNeighbour` are the seam's own types, so UniFFI's types stop at the seam and
the rest of the app never sees them. S3's levelling therefore runs through the crate already — P6.2's
remaining work is the OTHER rules (radio, repeat, autoplay, sleep, queue), not levelling.

**Lanes.** Nearly serial, and that is the correct answer here.

- **Lane A — P6.1** (`scripts/rules-ios.sh` and the generated bindings): nothing can start before the bindings build.
- **Wave 2, two lanes with disjoint files — B: P6.2** (`ios/Cratarr/Rules/Rules.swift`) alongside **C: P6.3**
  (`CratarrTests/RulesParityTests.swift`, append-only test exception).

**Gate P6:** `xcodebuild test -only-testing:CratarrTests/RulesParityTests` green, and P6.3's parity fixture set
recorded in the PR.

## P7 — The full-functionality sweep (this is the "1:1" proof)

P2–P6 build the machinery. This phase proves nothing is missing, mechanically.

| ID | Work | Depends on | Actor | Touch | Done when |
|---|---|---|---|---|---|
| P7.1 | `protocol/app.json` grows an `ios` flag per kind | P1.3 | Agent | `protocol/app.json` | every live kind is `true` or has a `parked` reason |
| P7.2 | A test fails while any live kind is not implemented | P7.1 | Agent | `ios/CratarrTests/` | the test is red today for the unimplemented set, green at the end of P7 |
| P7.3 | Walk the page's own feature list on the device: library, records, crates, playlists, radio, autoplay, discover, requests, settings, accounts, visuals, tempo, health | P7.2 | Both | `ios/QA.md` | each row signed, or logged as a defect with the page's own diagnostics |
| P7.4 | Every defect found in P7.3 is fixed or parked with a reason | P7.3 | Agent | `ios/` | the sweep table has no open row |

**Gate P7**

```
cd ios && xcodebuild test -only-testing:CratarrTests/ContractCoverageTests
grep -c "signed" ios/QA.md
```

This is the phase that answers the owner's actual request. Nothing in P7 is "looks like"; each row is either
`signed` or `parked with a reason`.

## P8 — Release and proof

| ID | Work | Depends on | Actor | Touch | Done when |
|---|---|---|---|---|---|
| P8.1 | `scripts/gate.sh ios`: xcodegen, build, unit tests, contract suites, in one command | all | Agent | `scripts/` | exits 0 locally |
| P8.2 | CI on a Linux runner with `xtool` (no Mac runner needed) | P8.1 | Agent | `.github/` | builds on push |
| P8.3 | TestFlight (needs the paid programme) — optional while a cable works | P8.1 | Owner | App Store Connect | a build installs without a cable |
| P8.4 | `ios/README.md`: build, run, test, the bridge, as `android/README.md` does | all | Agent | `ios/` | a person who is not us can follow it |
| P8.5 | The full QA matrix signed | P4.4, P7.3 | Owner | `ios/QA.md` | every row signed, every `parked` row names why |

**Gate P8:** `scripts/gate.sh ios` exits 0; a stranger builds from the README; the matrix is signed.

---

## The agy review loop — how every phase lands

One PR per phase, and only this loop merges. **Never merge by hand. Never let a builder child run the close.**

```bash
# 0. quota first: under ~20% weekly Gemini, stop and say so
agy usage

# 1. push everything you intend to land BEFORE reviewing (the squash takes the reviewed head)
git push -u origin ios/p3-audio
gh pr create --base main --head ios/p3-audio --title "…" --body "…"

# 2. one review round
./agy-pr-review.sh --pr <n> --post   # a local harness you supply

# 3. blockers come from the COMMENT BODY, not the summary table
sha=$(gh pr view <n> --json headRefOid --jq .headRefOid)
gh pr view <n> --json comments --jq ".comments[] | select(.body|contains(\"agy-pr-review: $sha\")) | .body"

# 4. hand that text verbatim to ONE glm builder, push, re-review

# 5. merge only through the gate, and only when every open PR is Approved at its head
./agy-auto-merge.sh --execute --conversation "$(cat $SCRATCH/agy-review-<n>.conv)"   # ditto
```

Rules that keep it safe, from the skill and from this repo:

| rule | why it bites here |
|---|---|
| The merge gate needs **every** open PR approved, none a draft | a second in-flight PR silently blocks the merge of the first. Keep PRs **file-disjoint**; land one phase before opening the next |
| Verdict is a marker on the **head sha**, never prose | the gate re-reads `Review: **Approved (LGTM)**` at the current head |
| Fixes go in the review's order, **cheap gate only** (`xcodebuild test -only-testing:…` near the change) | the full suite is the phase gate, not a per-round gate |
| Stop on a round that changes nothing (stalemate), hard cap 6 rounds | then hand to the Owner |
| One bare `--post` at the phase end, not per PR | a bare run reviews every open PR and yields merge order |
| PRs target `origin/main` in the fork, **never `upstream`** | `AGENTS.md`: nothing to ozdeboz without per-item yes |
| agy is a **defect finder, not the design veto** | the design came from the same model family; independence is not claimed |

**What the loop cannot do for this project:** it reviews diffs. It cannot hear gapless playback, measure background
survival, or see a lock-screen tile. Those are the QA rows, and they are the Owner's.

## What runs unattended, and what cannot

| work | unattended? | the constraint |
|---|---|---|
| P1 (contract, fixtures, conformance), P3–P6 code | **yes**, in phase-sized lanes | each lane needs a disjoint file set; parent verifies, never trusts a child's "green" |
| P0.1, P0.5 install, P0.7, P0.8, P0.10, P4.4, P5 gate, P7.3, P8.3, P8.5 | **no** | Apple ID, a cable, ears, a car |
| the review loop and every merge | **no — the parent turn runs it** | a builder child never owns the close; nothing resumes the loop after the turn ends |
| Apple's own clocks (entitlement, review) | **no** | parked with CarPlay; TestFlight only at P8.3 |

## Risks and kill criteria

| ID | risk | trigger | response |
|---|---|---|---|
| R1 | gapless fails on AVFoundation | P0.6 shows audible gaps | switch to `AVAudioEngine` + decoder; P3 becomes two phases; re-plan before continuing |
| R2 | the page freezes in the background and takes the audio with it | P0.7 music stops | the native player owns the queue, the page is a view only (as Android's `PagePlayer` does) |
| R3 | WKWebView cookies drift from `URLSession` | P2.3 session lost | mirror both ways per domain; test relaunch and both addresses |
| R4 | WebKit evicts page storage | kept or index lost | the app's container is the source of truth; the page reads through `WKURLSchemeHandler` |
| R5 | the protocol drifts while iOS is being built | any message change | P1's gate is the only door; it runs on every web change |
| R6 | iOS 27 replaces `MP*` mid-project | build warnings, missing tile | P0.8 records which API reports correctly; never mix the two |
| R7 | a phase's gate cannot be run | any | the phase is not done; say so; do not substitute "looks finished" |

## Parked backlog (deliberately not in P0–P8)

| what | why parked |
|---|---|
| CarPlay | owner's car has no CarPlay; needs Apple's entitlement. Nothing in P0–P8 waits on it |
| Play On / Home Assistant control | iOS has no foreground service; only APNs, which Apple documents as droppable |
| choosing the audio output, setting system volume | no public iOS API |
| Sync Play / Snapcast groups | iOS forbids spawning bundled binaries |
| Announce, Live sound for visuals, device music | not part of "full functionality" as the page offers it; each is a large native rewrite |
| the phone's own files as a library (0052) | a mode of its own; revisit only after P7 |

## Open decisions

| ID | question | default if unanswered | owner | trigger |
|---|---|---|---|---|
| D1 | bundle id and app name | `app.cratarr.ios` | Owner | P2.1 |
| D2 | ship the `PageRoutes` refactor upstream as a question? | **no** — park it as a note | Owner | after P1.4 passes |
| D3 | native Settings screen, or the page's own Settings? | the page's Settings | Owner | P2.5 |
| D4 | TestFlight now, or cable-only until P7? | cable-only; buy the programme at P8.3 | Owner | P8.3 |
| D5 | local mode (the phone's own files) | out of scope | Owner | after P7 |
