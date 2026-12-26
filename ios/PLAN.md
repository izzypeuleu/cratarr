# iOS — the plan

What comes next on the iPhone app and **in what order**, so that several agents can work at once without
touching the same file. `ios/SPEC.md` holds what the app does now, kind by kind; this file holds only what is
left, and it is not a log: a sprint that lands is deleted from here and its rows in `SPEC.md` lose their
`Planned:` mark. Nothing in this file says what is done.

**372 tests** (counted on `main` = `fca852ee`) and **19** UI bodies (`CratarrUITests`, counted on
`origin/main` = `b9e868d9`), **0** open PRs. The contract: **32** page → app kinds
and **23** app → page kinds live, **2 + 2** answered, **23 of 23** `player` ops, **27** kinds with a live
handler in `Bridge/Kinds/`. `ios/SPEC.md`'s tally is the number that counts.

## Why this file exists, and why it looks like his

Cratarr's own repository plans in five layers with one job each: decisions say *why*, the living spec says
*what it does now* (with a `Planned:` mark that goes when it ships), the runway says *what is next* (one line per
item, a size, a link), a per-version **Order** says *in what order* — "so no feature touches a file the moves
relocate before the moves land" (`docs/versions/0.20.md:462`) — and git says *what changed*. Decision **0112**
wrote that shape down after the plan had become "a log as much as a plan": eight numbered versions, items
landing because they were next, facts with two homes, no sizes, and a "not placed yet" bin that only grew.

The iPhone app is planned the same way, one layer down, for one reason: it has to be worked on by several agents
at once, and a log cannot be read by a machine.

## The order

| | what | size | why it is here and not elsewhere |
|---|---|---|---|
| **S11** | the tape can wind: a wind stream in the audio layer, so `PB-19` and `PB-20` can be finished and pressed | M | before S8, whose count cannot reach zero while two of its rows have nothing to sound |
| **S8** | every visible row has a UI test, the count is provable, and the walk is done | M | after the todo set reaches zero, or it proves nothing |
| **S9** | it ships: icon, README, one command, the matrix signed | M | last by definition |
| **S10** | the queue sheet's per-tick work is measured, then cut | S | after S9: it needs a real queue to judge, and it must never block shipping |



### Which files a landing owns

A sprint **adds** its own files. These are the only shared ones, and who may touch them when:

| file | S1 | S2 | S3 | S4 |
|---|---|---|---|---|
| `Bridge/CratarrBridge.swift` | — | — | — | — |
| `Bridge/Kinds/<kind>.swift` | new | new | new | new |
| `App/PlaybackModel.swift` | — | — | edit | — |
| `Audio/PlayerOps.swift` | — | — | edit | edit |
| `Web/Cookies.swift` | — | edit | — | — |
| `Prefs/Prefs.swift` | — | edit | — | — |

Read it as: **S3 and S4 never in the same wave** (`PlayerOps.swift`); `PlaybackModel.swift` is S3's.
Everything else is disjoint and may run together — one iOS job per simulator, though:
two agents on one simulator produce "Test crashed with signal kill before establishing connection", which looks
like a code failure and is not.

## The sprints

Each has the same shape: what lands, what it closes in `SPEC.md`, the gate that proves it, and anything only the
owner can answer. **A sprint is one wave (≤ 4 lanes) + one review + one merge on a clean base.**

### S11 — the tape can wind

- **Closes:** `PB-19` (`direction`) and `PB-20` (`wind`) in `SPEC.md`, both moved here from S8 on 2026-12-27 after the simulator said no test could prove them.
- **The measurement, and why it is not a test problem:** `PlayerState.canWind` is `false` and is set nowhere in `ios/Cratarr` (`Audio/PlayerOps.swift:96`), which is the audio layer's `windUrl != null` answer — so `directionOp` refuses L every time (`:612`, `.directionRefused`) and the page's knob flips back within one report tick. `windOp` stores the hold and emits a ramp, and `Audio/AudioController.swift:628` has no wind stream to sound, so a hold on Next plays at 1×: measured 9.0 s of playhead travel in 8.5 s of wall time. Android's contract assumes `windUrl`; this app has no equivalent, so both rows are *implemented as far as the state and the ramp* and silent where the sound should be.
- **Lands:** a rate/seek path in the audio layer that can run the playhead at speed (and backwards), `canWind` derived from whether the playing item has one, the knob's L honoured, and both rows' UI bodies in `CratarrUITests`.
- **The trap, measured 2026-12-27:** a test that asserts "the playhead advanced 2.5 s after a 2.5 s hold" **passes on ordinary playback** — a false green that proves nothing. The proof must compare playhead travel against wall-clock time (travel > time, and never a fall back), or it is a story.
- **Gate:** the two UI bodies green with both red proofs (neuter the wind path, watch them fail), and `PB-19`/`PB-20` `Done:` + `UI:` in the same commit — their `Done:` names the unit bodies they lost on the way to `Planned:` (`testDirectionStoresTheKnobAndRefusesWhereNothingCanBeWound`; `testWindModelsTheHoldAndPhaseStopEndsIt`, `testAWindWithAnUnknownDirectionIsIgnoredNotCoerced`), restored from this sprint's branch history, not dropped.

