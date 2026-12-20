# Plans

Big ideas that are not decided and not being built. Each entry gives what it is, why it waits, and the catches known so
far. A plan that is taken up becomes a decision in [decisions](decisions) first, and its entry here points to it.

Most of these wait for the same reason. Cratarr is a **thin client**: the server holds the library, the queues (0033)
and the pages, and the app shows the server's pages, with a native player under them (0031). The app keeps tracks for
offline play (0038), but it only knows what the server tells it. Each plan below asks the phone, or a car, to know
something the server doesn't.

## The runway

What comes next: the one place it is written ([0112](decisions/0112-how-the-runway-is-planned.md) sets how). Only the current
version and the next two carry numbers; each has a file of its own in [versions](versions) holding its detail, and is listed
here one item to a line, with a rough size (S, M, L). After them, themes in rough order, numbered when they move up. A version
has one theme; an item enters it only when it serves that theme. Self-contained page or app items (no server change, nothing
needed from an unreleased version, no other half waiting) ride point releases between versions instead, from the live
release branch (now 0.19's), each landed on trunk too; a new item is checked against this as it is placed. The why lives in
[decisions](decisions) and the scenarios; what each release changed is in its What's new; history is in git.

**Shipped:** 0.18.0 to 0.18.12 ([versions/0.18](versions/0.18.md)); 0.19.0 to 0.19.9 ([versions/0.19](versions/0.19.md)); production runs 0.19.9.

**Due, in no version:** AudioMuse installed again ("after 0.19 ships"), its import keeping each track's analysis (no feature of 0.19's).

### Now: 0.20, the move ([versions/0.20](versions/0.20.md))

Theme: each piece of code with its owner, the server's and the page's, and the tools that prove it; no behaviour change
beyond what the moves need. Split from data and state on 2026-12-11 (the owner, by question), reversing 2026-12-10's one release.

