# 0116: Discovery looks wider, and ranks on the account's own taste

- Status: accepted (the owner, 2026-12-19: Discovery "feels based on only 25 albums and is full of noise from artists they
  barely play"; measured on the live instance the same day)
- Date: 2026-12-19
- Builds on: 0069 (Discover, its 0.9 amendment: the discographies), 0094 (taste in sequences and lists)

## Context

A Discover look kept 500 suggestions from 87 artists: Frits Wentink 17 cards, Coldplay 11, Declan McKenna 8, Chromatics 5, and a
MusicBrainz-timeout note from ListenBrainz beside them. Three things in `app::discover` made the page what it was:

- **The look was narrow.** `DISCOGRAPHIES_PER_LOOK` was 25: MusicBrainz was asked for the 25 most played library artists'
  discographies a look, the rest over the days after, so a first look drew on 25 artists' gaps.
- **One artist could fill the page.** The kept list was every candidate by its sources' score, cut at `MOST` (500). A prolific
  artist's every missing album scored alike (by how much the account plays them), so 17 of one artist's cards stood among the 500
  and 87 artists had to share the rest.
- **The score knew what the services know, not the account.** A card ranked by its sources' own measures (ListenBrainz's
  confidence, Last.fm's likeness, the account's plays of the artist, a second source's agreement). A card's genres were read for
  the card to show and weighed nothing: an album of music the account never plays ranked beside one it does.

## Decision

1. **A wider look:** `DISCOGRAPHIES_PER_LOOK` is 100, from 25. MusicBrainz is still asked one request a second, in its turn, as a
   background task; the step's progress total is that budget.
2. **Spread across artists:** `MAX_PER_ARTIST` is 5. The kept list is every candidate by score, with the strongest five cards of each
   artist alone; an artist's cards past that make room for the other artists' that follow them in score, and the list is cut at
   `MOST` as before. So a prolific artist fills neither the page nor the places the other artists could have filled, and where the
   others cannot fill `MOST`, the list is what they supply.
3. **Ranked on the account's taste:** the account's own genres are its library's, the twenty with the most tracks
   (`Library::genres`, a tally the library already keeps; no new query). Once a look has read each card's genres, a card sharing a
   genre with them is lifted 0.3 a shared genre, 0.6 at most; a card with genres and none shared sinks 0.5; a card without genres
   stays as the sources ranked it, since unknown is not off-taste. An account whose library has no genres ranks as before.
   Genres are compared as the rules read them (`cratarr_rules::genres::key`), so "Drum & Bass" and "Drum n Bass" are one genre,
   and the twenty are twenty names whatever the tags' spelling.
   The move a card earns is kept with the list and carried into whichever mode ranks it, so a mode's order is on taste too: an
   artist whose every card is off-taste ranks below zero rather than at it, or the noise the taste sinks would rise back to where
   it was.
4. **An ordering, never a filter.** The taste moves scores and so the order kept; no card leaves for its genres, so the page can
   never come out empty or thin for an account whose tags and MusicBrainz's disagree. The cap, by contrast, is the one place cards
   are left out, and only an artist's own surplus.

## Consequences

- A look takes up to about 100 seconds of paced MusicBrainz calls for the discographies (one a second, 100 artists), still in the
  background; the page shows the previous look meanwhile and fills in as this one keeps.
- A prolific artist shows at most 5 cards; the 500 are spread over more artists (a library of 87 artists with gaps shows up to 435
  from them, the rest from the services).
- Suggestions without genres keep their place; those off the account's taste sink below them, those on it rise, and every card
  stays on the page.
- A library tagged with several genres in one tag ("Rock; Pop") counts that as one genre of its own spelling, which shares with
  nothing; splitting a tag is the library's business (its encoding), not Discover's.
- The genres are read after the list is cut, so taste orders the 500 and does not choose them; choosing by taste would ask
  ListenBrainz and Discogs for every candidate's genres before the cut.

## Amendment (2026-12-20, PR #5 / `243c5bb5`)

A failed MusicBrainz discography read previously stored nothing, leaving the artist *never read* and pinning the walk to the same
handful of artists whenever MusicBrainz returned global 503s (measured on the live host: 8 kept discographies out of 245 artists
with a MusicBrainz id).

- Failed reads are now recorded with `set_discography` dated `now - DISCOGRAPHY_FRESH_SECS + DISCOGRAPHY_RETRY_SECS`
  (`DISCOGRAPHY_RETRY_SECS = 20 * 60`), preserving any previously cached groups and retrying after 20 minutes with no schema
  change. Unread artists still sort ahead of failed attempts.
- `FAILURES_IN_A_ROW` (5) consecutive failures end the walk for that look so a busy MusicBrainz does not spend the 100-artist
  batch on refusals; the next look continues with the artists it did not reach.

## Amendment (2026-12-20, PR #6 / `506494f8`)

`similar_seeds` previously took up to `OWN_SEEDS` (25) played library artists with a MusicBrainz id and then appended every
ListenBrainz top artist uncapped, allowing a stale or pop-heavy ListenBrainz history to outnumber and outrank the account's own
plays (where only about a third of top played artists carried a MusicBrainz id).

- `similar_seeds` now seeds from the account's own library artists with a non-empty MusicBrainz id — most played first, then
  most albums held (`OwnArtist.albums`), then by name — up to `OWN_SEEDS` (25). ListenBrainz's top artists only top the list up
  while it is short of `OWN_SEEDS` and never past it.
- `shelves_of` / `mine` filter `own()`'s rows to the account's own shelves: `Main` libraries (household) plus `Own` subfolders
  named after the account (matching `Active::libraries`). `Incoming` and other accounts' `Own` folders are excluded.
  `shelves_of` returns `Option<HashSet<i64>>` so unknown kinds (`None`) keep every album as before, whereas known kinds with no
  matching folder (`Some(empty)`) exclude albums in other folders (rows with no copy row stay). `have.release_groups`,
  `Matcher::library_albums`, and `have.known` deliberately remain whole-library so music already on the server is not suggested
  back as new.

## Amendment (2026-12-20, PR #8 / `4c87c247`)

Two leaks remained after PR #6: the albums-held fallback in `similar_seeds` still seeded from unplayed library artists (e.g. an
owned pop album with zero plays), and ListenBrainz's collaborative-filtering recommendations (`from_listenbrainz`, normalized
via `score / most` so even ~`0.0007` raw scores reached `1.0`) still led the look.

