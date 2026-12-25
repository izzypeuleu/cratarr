# Fixtures for the page ↔ app contract

One file per **live kind** of `../app.json`: a message that side really sends, in the shape it
really sends it. These are what the Kotlin test (`android/app/src/test`) and the Swift test
(`ios/CratarrTests`) decode, so a contract change breaks both of them at once instead of drifting
quietly.

```
fixtures/
  page-to-app/<type>.json     a message the page sends
  app-to-page/<type>.json     a message the app sends
```

```json
{
  "kind": { "type": "player", "direction": "page→app" },
  "message": { "type": "player", "src": "…", "playing": true }
}
```

`kind` says which entry of `types` this belongs to, and the guardrail
(`web/tests/app-fixtures.test.ts`) checks the two agree — a fixture filed under the wrong direction,
or carrying a key the spec does not list, fails.

## What "live" means

A kind is live when the side that would send it actually has a sender, per `senders` in
`app.json`: `page` for `page→app`, `android` for `app→page`. The five dead kinds (`page→app address`,
`page→app network`, `page→app open`, `page→app settings`, `app→page tape`) get no fixture — a fixture
for a message nobody sends would pin a shape that does not exist. Their findings are recorded in
`../../protocol/README.md`.

## Fixtures are one per live (kind, direction) pair

These files say **what a live message of the kind looks like** — nothing more. There is exactly one
fixture per live (kind, direction) pair, never one per op: a `player` op has no fixture of its own.
Per-op coverage lives in the consumers' tests — P3.1 covers the twelve player ops, and
P1.4/P1.5 decode every fixture in this directory. If a new op needs a test, write it
there; adding `player-play.json`, `player-seek.json`, … here breaks the population guardrail
(`app-fixtures.test.ts` asserts the exact fixture count) without pinning anything the fixtures don't
already say.

## What the gate checks

`web/tests/app-fixtures.test.ts` enforces one fixture per live kind, each fixture's declared `kind`,
and the TOP-LEVEL keys of `message` — nothing more. It does not validate nested object shapes or
JSON value types; that arrives with the Kotlin/Swift decoders in P1.4/P1.5, so a green gate here is
not full schema validation.

## The values are real, the field lists are not

Every fixture was read out of the sender that produces it, so the **keys and value types are what
the code writes**. `app.json`'s per-type `fields` lists are auto-extracted and, as `README.md` says,
approximate; the guardrail therefore enforces that a fixture's keys are *listed* in the spec, and a
mismatch is a finding to fix in `app.json` — not a reason to invent a key here.
