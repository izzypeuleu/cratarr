# iOS — the plan

What comes next on the iPhone app and **in what order**, so that several agents can work at once without
touching the same file. `ios/SPEC.md` holds what the app does now, kind by kind; this file holds only what is
left, and it is not a log: a sprint that lands is deleted from here and its rows in `SPEC.md` lose their
`Planned:` mark. Nothing in this file says what is done.

**432 tests** and **21** UI bodies (`CratarrUITests`, on `main` at `4fb96788`), **0** open PRs. The contract: **32** page → app kinds
and **23** app → page kinds live, **2 + 2** answered, **23** `player` ops (**22** done, `PB-17` planned), **27** kinds with a live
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
| **S8** | every visible row has a UI test, the count is provable, and the walk is done | M | after the todo set reaches zero, or it proves nothing |
| **S10** | the queue sheet's per-tick work is measured, then cut | S | after the ship: it needs a real queue to judge, and it must never block shipping |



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

### S8 — provable

- **Closes:** the `Planned: S8` rows remaining in `SPEC.md` (`PB-17`; on 2026-12-27 `DCK-1`, `DCK-2` and `DCK-5` left for `SPEC.md`'s invisible-row list, each with the measurement that says no element carries it) — every kind a person can see, proven by a named body in `ios/CratarrUITests`. Measured 2026-12-26 against `web/src`: eight of the rows then planned could never carry a UI test, and five of them now carry their mark instead — `PB-9` (`play`), `PB-10` (`pause`), `PB-12` (`stop`), `PB-18` (`upcoming`) and `DEV-3` (`page-prefs`) sit in `SPEC.md`'s "invisible rows of a visible kind" list with their one-line reasons beside it, and their unit proofs (`testPlayResumes`; `testPauseHoldsWhereItIs`, `testPauseHoldsTheOutputInsteadOfStoppingIt`; `testStopClearsTheQueueAndEndsThePlay`; `testUpcomingReplacesEverythingAfterThePlayingTrackByTheCrateSplit`, `testTheCrateAnswersWhereTheUpcomingTracksStart`; `testPagePrefsPersistsTheDevicePrefsTheOwnPrefsAndTheirOwner`, `testTheRestoreScriptWritesTheStoredPrefsIntoLocalStorageBeforeThePageRuns`) are back on their rows. On 2026-12-27 (`#100`, `2442280c`), the owner ruled that six more implemented-but-unprovable rows join the same invisible override list with their unit proofs: `PB-21` (`mode`), `PB-22` (`preview`), `PB-23` (`preview-end`), `DEV-8` (`keyboard`), `ACC-3` (`sign-out`) and `ACC-4` (`signed-out`). Measured 2026-12-27 in the simulator, with a probe that opened the player and read every element in the web view, before `S11`: `PB-19` and `PB-20` were not provable then — the app could not wind (`canWind` was `false` at `PlayerOps.swift:96` and was set nowhere in `ios/Cratarr`, so `directionOp` answered `.directionRefused` for L at `:612`, and `windOp` stored the hold while `AudioController.swift:628` sounded nothing) — and `S11` closed `PB-20` on 2026-12-27 (a wind stream in the audio layer and one UI body), so it is `Done:` again; and `PB-17`'s control is reachable (the `More music` toggle, label exactly `More music`) but its sheet's rows never enter the accessibility tree: re-measured 2026-12-27, the player's own corner toggle leaves the tree at 221 elements before and after (the sheet is opened from the queue sheet's own `More music: …` pill instead), that sheet's dialog and its `Radio` and `Autoplay` cards *are* in the tree, and the tree ends at Radio's `After each track` slider — `Ignore favourites` and `From` sit below the fold and are never drawn, so a test cannot press them. So `PB-17` waits on the sheet exposing its rows. **Re-measured 2026-12-27 (run 31), which reorders the two blockers: in that state the sheet does not open at all.** With the queue sheet's pill reading `More music: ∞ Similar`, four presses in one run — each resolving the pill at the press itself, so a node the page re-rendered is not the explanation — left the screen exactly as it was: no `More music` dialog, no element whose label contains `Ignore`, and the screenshot is the queue sheet unchanged. Two further runs reproduced it. The fold measurement above was taken on a sheet that was already open, and the area test still opens one, so the failure is not every state: it is the pill's state as it stood here that decides, and which part of it does is not established — `SimilarBy` has two mount sites (`:72` for Radio `Similar to the track`, `:94` for Autoplay `Similar`), and the on-state adds more than that. Nothing was isolated then, and the page's console was not forwarded by the app, so no exception text was available. **Measured 2026-12-27 15:22, now that `#116` forwards it: the press throws.** 0.6 s after the tap the page logs `Error: https://svelte.dev/e/each_key_duplicate` (`…/assets/Icon-zKt0Lozb.js:1:10095`) — some keyed `{#each}` in the flush the press causes gave two items one key, and Svelte discards the whole update, which is exactly the unchanged screen (`buttons=908 switches=4 others=284 texts=27` before and after; the screenshot is the queue sheet, its pill still reading `∞ Similar`). So the sheet is not waiting on a state: it mounts, throws, and is rolled back. That measurement rules out three things. The account's settings hold no `similar_by` and no `autoplay` at all (`userdata.sqlite` → `user_settings`: `Ismael` is `{"scrobble":"server"}`, `ilse` only `more_music`), so `similar.by` is empty and `SimilarBy`'s list is the eleven `SIGNALS` in their own order — not a duplicated key there. Both `ChoiceList`s key on `option.value`, and their option lists (`off/track/artist/era`, `stop/similar/artist/era/random/taste`) are distinct. And the page the app runs is this branch's own sources, read out of the app's WebKit cache (`MoreMusicSheet` and `SimilarBy` compared against `web/src`), so a stale build is not it either. A later read rules `SimilarBy` out as the thrower: its `{#each}` sits behind `{#if open}` (`SimilarBy.svelte:58`, `:60`) with `open = $state(false)`, so the loop does not run when the sheet mounts — the row is in the tree, its list is not. The `From` card's `libraries` is what remains, keyed by `l.id` from the `cratarr` source's `library_info` (`getAlbums` → `/api/albums`, `api.ts:1589`); the server's own `settings.json` lists four libraries (`0`, `6`, `4`, `5`), all distinct, and what the view adds per account is guarded against a repeat (`albums.rs:297`, `!library_info.iter().any(…)`), so the configured data does not repeat one — though the response itself was not read, because it needs the account's session. The pill's own taps are the other open question: in the `Off` state a press by element and one by coordinate both delivered nothing — no sheet, no error — so the pill cannot yet be used to bisect the state. **Next:** the same press under `pnpm run e2e:standin` in dev mode, where a thrown Svelte error names its component and its source line; the app's production bundle reports only a chunk offset, which is why the app's log has now named this error twice and never the component. `DCK-1`, `DCK-2` and `DCK-5` were measured the same day and left for `SPEC.md`'s invisible-row list with their unit proofs (`DCK-1`/`DCK-2`: the clip is a sound and its two drawings are `aria-hidden`, and its menu hides the player's own readouts while closing the menu is the let-go; `DCK-5`: the app's ramp carries `effect: false`, so the play button's name never moves and the fill is never drawn for it — `NowPlaying.svelte:116` takes a ramp as an effect only). On 2026-12-27 `DCK-3` and `DCK-4` (`target`) left `Planned: S8` for `SPEC.md`'s invisible-row list with their measurement, on the unit bodies they already had plus the pure decision test: the page sends `target` only from its own plumbing (`onSeedTarget`, `pointAt`, `fromApp`'s legacy `server` correction in `playOn.svelte.ts`), none of it a control a finger presses (`choosable()` filters the app's own player out, `moveTo` returns when the output is already this device's, `decouple()` returns when nothing is driven), and the app answers `self` always — the page's own default, which nothing in `web/src` draws. `PB-19` (`direction`) is `Done:` as of 2026-12-27: `testTheKnobTurnsBackwardsAndTheAppKeepsItThere` turns the deck on through the product's own Tape sheet (Tape winding, then Animation `Always`), presses the knob, and reads it back at 1 — still 1 four seconds later, which is the app's own report keeping it there. Area tests, not fifty per-kind files: each opens one screen once and checks every control on it, and several rows may name the same body. Copy `PlaybackUITests.swift`: controls by the page's own `aria-label`, no stubs, no injected DOM, no test-only app code; one app launch per area; build once (`build-for-testing`) and re-run with `test-without-building`. **A control is not always a button**: `More music` is element type 40 with its `aria-pressed` as the value, so a `web.buttons` query finds nothing — match on the label across any kind and read the value (the tape knob and every `Switch` are the same shape). A test that needs a signed-in page calls `XCTSkip` when the page shows its sign-in form, and a skip is reported as **no proof**, never as a pass. A row moves back to `Done:` as `Done: the unit bodies it had` + `UI: its new body` — the unit names the row lost when it became `Planned: S8` are in this sprint's branch history and go back in the same commit as its UI body.
- **Measured 2026-12-27 10:40** (in the page's own browsers, not the app): the More music pill opens its sheet in **every**
  state it can be in — `Off`, Autoplay `Random`, Autoplay `Similar`, Radio `Similar to the track`, Radio `Same artist` — in
  **Chromium and WebKit 2370**, and the page throws nothing of its own doing it. `web/e2e/more-music-sheet.e2e.mjs` is the
  test, on the stand-in (the real page under Vite, a queue seeded as `e2e/queue` seeds one, the states set through the
  player's own `setRadio`/`setAutoplay`); it also asserts that `Similar by` is mounted in exactly the two `Similar` states.
  The commands, both green: `pnpm run e2e:standin e2e/more-music-sheet.e2e.mjs` (Chromium, 1 pass) and
  `ENGINE=webkit CHROMIUM=<a chromium> pnpm run e2e:standin e2e/more-music-sheet.e2e.mjs` (WebKit, 1 pass; the runner
  insists on a Chromium being named even when the test launches WebKit itself). The only page errors either run carries
  are the stand-in's own CORS refusals, which it answers no headers for. So **the state is not what stops the sheet in the
  app**, and `SimilarBy` — the one part only the two `Similar` states mount — is not the suspect it looked like.
  Re-measured in the app the same hour (iPhone 17, a real queue, a clone so the state could not leak into the area suite):
  the pill reads `More music: ∞ Similar`, a press resolves the pill at the press itself, and the screen does not change
  (`buttons=909 switches=5 others=285 texts=27`, identical before and after). What is left is the app's own web view or the
  page that server serves — the app forwards no page console, and it does not report which build of the page it loaded, so
  neither can be settled from a lane.
- **Gate:** the spec check green with every visible row `Done:` and carrying a `UI:` body, plus the owner's walk (`ios/QA.md` signed).

### S10 — the queue sheet's per-tick work is measured, then cut

- **Closes:** nothing in `SPEC.md` — a performance defect is not a message kind, so the ledger does not move and
  the acceptance is a **number**, quoted twice.
- **Measured 2026-12-27** (`ios/DECISIONS.md` D2, with the method and the raw runs): opening the sheet grows with the
  queue — **18 / 28 / 53 ms** from the press to the last row laid out at **5 / 25 / 51** rows, about 0.75 ms a row,
  so a 199-row sheet is ~160 ms of row work on this machine — while pressing a coming row does not grow with it
  (**83 / 94 / 95 ms**, and what moves there is the track it starts). The sheet's own entry paint is **114–143 ms**
  at every size, larger than the row work it holds at 51.
- **What is still open is the tick**, and it is the half that answers the owner's report: `count` and `lines` are
  rebuilt on every player report (`QueueSheet.svelte:75`, `:258`) and the app reports once a second, but a browser
  cannot show it — the page's own player stops at its first track in headless WebKit, and the app's report cannot be
  driven from the page.
- **Gate:** the tick measured at 1 Hz on a long queue against a short one — one `XCTClockMetric` UI body that holds
  the sheet open across several player reports on the deployed page with a seeded queue, or the stand-in
  (`web/e2e/standin.mjs`) answering a player state — and then, only if the long queue is measurably worse, the three
  lines below. The open numbers are not a licence to window on their own: a window changes what a person sees.
- **Then:** compute the sums on list change, update only the clock text per tick, and render a window of rows.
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
