# 0116: The upgrade path from 1.0: any 1.x opens on any later 1.x

- Status: accepted (the owner, 2026-12-08, by question: each recommendation taken)
- Date: 2026-12-08
- Builds on: 0113 (0.20: one migration framework per store), 0115 (owners by meaning; open steps an ordered list at the top)

## Context

Before 1.0 each version promises to open only the data folder the version before it left. 0.20's opening check (SRV-9)
says so at the start: a data folder older than 0.18 stops with "install 0.18.x, start it once, then 0.20", before anything
opens. Semantic Versioning names this stage: major version zero is initial development, where anything may change, and
1.0.0 defines the public API that later versions are judged against. For a self-hosted server the data folder is part of
that contract: whoever installs a later 1.x expects their library, crates, history and settings to open on it.

Deleting 0.16 to 0.18's upgrade steps before 0.20 cost more than 6,000 lines across some 50 files. The cost was not the
steps' own SQL: the steps called the live code (the record fold, the matcher, the credits), and tests built their data by
running them. A step written that way can never be kept for long, as every change to the code it calls changes the step.

Every widely used tool has settled the same answer, in parts:

- **Numbered migrations, applied in order, never edited.** Each store records the last one it has; a start applies the
  rest, each in its own transaction. SQLite keeps an integer in each file's header for the application's own use
  (`PRAGMA user_version`); `rusqlite_migration` builds on it, with SQL kept as strings or loaded from a folder of `.sql`
  files.
- **Squash, or baseline, history.** Django squashes a run of migrations into one; Rails loads the schema file for a new
  database rather than replaying every migration. A new install then runs one file, and history can be dropped below a
  version no longer supported.
- **Required stops between eras.** GitLab publishes the versions an upgrade must pass through, on a fixed schedule, from
  one source of truth (`upgrade_path.yml`), and keeps an upgrade path tool that names them.
- **Expand, migrate, contract.** An incompatible change is split across releases: the new shape added beside the old,
  everything moved to it, the old removed later (Fowler's Parallel Change). Most releases then need no data migration.
- **What needs a person is raised, never blocking.** Home Assistant keeps such items in a registry the user works through
  (Repairs); a deprecation that needs input gets an item there.

## Decision

1. **The window.** From 1.0.0, any 1.x data folder opens on any later 1.x by itself, however many versions it skips. 2.0
   may require the last 1.x first: one required stop per major, said by the opening check before anything opens, as 0.20's
   says today.
2. **One runner, numbered migrations, per store.** Each store's migrations are an ordered list, appended to and never
   edited; the store's version is its `user_version`; each migration runs in one transaction. The runner is the
   `rusqlite_migration` crate: 0.20's "one migration framework per store" is built on it.
3. **A migration is frozen.** It is SQL, or a transform kept with it that calls no live code. A migration that needs the
   matcher, the fold or any rule of the day is the sign of a change that belongs in a job after the start, not in the
   migration.
4. **Expand and contract.** A change that would break a reader is split across releases; readers tolerate a field or column
   they do not know and one that is missing. A release with no data change ships no migration.
5. **A baseline at each major.** A new install runs one file holding the current schema. At 2.0 the 1.x migrations become
   2.0's baseline and are deleted, with the stop of point 1 making that safe.
6. **State in SQLite.** What is kept on disk as JSON (queues, crates, Soulseek's list, the intake) moves into tables under
   the runner, so no store needs upgrade code of its own (0.20's state into SQLite).
7. **A copy before migrating, no downgrade.** Before a start migrates a store, it keeps one copy of it beside it, from
   before the last upgrade, replaced at the next; going back is restoring that copy and the version before. A migrated store is never migrated down.
8. **What the person sees.** A migration that takes a while shows a page saying the library is being upgraded and how far
   along, never a server that seems dead. Anything that needs a choice is raised in Health after the start (the Repairs
   model), never asked of the start itself.
9. **Proof by two tests, not one per migration.** An empty store migrated through every migration has the baseline's
   schema; and the frozen data folder of each supported release (as FX18 is 0.18.12's) opens and migrates on the current
   build. Each release adds its data folder and no test code.

## Consequences

- 1.0.0 is a milestone with a gate rather than a date: it ships when the window can be kept. Its gate: every store on the
  runner, with its baseline and the two tests; the JSON state in SQLite; the copy before migrating; the upgrade page; the
  opening check naming 2.0's stop; and the public contract written down (the data folder, and the API the app and devices
  call).
- Progressive: 1.0.0 is the first version where all of it holds, and nothing waits for it. Each part lands as soon as it is
  ready, from 0.20 on, each release keeping what the ones before it promised. Already there: the opening check that stops a
  folder outside the window (SRV-9) and the frozen data folder of 0.18.12 (FX18). With 0.20's one migration framework per
  store: the runner, the frozen-migration rule and a frozen data folder per release. The rest (the copy before migrating,
  the upgrade page, the baselines, the window widened to any 1.x) as each is ready; until 1.0 the window stays what the
  opening check says.
- Upgrade code stays small: a runner, short SQL files cleared at each major, two generic tests and one frozen data folder per
  release.
- A change that would need a thawed migration is redesigned as expand and contract, or as a job after the start.

## The owner's rulings

- The window: any 1.x to any later 1.x, not GitLab's fixed stops within 1.x.
- The runner: the `rusqlite_migration` crate, not one of our own.
- The copy before migrating: the last one, beside the store.
- The milestone: on the runway only, no milestone on GitHub.
- Progressive: 1.0.0 is where it is whole; its parts land earlier, each as it is ready, from 0.20 on.
- Until 1.0.0 the cost threshold is low: no instance but the owner's own is expected to run Cratarr, so compatibility
  beyond the window the opening check states is not paid for, and upgrade code outside it is deleted. The parts built
  toward 1.0 are built frozen so they can be kept, not to widen the window before then.

## Sources

- [Semantic Versioning 2.0.0](https://semver.org/): major version zero is initial development; 1.0.0 defines the public API.
- [SQLite PRAGMA statements](https://www.sqlite.org/pragma.html): `user_version`, an integer the application owns.
- [rusqlite_migration](https://docs.rs/crate/rusqlite_migration/latest): migrations on `user_version`, SQL from strings or a
  folder.
- [Django: migration squashing](https://docs.djangoproject.com/en/dev/topics/migrations/#migration-squashing).
- [Rails: Active Record migrations](https://guides.rubyonrails.org/active_record_migrations.html): the schema file and
  loading it for a new database.
- [GitLab: plan your upgrade path](https://docs.gitlab.com/update/upgrade_paths/) and
  [avoiding required stops](https://docs.gitlab.com/development/avoiding_required_stops/).
- [Martin Fowler: Parallel Change](https://www.martinfowler.com/bliki/ParallelChange.html): expand, migrate, contract.
- [Home Assistant: repairs](https://developers.home-assistant.io/docs/core/platform/repairs): issues raised for the user,
  kept until fixed.
