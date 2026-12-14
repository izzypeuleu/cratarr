# 0113: Code, then data, then identity

- Status: accepted (the owner, 2026-12-04, by question, after the options were laid out)
- Date: 2026-12-04
- Builds on: 0112 (how the runway is planned), 0106 (the crate split)

## Context

0.19 held the code's reshaping, its listed changes, its second half (derived data as jobs, J) and SE2 whole: one owner per
table and answers apart from conclusions, the latter moving and re-keying about 50 tables (migration parts M2 and M5). That
made 0.19 the riskiest version on the runway, its first half's proof ("the same answers before and after") harder with data
moving, and 0.21's own disk changes (one migration framework per store, state into SQLite, renames of stored names) would
then touch the same tables a second time. Identity (then 0.20) wants answers kept once, under the services' own ids, before
it starts.

## Decision

1. **0.19: the code's shape.** Its first half, with SE2's first part (one owner per table, a code move after SE3), and its
   changes. No outside data moves.
2. **0.20: data and state.** J (derived data as jobs, kept with what it was built from), SE2's second part (answers apart
   from conclusions, M2 and M5), and what was 0.21: one migration framework per store, running state into SQLite, the renames
   of identifiers and stored names in the same parts as SE2's, accounts' one-way hashes and API keys, no process-wide
   globals, whole-stack health.
3. **0.21: identity**, on clean answers and conclusions.
4. **The fallback:** if 0.19's heap profile shows production's memory or speed needs J sooner, J returns to 0.19 (SE2's
   second part stays in 0.20).

## Consequences

- 0.19's single preview comes after its changes, not after a second half.
- `docs/versions/0.20.md` and `0.21.md` swapped: the data version's file holds J's and SE2's second part's text; identity's
  file is 0.21's.
- Each version proves one kind of change: the code (same answers), the data (each migration part resumable, rehearsed on
  production's copy), identity (its scenarios).