### S8 — provable

- **Closes:** the 12 `Planned: S8` rows remaining in `SPEC.md` — every kind a person can see, proven by a named body in `ios/CratarrUITests`. Measured 2026-12-26 against `web/src`: eight of the rows then planned could never carry a UI test, and five of them now carry their mark instead — `PB-9` (`play`), `PB-10` (`pause`), `PB-12` (`stop`), `PB-18` (`upcoming`) and `DEV-3` (`page-prefs`) sit in `SPEC.md`'s "invisible rows of a visible kind" list with their one-line reasons beside it, and their unit proofs (`testPlayResumes`; `testPauseHoldsWhereItIs`, `testPauseHoldsTheOutputInsteadOfStoppingIt`; `testStopClearsTheQueueAndEndsThePlay`; `testUpcomingReplacesEverythingAfterThePlayingTrackByTheCrateSplit`, `testTheCrateAnswersWhereTheUpcomingTracksStart`; `testPagePrefsPersistsTheDevicePrefsTheOwnPrefsAndTheirOwner`, `testTheRestoreScriptWritesTheStoredPrefsIntoLocalStorageBeforeThePageRuns`) are back on their rows. The remaining three — `PB-21` (`mode`), `PB-22` (`preview`), `PB-23` (`preview-end`) — are never sent from a control either (`mode`, `preview` and `preview-end` are not among the page's `hand(...)` ops; the page sends `snippet` and the app maps it onto `preview` itself), and they wait on the owner's decision: do they follow the five into the invisible list, or does a future screen make them provable? Measured 2026-12-27 in the simulator, with a probe that opened the player and read every element in the web view: `PB-19` and `PB-20` are not provable here at all — the app cannot wind (`canWind` is `false` at `PlayerOps.swift:96` and is set nowhere in `ios/Cratarr`, so `directionOp` answers `.directionRefused` for L at `:612`, and `windOp` stores the hold while `AudioController.swift:628` sounds nothing) — so they moved to `S11`; and `PB-17`'s control is reachable (the `More music` toggle, label exactly `More music`) but its sheet's rows never enter the accessibility tree: 218 elements before the tap and 218 after, no `Ignore favourites` label in any kind, and a swipe on the open sheet scrolls the page beneath it instead. So `PB-17` waits on the sheet exposing its rows, and seven remain provable today: `ACC-3`, `ACC-4` (both 2) and `DCK-1`..`DCK-5` (5). `ACC-3`/`ACC-4` are provable *only* where the simulator can be signed back in — a sign-out ends the session every other area test needs, and no agent holds credentials. `DEV-8` is provable only where a software keyboard appears, and this simulator shows none — `app.keyboards` sits at minY 918 on an 874-point window and the typed field did not move (measured 2026-12-26), so the row waits for a simulator or device that has one. Area tests, not fifty per-kind files: each opens one screen once and checks every control on it, and several rows may name the same body. Copy `PlaybackUITests.swift`: controls by the page's own `aria-label`, no stubs, no injected DOM, no test-only app code; one app launch per area; build once (`build-for-testing`) and re-run with `test-without-building`. **A control is not always a button**: `More music` is element type 40 with its `aria-pressed` as the value, so a `web.buttons` query finds nothing — match on the label across any kind and read the value (the tape knob and every `Switch` are the same shape). A test that needs a signed-in page calls `XCTSkip` when the page shows its sign-in form, and a skip is reported as **no proof**, never as a pass. A row moves back to `Done:` as `Done: the unit bodies it had` + `UI: its new body` — the unit names the row lost when it became `Planned: S8` are in this sprint's branch history and go back in the same commit as its UI body.
- **Gate:** the spec check green with every visible row `Done:` and carrying a `UI:` body, plus the owner's walk (`ios/QA.md` signed).