- `played_seeds` now restricts the account's own seeds to library artists with `plays > 0` and a non-empty MusicBrainz id,
  ordered most played first and then by name, deduped by lowercased id, capped at `OWN_SEEDS` (25). The `OwnArtist.albums`
  fallback is removed; owned is not played, and fewer played artists honestly produce fewer seeds.
- `OWN_SEEDS_ENOUGH` (5) and `its_own_taste_leads` gate ListenBrainz once the account has enough played seeds of its own:
  `listenbrainz_jobs` skips `from_listenbrainz` entirely (keeping `from_fresh` and both error notes verbatim) and
  `top_artists_for_seeds` skips `lb_top_artists`. Fresh accounts with fewer than `OWN_SEEDS_ENOUGH` own seeds are still filled
  from ListenBrainz as before.
- Extracting `listenbrainz_jobs` and `top_artists_for_seeds` lowers `look`'s cognitive complexity from 74 to 70 in
  `complexity.txt`.

## Amendment (2026-12-20, PR #7 / `e0ffb275`)

Two sources that answer from the catalogue's own shelves, never from the account's listening history (the owner: "de labels die
je zelf verzamelt", "wie er naast elkaar op je platen staat"), which was the half of a taste ListenBrainz's stale history could
not give:

- `from_labels` reads the labels two or more of the library's records hold (`labels_held`), up to `TOP_LABELS` of them, each one
  page of its releases by MusicBrainz label id (`LABEL_RELEASES` cards a label), what the library does not have, ranked by how
  much the account collects it. A label's id is the catalogue's stored `musicbrainz/label` reference where there is one, else
  MusicBrainz's search by its name — kept as a page keeps one (C56: `search`), so a label resolved once is not searched for
  again — and a name MusicBrainz knows no label of costs nothing and is asked again another day.
- `from_company` reads the other artists credited on the same records as the artists the account plays most (`standing_beside`
  over `record_artists`, seeded by the seeds' MusicBrainz ids), the closest `TOP_COMPANY` by how many of those artists' records
  they share in all, each one's albums through `from_discographies_of`: a discography kept and fresh is reused, and MusicBrainz
  is asked only for what is missing (`COMPANY_DISCOGRAPHIES` a look). An artist the library already has albums by is none of
  them — `Beside::library`, the same `LIBRARY_ARTISTS` rule by id — since its gaps are the missing list's own, and neither is
  one the catalogue keeps no MusicBrainz id of.
- Both count refusals as the discography walk does: `FAILURES_IN_A_ROW` (5) in a row ends that source for the look, one line in
  the log, the cards it did read kept. A label's id a store will not keep is logged and is no refusal by MusicBrainz, and the
  look goes on with the id it found.
- Everything here is by id: no name is compared, so `discover.rs`'s `artist_of(` and `loose(` counts in
  `tests/name_compares.txt` are unchanged, and two artists of one name — namesakes the catalogue numbers apart — stay two
  artists, two seeds and two cards.
- The look's own growth is in helpers, not in `look` (`from_the_catalogue`, `name_albums`): `complexity.txt` lowers its score
  from 74 to 72, and main's own split (PR #8) takes the merged function to 68.

## Amendment (2026-12-20, PR #9 / `e22aa8bc`)

Discover cards without a Bandcamp page now play a thirty-second preview from Deezer through the same corner `CoverPlay` button
(the owner: "Ik vind het jammer dat we geen previews hebben bij discover. Hoe weet ik dan of het vet is voor dat ik besluit te
downloaden?"). Measured live, only 11 of 500 Discover albums carried a Bandcamp page.

- `server/crates/outside/src/app/deezer.rs` resolves one album search (`q="<artist> <album>"`, limit 10) and one album fetch,
  matching both title and artist modulo case and punctuation, and re-checking the chosen track URL against the album answer and
  `Purpose::Previews` (`api.deezer.com`, `cdnt-preview.dzcdn.net`, `cdn-preview.dzcdn.net`). Hits and misses are kept in memory
  for `KEPT_SECS` (600 s, inside Deezer's ~15 min `hdnea=exp` token) and expired entries are pruned on insert.
- `POST /api/discover/preview` (`server/crates/api/src/api/records.rs`) replaces the initial `GET` draft so LK.0 is respected;
  it is listed as `waiting LK.0c` in `server/tests/write_lookups.txt` (`FIRST_WAITING_WRITES` 13→14).
- On the client, `web/src/lib/hearing.ts` tracks monotonic tokens for superseding taps/stops, a matching `KEEP_MS` (600 s) URL
  TTL, and `forgetIf(token, key)` so a superseded `AbortError` never evicts a valid URL. `web/src/Discover.svelte` stops the
  other audio source in both directions (Bandcamp ↔ Deezer) and stops the page's `<audio>` element on unmount.
- Left open deliberately: `no-unplayable` still filters on `card.bandcamp.is_some()` because resolving Deezer previews for all
  500 cards at look time would violate LK.0.

## Amendment (2026-12-20, PR #10 / `199212a2`)

Discover now asks MusicBrainz (and seeds ListenBrainz) by a strict MusicBrainz UUID alone: an artist row's `mbid` column can hold a
Discogs artist id (`370175`), a Discogs number (`4065073`), a Bandcamp page, or an empty string, which previously spent the look's
MusicBrainz budget on 400/404 answers and logged a line per artist every look (measured live before the change: 4 of 6 ids in a
single look were not MusicBrainz ids).

- `a_musicbrainz_id` in `server/crates/records/src/app/discover.rs` enforces 36 bytes, hyphens at indices 8, 13, 18, and 23, and
  ASCII hex digits elsewhere (either case).
- It guards the four places where an artist id is spent on MusicBrainz: `own()` (non-UUID values become `None`),
  `discographies_due`, `played_seeds`, and `similar_seeds`' `theirs` top-up.
- No migration and no rewrite of existing rows; `cratarr_store::userdata::is_mbid` is deliberately left untouched to keep the
  change scoped to Discover.
- Follow-ups noted in review: `related_discography` / `mb_discography` do not yet validate `r.mbid` directly, `played_seeds` has a
  redundant second `a_musicbrainz_id` filter, and `discover.rs` lacks a trailing newline at EOF.
