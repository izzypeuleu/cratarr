# The server

How Cratarr's server answers and works: what a request may do, how derived data is built and kept, who a piece of work acts for,
and how an install is upgraded. One rule at a time, each with its id (see [rule ids](README.md#rule-ids)) and where it comes from.

The budget every rule here serves (the owner's): a light route answers within 100 ms, every page's request within 500 ms at the
95th percentile on one CPU, and no request waits on background work.

## Derived data

Derived data is what Cratarr works out from the library rather than reads from it: the crates' facts, the similarity library,
Home's sections, a crate's selection, a playlist's similar playlists, insights, the health report, a device's index.

### DRV-1 Built by a job, never by a request

The crates' facts and the similarity library are built by a job of their own. A request that needs them gets the last complete
version at once and, where it is stale, a rebuild is begun behind it; the next request after the job ends gets the new version.
Before any version exists, the job runs at start, and a request meanwhile answers that it is being prepared, in the page's
existing waiting state.

From: the 0.18 speed work.

Also: S3.1 (the plan's scenarios).

### DRV-2 Rebuilds wait for quiet, and say why

A run of writes rebuilds once: when the writes have been quiet for 30 seconds, or every 5 minutes at most while they go on. A
rebuild for writes, harvested words or credits also waits for the later of 5 minutes after the last build and four times that
build's time, so it holds at most about a fifth of one CPU at any library's size. A new library build, a change of folders, tag
rules or marks rebuilds at once. Each rebuild logs how many files it read, how long it took and which input changed.

So a new arrival or a credit shows in crates within about 5 minutes.

From: the 0.18 speed work; the spacing, the owner, 2026-11-28 (by question).

Also: S3.2.

### DRV-3 One mechanism for every derived result

Planned: 0.19.

Every kind of derived data has a key (what it is for: its kind, the account, the look), a builder (a pure decision over what it
reads) and the stamps of what it was built from. The mechanism keeps the last complete result per key with those stamps; a
result is stale only when one of them moves. No kind keeps a cache of its own beside it.

- **Given:** Home's "Jump back in" kept for an account, built from that account's plays at one stamp.
- **When:** another account plays a track; then the account itself does.
- **Then:** the first leaves the result current; the second makes it stale.
- **Never:** a kind keeping its own cache; a key built from anything but what is handed to it.

Also: J1.

### DRV-4 A request reads; only a job builds

Planned: 0.19.

A request for a derived result answers at once: the current result, or the stale one with a rebuild begun behind it, or
"preparing" with a build begun when none is kept. Onto this, in order: the device's index and the own index, insights, Home's
sections, the crates' selections, a playlist's similar playlists, the health report.

- **Given:** a builder held back, as a slow build would be.
- **When:** a request asks for its result, kept or not.
- **Then:** it answers within 50 ms, the old result or "preparing"; once the build ends, the next request has the new one.
- **Never:** a request building, or waiting on a build or its lock; a request's handle able to call a waiting read at all.

Also: J2, J4, S3.3, S3.4, S3.5, S3.6, S4.1b, S4.2.

### DRV-5 One build per key, within the memory there is

Planned: 0.19.

At most one build per key runs, and one waits behind it; asks in between join the waiting one. A stale key waits for its inputs
to be quiet, as DRV-2 says, unless a person's own change made it stale: then at once. A build first asks for the memory it needs,
and kinds whose needs together pass the room never build side by side. Each build logs its kind, key, why, its time and its
memory.

- **Given:** three asks for one stale key while its build runs.
- **Then:** one more build follows the running one, not three.
- **Never:** two builds of one key at once; a build that does not fit started anyway.

Also: J3.

### DRV-6 What is kept survives a restart

Planned: 0.19.

Kept results live in their owner's store with what they were built from. After a restart they answer at once while still
current, and are rebuilt behind where not.

Also: S3.7.

## Who acts

### ACT-1 Who acts is always named

Planned: 0.19.

Every request past the access check, and every piece of Cratarr's own work (a pass, a schedule, a job, a signed link), acts for
someone named: an account, or Cratarr itself. With sign-in off, the access check names the owner's account, there and nowhere
else.

- **Never:** work acting for no one, left to each reader to guess what that means.

Also: A1.

### ACT-2 Handed on, never looked up

Planned: 0.19.

Who acts is handed to every reader that needs it, and to work handed on (spawned, run on the blocking pool, a job begun) as an
argument, so the compiler finds each place. Nothing decides by a value read from the running task.

- **Given:** a device asking for its offline facts.
- **Then:** the facts carry that account's plays.
- **Never:** an account's own data left out because its account was lost on the way.

Also: A2.

### ACT-3 Cratarr's own work sees what it is said to see

Planned: 0.19.

Cratarr's own work has an identity of its own, not the first administrator's. Each reader says what it gets: every account's
players, for instance, but no account's own data (plays, stars, crates, insights, Home), as it has no account.

- **Given:** Cratarr's own work.
- **When:** it reads the players, then asks for insights and Home.
- **Then:** it sees every account's players; insights answer none; Home is never kept under an account's key.
- **Never:** an account's work read as Cratarr's; Cratarr's own work kept under an account's key.

Also: A3.

## The server as a whole

### SRV-1 A request never waits on background work

Planned: 0.19.

What a request may call and what only a job may call are apart by type. Each store's reads go through its readers and its writes
through its writer, so a read on the writer does not compile. A request's handle cannot reach a job's waiting read.

- **Given:** a job holding the user data's writer through a long import.
- **When:** a page asks for the account's stars.
- **Then:** it answers within 50 ms, from a reader.
- **Never:** a request waiting behind a job's transaction; a read on a writer.

Also: H1, H2, H3, H4.

### SRV-2 Each piece of work holds the server it was begun for

Planned: 0.19.

Work reaches the server it was begun for, handed to it, never a process-wide one. So two servers in one process, as tests have
them, never see each other's data, and what a server keeps is its own.

- **Never:** a process-wide store of a server's state.

Also: G1, G2, G3, G4, G5.

### SRV-3 Busy, said, past the cap

Planned: 0.19.

Requests run at most so many at once. Past that, a request waits a moment, then is answered busy (503, with when to try again),
never queued without end. Work that is heavy whatever the reads do (analyses, a build) still waits for the memory it needs. The
whole-library turn goes, as no request reads the whole library any more.

Also: J4.

### SRV-4 A change sent again is made once

A change sent with an `Idempotency-Key` is made once: the same key again, from the same account, for the same method and path,
gets the first answer back, marked as replayed. Kept a day in memory and 30 days in the user data where the answer is small. So a
device that lost an answer can send its change again safely.

Planned: 0.19: every command carries one, as part of the typed contract.

From: [decision 0087](../../decisions/0087-offline-writes.md); the offline changes of 0.9.15.

### SRV-5 One spelling, on disk too

Planned: 0.19.

The names Cratarr stores (its database files, their tables and columns, the keys in its API and settings) use American spelling,
as the documentation and the interface do: an upgrade renames them once in an existing install, and the apps change alongside.

- **Given:** an install from before 0.19, with `catalogue.sqlite`.
- **When:** 0.19 starts for the first time.
- **Then:** it is `catalog.sqlite`, its tables and columns renamed, every record, play and setting kept.
- **Never:** two spellings of one name at once; data lost or left behind by the rename.

From: the owner, 2026-12-02.

## History

- The plan's scenarios S3 (0.18's speed work: S3.1 to S3.8; 0.19's first half: A1 to A5, G1 to G5, H1 to H4; its second half: J1
  to J5) and S4 (S4.1b, S4.2).
- [Decision 0087](../../decisions/0087-offline-writes.md) (a change sent again).