### S9 — ship

- Icon and asset catalog (there is none today: the app has no `Assets.xcassets`), `ios/README.md` from a clean
  checkout, one command for the whole check, and the matrix signed or parked.

### S10 — the queue sheet's per-tick work is measured, then cut

- **Closes:** nothing in `SPEC.md` — a performance defect is not a message kind, so the ledger does not move and
  the acceptance is a **number**, quoted twice.
- **The suspicion, from the code (not yet measured, so not yet a diagnosis):** `web/src/lib/QueueSheet.svelte`
  keeps a `listed`/`listedKey` pair precisely because "`np` and `listed` are new objects on every player update",
  and `loadFavorites` is already memoised on that key — so the sheet is not as naive as it looks. What remains
  per tick is `count` (a `map` + `every` + `reduce` over the upcoming tracks **and** a
  `new Date(...).toLocaleTimeString(...)` to update one clock string) and a fresh `lines` array
  (`withRequests(np.upcoming, …)`), while every row is rendered (`{#each lines …}`, no window).
  Whether that is what the owner feels is **the question this sprint answers**, not something to assume: the
  owner's "slower the more tracks are queued" is the report, and a 199-row sheet at 1 Hz may well be innocent.
- **Gate:** a measuring test FIRST — the sheet on a long queue and on a short one, timing "open" and "press a row"
  (`XCTClockMetric` in a UI test, or a page-side long-task probe read back through the bridge), both numbers in the
  PR. Then, only if the long queue is measurably worse: compute the sums on list change, update only the clock text
  per tick, and render a window of rows.
- **Never:** change what a row does or how it looks, and if the measured pair does not move, revert rather than
  keep a cleverer shape. A performance claim without its before/after pair is a story.

## Parked, with the reason

- **Local mode** (`device-music`, `device-library`, `device-library-changed`, `device-folders`): the phone's own
  files — a scanner, a folder picker, a permission engine. The page gates the surface behind `deviceMusic:
  'granted'`, which this app never says. Waiting on a decision, not on effort.
- **Live sound** (`live`): the visuals' own audio path; not in scope until the visuals are.
- **`back`**: Android's hardware back button. iOS has none; the page's navigation does not need one. `na`.
- **CarPlay, Announce, Sync Play, remote volume/output**: not planned here; each is its own decision.
- **The page's read of the kept index** (`/__device/index`): the app keeps and reports the index (S5), but
  `WKURLSchemeHandler` cannot intercept `http`, so letting the page read what is kept needed a serving decision.
  **Decided 2026-12-26, `ios/DECISIONS.md` D1: a loopback server**, not a proxy scheme handler — a scheme handler
  moves the page's origin and with it its cookies, storage, streams and range requests, while a listener on
  `127.0.0.1` serving only `/__device/*` leaves all of that alone. Not built: it is off the Order's critical path
  (the last two sprints do not wait on it), so it is built after them, from D1's own shape.
- **The player pouring plays into the scrobble queue**: S7 keeps the device's own sign-ins (Keychain, per account),
  the way, the tracking, the queue and the send — but what fills that queue is the app's own player, which
  `App/PlaybackModel.swift` (S3's file) owns. One small lane; until it lands, `queued` is 0 and the file says so.
- **A second radio player, AirPlay routing, gapless in the page's own player**: not this app's job — the page's.

## What only the owner can do

`P0.6` on the device, `P0.7` background survival, `P0.8` the tile, `P0.10` the car, every unsigned row in
`ios/QA.md`, and `P7.3`'s walk. A lane never waits on these: it names them and moves on.

## How a lane ends

1. One task per PR, a fork branch in `.worktrees/<name>`, off `origin/main`.
2. Red first: the test alone, then the change with a `Red-Test:` trailer naming it. A change no test can show
   carries a `No-Red:` line saying why.
3. The gate on a clean checkout of the commit; `scripts/gate.sh fast` is the floor, the iOS suites are the proof.
4. **The `SPEC.md` marks move in the same PR** — a row whose work landed and whose mark did not is the drift this
   whole file exists to prevent (the same failure `web/tests/ios-docs.test.ts` was written for).
5. One `LEDGER`-free record: the commit message says what the user can now do, what was measured, what was tried
   and dropped, and which decision it follows. That *is* the log; git keeps it.
6. `ios/PLAN.md` loses the sprint when it lands, in the same PR. A plan that keeps its finished items is a log.
