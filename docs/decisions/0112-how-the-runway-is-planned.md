# 0112: How the runway is planned

- Status: accepted (the owner, 2026-12-04, by question, after a talk on the runway's anti-patterns)
- Date: 2026-12-04

## Context

The runway had grown into a log as much as a plan. It numbered eight versions ahead (0.20 to 0.27), so every insertion renumbered
what followed. Items landed in "the next version" because it was next, not because they served its theme: 0.20 held identity,
Discover, wanting, navigation, classical and loose page items. Reasons, dates and quotes sat inline beside the build detail, so
the plan was hard to read as a plan and many facts had two homes. Nothing said how big an item was. Self-contained page work
waited behind server versions it did not depend on. And a "not placed yet" list only grew.

## Decision

1. **Horizon.** Only the current version and the next two carry numbers. After them, themes in rough order, numbered when they
   move up.
2. **One file per numbered version.** `docs/versions/<version>.md` holds that version's detail, the one home the builders work
   from. The runway lists each item as one line: what it is, a rough size (S, M, L), and links to its decision or scenarios. A
   theme gets its file when it is numbered; a shipped version's file stays as its record.
3. **The runway holds what and where.** The why lives in decisions and the scenarios, what a release changed in its What's new,
   history in git.
4. **One theme per version.** Each version states its theme in a sentence; an item enters only when it serves that theme.
5. **Point releases for self-contained items.** An item that changes no server code, needs nothing from an unreleased version
   and has no other half waiting rides a point release between versions, cut from the live release branch (release/0.18
   now: 0.18.10; trunk carries the next version unfinished), landed on trunk too, each with its own proof and the
   owner's go. An item found to need the server leaves the list for a version.
6. **No bin.** The "not placed yet" list is triaged once with the owner: each item placed in a theme, made a point-release
   item, or dropped. After that, an item is placed when it is written down.

## Consequences

- 0.18 to 0.21's blocks moved verbatim into `docs/versions/`; 0.22 to 0.27 became unnumbered themes, with Navigation (0111 and
  predictive back) and Classical by its works among them.
- References to a later version's number name its theme instead.

## Amendment, 2026-12-04: point releases on the owner's word

The owner, by question: point releases only now and then, never one fast release for a single fix. Item 5 is amended:

- An item that could ride a point release is marked so where it is placed, and is written on trunk as usual. It waits there.
- A point release is cut only on the owner's word: no trigger of its own, not tied to the next version's estimate, not to how
  many items wait or how long. Then every marked item that is ready goes in it at once, cherry-picked onto the live release
  branch.
- The runway's point-release list shows the marked items and since when each is ready, so the owner can judge.
