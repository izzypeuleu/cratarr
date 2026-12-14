# Where a fact lives, and who writes it

Cratarr keeps four kinds of data, and the line between them is the line most bugs cross. This page says what each kind is,
where it lives, who may write it, and who only reads it. [How Cratarr is put together](architecture.md) maps the code;
the [server's specification](../reference/spec/server.md) holds the rules for derived data.

## The four kinds

| Kind | What it is | Where | Written by | Read by |
| ---- | ---------- | ----- | ---------- | ------- |
| Files | The music, its tags, covers and playlists | The music folders | One way only: the gate ([decision 0092](../decisions/0092-one-way-to-change-files.md)) | The catalog's walk |
| What the files say | Each file's tags, place and analysis, as read | `catalogue.sqlite` | The catalog's walk and readers | The read model's build, the passes |
| Stored facts | What a person set, what a source answered, what was played | `userdata.sqlite`, `journal.sqlite` and the other stores | One writer per fact | Jobs, the read model's check |
| The read model | The library as every view shows it: songs, records, artists, search | `library.sqlite` | Its build alone | Every view, every route |

Derived data sits across them: worked out from the others by a job, never by a request
([DRV-1](../reference/spec/server.md#drv-1-built-by-a-job-never-by-a-request)). What it works out is either kept in memory
with what it was built from, or, where other parts need it, written as a stored fact by that one job.

### Files

The files are the music. Cratarr reads them all and changes them only through the gate: every change is a plan that an
administrator says yes to, applied one way and one run at a time, recorded once in the journal with one Undo. Nothing else
opens a music file for writing. What Cratarr knows better than a file (a linked name,
a year set by hand) is shown from the stored facts and never written back into the file, until writing to files is its own
feature (a later theme on [the runway](../plans.md)).

### What the files say

The catalog is a reading of the files: each file's tags, its place in its record, its analysis. Its walk and readers write it,
and they write only what a file says. A fact from anywhere else never goes into the catalog, so the catalog can always be
read again from the disk.

### Stored facts

A stored fact is something Cratarr can't read again from the files: a record's title set by hand, a classical mark, a star, a
play, what MusicBrainz answered about a release, the tracks a work names. Each kind has exactly one writer:

- a person's change, through its one route;
- a lookup's answer, through its job (a lookup is a job, never part of a page's read:
  [SRC-1](../reference/spec/outside-sources.md#src-1-a-lookup-is-a-job-never-part-of-a-pages-read));
- a derived fact, through the one job that works it out.

Stored facts survive anything: a new release, a rebuilt read model, a restart. They are written in one transaction each, and a
writer changes only the rows that differ, so a fact that didn't move causes no work downstream.

### The read model

The read model is the library as it's shown: songs, records, artists, genres and the search tables in `library.sqlite`. It is
built from two things only: what the files say, and the stored facts handed to it. The served check loads the stored facts it
needs, fingerprints them with the catalog's state, and builds again only where something changed (the folders whose rows or
facts moved). Every choice a view would otherwise make (which copy plays, which title shows, which year) is made once, here, and
written into the row.

So the read model is never a source of truth. Deleting it loses nothing: the next start builds it again from the catalog and
the stored facts. Its layout has a number, and a different number rebuilds it whole.

A view, a route, a scrobble or a Subsonic answer reads the read model and adds no choice of its own. Where two views disagree,
one of them is choosing, and the choice belongs in the build.

## One example, end to end

A classical movement's name ([NM-1](../reference/spec/library.md#nm-1-a-movement-is-named-by-its-work)) crosses every kind:

1. **Files:** the file's title tag says "…op. 83: III. Andante". It's never written.
2. **What the files say:** the catalog holds that tag and the track's MusicBrainz recording id.
3. **Stored facts:** the works pass, a lookup job, stores MusicBrainz's answer: the release's tracks, each track's works, each
   work's title.
4. **Derived data:** the classical index works out which records are classical and which work each track performs. From it, the
   `work-titles` job writes one more stored fact: the tracks a single work names, with that work's title.
5. **The read model:** the served check hands those titles to the build, which writes the work's title into the song's row, by
   one pure rule (`shown_title`).
6. **Views:** the player, the queue, the car, the notification, Subsonic clients and scrobbles read the row. None of them
   chooses.

## What goes where

When adding something, ask in order:

1. **Can it be read again from the files?** Then it's the catalog's, written by its walk.
2. **Did a person set it, or a source answer it?** Then it's a stored fact with one writer: the person's route, or the
   lookup's job.
3. **Is it worked out from other data?** Then a job works it out (a pure rule over what it's handed). Kept in memory if only
   one reader needs it; a stored fact, written by that job alone, if the read model or another part needs it.
4. **Does a view show it?** Then the read model's build applies it, once, and every view reads the result.

## Where this is going

0.19 makes the distinction a type rather than a habit: a store's read methods get only a read handle, writes happen only inside
one write transaction, and a request's handles are apart from background work's, so a request can't wait on a job. Derived data
gets one mechanism, keyed and stamped
([DRV-3](../reference/spec/server.md#drv-3-one-mechanism-for-every-derived-result)). 0.20 removes the process-wide state that
still holds some of it. The [plans](../plans.md) list both.
