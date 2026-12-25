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

None of these is a crash. Each is either dead code or a feature that silently does nothing — the class of bug the
gate in S1.3 is meant to catch. **D1 and D2 must be confirmed against a running app before being called bugs**
(AGENTS.md: no claim without a reproduction on a clean install).

## What is not here yet

- `protocol/fixtures/<type>.json` — one request and one reply per kind (S1.2).
- The three conformance suites (S1.3–S1.5).
- The Kotlin seam that makes the page→app side testable at all: `MainActivity.onPageMessage` is a private
  thirty-branch `when` inside an `Activity`, executed by **no test today**. It becomes
  `PageRoutes.of(JSONObject): Route?` — pure, JVM-testable — with `perform` left as the platform half.

The plan is `~/.hermes/notes/cratarr/ios-app-plan.md`, sprint S1.
