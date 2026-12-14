# 0115: Owners by meaning; every call points down

- Status: accepted (the owner, 2026-12-06, by question, one ruling at a time after a pattern map of the code)
- Date: 2026-12-06
- Builds on: 0106 (the crate split), 0113 (code, then data, then identity)

## Context

SE2's first part (SCENARIOS-S3) claims every table for one owner. Before the code moves to its owners in 0.20, the store's
production functions were mapped from a rust-analyzer index of trunk, one row each with its dimensions (its owner by the tables
it touches, its callers, where it would move): 1,302 functions, 19,585 lines. 876 of them belong to an owner above the store
crate, 29 below it, 350 to none or several. Four patterns lie under most open issues: types that hold every owner's methods
(`UserData`, `Catalogue`, `Library`, `Journal`), a store that calls up into its users, per-thread marks standing in for a
type, and boundaries drawn by who calls a function rather than what it means.

About 90 functions in a lower crate call a higher owner's tables. Asked for their default fix, the owner wanted them analyzed
first, then ruled each kind. A first recommendation that moved tables to whoever calls them was withdrawn: a claim follows what
the data means and who writes it, never who reads it.

## Decision

1. **Data and code belong to the owner of their meaning.** Every call points down the owner order; what spans owners is put
   together at the top. Reordering owners fixes nothing: where a lower crate needs a higher owner, the code is in the wrong
   place, the claim is wrong, or the work is orchestration.
2. **A typed handle per owner, the files shared.** `RecordsDb`, `CatalogueDb`, `MediaDb` and the others, each over the shared
   file's connection; the connection is infrastructure in core. No per-thread marks. The store keeps infrastructure only. An
   owner with a crate below the store keeps its handle there (Records in `discography`, Served in `library`, Catalogue and
   Media in theirs); its features stay in its upper crate. No data moves.
3. **Open steps and build parts: an ordered list at the top.** The server crate holds each file's open steps and build
   parts in order; the store's runner runs them.
4. **Writes across owners: one unit of work at the top**, one transaction over both handles. Catalogue and Records stay
   separate owners.
5. **The upward calls, by kind:** code in the wrong crate moves to its owner; a table claimed by the wrong owner is claimed by
   its meaning; an outer adapter (Cratarr's server face for apps) moves above what it serves; orchestration goes to the top;
   plain helpers (an HTTP client, a sent request) are infrastructure and owned by no one. A table holding unrelated owners'
   facts under string keys is split, each owner its own, typed.

## Consequences

- The moves each ruling names are listed in [0.20](../versions/0.20.md), with SE2's second part.
- Architecture's rules gain an eighth ([How the code is shaped](../explanation/architecture.md#how-the-code-is-shaped)).
- The pattern map is run again against the per-owner handles, so the moves can be scripted.