- The moves by machine, in a single step (the owner, 2026-12-07): the code-shape tool into the repository as one command, the
  residue decided first as rules, the mover, one generated landing on one base ([0114](decisions/0114-proof-as-code.md) point
  3), before any feature touches the moved files. M. Each cut rule names its kind (0115 point 6: a port, a notice, wiring at
  the top, a test with its code) and the tool flags one that fits none, and a port with one implementor (the owner,
  2026-12-11, by question). From the move's audit (the owner, 2026-12-14, by question): the handles take the transaction,
  decided first; the mover's accessors a list that only shrinks; the upgrade steps deleted before it; a record named a
  record in the code in the same run, the stored names left to 0.21. Its names on the wire (the routes, the JSON fields,
  the MCP server's tool names) are 0.21's first landing (the owner, 2026-12-19, by question): 0.20.0 changes no answer
  and no data, so going back to 0.19 leaves the apps as they are. Extension traits carry the move, phased: B1a one
  mechanical pass for every owner, B1b the calls up that remain (the owner, 2026-12-18, by question). B0, one owner
  first, landed 2026-12-19.
- The code moved to its owners by meaning ([0115](decisions/0115-owners-by-meaning-calls-point-down.md)): each owner's
  methods as its extension trait on the hub, a handle only where a measurement shows access must be cut, and the moves
  they list; the page's lib by owner, as the server; a flat crate graph, its levels ratcheted down. L.
- Privacy checked as code: one pure checker over a landing's every commit, message and published file, in the hooks
  and the gate; the whole history published once it guards every push. S. A push checks only what is new to GitHub
  (commits on none of its refs: a tag on a published commit publishes nothing); a release goes out by one command, one
  snapshot on main and its tag, its tree proven for the release tier by the gate's notes, the same tree as its tag, a
  fast-forward, and on main privacy only, the message's form being development's (the owner, 2026-12-14, by question;
  0.19.5's snapshot pushed that day by hand, its tag a one-off once the hook takes it, the 0.19 line keeping no notes). S. What a build ships read by the same checker
  over its one names list, `CRATARR_HOUSE_PATTERNS` dropped (the owner, 2026-12-13: two checks, one list). S. Taken by a
  peer (the owner, 2026-12-13, by question).
- The gate by steps: steps that run alone, each result kept by tree, chosen by reach, in three tiers. M.
- The gate after the week of 2026-12-15 (the owner, 2026-12-19, by question, once canonical sources were found to agree:
  Hoare's not-rocket-science rule and GitHub's merge queue, Playwright's CI guide, the Rust book's tests and Luo et al.'s
  flaky-test study, detekt's baselines and Google's large-scale changes), each red first:
  - Nothing lands untested: a merge onto the 0.20 line, trunk or a release branch refuses a tree whose gate note has no
    passed landing, unless the owner says otherwise (a commit landed on a targeted proof on 12-18 and left a complexity
    line stale for a day). A note is carried to a tree whose diff no step reads (prose alone), so wording costs no
    rerun. S.
  - The browser and the routes in every proof, on every machine that proves, with Playwright's own browser installed
    there; no proof leaves them to another machine (they were missing from this machine's proofs for days). S.
  - Tests hermetic: each test its own runner and switches, never the process's (a shared runner flaked the playing tests
    under load on 12-19). M.
  - A move keeps every list: the mover writes the complexity and clone lists' move and split arguments for what it moves,
    and its dry runs run those steps (B0's move broke both lists, mended by hand). S.
- The gate's tiers and gaps (moved from 0.19.1): when each step runs, both browser runs, the crates' edge ratchet. And the
  guards that never ran (the owner, 2026-12-12: "we need to fix everything"; after 0.19.5's deploy, before tier 5): the
  weekly set (deny, edits, contract; mutants a landing's, below) run once and then on a schedule, contract never run before; the
  release tier's candidate and rehearsal, never run, on a scrubbed copy of production's data (the owner's yes, kept outside
  any repository); the red step's runner for browser files; 0.19.x's edits cap; the one ignored test nothing runs. Two
  route checks (the owner's yes, 2026-12-12): every server route has a caller in the page or the apps, or is declared as
  reached from outside (Subsonic, MCP, Home Assistant, callbacks), each route with none (21 that day, the artist rename
  among them) wired in or deleted by hand, never by the check; and route coverage per method and path, read from the
  requests the server and browser test runs send, never from the source text: no new route without a test, the untested
  ones (about 200 by text that day) a list that only shrinks. The owner's own: the Android release key, pushing (with the privacy item). M.
- Proof as code, its second part ([0114](decisions/0114-proof-as-code.md)): mutation testing on the pure core. S. A landing's
  own (the owner, 2026-12-12, by question): the mutants in its diff of the rules' and the domain's sources, run against the
  behaviour tests, a new miss failing it; no weekly pass of all of them (about 7,700, some 6 h). Landed on trunk. Taken by a
  peer (the owner, 2026-12-13, by question), in order: tests for the known missed mutants, each one commit whose No-Red
  names the mutant it kills (the code already holds; the owner, the same question); then tests for the untested routes,
  each with its line off routes-untested.txt, red first; a route reaching an outside service against a local stand-in (the
  owner, 2026-12-13, by question). A stand-in's answers are checked against a real answer recorded once from the service
  (the owner, 2026-12-14, by question: one written from the docs alone drifts from the service unseen): the public ones
  (MusicBrainz, the Cover Art Archive) recorded by a peer and kept as fixtures, data only, none of an account's; a service
  that needs a key or an account only on the owner's go. Every public service's stand-in is checked, the older modules'
  too (the owner, 2026-12-14, by question). The owner's go, the same day: the public lookups that need a key (Discogs,
  Last.fm's catalogue reads, AcoustID), with keys the owner sets on the peer's machine themselves; and a throwaway LLDAP
  directory and OpenSubsonic server in Docker with made-up data. Later that day, by question: the keys not now, those
  routes untested for the moment; the LLDAP and Navidrome images yes. Not recorded: what needs an account (Last.fm's signed
  calls, ListenBrainz's token) and Soulseek, whose answers carry other people's names and shares. The owner, the same
  day, by question: a Bandcamp page recorded once through its link, the supporters' account names made up before it is
  kept (as a Commons photo's credit); TheAudioDB with its published free test key; and the stand-ins check every answer
  they gave when a test ends, each test checked without opting in, an answer with no recording for its question passing
  unchecked.
- A suite's strength, not its size (the owner, 2026-12-14, by question, from a survey of that year's practice: agents'
  tests pin what the code does today and swell a suite). Surplus tests found: from the mutants' run, the tests that kill
  no mutant another test does not, listed for a person to judge, never deleted by the tool; the pure core first. S. The
  page's pure rules mutated too (Stryker), once the move puts them in owners: in a landing's diff, as the server's mutants
  step. M. Property tests (proptest) for the few pure rules with an invariant a sentence states (a play heard never longer
  than its track, the release-type rule, the facts due), beside their hand tables, never in their place. S.
- Tests that test, each red first, Node 26 with its `--test-forbid-only` ([0.20](versions/0.20.md); moved there whole,
  the owner, 2026-12-14, by question). S each.
- Three more gate lines, each a list that only shrinks: knip, duplicated code, the server's warnings. S each. Knip's and
  duplicated code's taken by a peer (the owner, 2026-12-11, by question). Duplicated code skips lines that are only attributes or
  annotations (the owner, 2026-12-15, by question: two types each saying their own wire shape stay as they are; a run with
  code among its attributes still counts), red first on two fixtures. A peer. S. And lines that are only a svelte file's script
  or style tag, so a clone of shared markup no longer runs on through a different script or style (the owner, 2026-12-16, by
  question: "1 now"); the two panels' shared opening, the glass bar with its crumbs, then becomes one part, a peer's after the
  page's B4 to B7. Its ceiling is under 5% (the owner, 2026-12-16, by question; that day 1.57% of all code, Rust 1.63%,
  TypeScript 1.20%, Kotlin 0.69%): the list, stricter (nothing new, nothing grows), stays the one check, and the components'
  styles (9.09%) wait for *Component refactoring* (below, in the Later list). The server's warnings are
  read from two builds, every target's and production's, the tests' feature off there, so a function only tests call shows
  as dead (the owner, 2026-12-16, by question: two did, unseen since 12-06 and 12-08, and went under the tests' cfg).
  The page's meaning check (the owner, 2026-12-16, by question: "Yes, in 0.20's gate lines"), as the server's code shape
  judges its moves: each page move carries its reason, and a reason that places a file by its readers is a finding until
  the owner rules. Every known placement by its readers is listed from the start, the list only shrinking as each is
  placed again by a ruling, and the split's lowest user places nothing without a meaning or a ruling (the owner, the
  same day: "List them, shrink by ruling"). The page's calls are read against their routes' owners from the route table,
  a call out of its route's owner a finding until a ruling ("One rule: route's owner"). The check sees only what is
  marked: a green is no proof of placement by meaning. A peer. S, red first.
- Every machine's environment checked as code (the owner, 2026-12-15, by question, after one machine alone could run
  jscpd: two had stale or no page packages, and the Rust test image had no clippy, rustfmt or nextest): one script in the
  repository, red first, that each machine runs before its work counts, holding the repository's own pins: node and pnpm
  as package.json pins them, the page's packages matching the lockfile, Rust as the toolchain file names it. A tool that is
  there must match its pin; one that is not is reported, not failed. No roles in the repository (the owner, the same day:
  each machine installs what its role runs, by practice outside it). Now, before S6 lands. A peer. S.
- The repository audit's findings for 0.20 (2026-12-10): the gate's reach and proof keys, one counted-play rule, docs; four
  more with their owners. M. Their A part first read against the repository, each marked done or open, docs only: taken by a
  peer (the owner, 2026-12-11, by question). Five of the gate's light findings, each red first, taken by a peer (the owner,
  2026-12-12, by question): "moved out" read as moved, the reach map (a server change reaches the browser and desktop
  steps, its cost accepted; then, the owner's yes on 2026-12-12, reach narrowed only as inputs are: the server tests' proof
  copies only what tests read, as the text scans retire and real inputs are declared), the desktop's house check over the page it ships, CI actions pinned by sha, the upgrade
  rehearsal's row check. Taken by a peer (the owner, 2026-12-12, by question), each red first: the outbox's one rule, then
  the counted-play rule, its Android side on another machine; what counts is the scrobble services' standard, half the
  track or 4 minutes actually played (the owner, the same question).
- Bugs registered: product bugs as issues on this repository, in product terms, each report privacy-checked before it
  is posted (in use since 2026-12-13: [#1](https://github.com/ozdeboz/cratarr/issues/1) to #4); house-specific problems in
  a new private repository's issues, made on the owner's go. The bugs reported and not yet fixed (this file's
  point-release list, notes kept elsewhere) each become an issue once, this file then linking them. Its chain to the
  release note moved to 0.21's Release notes as code (the owner, 2026-12-14, by question).
- Flakes tracked, speed held ([0.20](versions/0.20.md)), its browser half: taken by a peer (the owner, 2026-12-12, by question),
  each red first: known failures as a list a machine reads, then the browser step's results and environment in the gate note,
  then each browser test's history with its cause. Every step's time by machine, with its memory, the crates it compiled
  and kills from outside, read by one command (the owner, 2026-12-20). S.
- The pure rules whose wiring is 0.21's land first: readiness and objectives, SRV-9's opening, which page runs, the release
  notes' fragments. S each. Which page runs: taken by a peer (the owner, 2026-12-11, by question). All landed on trunk.

0.20.x, on the moved code (the owner, 2026-12-11, by question), each red first:

- Credits, one list: every surface naming a record's or a track's artists, Subsonic answers and scrobbles included, a credit
  linked by id showing that artist's one name (CRD-5); with it Discover's cards read one way (CARD-1 to CARD-6). M.
- Back, one place at a time (APP-6). S.
- A crate's panel as the Library: a crate's records in the Library's orders, columns and table (moved from 0.19, the owner
  2026-12-07; CRT-5). M.

### Next: 0.21, data and state: one owner, one home on disk ([versions/0.21](versions/0.21.md))

Theme: what is kept, kept once, by its one owner, on one migration framework; no behaviour change beyond the listed.

The data's North Star (the owner, 2026-12-07; it pairs with the Filter's, under the point releases): **one resolver per fact.**
Evidence is what was read or answered (the files' tags as scanned, each service's answers as they came); only that fact's
resolver reads it, and it writes one owned value with how it came about. Every copy (the served index, the filter's facts,
the device index, search, the crates' selections, radio) is built from owned values only: a copy never parses tags or reads
saved answers. Every display (the Library, record, artist and label pages, cards, search, now playing, Home Assistant,
exports) shows the owned fact; only an evidence view (a sources view, a Bandcamp page as that page, later the tag editor)
shows evidence, and says so. Reads never touch files; what is not yet resolved shows as being read. Pinned by tests: the
same record through every copy equals the owned value; no copy reads an evidence table (a source test, as
`no_switch_table_outside_lists_rs`). The audit of 2026-12-07 (b84a454ba): year, types, credits and words one route each;
label names, BPM, Added and the facts' artist list two; album title and artist, plays, rating, hearts, covers, MusicBrainz
ids and composers not yet checked. Placed: BPM, label names and covers in 0.21's steps below; 0.22's cross-references.

- The names on the wire, first (0.20's B2 until the owner moved it, 2026-12-19, by question): the routes, the JSON fields
  and the MCP server's tool names that say album renamed record by the table, with the page and the apps, its oracle the
  API contract differing by the table exactly. M.
- Also 0.21's, detailed in [versions/0.21](versions/0.21.md)'s first block and named here so the runway lists them (2026-12-07):
  production observability's objectives (its error-path log line already in 0.19); T1/G0 with K4/K5; G4's rest (Clock,
  Hooks, TEST_STATE gone, with no process-wide globals).
- The data's North Star in 0.21 (with J and SE2's second part, [versions/0.21](versions/0.21.md)): the served index and the
  filter's facts stop resolving (titles, credits, years, BPM, Added, key, label names); their resolution moves to the owners
  in the same step that makes them job-built copies, so each table is touched once ([0113](decisions/0113-code-then-data-then-identity.md)).
  Added one conclusion (a media server's date an answer); the copy-agrees and no-evidence-read tests; LBL-2 and APP-2's
  server chips read `record_labels`. Two refinements, as master data management does it (the owner, 2026-12-07): resolution
  per entity with a rule per field (one resolver per entity kind, record, artist, label: one pass, not one a fact); and the
  evidence kept unchanged, each owned value stamped with its rule's version, so a changed rule re-resolves from the kept
  evidence (no file re-read, no service asked again) and a value an older rule made can be named.

- Derived library data built by jobs, kept in tables with what it was built from; the served index (library.sqlite) the first,
  its copied columns joined or stamped; the device and own index, insights, Home, the crates' selections, then radio and
  similarity onto it (0.19's second half until 2026-12-04; the owner 2026-12-05). Among the first, the reads a request
  makes over the whole catalogue (file facts, holdings, known issues: each over a second with the catalogue held, on
  production 2026-12-06, every other request waiting behind it; the owner, 2026-12-06). A small change rebuilds only what
  it touches: on 0.19.0's first start in production (2026-12-08) the work titles (a few movement names) set off a second
  whole library build two minutes after the first, and the whole-library reads waited behind it for about 4 minutes (the
  filter, the crates' list, a genre's crate: 240 s on the turn; the owner, 2026-12-08). L.
- Answers apart from conclusions: what each outside service said in `outside`'s tables under its own ids, Cratarr's
  conclusions in their domain crates, mixed tables split, each owner's code moved into its crate below the store with the
  tables it touches, and every file opened through one checked path, so a raw connection's reads and open-time writes are
  checked too (0.19 declares them; SE2's second part, migration parts M2 and M5; the moves from 0.19, the owner 2026-12-05,
  the raw connections 2026-12-06). L.
- On the moved code ([0115](decisions/0115-owners-by-meaning-calls-point-down.md)): `import_choices` and `refusals` split by
  owner; typed tables, the page's typed keys; one decode per file for all background hearing, then the library hearing what it holds,
  flaws in Health (Find a better copy for a record to 0.18's polish and outside services, the owner 2026-12-10). L.

- How it ships: one release, 0.21.0, one rehearsal on a production copy; first the code-only follow-ons of the move (the
  other type classes, the tests' fakes, the route document, decisions into the pure core, no process-wide globals), then
  the migration framework and the data (Various Artists first; the owner, 2026-12-11, by question).
- Proof as code's clock: a deterministic clock and scheduler for jobs, builds and the engine ([0114](decisions/0114-proof-as-code.md)). M.
- Various Artists, one artist, and one artist with many outside ids, by id (ART-4, REC-13). M.
- No process-wide globals; one migration framework per store; running state into SQLite; a consistency check in Health. L.
- Accounts apart from the Subsonic adapter: one-way hashes, OpenSubsonic API keys. M.
- Decisions into the pure core; old request columns dropped. M.
- An administrator's key, the one way to change files, with the accounts above (the MCP server's write tools to Cratarr
  across devices and machines, the owner 2026-12-10). M.
- Release notes as code: one fragment per change, one changelog, the What's New sheet across minors; with it bugs
  registered's chain: `Fixes: #<n>` on a fix's red and fix, a fragment for each, `No-Note:` refused for it, a milestone
  per version, the cut writing each line with its issue and closing it (moved from 0.20, the owner, 2026-12-14, by
  question). Its checks landed in 0.20 switched off until `scripts/notes-baseline` names a start, with the privacy
  checker's `--file` for a report before it is posted; the start and the notes' one home stay here (the owner,
  2026-12-15, by question). M.
- One rule for which page runs, from the server's build, shared by both apps. M.
- BPM's one parse and label names by their ids (S each), then a BPM set by hand as a stored fact (M); one words pass for every record, had or not (L); with the data's North Star.
- A record's cover, one owned fact (the owner, 2026-12-20, by question): the picture shown (its own, its release group's, its
  Bandcamp page's) and the Library's "Missing cover" (`albums.cover`, no file beside the files, changed only when the library
  build passes its folder again) are two rules that update apart, so a new arrival's cover showed long before its lack line
  went. One resolver says whether it has a cover and which; the picture and the lack both read it, and the line changes with it.
  With the data's North Star. M.
- A Want's hand-over, a stored state (the owner, 2026-12-20, by question): 0.19.9 reads the stored line through one rule
  (`handover_of`), its words unchanged; here the state becomes the request's own column, old rows turned once, and that rule's
  one legacy pattern goes. With it, a Want Lidarr didn't know is asked again once a week, one per round (the owner: this waits
  for the column, never a row of its own before it). S.
- The library build catches up at a folder pass's end. S.
- Whole-stack health: `/api/health` failing when a part Cratarr needs is broken. S.
- Identifiers and stored names in American spelling, renamed by an upgrade step on this version's framework, in the same parts as SE2's;
  the served index's `artists` renamed (`artist_index`), so no table name means two things (the owner 2026-12-05); the saved
  column orders' keys with them, the one table's `saved_as` renamed in the same step (0.19's one table). M.
- A request's change in the change log (the owner, 2026-12-11, by question): a request made, its state changed or its
  record given is a change kind of its own, so a device that was away replays it as it replays a playlist's, where 0.19.4
  tells only the pages open at the time (`changed {area:'requests'}`) and the rest read it fresh at their next open. With it
  a Bandcamp album page's kept outcome (found, candidates, none, a pick), keyed by the page, for the same reason (BCA.6;
  the owner, 2026-12-11, by question: 0.19.4 sends `changed {area:'bandcamp', page}` only). S.

### Then: 0.22, identity ([versions/0.22](versions/0.22.md))

Theme: who and what each thing is, by id.

- The data's North Star's last steps (cross-references, 2026-12-07): the one credit rule retires the facts' tag artist list;
  "who a record is, by id; one album once" settles album title and artist; tracklists' one numbering rule; pictures by one
  picker ([0107](decisions/0107-pictures-are-facts-with-one-picker.md)).

- A tracklist paired with a record's files by one rule, matching a daily job; tracks numbered by it (RM, TRL-4, TRL-5). L.
- A record with no tracklist naming every source and its next ask (TRL-6). S.
- One record row: every list of records one row, the lists missing the preview first (REC-15). M.
- Records, artists and labels by id: credits by id, one album with its versions, one thing is one thing, the identity rules
  checked daily in Health (CRD-1, RM.5, RM.7, RM.2, REC-9, REC-10, MTC-7, ART-1, ART-2, LBL-1). L.
- "Sign-in off means the owner" decided once, in the access check (ACT-1; the audit, 2026-12-10). S.
- A record's credit by its rules and read from the files as one credit (CRED/F54; Trance Frendz, Ireti; one item, the
  owner 2026-12-10). M.
- A label's page as the Library answers (LBL-2): a label filter list with its Type axis, the Library's fields on the rows
  had, the rows not had sorting last. M.
- The card editor's server chips (APP-2's second half): a record's label on the Library's rows; Debug's sources and links,
  catalogue state, how its credit was set, pending jobs. S.
- A label's About, as an artist's: its profile, dates, area, code and kind, Parent and Sublabels as chips. M.
- Global search finds a person's whole work: their other names here and those names' records, each saying why. M.
- Not decided (to weigh with the owner): the bare records' fingerprinting job; a player by id; an artist's picture picked
  ([0107](decisions/0107-pictures-are-facts-with-one-picker.md)); matching's leftovers.

### For a point release (from 0.19's release branch)

Page or app items, and fixes, between versions ([0112](decisions/0112-how-the-runway-is-planned.md)'s rule, above), each
landed on trunk too. Cut only on the owner's word, every ready item at once. A lane with nothing from the current version
takes the next item here as spare work, red first; the version's work comes first whenever it arrives (the owner,
2026-12-04). 0.18.10 to 0.18.12 shipped every item this list held for 0.18; what is open is below.

- **0.19.2, decided** (the owner, 2026-12-10, by question; seen on production 2026-12-09): a Kodi player
  left on Cratarr's own expired file link retries it every few seconds (1,755 refusals in a night), as the
  link renewal skips the item playing and, after a server restart, holds no queue to renew. Wanted: Cratarr's own expired
  link recognised from its address even after a restart, the stuck player stopped with its queue kept, and Health naming the
  device. Red first in kodi.rs's pure vectors. Server. M.

- **0.19.2, decided** (the owner, 2026-12-10, by question, "Find it, into 0.19.2"): an album's panel opened on no
  album. Seen on production 2026-12-10 00:32, Chrome on Linux, under the NAS's slow minute: `GET /api/records/undefined`
  (404), `GET /api/albums/cratarr/undefined` (409) and `POST /api/filter` (409) within 250 ms, the album panel's three reads
  of `album:cratarr/undefined` (the records cache, its rows, its profile); a real album's panel followed 2 s later. No page
  log line, so what the panel showed is unknown (the errors-in-the-log rule). Its opener is not found by reading: every
  `albumSubject` caller is typed with an id. Wanted, red first: no view of an album without its id (`albumSubject` and
  `albumOf` refuse an absent, "undefined" or "null" id, a page test of the rule); a refused open logs its opener's stack as
  a page line, so the next one names it; what the panel shows on a 409 is logged. Page only. S.

- **0.19.2, decided** (the owner, 2026-12-10, by question, at its proof's go): the desktop app's setup page connects to
  Cratarr as it knows it everywhere (it refused every current server: the repository audit's one critical finding,
  2026-12-10); the desktop app on Electron 45.7.0. Desktop. S.

- **0.19.2, decided** (the owner, 2026-12-09, by question, "Deploy now, fix in 0.19.2", at 0.19.1's cut): a crate deleted
  from its builder closes the panel. Seen: the browser suite's crate test, its typed word fixed in 0.19.1 (it typed "rock",
  which no fixture holds, so from 0.18.11 it stopped at its edit mode and never reached its Delete), now reaches the Delete
  and is red there: the panel shows `crate-new`. `crateDeleted` (lib/panel) drops the crate's `crate:` and `crate-edit:` views
  but not the builder it was saved from, which stays under it in the panel's history. Wanted: a new crate's save makes its
  builder that crate (or its Delete drops the builder that made it), so a Delete closes every view of it and Back never
  reopens the builder of a saved crate. Red first: that test as it stands, and a page test of the history's rule. Page only. S.

- **0.19.2, decided** (the owner, 2026-12-10, by question; seen 2026-12-07 on the desktop app, 0.16.2): hidden to the tray, the app's page still reads
  `visibilityState` "visible" (every window unmapped), so what the page stops when hidden keeps running (animations, the cover
  wait's spinner, polling, drawing): ~16 % CPU with music playing, heat on a laptop. Hiding or minimizing the window makes the
  page hidden, showing it visible again; red first (hidden: `visibilityState` "hidden", a `requestAnimationFrame` loop stops).
  First checked: minimizing alike, the Linux webview, the current trunk app. S. Cause: the app's `backgroundThrottling: false`
  (0078); the fix hands throttling back to Chromium (hidden-1). It ships only together with the player's own fix, as a hidden
  page gets one timer wake-up a second: a start from rest (the declick, Start's ramp, the vinyl spin-up) and a handover's
  25 ms stream poll ran on timers, so hidden and silent they come up to a second late and plop (a browser tab in the
  background has this today). Ramps on the audio clock (the GainNode's own automation), the handover on its stream's events;
  red first with timers made late. M.

- **0.19.2, decided** (the owner, 2026-12-10, by question): a Filter works on the list in front of it (the owner, 2026-12-07: on a label's panel, Type ·
  Album still lists its EPs and singles and the sheet counts "0 of 0": the Filter shown is the page's behind it). "A panel's
  filter always works on the panel, a page's on the page": one rule says which list a Filter sheet belongs to, the panel in
  front or else the page, and its conditions, count and badge are that list's, for every panel with a list (label, artist,
  crate, playlist, album, label). The owner's answers (12-07): on a wide screen the bar's Filter stays the page's and the panel
  shows its own; every panel list gets its local Filter, by the existing panel-filter pattern (its icon checked: the one funnel).
  A panel's filter is temporary: every open starts with none, and it is kept only in history (Back to that panel brings it
  back); no remembered filter per panel kind. A record's panel has none (the owner, 2026-12-10, by question: 2026-10-24's
  rule stands, an album's filter makes no sense); every other panel list keeps its own.
  The Filter's North Star (the owner, 2026-12-07): (1) a funnel filters the list it belongs to, one funnel per list: a page's, remembered;
  a panel's, temporary, kept only in history; nothing crosses between them. (2) The sheet offers only what that list's items
  can answer, from the server's answer for it; never a funnel or condition that does nothing. (3) One rule judges everything,
  on the server: a record's facts are built one way (its own, plus its files' when it has files) and one judge reads them, so
  a condition means the same on every surface. A funnel is a list's: a panel with several lists (a label's had and not had)
  has a funnel per list, each its own conditions and count. Every condition is offered, and a record without files answers
  a file condition truly (no FLAC of it is had, it was never played): no hiding, no special case. A fix, red first; LBL-2's label panel as the Library answers (below, 0.22) stays the
  redesign. M.

- **For a 0.19 point release, decided** (the owner, 2026-12-08, from 0.19.0's staging hour: HH with Genre Hip Hop showed the
  Style chips' whole-library counts, Downtempo 9,767 first, no hip-hop style near the top): the crate editor's condition
  counts are **disjunctive facets**. Each axis's values are counted over the tracks the other enabled conditions match, its own
  left out, as Meilisearch's disjunctive facets and Solr's JSON faceting with excludeTags do; sorted by that count, a value
  at 0 last and still found by the axis's search; recounted when a condition, its switch or its Not changes. On the server,
  one pass over the tracks with an "all but this axis" mask per axis. It amends [0061](decisions/0061-filters-are-unsaved-crates.md)'s
  counts "over all its items" for the crate editor; the Filter sheet follows, its axes counted the same way (the owner,
  2026-12-11, by question; both in 0.19.4).

- **For the point release after Electron 46 is stable** (the owner, 2026-12-08: out of 0.19.1, decided after the first
  choice to ship on the beta; checked on the desktop app on Linux Mint): the system's media controls (Cinnamon's sound
  applet, GNOME's, KDE's) tie the desktop app's player to Cratarr's icon and launcher. `desktopName` (cratarr.desktop) is
  set since the first desktop release and matches the installed file; the player's DesktopEntry still fails, because
  Chromium publishes it only from 160 (Electron 46; 46.0.0-beta.1 on 2026-12-07, stable expected around 2026-12-16).
  The fix: Electron 46, and a red check that the running player's DesktopEntry is "cratarr". No code change. S. Taken by a
  peer (the owner, 2026-12-13, by question).

- **0.19.3, decided** (the owner, 2026-12-10, by question, from the repository audit of that day): security, privacy and data loss, each red first.
  The Android app publishing a Jellyfin or Subsonic sign-in in its media session's artwork address, readable by any app;
  tracking switched off elsewhere not stopping the device's scrobbles; a deactivated or deleted account's API keys still
  admitted; the MCP `health` tool giving any key the administrator's report; one account's crate changes lost between two
  locks; 0092's one lock taken by every writer of library files (Delete, an album's Undo, Copy to, the conversion swap),
  single-track intake journalled before its files change, the intake's plan writing no cover into files, Undo's "changed
  since" for cover and track runs, the conversion queue's way back kept on an unreadable file, `retag::rewrite` synced and
  owned; no cross-site POST to `/api` (an Origin check); a library scan only by an administrator; one listen ListenBrainz
  refuses never dropping its batch. Judged plausible, each a red first and dropped where none goes red: the session handed to
  a host spoofing the home address (Android); a failed read at the catalogue's open rewriting its generation; the marked
  library build's fallback; the desktop's navigation guard. The spoofed home address goes red (the owner, 2026-12-10
  evening, by question: fixed in 0.19.3): the app learns a key from the server over https, and trusts a home address only
  when it signs a fresh challenge with it. M.
  0.19.3 shipped the security and privacy half on 2026-12-11. The data-loss half and the three judged plausible after
  the spoofed address never shipped: into 0.19.6, then 0.20, each red first (the owner, 2026-12-16, by question).

- **0.19.4, decided** (the owner, 2026-12-10, by question, from the repository audit of that day): the page's, the apps' and the desktop's correctness, each red first.
  The page: "Play is play now" against its "New queue" toast and Undo; inline error lines and raw messages through the page
  log (LOG.2); a library switched off reaching an open crate preview and global search; the change log read on reconnect, not
  after every answer; a deleted playlist out of the panel's deeper levels; Sleep's "end of track" on that track's end only;
  the guest page's search dropping late answers. The Android app: the scrobbler's lock never held across a network call;
  "Stay ready" back after a reboot (Android 15 and later); its shown errors in the log. `--healthcheck` dialling the address
  the server is bound to. Judged plausible, red first: the player hanging once a track's last form fails; the background sync
  of kept items; a play from the page after the app drops tracks; the queue under Repeat all and Autoplay; the desktop with no
  tray host; a Soulseek record whose title is all dots; Radio's answer dropped. An artist chip on a record from outside
  (a Bandcamp result) opens the artist when they are not in the library (the owner, 2026-12-11, by question, from the
  tablet): today the same-name rule (CI.3) shows it unable, as it opens an artist by Cratarr's id alone; it opens by the
  artist's MusicBrainz id instead, found by a lookup job where the record carries none, the page saying which artist it
  found or offering the candidates where several share the name, so MusicBrainz's and Discogs' facts show with no records
  here; with no MusicBrainz id it stays unable, as today (an artist known by Discogs alone is 0.20's, the owner,
  2026-12-11, by question). M.
  0.19.4 shipped on 2026-12-11 with the artist chip and the items after this one, not the audit's list above: into
  0.19.6, then 0.20, each red first (the owner, 2026-12-16, by question).
  And the Android app in the system's floating windows (the owner, 2026-12-11, by question: movable and resizable, as a
  tablet's window menu opens them; not picture-in-picture): the manifest blocks none of it, so the work is the page at a
  small window's widths, measured on the tablet first for the list of what breaks. Page and app only. Checked by the
  owner on the tablet the same night, in another session: "the floating window works. Nothing is broken." Done, no
  work.
  And a Bandcamp album's Want and Requested as one state (the owner, 2026-12-11, from the tablet: the record's sheet said
  Requested while its panel's action row still offered Want): today the sheet and the row each read it once through their
  own lib/bandcampWant and are never told of the other's request; one state per album page, which both read, asked again
  when the server says the account's requests changed (so a request from another device shows too). Red first. S.
  And the globe as a step of the history (the owner, 2026-12-11, from the phone): tapping it while the search has words
  pushes a step, so back from a result it opened comes to everywhere's results again, and back once more to the page's
  own; back right after tapping it closes everywhere's results onto the page's (the owner, the same night: today back
  leaves the page instead). Today it only sets the scope (lib/ContentControls), and rememberSearch keeps the search on the page's step, whose
  back restores it only on coming from another page (lib/globalSearch: a panel over the same page closes onto it with
  the words gone). Red first. S.
  And Beyond's artists beside its records (the owner, 2026-12-11, by question): its short part ranks its artists and
  records together by the search's own best match (lib/search relevance, as every other group's; not the sources'
  scores, Discogs' rows have none) and shows the top as many as each group does; today it shows records only, its
  artists only once opened whole. Page only: the server sends them already. Red first. S.
  And a Bandcamp album's view reads only what is stored (the owner, 2026-12-11, by question; found by another session's
  survey for the artist chip): bandcamp_album_view fetches Bandcamp inside its GET, against Lookups are jobs (SRC-1); its
  read becomes a job its open starts, the GET answering what is kept. Its own item, apart from the chip. Red first. M.
  And tag lists read apart (the owner, 2026-12-11, by question, from the tablet: a crate's Style offered one chip,
  "Psychill | Psybient"): a tag that lists several names or words is read as that many, each red first. Artists: a bare
  "/" splits where the file's ids number its parts, or where one value's ARTIST or ALBUMARTIST line differs from it and
  begins with its first part (`listed_apart`, CRED.24 (p19) to (p22); about 76 files). Words: "|" joins the default genre
  separators. Role tags (composer, lyricist, writer, remixer): read with the library's artist separators and never-split
  list, as Jellyfin and Navidrome read every name tag; a bare "/" splits there, as they carry no ids or line to check
  against (about 500 files). "|" may be an artist separator (GEN.63 widened) and joins the default. A saved library keeps
  its own separators (GEN.63), so its admin adds "|" in Settings. Junk values (a lyricist that is a web address) are
  reported, not ruled. M.
  And New artists holds only artists the account has not (the owner, 2026-12-11, by question): a suggestion with any
  reason or credit proving the artist had ("Missing from X's albums", a credited artist known by id) never lands there, its
  "Like Y" counting for Alike; and a merge keeps what either candidate proved. Lee 'Scratch' Perry, had 15 times, was
  listed there with "Missing from" on his own card. S.
  And a Discover card opens its record (the owner, 2026-12-11, by question): a tap opens the record panel as search's does
  (`openNotHad`: a record made from its release group first, W9), the Bandcamp view only where it has no release group;
  cards without a Bandcamp page opened only their menu. And while the player covers the panel, the view beneath is not
  drawn: its Back and Close showed through the player's top and took no tap. S.
  And one card per album on Discover (the owner, 2026-12-11, by question): a suggestion without a release group joins the one
  with it where they share a Bandcamp page, or where exactly one with a release group has its artist and title; two
  releases of one name stay two. Tricky's "Different When It's Silent" showed twice, keyed once by its release group and
  once by its name, one Bandcamp page. S.
  And a record's listeners named by their source (the owner, 2026-12-11, by question): About's count says "on ListenBrainz",
  where it said "on Last.fm" for ListenBrainz's number (LF.7: Last.fm is asked for listeners no more). S.
  And the browser step ready on the tests' own path (the owner, 2026-12-11, by question; a gate fix every 0.19 proof
  needs, so it rides here and trunk): scripts/browser-e2e.sh waits until /api/me through the page's dev-server proxy
  answers Cratarr's sign-in 401, not only the server directly. On a failure it keeps the proxy's log and the server's
  (`docker logs`, before the container goes) and stops with one line naming the failure, not 95 sign-in timeouts
  (Playwright's webServer waits on a URL the tests use). The tracking and the hermetic step are 0.20's (Flakes
  tracked). S.
- **0.19.5, decided** (the owner, 2026-12-11, by question): a stop lets its music go. After a stop (the Away rule
  stopping a player, say) the page's player kept the stopped track loaded: it removed the source without the load the
  element needs to let it go, so a later resume, toggle or media-session play replayed it from where it stopped, stalling
  after 30-60 s while the page said nothing played and Home Assistant re-sent resume. A stop now lets the track and its
  media-session metadata go; a resume or toggle with nothing queued plays nothing. And closing the full player leaves a
  record opened from a search (the owner, 2026-12-12): a panel's new step no longer carries the search, which
  came back over the record (the 0.16.0 report; its browser test had passed only on an earlier test's open panel). The
  page alone. S.

- **0.19.6, decided** (the owner, 2026-12-13, by question; found by a peer's route tests,
  [#1](https://github.com/ozdeboz/cratarr/issues/1)): a listening service switched off and on, and disconnected, again.
  Settings sends PUT and DELETE to the service's own address (`/api/scrobble/listenbrainz`, `/api/scrobble/lastfm`), whose
  routes took the sign-in's POST alone, and a static path beats `{target}`: the router answers the methods they lack 405,
  and `/api/scrobble/{target}` never took them; every 0.19 release had it.
  Both paths take PUT and DELETE as `{target}` does. Red first on release/0.19.6 from v0.19.5; 0.20 has its
  own red and fix. And [#2](https://github.com/ozdeboz/cratarr/issues/2) (found by a peer grounding MusicBrainz; into
  0.19.6, the owner, 2026-12-13, by question): a track fetch's release read never asked for the release group, which
  MusicBrainz gives only with `inc=release-groups`, so the twin rule's second route (another recording of the same
  release group) never opened for Replace and the bulk queue; the read asks for it. Server only. S.
  And, by question on 2026-12-14: [#3](https://github.com/ozdeboz/cratarr/issues/3) (a heart from a player reaches the
  crates at once, as the page's does) and [#4](https://github.com/ozdeboz/cratarr/issues/4) (hearting a playlist no
  playlist has is refused), both a peer's route tests' finds; and a Play button replaces the queue while a row's tap plays
  the track now and keeps it ([0033](decisions/0033-cratarr-holds-the-queues.md)'s amendment of 2026-12-14: Play and
  Shuffle, with a short Undo; a sheet asks Keep or Clear for tracks added by hand, the choice remembered per account; a
  peer's scenarios, PB.1 to PB.10). The rules crate, the page, the app (an APK) and Play On's queue on the server. #3 and
  #4 S each; the Play rule M.
  And, by question on 2026-12-14 (the owner's report from a tablet): [#5](https://github.com/ozdeboz/cratarr/issues/5), a
  crate's similar crates cost about 8 s of work each (`crates_like` reads every crate's tracks on every ask, keeping
  nothing) and queue for one turn each, so browsing crates timed the page out and made Cratarr busy; they are kept until
  the crates or the library change, and an ask the page gave up on is not worked out at everyone's expense. Server only. S
  to M. And [#6](https://github.com/ozdeboz/cratarr/issues/6), the page's "took too long" never reached the log
  (SCENARIOS-LOG): the page tells the server, as its other shown errors. The page alone. S.
  And, by question on 2026-12-14 (the owner, seeing a red dot on a tablet's launcher): the Android app's "Stay ready"
  notification quieted, its channel at the lowest importance with no badge, so no dot on the launcher and the notification
  folded to the foot of the shade. It runs as now while switched on, so Play On still reaches an idle device. The app
  alone. S.
  And, by question on 2026-12-14 (the owner's report): [#7](https://github.com/ozdeboz/cratarr/issues/7), Start radio
  with "Only this artist" played one track and kept the queue: `playQueue` took the radio's tracks for a new play and
  cleared the seed and the `within` `startRadio` had just set, and over a playing queue it was play now. Every radio
  started (from a track, a record, an artist, a label, a playlist or a crate) always replaces the queue (the owner, by
  question, then: "All radios should always replace the queue"): a new queue of the radio's tracks, no sheet, nothing of
  the old queue carried in, which is kept in the queue list as every Play leaves it, with the short Undo; it keeps to
  its artist, label or crate as long as it runs. No test started a radio; red first, on this page's player and on one
  driven through Play On. The page, and Play On's queue on the server where it differs. S to M.
  And, by question on 2026-12-14 (the owner's report from a phone): [#8](https://github.com/ozdeboz/cratarr/issues/8), a
  panel drawn full (a record, an artist, a label, a playlist or a crate on a phone) showed Back and Home only, so a level
  deeper nothing closed it and Home replaced the page under it. Its bar holds Back, Home and Close: Close closes the
  panel, every level of it, and leaves the page under it as it was. Red first, a page test with the panel full and a
  level deeper. The page alone. S.
  And the card work, built as 0.19.7 and folded into 0.19.6 once built (the owner, 2026-12-15, by question: one proof,
  one deploy, one rollback point; 2026-12-14, by question, split from the feature below): the card editor's two faults,
  [#9](https://github.com/ozdeboz/cratarr/issues/9). Library dots placed after the artist show there (the artist line is a
  block of text, where a dot's width and height took no effect). The cover's chips were an ordered row the cover never
  followed; the cover gets its zones instead, from the feature below (the owner, by question, the same evening: "Why do we
  need an order? The 5 zones are self explanatory"): its four corners and its middle, one chip each, holding only what acts
  on the record (the Play button, the Heart). The middle draws a larger button; while it is filled, the corners keep what
  they hold, shown inactive in the editor and not drawn, back when the middle is emptied. A card not edited keeps today's
  places, Play in the upper right corner and the heart in the lower left. A chip dropped on a filled zone swaps with the
  one there when it came from another zone, else the one there goes to the tray; the middle is 48 px (32 on the rows'
  small covers) against the corners' 30 (22) (the owner, by question, as a peer built them). And the chips after the
  artist each with " · " before it, the library dots too, as "playing" has (the owner, by question, the same evening; a
  peer's find: "Glass Harbour2019" read as one word). And the card's heart (the owner, by question, the same evening): a text character so far, thin beside the icons;
  it becomes the icon set's heart. On the cover it is drawn as the Play button is, a green circle with a dark heart, and
  stays a mark, on favourites only, not a button; in the rows it is the same icon filled in the accent colour at the
  text's size, no circle. And Previous and Next on the mini player (the owner, the same evening: "extremely relevant for
  tablets and more so even for desktops"): two rows in Settings › Layout, kept on the device, one for each, each its
  button switched on or off (off as today until turned on); they sit all the way at the mini player's right end, Previous
  before Next, and its swipe stays. Red first. The page alone. M (S before the cover's zones).
  And [#10](https://github.com/ozdeboz/cratarr/issues/10) (a peer's find on a Linux desktop; into 0.19.6, the owner,
  2026-12-15): the page's player told the desktop the playing position on every 250 ms tick, paused or playing, which
  Chromium sends as an MPRIS Seeked each time, so the desktop's controls got about 8 a second (120 in 15 s, measured). The
  position is told only when the controls could not work it out: another track, play or pause, another duration, or a
  place more than a second from where they reckon it. One pure rule beside the metadata's, red first. The page alone. S.
  And [#11](https://github.com/ozdeboz/cratarr/issues/11) (the owner's, on a tablet driving a desktop player; into
  0.19.6, the owner, 2026-12-15, by question): the app's volume keys on another player stepped from its last reported
  volume, which comes about a second after a change, so every press in that second asked for the same level (held, one
  step of 5), and the system's slider moved 1 a press, then jumped back. Each press steps from the last level asked for
  until the report catches up, and the slider moves as the volume does (20 steps of 5). Red first. The app alone. S.
  And the 12-10 audit's items that 0.19.3 and 0.19.4 shipped without (above, under each): into 0.19.6, so it ships every
  ready item at once, then each its own red and fix on 0.20 (the owner, 2026-12-16, by question).
  Of those, by question on 2026-12-16: "Stay ready" after a restart on Android 15 and later runs as a connected-device
  service of its own, which the boot may still start ("Own connected-device service"); a start Android still refuses
  leaves "Tap to stay ready". The desktop's two, both in 0.19.6: every page the app shows keeps to its navigation
  guards, a popup's too, the setup page known by its own file; closing the window hides it to the tray only where a tray
  shows. Rows following a song to a new id that has rows of its own fold into them by
  [0101](decisions/0101-own-music-one-track-id-library-on-the-device.md)'s rules ("Combine them", then "Yes, 0101's
  rule"); each account's time of day goes by its own page's clock. A track's Add is kept as a run before its file
  changes, and after a stop the fetch's next Add takes up the run the first left, writing nothing again ("Adopt the
  run"; the bulk intake's DS5 amended so). The marked library build's fallback, then a failed read at the catalogue's
  open rewriting its generation, are held by a peer ("Both, library first"). The complexity ratchet: the page's four
  functions that grew in 0.19.6 brought back under their lines in the page's own lane now, and the generated Android
  bindings left out of its count as vendored code is ("Leave generated out"). And 0.19.6's assembly makes the page's
  rules builds again: the committed ones predate Play's rules (a peer's find).
  Later the same evening, by question: every page finding of that audit goes into 0.19.6 ("All"), each red first or
  dropped with its reason, built by a peer: the error lines and raw messages through the page log first; then the
  switched-off library, the change log read on reconnect, the deleted playlist, Sleep's end of track and the guest
  search's late answers; then the Undo on a driven player, Radio's dropped answer and the player's silent hang. Sleep's
  "End of track" pauses when the track then playing ends: a move the person makes (Next, Previous, another row, a Play)
  keeps the timer, and only a track ending by itself fires it ("Pause at new track's end"). The intake sheet's cover is
  kept in Cratarr's store as the record's chosen cover, nothing written into or beside the files ("Keep it in the
  store"), as an entry of the sheet's own run: Write shows the run's page as today, and the run's Undo puts back the
  cover shown before ("One run, one Undo", by question the same evening, as the sheet's Write shows its run). Undo's
  "changed since" for cover and added-track runs is held by a peer (the owner, by question, the same night), red first
  and dropped where none goes red. The audit's three Android items judged plausible in 0.19.4's list (the background
  sync of kept items, a play from the page after the app drops tracks, the queue under Repeat all and Autoplay) are
  held by another peer (the owner, by question, the same night), each red first or dropped with its reason.

### Later, in rough order (numbered when they move up)

- **Milestone 1.0.0: the stable data folder** ([0116](decisions/0116-the-upgrade-path-from-1-0.md)): any 1.x opens
  on any later 1.x. Gated, not dated: every store on one runner with its baseline and two tests, the JSON state in SQLite, a
  copy before migrating, the upgrade shown as it runs, 2.0's stop named, the public contract written down. Its parts land from
  0.20 on, each as it is ready (the runner and the frozen-migration rule with 0.20's migration framework).

- **Kodi on Cratarr's stream** (the owner, 2026-12-04): a lone Kodi announces Home Assistant's speech with the music ducked
  by it. A stock Kodi 21 applies one master volume to every stream and lets nothing outside reach the music's own
  (xbmc Omega: ActiveAE.cpp's Deamplify, PAPlayer::SetVolume empty), so Cratarr's server mixes music and speech (Android's
  Mixer, on the server) and the Kodi plays one continuous stream from it. First a test on the box: which Kodi player takes
  a live stream, its delay, what it shows. Server-side. L.
- **A connected Jellyfin's Play On** (the owner, 2026-12-14, by question, after the route checks found
  `POST /api/albums/{source}/{album}/play` with no caller): the Jellyfin's players, its sessions that take remote control
  (its Sessions API: listed, sent music, played and paused), listed in Play On's list beside Cratarr's own; every play goes
  through `/api/play`'s `on`, a record, a playlist, a crate or tracks alike, and the controls are every player's; music that
  server lacks is refused, saying so. Done as every outside API is: in the Jellyfin adapter, tested against a stand-in made
  from Jellyfin's API reference. The album-only route, its source method and the page's unused `playAlbum` go with it; until
  then the route stays on the untested list. Server and page. M.
- **Our own push, no Google** (the owner, 2026-12-14, by question: "I do like using our own push service, really. I don't
  like Google."): the Android app wakes through UnifiedPush, its distributor ntfy on the server's own machine, never
  Firebase. The server sends a device its wake-up (a Play On, a sync) through that device's endpoint; a device with a
  distributor needs no "Stay ready", one without keeps it, so a Cratarr without ntfy still reaches its devices. Waits for
  ntfy running beside Cratarr (set up outside the repository). Server and app. M.
- **The card editor's rows by dragging** (the owner, 2026-12-14, by question, after using APP-2's editor; its cover zones
  went to 0.19.6, built as 0.19.7, the owner, by question, the same evening). No empty rows are shown: holding a
  chip between two rows (or above the first, below the last) opens a gap that becomes a new row when it is dropped, and a
  row left empty goes. The title and the artist are no longer fixed anchors (the owner, by question, the same evening):
  each is an item placed as a chip is, in any row and in any order (the heart left of the title, the artist on a row of
  its own above or below, or beside the title), and the rows reorder; neither goes to the tray, so a card always names its
  record. The page alone. M.
- **Navigation and motion:** how areas open, move and step back, designed once. Each area owns its search
  ([0111](decisions/0111-each-area-owns-its-search.md)); one change, one movement: whatever a tap changes moves together on
  one clock and curve, every change of place at once (the page's edge glides with the panel, replacing lib/ui/panelMotion's
  "narrows or widens at once"), likely on the browser's View Transitions, reduced motion instant; the Android app's
  navigation with it, predictive back included. Page and app only.
- **The desktop app's own media player on Linux (MPRIS)** (the owner, 2026-12-08): the desktop app publishes its own
  MPRIS player from its main process (the way Linux music players do), replacing Chromium's, which carries only what the
  page's Media Session says. What it adds: Raise (the system's media controls bring the window back, from the tray too),
  Quit, Shuffle and Loop (the Media Session API has neither), the cover by a URL the desktop loads, and, when the app
  controls another device through Play On, that device: its track, position and controls under the media keys. One player
  model for both, read from the player's state, never a second copy of it. Checked first on Linux Mint (2026-12-08): Chromium's
  player already gives title, artist, album, length, cover, position, seek, next and previous; CanRaise false, no
  DesktopEntry, no Shuffle or Loop, local playback only. Desktop app only. M.
- **Discover and Want:** Fresh and Discover's reasons; Want whatever the version; Bandcamp and YouTube links; Uploads; other
  versions not in the library, shown with Discover (their detail in [versions/0.22](versions/0.22.md) until numbered).
- **Interface text:** message catalogs for the page, the app and the desktop app (a missing message failing the build), the
  server sending message keys and values, never worded text; no second language yet (detail in
  [versions/0.20](versions/0.20.md) until numbered).
- **Classical by its works:** an artist page's sections by role, a composer's page, a work its own panel, a track's composer
  its linked work's (WRK-1 to WRK-6, WD-1, MB-3, APG-1 to APG-6, CRD-2, CRD-3); versions matched by title and composer where
  MusicBrainz has no work.
- **The tape engine on every device** ([0075](decisions/0075-one-tape-engine.md),
  [0102](decisions/0102-the-tape-engine-on-the-device.md)): its start on its own branch, a native switch per device.
  The tape the default wherever it runs (the owner, 2026-11-07: "one engine which should handle everything. But obviously,
  if the architecture doesn't support that engine, we fall back to something that works"): a device that cannot run it (no
  WebAssembly, too little memory, an output it cannot drive) falls back to the normal player by itself and says so on the
  device's settings, the reason logged; the per-device switch stays for anyone who wants the normal player. Red first: a
  device without the engine's needs plays on the normal player and names why.
- **Your own files.** Files only (Cratarr reading nothing but the files), the library's sound check, the app's rules moves
  with one device session, and the artist page's relation sections (a person's groups, a group's members, credits).
  *Proposed, not decided:* one player machine for the page and the app, a refactor with today's behaviour pinned.
- **Home Assistant for any account, and the player's objects.** Any account connects its own Home Assistant, several
  people per Home Assistant; the Play On target, the queue and Ask as objects, one player model; "Playing from" following the
  playing track's lane (Play inserting and keeping the queue, and Add to queue at the end, came in 0.19).
  With it, a voice command (the owner, 2026-12-07): "play {genre or style} radio" shuffles everything of that genre or
  style, as a crate with that one condition holds it (the one filter rule), not one of Cratarr's radios: the play command
  takes a word as an ad-hoc crate's condition, shuffled, about two hours of its tracks queued; then Autoplay takes over, as
  after any queue, and that is the "radio" (it keeps playing); cratarr-ha's play_media `genre:`/`style:`; the sentence before the
  playlist wildcard, the spoken word through the one matcher, the closest named where none fits. S.
- **0.18's polish and outside services.** What 0.18 left: Soulseek's Cancel and "Take it anyway", the gate's runs as
  jobs, the rest of the credits and covers; Soulseek's search ladder, the update notice, AcoustID voting, Discogs' videos.
  And the labels' outside half (D2: a label's Bandcamp account and albums, search's Labels from the sources, Discover's
  "an artist you have"), rebuilt from SCENARIOS-DC3's LBA, SLB and LIB and their reds on D2's own branch, its unfinished green
  kept there as a reference only (the owner 2026-12-01). Find a better copy for a record (CPY-7; from 0.20, the owner
  2026-12-10).
- **Cratarr across devices and machines.** Cratarr peers ([0103](decisions/0103-cratarr-peers.md)), pairing by QR code,
  the MCP server ([0090](decisions/0090-mcp-server.md)) and its write tools (from 0.20, the owner 2026-12-10), worker processes on other machines; downloads wholly the device's own, so
  another server's behave as Cratarr's.
- **Writing to files.** Writeback of what Cratarr knows into the files, and new outside sources behind 0.19's interface.
  Its comparison of a file's words with Cratarr's splits by the library's encoding, not `flat`'s ";" alone (the owner 2026-12-02:
  "Dub, Reggae" would read as differing from Dub and Reggae).
- **Audiobooks.**
- **The job runner simulated** (the owner, 2026-12-14, by question): the runner, its clock (taken already) and its
  scheduler under a seed, a failure replayed exactly (deterministic simulation, as FoundationDB's and TigerBeetle's), where
  the hangs and the memory ceiling were found by hand; proven so far for databases, not yet for applications like this.
- **Component refactoring** (the owner, 2026-12-16, by question, into this list): the page's components refactored
  so the styles they share live once, in shared parts and classes, not copied from component to component. Its measure
  is the clones check's own: the components' styles were 9.09% duplicated on 2026-12-16, against 1.57% for all code, and
  the clones list shrinks as it lands. Page only.

## Soulseek in Cratarr, not through Lidarr (explored 2026-10-31)

The owner: "I want to explore whether it's time we left SoulSeek in the hands of Cratarr altogether instead of using
Lidarr. But I'm not sure about this." Decided 2026-11-02: the first way below, *Cratarr does Soulseek, Lidarr stays*,
in 0.15. Only the bulk intake of missing
tracks below is being built (the owner, 2026-10-31: "Bulk search, you approve").

**What happens now.** Lidarr keeps the wanted list (its monitored artists and albums, Cratarr's Requests among them)
and grabs through qBittorrent and, via soularr, through slskd. soularr picks a whole folder from one Soulseek user by
its name and hands it to Lidarr, which imports what lands, unchecked. Its 72 hours to 2026-10-31: about 40 albums
imported; 34 albums failed outright after retries (half of them Brahms: "Ein deutsches Requiem op. 45" and "A German
Requiem" are one work under many names), 6,869 enqueues and 945 folder looks refused by users gone or unwilling, 109
downloads broken off. Cratarr's own Requests did fine: all 82 approved arrived, within six days.

**What Cratarr would do instead.** Search by MusicBrainz release, recording by recording, as single-track intake
(0080) does now: a folder chosen because its files are the release's tracks (title and length), not because its name
looks right; every file gated (decoded whole, the recording's length, AcoustID at 0.9); into Incoming (0034), where
the owner keeps it, never straight into Music. The administrator approves what is fetched, many at once (the bulk
intake below), so March 2026's unattended batches cannot happen again.

**Two ways.**

- *Cratarr does Soulseek, Lidarr stays.* soularr goes. Cratarr takes Lidarr's wanted albums (Lidarr's API) and its own
  Requests, and fetches them from Soulseek its way. Lidarr keeps watching artists for new releases and grabbing
  torrents. The smaller step, and the same engine as the bulk intake of missing tracks.
- *Cratarr replaces Lidarr.* Cratarr also watches artists (MusicBrainz's new releases) and grabs torrents. Lidarr and
  soularr go. Several versions of work; Lidarr does those two things well.

**Catches.**

- Soulseek manners: one search at a time, paced; never a chat room (the owner's rule); slskd's own limits (its 409s
  when searches pile up).
- AcoustID's rate (three lookups a second) paces the gate on a big batch.
- Lidarr's own folder (`lidarr-music`, 813 albums) is not in Health's checks or the missing-tracks pass, which look
  at Music only; if Cratarr fetches, where its albums land decides what Health sees.
- Found while looking: Cratarr's analysis says "no sound" for Roll the Dice (2010), whose MP3s play fine (−15 dB);
  the decoder gets no frames from them (a large cover in the tag, perhaps). To be fixed on its own.

**Next after 0.13 (the owner, 2026-11-01: "Yes this comes next, first we move to release").** Searching Soulseek
needs no MusicBrainz; judging what was found does: a reference says which tracks and lengths the release has.

- *Three references, in turn:* MusicBrainz, then Discogs (its track lists, not only its genres), then Bandcamp (an
  album page's own track list and lengths, as Cratarr already reads it for playing, 0071; strong for independent,
  electronic and digital-only releases). One that agrees on the track count and each length is the target. Bandcamp
  is found through its search box's answers only, so a match counts only where the tracks agree; Cratarr keeps its
  own link to the page.
- *Checked without a reference:* each file decoded whole, lossless where it says so, no clicks or clipping; track
  numbers without gaps or doubles; one album, album artist and year in every file; the folder's name as the tags
  say; every track from one Soulseek user's folder (a mix was March 2026's mark); AcoustID per track (the right
  recording under its title); already in the library or not.
- *The hand check, where no reference agrees:* one intake card per arrival on the review sheet's pattern (0092):
  cover, where it came from, format, the tracks with their lengths, each check green, amber or red with its one
  sentence, and per track a small waveform and play buttons for its start, middle and end (seconds per album, not
  a whole listen). Keep, Replace or Delete; nothing moves or is written before that yes. All green with AcoustID
  agreeing: offered with Keep ticked; amber or red: left open with its reason. A record checked by hand is its own
  reference for its type and year after.
- *One Health item for the references of every indexer* (the owner, 2026-11-01): "References", across MusicBrainz,
  Discogs, Bandcamp and AcoustID, never one item a source. Its entries: a record no reference agrees with (its
  type, year and completeness rest on its files alone; paste a link, or "checked by hand", the record then its own
  reference); references that disagree (track count, lengths, year side by side; the owner picks the one that
  counts); a reference found by guessing (Bandcamp's search box, MusicBrainz without an id in the files), shown
  once to confirm. Open, a record shows a row a source, agreeing, missing or differing, and what each says. What
  would change the files goes through the review sheet (0092).
- *CLAP, maybe, never with certainty* (the owner, 2026-11-01: "possibly but not with any certainty"): not a reference
  (it knows a sound, not a track list), at most an amber hint where AcoustID knows nothing: a track that sounds
  unlike its album, a "Classical" that sounds like house. Never red, never blocking; only if AcoustID turns out to
  miss too much. AudioMuse runs after import, so in Health, not on the intake card.
- Mockups of the intake card first, then the server's checks and references.
- *All of it in 0.14* (the owner, 2026-11-02): Discogs' and Bandcamp's track lists and lengths as references, not only
  MusicBrainz's; a record checked by hand its own reference for its type and year; references that disagree side by
  side, and one found by guessing confirmed once; where a record came from for Lidarr and Bandcamp too.

**From SoulSync and DroppedNeedle (reviewed 2026-11-02).** The owner's rule:
0.14 stays light, only truly helpful bug fixes; the rest into 0.15 or 0.16, 0.17 only for a very good reason. Never
anything in without the owner's tick (0080); never a chat room.

- *0.14: nothing.* gapfill's two bugs are not Cratarr's: a refused enqueue fails the item at once (slskd's status, its
  failures, no batch: `slskd::fetch`), and a transfer slskd dropped fails it at the next read, every 2 s (the batch
  gone or empty is an error in `track_fetch::follow`), not after the 45 minutes. What gapfill guards, Cratarr's add
  already does: never overwriting (a file there already refuses), decoding whole, the length measured on the file
  against the recording's, AcoustID, copied in under a hidden name then renamed (no move across filesystems half
  done), a replaced track to the trash first and an Undo.
- *0.15, with the bulk intake (0096: a library's fetcher is a setting):* on to the next candidate when a peer refuses,
  errs or keeps it queued too long (its own queued limit, now one 30 minutes); a read of slskd that fails once is not
  the end of a fetch (today it refuses it and leaves slskd's download running, its file in slskd's folder); the
  intake's state on disk (in memory today: a restart forgets it); the peers that failed remembered per record; a
  ladder of searches (record and year, the title stripped, the main artist only, wildcards for artists Soulseek's
  server filters, none twice); a ladder of retries for missing tracks (none after 0 or 1 failures, 4 hours after 2, a
  day after 3, a week after 4 and more; never given up; Search now overrides; a time that cannot be read counts as
  due); each file set aside with why.
- *0.16, with each user's own music (0084):* the intake per library, each user's own and their room. Maybe a whole
  track's spectrum beside the 16 kHz gate (SoulSync's own detector is too crude to copy).
- *Not planned:* other sources (Usenet, streaming).
- To read again when building: DroppedNeedle's thin slskd client (429: one search or enqueue at a time; a circuit
  breaker; a test that keeps Soulseek's protocol out of the app) and SoulSync's retry backoff and quarantine (a JSON
  note beside each set-aside file).

## External library

Taken up for 0.12 as modes per server (the runway above). What follows is the plan as it stood. A friend's Cratarr is
the exception since 2026-11-04: a library of your own server, shape A below ([0103](decisions/0103-cratarr-peers.md)).

Another music server's library played in Cratarr's app directly: an OpenSubsonic server, a Jellyfin, through the same
kind of adapters Cratarr's own sources use (0005).

- Waits for: the thin-client model. Today another server's music reaches the app only through Cratarr's server, as one
  of its sources.
- Catches:
  - The app would need its own adapters, its own sign-in for each server, and a library view that isn't a server page.
  - Queues, Play On and the history are held by Cratarr's server (0033). A track that only the phone can reach can't be
    handed over to another player, and its plays are not counted where the rest are.
  - Crates, playlists and analysis (0024, 0002, 0035) work on what the server catalogues. An external track would have
    no tempo, loudness or waveform unless the phone analysed it.
- What is new about it (2026-10-28): Cratarr's server already reads Jellyfin and Subsonic sources (0005, 0032), but
  those name files Cratarr sees on its own disks. An external library is music Cratarr cannot see as files, such as a
  friend's Navidrome, or one's own Jellyfin in another house.
- Two shapes (the owner, 2026-10-28: "just exploring for now", nothing chosen):
  - **A. Through Cratarr's server.** The other server is a remote source. The server reads its catalogue through its
    API and relays its streams (Subsonic `stream`, Jellyfin's universal audio). Everything that needs the server keeps
    working: mixed queues, Play On, Home Assistant, the history and scrobbles, crates over its tags, downloads, Radio
    and Autoplay. Waveforms, tempo and loudness could come from streaming each track once (opt-in, it costs bandwidth).
    The cost is two trips for the music (the other server to the NAS, then to the device), which matters on mobile data
    away from home. It keeps the thin-client model ("server first").
  - **B. In the app directly** (the plan as first written). The app has its own adapters and a sign-in per server,
    in a mode of its own, as local mode (0052) is. It works where only the phone reaches that server. It loses what
    local mode loses: Play On handover, Cratarr's history, crates, analysis, Home Assistant. It also needs library
    views that are not the server's pages.
- Settled (the owner, 2026-10-28): "because of our heavy feature set, we will offer extra servers only as modes". No
  combined library across servers, ever: each extra server is a mode of its own.
- The owner's lean before that (the same day, after "what fundamentally blocks one combined library?"): **different modes**, each
  server its own mode beside Cratarr's and Local, never mixed. That avoids matching one album across servers, mixing
  each server's user data, and queues holding tracks the next player cannot reach. Still open: whether a mode goes
  through Cratarr's server (shape A, with its queues, Play On, history and Home Assistant) or only through the app
  (shape B).
- Many servers, each its own mode (the owner, 2026-10-28): "possibly 2 Cratarr servers, 1 Jellyfin and also 1 local
  (never more than 1 local)", each separate.
  - The app holds the list, with a sign-in per server, and the mode switcher shows it (as Cratarr / Local now):
    in that example four entries, switched between as the two are now.
  - A Cratarr server's mode is that server's own pages, with its queues, Play On, history and Home Assistant. Each is
    its own origin, so their kept copies and storage never mix.
  - One queue per mode, and one mode sounds at a time: switching pauses the other, as Local does. Downloads are kept
    per server.
  - Catches:
    - A Jellyfin has no Cratarr pages. Its mode needs the app's own copy of the page with an adapter (shape B), which
      also lets the app work with no Cratarr server at all.
    - Two Cratarr servers may run different versions: the app's bridge must hold with either.
    - Settings split: the device's own (output, Start and stop, the tape, levelling) shared; Home, appearance per
      server.
    - The app is a Play On player on each Cratarr server: a play started from one switches to its mode.
    - Android Auto browses the current mode, or offers the modes as top folders.
    - The installed PWA stays one server's: it cannot switch origins or read the device's files.
- Open either way:
  - Whose favourites and plays they are: Cratarr's user data, the other server's stars mirrored (as Jellyfin's), or
    both.
  - Playlists are `.m3u` files of paths: an external track needs an entry form of its own.
  - Tags: only what the other server's API gives (genres, year, sometimes BPM).

### All servers in one library, on the device (explored 2026-10-31)

The owner, 2026-10-31, on the settled "modes only": the point of a merged library is one person with several unrelated
servers (a friend's Navidrome, one's own Jellyfin elsewhere, a Cratarr), merged on their own device, where no one
server can reach the others. Not decided; written down as the step after modes.

- How: the app signs in to each server and keeps each library's index on the device (a Cratarr server's by its change
  log, 0085's third step; a Jellyfin's or a Subsonic server's by their APIs). "All servers" is one more mode, the union
  of the modes' indexes, each record marked with its server's dot. Search, the filter and crates run on the device
  over it (the shared Rust core, the matcher); the queue is the device's (0085's fourth step); each track streams from
  its own server, and what is done to it (a favourite, a rating, a play, a playlist edit) goes back to its server.
- Graceful degradation (the owner's rule: nothing shown that cannot be consumed, nothing offered that cannot be
  upheld): each track carries what its server can do; its menu offers that, and a selection across servers what all
  of them can.
- What a track from another server goes without:
  - handing over: Play On, groups, Home Assistant, a server's queue for Android Auto hold only a Cratarr server's own
    tracks; a queue that mixes servers plays on this device, and offers no Play On;
  - the sound: Sounds like, Radio, Autoplay, the similar lists, AudioMuse's facts and the tempo; crates on those match
    only analysed tracks. Within its own server, that server's mix can stand in (Subsonic's similar songs, Jellyfin's
    Instant Mix), never across servers;
  - waveforms, snippets and the tape's own view until it has played here (the device can draw them as it plays);
  - one history: each play goes to its own server, so Cratarr's Insights, its week and its graves see Cratarr's tracks;
  - playlists across servers: no server holds one, so those are the device's alone;
  - one copy: an album on two servers shows twice, folded into one where both give its MusicBrainz release;
  - the library's care: Health, Discover, Requests, release types, Classical and its works, the Edit sheet.
- Only in the apps (Android, desktop): a browser page holds one origin's sign-in.
- It ends the thin client in that mode: the app answers the page's library itself, from its indexes.
- Order: modes per server first (each needs its adapter, its sign-in and its index on the device); then All servers
  as a view over them, after the device index and beside the queue moving to the device.

**Scrobbling from the device** (the owner, 2026-10-31: "scrobbling should indeed move to the device! This also makes
more sense privacy wise"): the device that plays a track tells ListenBrainz and Last.fm itself, its own queue of them
kept while offline (Last.fm takes them up to 14 days late, ListenBrainz any time). So it works the same for every
server's tracks, and the server never sends anyone's listening out nor holds the services' keys. Today the server
does it (0068's outbox, Connections). Settled the same day (the owner, question set), for 0.13 with modes:
- Each user's choice: **from each device** (the start) or **through the server**, to sign in to a service once and
  have it everywhere. Through the server, the devices hand it their plays of every server's tracks (the track's
  artist, title, album and when), which it scrobbles as now.
- Subsonic apps and Kodi, which play from Cratarr without Cratarr's app, follow the user's choice: through the server,
  it scrobbles them as now; from each device, the server holds no keys, and those apps scrobble themselves.
- Catches: from each device, a sign-in to each service on each one; a play told once, by the player that sounded it (a
  group's leader, not its followers); the switch between the two neither losing a play nor telling one twice.

## Local library

The phone's own music files, played in Cratarr's app beside the server's.

- Taken up (2026-10-19) as [0052](decisions/0052-local-library.md): a local mode of the app, never mixed with Cratarr's
  music. What follows is the plan as it stood.

- Waits for: the thin-client model, as above.
- Catches:
  - Reading the phone's files needs Android's media permission and an index of its own on the phone.
  - The same split as the external library: queues, Play On, history and crates live on the server, the files on the
    phone. Mixing both in one queue means a queue the server can't fully play elsewhere.
  - Not the same as kept tracks (0038): those are the server's tracks copied to the phone, and stay the server's.

## CarPlay

Cratarr's player in the car, on an iPhone.

- Waits for: an app on iOS. Cratarr has an Android app only (0031).
- Catches:
  - CarPlay shows an audio app through Apple's own list and now-playing templates, not a web page. The thin client's
    pages can't be its face in the car: the browsing would be native.
  - An audio app on CarPlay needs Apple's CarPlay entitlement for it, asked for and granted per app.
  - Android Auto, the counterpart on Android, was taken out of the app with the rest of Jellyfin's extras (0031).
    It is designed again and waits for a car or head unit that runs it (0055: the owner's tabs, voice and start; the
    car's JVC unit does not), and would come before iOS: Android Auto browses through a media library service
    (Media3), the kind of service the app's player already runs in.

## A chosen output while following a group

This device's chosen output (0033, amended 2026-10-19) applies when it plays alone or leads a group, not when it follows
one: then Snapcast's own player makes the sound, and the Snapdroid build Cratarr ships (v0.29.0.2) opens its Oboe stream
without a device. The owner (2026-10-19): "for later, if ever".

- What it would take, as looked at then:
  - The change is small: snapcast's `client/player/oboe_player.cpp` (v0.29.0) builds its stream with no `setDeviceId`;
    passing the `--soundcard` option's index there (and the app giving it the chosen output's id, restarting the player
    when the choice changes, as it does for a group change) is about ten lines.
  - The work is building snapclient ourselves instead of taking Snapdroid's: its build is Gradle with CMake 3.22.1 and
    NDK 27.2, snapcast as a submodule, and eight prebuilt dependency AARs from badaix/snapcast-deps v0.29.0 (boost,
    flac, oboe, ogg, opus, soxr, tremor, vorbis). Building arm64-v8a only would do for the tablet and the phone.
- Catches: GPL-3.0, so the patch stays in the repo with the source offer; our own build to keep up with Snapcast (or the
  patch offered upstream); a test by ear on a device following a group.

## One similarity for playlists and crates

Radio, Autoplay and "more like this" each found similar music their own way from a playlist, a crate or a track
(0036's profile: shared playlists, artists, genres, tags, era and AudioMuse's sound, 0054). The owner (2026-10-23): "we
should consolidate playlist and crate similarity into a unified module or path later on. We'll handle this after all
AudioMuse analysis is done."

- Done in 74.x (2026-10-23): one path, `similarity` (signals, rarity, middle and spread, the listener's Similar by),
  for the radio, Sounds like (a track's, an album's, your week's), and the similar albums, playlists and crates at a
  list's foot; the radio and the crates read a track from the same facts (`crates::Facts::like`).
- Left, and no longer waiting: AudioMuse's analysis of the whole library (with CLAP) finished on 2026-10-29 and is in
  Cratarr (31,687 tracks): weighing the signals (all equal now, or the listener's order), CLAP text search (the owner:
  "Yes, later", a design talk first), steering the radio by mood and energy, the closeness graph last.
- Seen so far: a crate's Start radio seeds from 300 of its tracks (drawn by the server since 73.2) and leaves the seed
  out; a broad crate (Unlisted, 16,000 tracks) makes a blurry profile. Play as radio (only the crate's tracks) is a
  different path again.

## AudioMuse-AI inside Cratarr, for bigger servers

AudioMuse-AI's analysis (0054) comes from separate software: its own containers and Postgres on a stronger computer,
its results handed over as a file. The owner (2026-10-24): having Beat This! and AudioMuse "opt in integrated would be
nice though for people running bigger servers". Beat This! has that now (`CRATARR_BEAT_THIS=on`, 0049's amendment of
2026-10-24). AudioMuse-AI is a larger step.

- What it would take: its models (MusiCNN for style and the sounds-like vector, CLAP for moods) run by the server
  itself, through tract or an ONNX runtime as Beat This! is, a file at a time behind the analysis' single turn, and
  only when asked for (an environment setting, off by default).
- Why it waits: CLAP alone needs far more memory and time per track than the NAS can give (a 768 MB server already
  could not hold Beat This!'s 650 MB); the models' licences and sizes have to be checked; the separate route works.
- The catch: the results must match the separate route's, so a library analysed one way and new music the other way
  stay comparable.

## Home offline, and Home in local mode

Home's sections are the server's (the owner, 2026-10-24: chosen there under one set of rules, no album without a cover,
no artist without a biography). Two cases are left without one, and the owner accepts the experience differing where
the limits are real, as long as it degrades gracefully:

- **Offline, with a server:** the app keeps the last Home it was given and shows it without a connection, what is not
  on the device marked and not playable. One implementation, the server's; the device only remembers.
- **Local mode (0052):** a different library, the phone's own, which the server never sees, so nothing it said
  applies. A smaller Home of its own, worked out on the device from what the device knows: the newest by date added,
  what was played here, favourites. The moment, Grave digging, Sounds like your week and Artists to explore need the
  analysis, the listening history or biographies, which only the server has: left out. In Settings › Home they show
  unavailable there, not switched off (the owner, 2026-10-24): greyed, "Needs your server", not to be switched on in
  local mode, and the account's own choice for them kept, so with the server again Home is as it was chosen.

## Requests: Want for everyone, in a queue (0.9)

Discover's Want sends an album to Lidarr (0069). The owner (2026-10-24): for someone not an administrator it should not
reach Lidarr directly, but go into a queue "the way Seer works"; to come in 0.9. Until then Want is an administrator's
(the server refuses anyone else's), shown unavailable to others.

Overseerr's and Jellyseerr's model (MIT; their code is TypeScript for films and series through Radarr and Sonarr, so
the design is taken, not the code, and they are credited): permissions per account (Request, Auto-approve, Manage
requests); a request's own status (pending, approved, declined with a reason) beside the album's (requested, being
fetched, partly there, in the library), which the requester sees on the album; the administrators' queue (approve,
decline, many at once), "3 requests waiting" in Health; limits per account if wanted (so many a week).

The owner, the same day, for 0.9 too: "surface the monitor of Lidarr in Cratarr to see what is currently being
monitored". Lidarr keeps the monitored albums it has not found yet (its Wanted, `/api/v1/wanted/missing`) and what it
is fetching now (`/api/v1/queue`): shown in Cratarr beside the requests ("Lidarr is looking for these"), each with how
far it is, so the queue and Lidarr's own watch read as one.

What Lidarr is for Cratarr (the owner, 2026-10-24): an acquisition engine, a want list on MusicBrainz plus a
search-and-import pipeline that drops albums into Incoming; Cratarr is already the curator around it (the library,
Incoming's Keep, Delete and Replace, upgrades, covers, Discover deciding what is wanted). Music also comes from other
sources than Soulseek, so Lidarr stays. The owner liked the intermediate step: in 0.9 **Cratarr keeps the want list and
each request's status itself, and Lidarr is one way of carrying a request out**, behind an interface another could take
(slskd directly, say) without the requests, their queue or their statuses changing.

## Listening before Want: Bandcamp

The owner, 2026-10-24, after first deciding against it and then reading GitHub's rules (no rule against software
using another service's public pages; Bandcamp's streams carry no copy protection; NewPipe, Bandcamp support
included, has long been on GitHub): "I do want to include this. Most definitely." A Discover suggestion on Bandcamp
plays as a preview in Cratarr's own player, never counted as plays nor scrobbled: each album page lists its tracks'
streams (NewPipeExtractor's Bandcamp part, GPL-3.0-or-later, ported to the server with its notice; a browser may not
read the pages, the server can). A decision (0071) to be written first.

## Genre territories on Insights' Map

The owner, 2026-10-24, from a ChatGPT conversation they shared: the playlists' map (Insights › Map, decision 0065)
gets genre territories, like a political map. Each genre is an area drawn around the playlists where that genre makes
up much of the music, so islands, holes and enclaves (a pocket of electronic inside rock) come out by themselves. A
mock-up was made (artifact UJ4zeUZEZPw2pcUie2D25B; geometry from scratchpad `territories/geo.py`: each genre's outline
is the 0.5 contour, by marching squares, of a Gaussian field weighted by the genre's share in each playlist, only
playlists with a share of 0.25 or more counting). The owner: "Yes, it looks fine." Built in 0.9.8 (2026-10-26,
lib/listening/territories; the per-playlist `shares`): the Map's points no longer move (the owner: "no node movement, a real
map"; pan and zoom stay), the six genres follow the Map's filters, a legend tap shows one, a tap inside one highlights
its playlists, and the Map fills its page with nothing to scroll.

Decided (the owner, 2026-10-24): a playlist's genres come from its tracks' genre tags (counted per playlist; not
MusicBrainz's genres, not AudioMuse's styles); the territories are a switch on the Map, off until turned on; the top
six genres are drawn, each its own colour (the palette's categorical order), the rest no territory.

## The track map (explored 2026-11-04)

The owner, 2026-11-04, after a screenshot of Kima Hub's vibe map: "I really like this concept." Every track in the
library drawn as a point, close to the tracks it sounds and feels like, so the library can be seen and walked through.
Insights › Map (0065) draws the playlists today, with genre territories (0.9.8); `plans.md`'s "One similarity" entry
already names "the closeness graph" as what is left. Not decided and not being built: each step below becomes a
decision when the owner takes it up. When: first "probably 0.17 work" (the owner, 2026-11-04), then, the same night,
"the least important" of the ideas: 0.17 took others (the runway above), and the map comes later.

**Learned from Kima Hub** (github.com/Chevron7Locked/kima-hub, GPL-3.0, read 2026-11-04;
`backend/src/services/matching/map.ts`, `mapLayout.ts`, `mapCompute.ts`): the map's neighbours are its similar-tracks
formula's own (15 per track), laid out by UMAP in 3-D from a start on the data's main axes with a fixed seed; the
library is laid out once, when its analysis has settled; after that each new track is placed among the others by
umap-learn's transform rule and nothing that has a place moves; a full layout again only when the formula's version
changes. Colour comes from turning the map onto calm–energetic and sad–happy, averaged over each track's 50 nearest.
Its weak spot: it never lays out again for growth, so a library that changes a lot drifts away from its first layout.

### What holds the map together

- **One similarity.** The map's neighbours come from `similarity` (server/src/similarity.rs), the radio's and Sounds
  like's own signals, so tracks drawn together are tracks the radio would play together.
- **A real map** (the owner, 2026-10-26, of the playlists' map: "no node movement, a real map"). Positions are stored
  on the server. Nothing moves except in a redraw the owner asks for, and a redraw is turned to fit the last one, so
  places stay where they were remembered (the "mental map", Misue et al. 1995).
- **The map is for looking, the similarity for choosing.** Distances across a UMAP map are not reliable (Chari &
  Pachter 2023; Distill's "How to Use t-SNE Effectively"): what plays (Song Path, Blend, a region's crate) is chosen by
  the similarity, with the map only saying where to look.
- **The server works it out, the page only draws it** (as Kima, as the playlists' map).

### Steps, each useful on its own

**0. Spike, nothing for the page.** On the dev instance, from production's data (0093):
- The 15 nearest neighbours of each track with a sound vector (AudioMuse's 200 numbers, 0054, plus feel and genres
  as `similarity` weighs them). Time and memory measured on the server (one core, lowest priority) and on a desktop
  beside AudioMuse. Scoring every pair of 30,000 tracks is about 450 million pairs; if it is too slow, an approximate
  index (HNSW, Malkov & Yashunin) or NN-descent (Dong et al. 2011, what umap-learn uses).
- UMAP layouts in 2-D and 3-D, written to a file and drawn as still pictures, with the genre territories over them,
  beside AudioMuse's own map (`app_map.py`) as a baseline. The owner looks at them.
- How stable it is: the same layout with five seeds, and with 2 % of the tracks taken out, each turned onto the first
  (orthogonal Procrustes, Schönemann 1966). Two numbers: how many of each track's 15 neighbours on the map stay the
  same, and how far points move after turning. They decide whether turning is enough or a redraw must start from the
  old places (below).
- The layout code: umap-learn's method (McInnes et al. 2018) step for step, as Kima did in about 600 lines; a Rust
  crate if one is sound and deterministic. Kima's code may be adapted with credit (GPL-3.0 into AGPL-3.0, 0029).

**1. The map, stored.** Server only.
- The catalogue keeps each track's place (x, y, and z if 3-D), whether it was laid out or placed, and the layout it
  belongs to; a layout keeps its version, seed, date, size and colour frame. `MAP_VERSION` is raised when the
  arithmetic changes, as `READER_VERSION` is for tags.
- First layout once the analysis has settled. A new track with a sound vector is placed at once: it starts at the mean
  of its neighbours' places and is settled among them, the others fixed (umap-learn's *Transforming new data*).
- A track with no sound vector yet (new music before AudioMuse's next pass) gets a provisional place near its
  album's and artist's tracks, marked as such, and moves to its real place once AudioMuse has heard it.
- A gone track keeps its place until the owner has reviewed it in Health (the owner, 2026-11-04: missing tracks are
  for manual review only).
- **Redraw, only when asked.** Health says how much of the map was placed since it was drawn ("4,100 of 35,800 tracks
  placed since the map was drawn"), and offers Redraw once 20 % of it was placed after the layout. A redraw starts
  from the old places (the idea of umap-learn's *AlignedUMAP*; Kobak & Linderman 2021: the start decides the big
  shape), is turned onto the old layout, and the old layout is kept for Undo (0026).
- `GET /api/map`: places, colour and the few fields a point needs, compact.

**2. Tracks on Insights › Map.** Tracks beside Playlists. 2-D first, drawn in WebGL (the visuals' engine, 0057) so
30,000+ points stay smooth on a tablet; 3-D later.
- Colour by feel (Kima's turn onto calm–energetic and sad–happy), by genre territories (lib/listening/territories, drawn around
  tracks instead of playlists), by energy, era, or listening.
- Each mood's or genre's name at its densest pocket. Search flies to a track; the playing track is marked; tap opens
  the track's card.

**3. Tools on the map**, each its own step. First Song Path and Layers; the others after:
- **A region is a crate.** Drawn around part of the map, it is an unsaved crate (0061), and can be kept; a kept one
  keeps the region, so new tracks placed inside it join.
- **Every queue on the map.** Cratarr holds the queues (0033): each player's queue drawn as a line from track to track
  (Kima draws only its own), so listening along (0079) and sync play's groups can be seen.
- **Song Path.** Two tracks, and a path of tracks between them: evenly spaced steps along the way, each filled by the
  closest unplayed track by the similarity, an artist never twice in a row; as a queue, a playlist or a crate. Cratarr's
  own tempo and key could keep the steps smooth.
- **Blend.** "Like these, not like those": 0088's Sounds like seeds with a "not like" side, as a crate rule.
- **Layers.** What was played over the period; parts of the library never visited; Incoming albums placed where they
  would land, before Keep; each user's own music (0084).
- **Words.** CLAP text search lighting up a region (already "Yes, later", design talk first). Needs CLAP's text model:
  on a desktop with AudioMuse, or on the server within its memory (to measure).
- **A visual.** A module that flies the map to the playing track.

### Not taken

- Downloading music for the map or for Discover (nothing reaches the library without being heard first: Incoming, 0013).
- A redraw nobody asked for.
- Map distances choosing music.

### Decided (the owner, 2026-11-04)

- **2-D first**, 3-D later. The spike still makes a 3-D layout to look at.
- **A provisional place** for a track with no sound vector yet: near its album's and artist's tracks, marked
  provisional, moved to its real place once AudioMuse has heard it.
- **Redraw offered at 20 %**: once a fifth of the map's tracks were placed after its layout. Never by itself.
- **A region crate keeps the region**: new tracks placed inside it join.
- **First tools: Song Path and Layers.** Region crates, queues on the map, Blend, words and the visual wait.
- **Where the neighbour pass runs: measured first.** The spike times it on the server and on a desktop; the server
  if it fits at lowest priority within its memory limit, else the desktop beside AudioMuse.

### Sources

- McInnes, Healy & Melville, *UMAP* (arXiv 1802.03426); umap-learn's documentation: *Transforming new data*,
  *AlignedUMAP*, *Parametric UMAP*, *Reproducibility*.
- Kobak & Linderman, *Initialization is critical for preserving global data structure in both t-SNE and UMAP* (Nature
  Biotechnology, 2021).
- Schönemann, *A generalized solution of the orthogonal Procrustes problem* (Psychometrika, 1966).
- Misue, Eades, Lai & Sugiyama, *Layout adjustment and the mental map* (1995).
- Chari & Pachter, *The specious art of single-cell genomics* (PLOS Comp. Biol., 2023); Wattenberg, Viégas & Johnson,
  *How to Use t-SNE Effectively* (Distill, 2016).
- Dong, Charikar & Li, *NN-Descent* (WWW 2011); Malkov & Yashunin, *HNSW* (arXiv 1603.09320).
- Pampalk, *Islands of Music* (2001): the classic music-library map.
- Kima Hub's map code (above); AudioMuse-AI's `app_map.py`.

## One index for the whole library (explored 2026-11-07)

A server browsed on a library of 34,000 tracks holds about 490 MB, and 262 MB of that has a name: the crates' facts,
Spotify's matcher, radio's index, the alike list and the words. Each keeps its own copy of the whole library, an entry a
track, however few rows a page shows, so paging changes nothing here. At this size the trouble is not how fast a search
is, it is holding the library several times over. The figures below are estimates: each step is measured when it is built.

The steps, the biggest first:

- **One index.** Built once per library build and read by crates, radio, similarity and matching. Each keeps ids into it,
  not rows of its own.
- **Compact rows.** Words and names as integer ids from one table, the rows in one block rather than many small
  allocations, bitmaps for "the tracks with this tag". Fewer small allocations may also be what lets the allocator give
  memory back.
- **The bulky parts on disk.** The sound vectors in a flat, memory-mapped file: the system caches it and can drop it under
  pressure, so it counts far less against a memory limit. As 8-bit values, about a quarter of the size.
- **What SQLite can answer stays in SQLite.** Filters and text search, from its indexes and FTS.
- **Letting go.** What has gone quiet is dropped after some minutes, and one whole-library read runs at a time.
- **A budget.** A target for resident memory after browsing a library of a given size, checked on every preview. A setting
  for the quiet minutes only if a small server needs one.

Not taken: an approximate vector index such as HNSW, which adds memory where a plain scan of 34,000 vectors should take
milliseconds; a separate search engine; paging.

## Decisions out of the app (2026-11-07)

The app's Kotlin holds no decisions (`docs/explanation/architecture.md`), and today it still holds some. Each moves to the rules crate when
other work touches it, not as a project of its own: refactoring as part of the work, old and new side by side until the old goes.
Before a decision moves, shared cases pin what it does now, and both sides must answer them alike. One at a time. From now on
nothing new is decided in Kotlin, so the list only shrinks. Moved so far: `Radio.kt`'s top-up and inserts and `Repeat.kt`'s
next round (0.16), `Levelling.kt` (0.17).

| When | What moves | Why then |
|---|---|---|
| When the tape engine's gate passes | `StartStop.kt` retires for `deck.rs` | It can't go before the engine has proved itself: the two stand side by side until then |
| Not placed (was 0.17, not done) | The storage budget in `Kept.kt` and `Downloads.kt`, and scrobbling held against the page's | They go with the "no mobile data" setting, which touches the same logic |

## The References door (2026-11-07)

In 0.17, with the references work: MusicBrainz, Discogs, Bandcamp and AcoustID behind one door, as `docs/explanation/architecture.md` has it.
Today only MusicBrainz's turn goes through one, and the services are mostly called one by one.

## Parked

- **Deezer for artists' pictures** (the owner, 2026-11-19): an option much further down the line, noted only.
- **Slugs: names, not ids, where a person reads them** (the owner, 2026-12-03 ~23:45: "possibly unimportant and good much
  later"). The address shows an id (`#/library?view=album:cratarr/al-123`, `crate:7`), and so do shares. A slug per
  record, artist and crate, kept unique, the id only where two share a name, every old address still opening. First a
  survey of every place an id shows where a name belongs (addresses, shares, notices, the log's words, Health, exports),
  then one rule for how a subject is named, used everywhere.

Liked, not taken up:

- The visuals' VJ ideas: fused passes, a blur pyramid, the loop at a lower resolution, layers at half rate, an A/B
  crossfade between racks, ISF shaders, a meter of each module's cost.
- Discover's Weekly (a handful of records each week) and a pick of the day.
- A measured seek ("beat jump"): a seek snaps to its place in the measure, only where the beat grid (0049) passed its
  confidence gate, with bars from the downbeats and the time signature. Elsewhere, a plain seek.
- An equalizer behind the auto-gain button.
- The full-screen player's spacing: on some devices the waveform sits too close to the play row, so the cover gets
  smaller, with care.
- Giving back to MusicBrainz, very far down the line: a record Cratarr knows that has no entry there is offered back
  through MusicBrainz's own form, filled in for a person to check and send. Nothing writes to it unattended.
- The visuals' touch work, for their next round: a cable picked by touch (the canvas does not pan, and the one picked shows
  a finger-sized grip), a module's view listing its outputs and where each cable goes, and a line on a snapshot saying
  what it is. Begun on a branch of 2026-10-20.

Shelved by the owner: a live DJ mix between tracks (Auto DJ), and an MCP server in the desktop app.
