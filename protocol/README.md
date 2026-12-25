# The page ↔ app contract

`app.json` is the one description of everything that travels over `window.CratarrApp` — the port the page and the app
talk through (decision 0031). Three consumers must agree on it:

| consumer | code | tested by |
|---|---|---|
| the page (Svelte) | `web/src/lib/app.svelte.ts` (`toApp`, `onApp`) | `web/tests/app-protocol.test.ts` *(planned)* |
| the Android app | `android/app/src/main/java/app/cratarr/MainActivity.kt` + `PagePlayer.kt` | `android/app/src/test/.../AppProtocolTest.kt` *(planned)* |
| the iOS app | `ios/Cratarr/Bridge/` *(not built)* | `ios/CratarrTests/AppProtocolTests.swift` *(planned)* |

Why it exists: the contract is unowned today. `ProtocolContractTest.kt` guards the *server* wire, and fourteen
web tests each hand-roll their own `window.CratarrApp` stub — so nothing pins the two directions together, and the
Android app can drift from the page without a single test going red.

## What is in `app.json`

Extracted from the sources on 2026-12-25 by script, not by hand:

- **56 distinct type names**, across **70 message kinds** (direction × type). 46 kinds page→app, 24 kinds app→page;
  some names travel both ways (`player`, `location`, `back`, `kept`, `export-save` …).
- Per type: which directions it travels, who sends it, who handles it, and the field keys its sender writes.
- 29 types have extracted fields (126 keys in total).

**Its limits, stated plainly:** the field lists are auto-extracted and *approximate*. The extractor reads the
`.put("…")` chain that follows `put("type", "…")` and the object literal in `toApp({…})`; where a chain runs on into
the next expression, keys leak between messages (e.g. `version`/`turnsRound` appear under `player` but belong to
`app`). **Every field list still needs one hand review per type before it can gate anything.** The type inventory
and the direction/sender/handler flags are reliable.

## Drift found while extracting (2026-12-25)

| # | what | evidence | reading |
|---|---|---|---|
| D1 | `address` — the Android app handles it, the page never says it | `MainActivity.kt:806` `"address" -> askForAddress()`; the literal `'address'` appears **nowhere** in `web/src` | a dead path: a page cannot send a string it does not contain |
| D2 | `tape` — the page registers a handler the app never emits | `onApp('tape', …)` in `web/src`; no `put("type", "tape")` anywhere in `android/` | the tape's state actually arrives inside `player` reports (`direction`, `speedX`, `deckAtMs`, `rewinding`) — the handler looks dead |
| D3 | `export-save` — the app emits it back, the page has no handler for it | `MainActivity.kt` posts `ExportSave.latest` on `hello`; `web/src` has no `onApp('export-save')` | progress is sent and never read |
| D4 | the documentation is 10 % of the truth | `android/README.md` documents 7 kinds; there are 70 | the README is a summary, not a contract — which is exactly why this file exists |

None of these is a crash. Each is either dead code or a feature that silently does nothing — the class of bug the gate in S1.3 is meant to catch.

### Verdicts (established 2026-12-25, from history and source)

| # | verdict | the proof |
|---|---|---|
| D1 | **dead code, settled** | `e2857eef` (2026-10-15) added `"address" -> askForAddress()` to the Android dispatcher *and* the page's `changeAddress`. `b06c418f` (2026-10-16, upstream) deleted the page's sender — *"The Change button (the app's own prompt) goes; the field holds the address and a change is sent as `setDevice({server})`"* — and left the Android branch. No page commit after 2026-10-16 contains `type: 'address'`. `askForAddress()` itself is live (`MainActivity.kt:344`, `:1020`, `:1048`); only the message branch is dead |
| D2 | **dead, never existed** | no `put("type", "tape")` in any of the 43 commits, and no `toApp` of it. The contract exists only as a comment (`web/src/lib/tape/words.ts:1-2`) and a handler (`localPlayer.svelte.ts:5201`). The refusal it was meant to carry is written to the device's own log instead (`StartStop.kt:415` → `LinkLog`) |
| D3 | **live sender, dead end** | `export-save` is posted on `hello` (`MainActivity.kt:520`), on every tick, and on done/failed/cancelled (`ExportSave.kt:139,172-193`); `onApp('export-save')` has existed in **no** commit. The page's dispatcher drops unmatched types silently (`app.svelte.ts:287`), so "No app on this device saves a file." reaches no one |
| D4 | stands | the README described 7 of 70 kinds |

What is *not* proven: that a user never notices. D1 and D2 are settled from source and history alone (no runtime path can produce them); D3 needs one instrumented save to *observe*, though its code path is unambiguous.


## What is not here yet

- `protocol/fixtures/<type>.json` — one request and one reply per kind (S1.2).
- The three conformance suites (S1.3–S1.5).
- The Kotlin seam that makes the page→app side testable at all: `MainActivity.onPageMessage` is a private
  thirty-branch `when` inside an `Activity`, executed by **no test today**. It becomes
  `PageRoutes.of(JSONObject): Route?` — pure, JVM-testable — with `perform` left as the platform half.

The plan is `~/.hermes/notes/cratarr/ios-app-plan.md`, sprint S1.
