# iOS — the plan

What comes next on the iPhone app and **in what order**, so that several agents can work at once without
touching the same file. `ios/SPEC.md` holds what the app does now, kind by kind; this file holds only what is
left, and it is not a log: a sprint that lands is deleted from here and its rows in `SPEC.md` lose their
`Planned:` mark. Nothing in this file says what is done.

Measured on `main` = `e3193d15` (2026-12-26): **202 tests**, 0 open PRs. The contract: **32** page → app kinds
and **23** app → page kinds live, **2 + 2** answered, **12 of 23** `player` ops. `ios/SPEC.md`'s tally is the
number that counts.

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

`A` is not a feature and it goes first: it is the landing that makes the rest parallel.

| | what | size | why it is here and not elsewhere |
|---|---|---|---|
| **A** | the seams: `Bridge/CratarrBridge.swift`'s one `switch` split into `Bridge/Kinds/<kind>.swift` behind a table generated from `protocol/app.json`, and `web/tests/ios-spec.test.ts` holding `SPEC.md` to that table | M | today every kind means an edit to the same 230-line file; a sprint that adds a kind must *add a file* or two agents collide. The measured test is the same one the protocol's own `README.md` already promises (`AppProtocolTests.swift`, planned) — it lives in the page's runner because the iOS suite cannot read the repository |
| **S0** | the player stops lying: the rate-limit flood, and the queue that is fetched whole before the first note | M | every later ear check is read against this player. The clock and the pause are fixed (#64); a 200-track queue still measured **26 s of `pos=0 dur=nil` and 3 GB on disk** before its first note (#65, quoted from #64's body) |
| **S1** | Downloads works: keep a track, watch it fill, remove it, refuse to fill the phone | L | the page draws this surface today and hears nothing (`Downloads.svelte:22-27`) |
| **S2** | the page's Settings is the app's Settings, and sign-out takes a second | L | the page shows its own defaults as facts, and every sign-out blocks 20 s on `signed-out` |
| **S3** | repeat, radio, autoplay, sleep, skip-favourites, upcoming | M | rides the rules crate already linked (#58); no new file needed |
| **S4** | preview clips, the deck, export as files | L | needs A's per-kind file for the deck and S3's crate seam; and it edits `PlayerOps.swift`, which S3 also edits — not in the same wave |
| **S5** | kept tracks browsed and played with the server gone | M | needs S1's store; it is what makes the app an app on a phone |
| **S6** | a second server plays, and the mode switch is real | L | per-server cookie jars, and `Cookies.swift` is S2's; after S2, one lane |
| **S7** | the tail: scrobbles, plays made here, the moment | S | nothing waits on it and it waits on nothing but A |
| **S8** | the count is provable, and the walk is done | S | after the todo set reaches zero, or it proves nothing |
| **S9** | it ships: icon, README, one command, the matrix signed | M | last by definition |

### Which files a landing owns

After A, a sprint **adds** its own files. These are the only shared ones, and who may touch them when:

| file | A | S1 | S2 | S3 | S4 | S5 | S6 | S7 |
|---|---|---|---|---|---|---|---|---|
| `Bridge/CratarrBridge.swift` | split | — | — | — | — | — | — | — |
| `Bridge/Kinds/<kind>.swift` | table | new | new | new | new | new | new | new |
| `App/PlaybackModel.swift` | router | — | — | edit | — | edit | — | — |
| `Audio/PlayerOps.swift` | — | — | — | edit | edit | — | — | — |
| `Web/Cookies.swift` | — | — | edit | — | — | — | edit | — |
| `Prefs/Prefs.swift` | — | — | edit | — | — | — | — | — |

Read it as: **S3 and S4 never in the same wave** (`PlayerOps.swift`); **S2 before S6** (`Cookies.swift`); **S1
before S5** (the store). Everything else is disjoint and may run together — one iOS job per simulator, though:
two agents on one simulator produce "Test crashed with signal kill before establishing connection", which looks
like a code failure and is not.

## The sprints

Each has the same shape: what lands, what it closes in `SPEC.md`, the gate that proves it, and anything only the
owner can answer. **A sprint is one wave (≤ 4 lanes) + one review + one merge on a clean base.**

### A — the seams

- **Lands:** kinds get their own files; the table they register in is generated from `protocol/app.json`; the
  spec check goes red for every unmarked row (it must: 27 + 16 rows are `Planned:` today).
- **Closes:** nothing. It moves no behaviour, and the 202 tests must stay green untouched.
- **Gate:** `pnpm test` in `web/` (the new case red on the commit before, green here), then the iOS suites
  unchanged. `cd ios && xcodegen generate && xcodebuild test -scheme Cratarr -destination 'platform=iOS
  Simulator,name=iPhone 17'` — 202 tests, 0 failures.
- **Never:** a generated table that a person edits; a kind added without a `SPEC.md` row.

### S0 — the player that lies

- **Lands:** (1) the flood is measured before it is fixed — a test that counts what the reporter sends in five
  seconds of playing; (2) a queue plays its first track before the whole queue arrives, and a pause sent while it
  fetches is felt.
- **Closes:** no `SPEC.md` row; both are defects against `PB-1`/`PB-24`, whose `Never:` lines name them.
- **Gate:** the counting test, and a queue of 20 tracks whose first note starts in under two seconds on this Mac
  (the 26 s / 3 GB figure above is the failing side of the same measurement).
- **Owner:** the ear. `ios/QA.md` checks 1–4 are the ones this sprint makes meaningful.

### S1 — what this device keeps

- **Closes:** KPT-1…KPT-10.
- **Gate:** `Downloads.svelte` drives `DownloadManager` end to end in the simulator; a budget refusal carries a
  reason the page can show; a kept list that cannot be read says so instead of reporting `syncing`.
- **Owner:** the ear, for what a download sounds like at its join.

### S2 — the page's Settings is the app's Settings

- **Closes:** DEV-1…DEV-9, ACC-1…ACC-4.
- **Gate:** a round trip per field — the page sets it, the app stores it, the next `app` message reports it — and
  sign-out answers `signed-out` in under a second with the cookie jar cleared (`testAFetchCarriesThePagesSignIn`
  is the test that proves the jar is the app's, #61).
- **Never:** a `device-set` the app ignores (the live example is `mobileData`, `protocol/README.md` drift D5).

### S3 — the queue's own rules

- **Closes:** PB-13…PB-18.
- **Gate:** one test per row of the shared rules table the crate carries (the shape `LevellingTests` already uses:
  "answers every row of the shared table").
- **Never:** a rule answered in Swift that the crate already decides (#58's whole point).

### S4 — the deck and the clips

- **Closes:** PB-19…PB-23, DCK-1…DCK-5, KPT-11, KPT-12.
- **Gate:** a clip plays and stops at its end; a chosen export lands in Files with the right name.
- **Never:** a deck control that exists only in the page's drawing.

### S5 — away from home

- **Closes:** IDX-1…IDX-3.
- **Gate:** aeroplane mode, cold start, a search that resolves against the index on disk.
- **Owner:** the ear, away from the house.

### S6 — a second server

- **Closes:** SRV-1…SRV-4.
- **Gate:** two servers, two sign-ins, each server's kept things its own; the mode switch moves the player.
- **Why it is late:** it needs a decision about what "one app, two libraries" means for the kept store, and it is
  the most expensive item here. It stays in scope; it is the one to cut if the app must arrive sooner.

### S7 — the tail

- **Closes:** LOC-1…LOC-6.
- **Gate:** each answers, and the page's own list shows what was answered.

### S8 — provable

- **Closes:** nothing new. `SPEC.md` has no `Planned:` mark left, and the check is what says so.
- **Gate:** the spec check green with every row `Done:`, plus the owner's walk (`ios/QA.md` signed).

### S9 — ship

- Icon and asset catalog (there is none today: the app has no `Assets.xcassets`), `ios/README.md` from a clean
  checkout, one command for the whole check, and the matrix signed or parked.

## Parked, with the reason

- **Local mode** (`device-music`, `device-library`, `device-library-changed`, `device-folders`): the phone's own
  files — a scanner, a folder picker, a permission engine. The page gates the surface behind `deviceMusic:
  'granted'`, which this app never says. Waiting on a decision, not on effort.
- **Live sound** (`live`): the visuals' own audio path; not in scope until the visuals are.
- **`back`**: Android's hardware back button. iOS has none; the page's navigation does not need one. `na`.
- **CarPlay, Announce, Sync Play, remote volume/output**: not planned here; each is its own decision.
- **TestFlight**: the cable works, so it ships on the cable. Revisit when the owner asks.
- **A second radio player, AirPlay routing, gapless in the page's own player**: not this app's job — the page's.

## What only the owner can do

`P0.6` on the device, `P0.7` background survival, `P0.8` the tile, `P0.10` the car, every unsigned row in
`ios/QA.md`, `P7.3`'s walk, and the decision behind S6. A lane never waits on these: it names them and moves on.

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
