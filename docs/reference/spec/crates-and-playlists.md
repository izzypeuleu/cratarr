# Crates and playlists

What a [crate](../glossary.md#crate) and a [playlist](../glossary.md#playlist) are, how a crate's tracks are chosen and kept, and
how both answer. One rule at a time, each with its id (see [rule ids](README.md#rule-ids)) and the decision it comes from.

## Crates

### CRT-1 A crate is worked out each time it is looked at

A crate is a dynamic playlist: a cross-section of the library by playlist membership, favorites, genre, year, plays and the
like, worked out when it is looked at. Three are always there and are neither renamed nor deleted: "Favourites", "Unlisted"
(tracks in no playlist) and "Unlisted favourites" (both). A crate changes only as its tracks change, never by hand: a track
sorted into a playlist leaves "Unlisted" by itself. Incoming's tracks never count. "Make playlist" saves a crate's tracks at that
moment as an ordinary playlist; the crate stays.

From: [decision 0024](../../decisions/0024-crates.md).

### CRT-2 The newest first

In a crate the newest tracks come first, by when Cratarr first saw them; a record kept from Incoming keeps the time it arrived
there. So what was just kept is on top.

From: [decision 0024](../../decisions/0024-crates.md).

### CRT-3 A crate of one's own is a list of conditions

A crate a person makes is a list of conditions that must all hold, each of which can be negated. A condition may take several
values of one kind (genre is rock or jazz) or a range (year 1990 to 1999). The always-there crates are conditions in the same
form ("Unlisted" is: not in any playlist). A crate keeps its id for good; its name is its own among crates.

From: [decision 0024](../../decisions/0024-crates.md).

### CRT-4 A crate answers from its kept selection

Planned: 0.19.

A crate's selection and order are kept per account, crate and look (the source, favorites only, the libraries switched off, a
filter), in the database, and built by a job when the crates' facts, the crate's conditions or the account's taste change. A
page of a crate, the filter's profile and a track's fit are cut from what is kept, within 100 ms. Crates and filters run as SQL
over kept tables, as Navidrome's smart playlists do.

- **Given:** a crate of 4,000 tracks for an account, its selection kept.
- **When:** the account opens its third page, then filters it.
- **Then:** each answers within 100 ms from the kept selection; a change of the crate's conditions makes it stale, and the next
  open answers the old selection at once while a new one is built behind it.
- **Never:** a crate's selection over the whole library worked out inside a request.

From: [the server's DRV-4](server.md#drv-4-a-request-reads-only-a-job-builds); the owner, 2026-11-30 (kept in tables, run as
SQL).

Also: S3.4.

## Playlists

### PLS-1 A playlist is a list a person keeps

A playlist is a list of tracks a person keeps, in the order they keep it, in Cratarr's database. `.m3u` files are an export for
other software: the first start read existing ones in once, and from then on the database is the truth. A playlist is never
dynamic; a crate is.

From: [decision 0096](../../decisions/0096-libraries-equal.md).

### PLS-2 A playlist's similar playlists are kept

Planned: 0.19.

Each playlist's similar playlists are kept, and built by a job when its tracks or the crates' facts change. Asking for them
answers from what is kept.

- **Given:** a playlist whose similar playlists were kept, then a track added to it.
- **Then:** the kept list answers at once; a new one is built behind and answers the next time.
- **Never:** similar playlists worked out inside the request.

From: [the server's DRV-4](server.md#drv-4-a-request-reads-only-a-job-builds).

Also: S3.5.

## History

- [Decision 0024](../../decisions/0024-crates.md) (crates) and [decision 0096](../../decisions/0096-libraries-equal.md)
  (playlists in the database).
- The plan's scenarios S3.4 and S3.5, and J1's store (2026-11-30).
