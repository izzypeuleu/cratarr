# The page ↔ app contract

`app.json` is the one description of everything that travels over `window.CratarrApp` — the port the page and the app
talk through (decision 0031). Three consumers must agree on it:

| consumer | code | tested by |
|---|---|---|
| the page (Svelte) | `web/src/lib/app.svelte.ts` (`toApp`, `onApp`) | `web/tests/app-protocol.test.ts` |
| the Android app | `android/app/src/main/java/app/cratarr/MainActivity.kt` + `PagePlayer.kt` | `android/app/src/test/.../AppProtocolTest.kt` *(planned)* |
| the iOS app | `ios/Cratarr/Bridge/` *(not built)* | `ios/CratarrTests/AppProtocolTests.swift` *(planned)* |

Why it exists: the contract is unowned today. `ProtocolContractTest.kt` guards the *server* wire, and fourteen
web tests each hand-roll their own `window.CratarrApp` stub — so nothing pins the two directions together, and the
Android app can drift from the page without a single test going red.

## What is in `app.json`

Extracted from the sources on 2026-12-25 by script, then re-derived through the drift gate itself
(`web/tests/app-protocol.test.ts`), which resolves literal sends, ternary sends, and computed sends one hop through
the wrapper that owns them (`tellApp(type)`):

- **46 distinct type names**, across **60 message kinds** (direction × type). 36 kinds page→app, 24 kinds app→page;
  some names travel both ways (`player`, `location`, `back`, `kept`, `export-save` …).
- Per type: which directions it travels, who sends it, who handles it, and the field keys its sender writes.
  The gate checks sender and handler flags **in both directions**: a type the page sends but the spec lists with
  `senders.page: false` fails, and so does a `senders.page: true` the page no longer sends.
- **194 field keys** across 35 types.
- A top-level `ops` map: the ten `op` values that are **not** message kinds (`allow`, `folder`, `folders`, `forget`,
  `keep`, `lastfm`, `library`, `list`, `mode`, `way`), listed under their owning message (`device-music`,
  `scrobblers`, `servers`). Every key in `types` is a real message kind.

**Its limits, stated plainly:** the field lists are auto-extracted and *approximate*. The extractor reads the
`.put("…")` chain that follows `put("type", "…")` and the object literal in `toApp({…})`; where a chain runs on into
the next expression, keys can leak between messages. The `version`/`turnsRound` leak that put keys from the `app`
message under `player` is fixed as of 2026-12-25, but **every field list still needs one hand review per type
before it can gate anything.** The type inventory, the `ops` map, and the direction/sender/handler flags are
gate-checked and reliable.

## Drift found while extracting (2026-12-25)

| # | what | evidence | reading |
|---|---|---|---|
| D1 | `address` — the Android app handles it, the page never says it | `MainActivity.kt:806` `"address" -> askForAddress()`; the literal `'address'` appears **nowhere** in `web/src` | a dead path: a page cannot send a string it does not contain |
| D2 | `tape` — the page registers a handler the app never emits | `onApp('tape', …)` in `web/src`; no `put("type", "tape")` anywhere in `android/` | the tape's state actually arrives inside `player` reports (`direction`, `speedX`, `deckAtMs`, `rewinding`) — the handler looks dead |
| D3 | `export-save` — the app emits it back, the page has no handler for it | `MainActivity.kt` posts `ExportSave.latest` on `hello`; `web/src` has no `onApp('export-save')` | progress is sent and never read |
| D4 | the documentation is 10 % of the truth | `android/README.md` documents 7 kinds; the extraction measured 70 kinds at the time (46 types / 60 kinds today, after ten `op` values moved to `ops`) | the README is a summary, not a contract — which is exactly why this file exists |
| D5 | `device-set.mobileData` never reaches Android | the page sends `setDevice({ mobileData: v })` with `v` ∈ all\|none\|notDownloads (`web/src/lib/settings/SyncPart.svelte:42`) and reads `m.mobileData` (`web/src/lib/app.svelte.ts:224`); Android reads and reports `downloadOverMobile` (boolean, `MainActivity.kt:707-708`, `:874`). `mobileData` appears **nowhere** in `android/` and `downloadOverMobile` **nowhere** in `web/src` | neither side reads the other: the Settings control's value never reaches Android. Recorded, not fixed here; **not yet confirmed user-visible on a device** |

None of these is a proven crash. Each is either dead code or a feature that silently does nothing — the class of bug
the gate in `web/tests/app-protocol.test.ts` now catches for the page side (both directions, computed sends included).

### Verdicts (established 2026-12-25, from history and source)

| # | verdict | the proof |
|---|---|---|
| D1 | **dead code, settled** | `e2857eef` (2026-10-15) added `"address" -> askForAddress()` to the Android dispatcher *and* the page's `changeAddress`. `b06c418f` (2026-10-16, upstream) deleted the page's sender — *"The Change button (the app's own prompt) goes; the field holds the address and a change is sent as `setDevice({server})`"* — and left the Android branch. No page commit after 2026-10-16 contains `type: 'address'`. `askForAddress()` itself is live (`MainActivity.kt:344`, `:1020`, `:1048`); only the message branch is dead |
| D2 | **dead, never existed** | no `put("type", "tape")` in any of the 43 commits, and no `toApp` of it. The contract exists only as a comment (`web/src/lib/tape/words.ts:1-2`) and a handler (`localPlayer.svelte.ts:5201`). The refusal it was meant to carry is written to the device's own log instead (`StartStop.kt:415` → `LinkLog`) |
| D3 | **live sender, dead end** | `export-save` is posted on `hello` (`MainActivity.kt:520`), on every tick, and on done/failed/cancelled (`ExportSave.kt:139,172-193`); `onApp('export-save')` has existed in **no** commit. The page's dispatcher drops unmatched types silently (`app.svelte.ts:287`), so "No app on this device saves a file." reaches no one |
| D4 | stands | the README described 7 of the kinds |
| D5 | recorded, unfixed | evidence as in the table; needs one instrumented device session to say whether the mobile-data setting is user-visibly ignored |

What is *not* proven: that a user never notices. D1 and D2 are settled from source and history alone (no runtime path can produce them); D3 needs one instrumented save to *observe*, though its code path is unambiguous; D5 needs one instrumented device session.

## What is not here yet

- The Android and iOS conformance suites (P1.4–P1.5). `protocol/fixtures/` (55 live kinds: 32 `page→app`,
  23 `app→page`) and the top-level key gate `web/tests/app-fixtures.test.ts` landed in #28 (`cd5711b4`);
  the page↔spec drift gate is `web/tests/app-protocol.test.ts`.
- The Kotlin seam that makes the page→app side testable at all: `MainActivity.onPageMessage` is a private
  thirty-branch `when` inside an `Activity`, executed by **no test today**. It becomes
  `PageRoutes.of(JSONObject): Route?` — pure, JVM-testable — with `perform` left as the platform half.

The phase plan is the repository's own `ios/ROADMAP.md`; the earlier sprint note lived outside the
tree and is no longer the reference.
