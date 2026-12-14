# 0114: Proof as code

- Status: accepted (the owner, 2026-12-04, by question, after a talk on why proof feels apart from the code)
- Date: 2026-12-04
- Builds on: 0112 (how the runway is planned), 0113 (code, then data, then identity)

## Context

Most of what proves a change lives beside the code, not in it: gate and run scripts outside the repository, a before-and-after
comparison run by hand on a copy of production's data, red runs made by checking out older files. One day (2026-12-04) showed
the cost: a red run served the green code (a file the green added was never removed), a test pair failed for the wrong reason
(its fixture held no records, so every answer was empty), a timing test failed under load and held a whole landing, and two
failures were bugs in the proof scripts' own paths. Writing proof is not the expensive part; waiting for it, rerunning it, and
trusting it without a check that it can fail are.

## Decision

1. **Invariants into types** (0.19's foundation, kept): what a type can hold is proven on every compile; a rule moved into a
   type is a test no one writes or runs again.
2. **One gate, in the repository, hermetic** (0.19): the release check, the tests, the end-to-end and browser suites, and red
   runs, as one command the repository holds, giving the same result on any machine; the scripts beside it retire.
3. **Smaller landings** (0.19): a landing is a scenario set or a slice, proven alone, not a batch of hundreds of commits.
4. **Mutation testing on the pure core** (0.20): a test that never fails when the code is broken is found by machine, not by
   someone noticing; red-first stays for new rules.
5. **A deterministic clock and scheduler** (0.20, where the runner and the stores are rebuilt): jobs, builds and the engine
   run on a clock and order a test sets, so a race reproduces every time and a pass means something.
6. **People judge what machines cannot**: a staging review is for feel and taste, not for finding regressions.

## Consequences

- The before-and-after comparison's deterministic parts become checked-in answers reviewed as diffs; the run on production's
  copy stays for what fixtures cannot reach.
- A test pair's red is valid only when it fails on the missing rule, its fixture asserted non-empty first.

## The gate's first choices (the owner, 2026-12-04, by question)

- The server's tests run under cargo-nextest: each test in its own process, results read from its JUnit report, never from a
  log; a retry is reported as flaky, never hidden.
- A green commit names the test that proves it in a trailer, `Red-Test: <test file or cargo filter>`. The gate runs it with
  the green's change taken out (it must fail on an assertion; a build or load failure is "not a red"), then with it (it must
  pass).
- The gate's results stay on the machine that ran it (git notes, never pushed) until the machinery has earned trust and
  follows standard practice; the owner may then choose to push them.
