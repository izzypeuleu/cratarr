# SCENARIOS-JA: a file's ARTISTS holding the others joined: the joined value dropped unless a source backs it

**The owner, 0.19.x (plans.md):** a file's multi-value ARTISTS that also holds the others joined ("A & B" beside A and B) credits the
record to the others, not to a joined artist, unless a source backs the joined value.
**Rule:** `cratarr_domain::joined_artists` (pure; vectors in `joined_artists/tests.rs`).

## JA.1 The joined value, not backed [Domain]
- **Given:** a file's ARTISTS = ["Susumu Yokota", "Rothko", "Susumu Yokota & Rothko"], nothing backing the third.
- **When:** the library reads the file.
- **Then:** the record is by the two, Susumu Yokota and Rothko.
- **Never:** an artist "Susumu Yokota & Rothko". An artist row made only from it, with no records, goes at the next build.

## JA.2 The joined value, backed by a source [Domain]
- **Given:** ARTISTS = ["Paul Simon", "Art Garfunkel", "Paul Simon & Art Garfunkel"], the third backed by any of: (a) an id in
  the files naming it (its MusicBrainz artist id beside the others'); (b) a source's artist (MusicBrainz or Discogs) of that name,
  tied; (c) records of its own.
- **Then:** "Paul Simon & Art Garfunkel" stays an artist of the record, with the two.
- **Not this case:** "Simon & Garfunkel" beside them is no join at all (JA.3: the others' names whole only; the owner, 2026-12-08),
  so it stays, backed or not.
- **Never:** dropped as a join where a source backs it; never kept for its name alone.

## JA.3 What a join is [Domain]
- **Given:** among the ARTISTS values, one made only of two or more of the others, each once, joined in any order by "&", "and",
  "x", "feat." or a comma; not necessarily all the others (the owner, 0.19.x: ["A", "B", "C", "A & B"]: "A & B" is a join).
- **Then:** it is a join (JA.1, JA.2).
- **Given:** a value that adds a name not among the others ("Susumu Yokota & Rothko & Someone").
- **Then:** not a join; it stays as it is.
- **Never:** a join by a partial match, by a spelling beyond case and spaces, or by another joiner.

## JA.4 What the rule never does [Domain]
- **Then:** no source is ranked above another, no tag is written to any file, no record loses a credit.
- **Never:** a credit removed but the unbacked joined value itself.

## JA.5 One rule [Domain]
- **Given:** ARTISTS read anywhere (a scan, a re-read, a hand's re-scan, a source's reconcile).
- **Then:** `joined_artists::artists_kept` decides.
- **Never:** one variant per reader.
