# Upstream work that is waiting

This folder is ours. Nothing here is a candidate for a pull request to `ozdeboz/cratarr`, and nothing leaves this fork without the owner's explicit yes for that one item. The rule is written in `AGENTS.md` (§ "De poort") and in the skill `cratarr-upstream-contribution` (§ "The gate"): seven points, and the gate line said out loud before anything is opened.

Why keep this: a new session should not re-investigate what is already settled, and nobody should rediscover the traps — a `Red-Test:` naming a test that is new in the same commit is not a red for `scripts/gate.sh`, and our own install is never the proof.

## Waiting

### 1. Discover: MusicBrainz is asked by a MusicBrainz id alone — **open as PR #16**

| | |
|---|---|
| What | An artist row's `mbid` can hold a Discogs id, a Discogs number, a Bandcamp page or the empty string. Every discography asked MusicBrainz with it, was answered `400`, and spent one of the look's discography slots — so the artist was never read and came up first again, every look, for ever. |
| Gate | **6 of 7**, and the seventh — the owner's yes — came 2026-12-21 (`Ja`, in answer to "is this PR-worthy?"). Reproduced on unit fixtures (no VM, no our data); red/green proven by hand — with the four production guards reverted and the tests kept, both named tests fail on `assert_eq`, intact they pass. Plan check done: decision 0116, accepted by the owner 2026-12-19. A fix, not a preference; no dependence on our setup. |
| Branch | `upstream/mbid-shape`: `42acf674` (tests only, red: 56 passed / 2 failed) → `d81e56f6` (fix, green: 59 passed). The tree after the second commit is byte-identical to the merged `9f0a20d0`, and the second commit reuses that message and its two trailers verbatim. |
| Blocker | The branch sits on **our** `main`, where `discover.rs` is +1641/−100 lines ahead of upstream. It cannot be the pull request. |
| What a real one needs | A branch off `upstream/main` (`8db8fb3c`, 0.19.9 — re-fetched 2026-12-21): the function plus guards at `own()`, `similar_seeds` and `from_discographies` — **three** sites, because `played_seeds` is our own feature and does not exist upstream (`from_discographies` asks by `a.mbid` unguarded at `discover.rs:940,944`; `DISCOGRAPHIES_PER_LOOK` is still **25** there, not our hundred). One test ports (`a_discography_is_asked_by_a_musicbrainz_id_alone`); `an_id_that_is_no_musicbrainz_id_is_no_seed` cannot, it tests `played_seeds`. The justification must cite his budget of 25, not 0116's hundred. Then `scripts/gate.sh full` on the two-commit shape. |
| Port | `upstream/mbid-port` off `8db8fb3c`: `b72a6f6d` red — 31 passed, **2 failed**, exactly the two named — then `82680786` green — **33 passed**. One file, +67/−10. `82680786` is `77efe49a` with one word fixed in its message ("has no that shape" → "not of that shape"): identical tree `4e50e569`, so the gate's result carries over. The existing `similar_artists_come_from_listenbrainz_by_id` moved its made-up ids (`m-most`) to real shapes; same assertions, and the commit says so. |
| Gate run | `scripts/gate.sh full HEAD`, 2026-12-21, after installing what this machine lacked (JDK 21, Android `platforms;android-37.0` + `build-tools;37.0.0`, Node 24 through `npx -y node@24`, Playwright's chromium headless shell as `CHROMIUM`). **Green:** versions, deny, android, pure, complexity, ratchet, image (738 s), browser (150 s), and **red** — `red before: 100; after: 0`. **Red, none of it ours:** `page` (3 golden frames, bit-identical on pristine 0.19.9), `desktop` (the tray test, same failure on pristine), `server-tests` (`cratarr-core db::store::tests::a_failed_part_keeps_the_turns_before_it` fails on pristine too; `cratarr-gate moves` and `cratarr-playing references_playing` pass 6/6 in isolation on both trees — flaky under load, and only `cratarr-playing` depends on `cratarr-records` at all), `edits` (docker daemon: `error reading from server: EOF`, no test ran). So `full: failed`, and a fully green gate is not reachable here without rewriting **his** golden references. |
| PR | **#16** on `ozdeboz/cratarr`, opened 2026-12-21 from `izzypeuleu:fix/mbid-shape-0199`, base `main`, MERGEABLE, 2 commits, one file, +67/−10. Text: what changes for the user, why the old behaviour is wrong, measured, what proves it, scope — including the line that it does **not** make a Discogs-only artist work (that is 0.20's, per `plans.md`). |
| Worth it? | Measured, not argued: 1169 artists, 259 with an `mbid`, **3 invalid** in our library — a Discogs artist id `370175`, a Discogs number `4065073`, a Bandcamp page. That is 3 of the look's twenty-five discography slots, **12% of every look, for ever**, because a 400 is never kept and sorts first (`discover.rs:939`, `i64::MIN`), and each one is another 400 to MusicBrainz. Production logs before the fix showed all three; after it, zero. No ranking changes: play counts still order the artists. |

### 2. Lidarr says it is looking for something that is not monitored

| | |
|---|---|
| What | Lidarr reports "is looking for it" while nothing in the library is monitored. |
| Gate | **0 of 7.** Not reproduced on a clean install; it may well be our configuration again — twice before, an apparent bug was ours. |
| Needs | A clean install with Lidarr, the exact step that shows the message, and the request it names. Only then is it a fix or a feature. |

## Never going up (kept in this fork on purpose)

| Work | Why not |
|---|---|
| The labels you collect, and the artists beside yours (#7) | A feature, and label-based Discover is already in his plan (D2, LBA, SLB) — a PR would duplicate a plan, and an issue would only ask what the plan already answers |
| Deezer 30-second previews (#9) | A feature, and it exists because Bandcamp answers `403` from cloud IPs — our environment, not his code |
| A seed is an artist the account plays (#8) | A feature |
| The account's own taste seeds the look (#6) | A feature |
| Play count as the seed weight (`fix/discover-seed-weight`) | A scoring decision, not a defect; his call, and he has not asked |
| The mini player's skip, the sidebar that stays open | UI is his. The sidebar is with him already (PR #13, taken 2026-12-19, "with you as the author") — and shipped in 0.19.9 on 2026-12-20: "A sidebar section can stay open" in `docs/whats-new-0.19.md` |
| Issue concepts for the label source and for Deezer | Dropped on 2026-12-20: both are features, one is already planned, one only compensates for our blocked cloud IPs |

## Known reds that are not ours

- `web/tests/isolated/golden-frames.test.ts` — 3 of 28 (`standard`, `standard-metered`, `example:fire`) fail on **pristine 0.19.9** (`8db8fb3c`, clean worktree, nothing of ours): `points.flame.1.x at frame 24 is 0.3545146195100217, was 0.351043` and `chain.carry.forces.5.dy at frame 24 is -0.026845360416720317, was -0.0309404`. Bit-identical over two runs, so it is his reference or engine drift. Never quote these as our damage.
- The web suite needs **Node ≥ 24** (`npx -y node@24`). On Node 22 it reports ~30 failures and 49 cancellations that are pure environment.
- Our Discover tests in `links_tests` and `missing_tests` (`discover.rs`) fail **intermittently on our own main**, before any merge: 3, then 4, then 5 failures in different combinations, parallel and serial. They fail **on pristine 0.19.9 too** — 5 of 66 in one run on the untouched tree (`.worktrees/upstream-clean`), different members each time — so they are not our damage and not the merge's. Cause is visible in our tree: the helpers keep process-wide state (`READINGS`, `TURNS`, `HELD`, keyed by `(turn, artist, source)`, `discover.rs:3159-3176` and `:3466`) with nothing that separates one test from the next. The `tests` module is **not** affected: 59 passed three runs in a row on main merged with 0.19.9, and #10's two tests live there. So a green run of `links_tests`/`missing_tests` is worth less than it looks — a green `tests` module is not.

## Adding an entry

Give it: what changes for a user, the gate line (`Poort: … | Bewijs: … | Toestemming: …`), the branch and shas, the test names, what is still missing, and the date. If the gate is not seven, it is not waiting — it is unfinished, and it says so.
