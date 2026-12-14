# SCENARIOS-SD: Discogs side letters as sides, and a side's disc

**The owner, 0.19.x (plans.md):** a vinyl record's Discogs positions (A1, B2) are sides, each numbered from 1, and its sides make its
discs; side headings ("Disc 1 · Side A") follow this item under the same decision.
**Rule:** `cratarr_domain::discogs_sides` (pure; vectors in `discogs_sides/tests.rs`).
**Out of scope:** how files are matched to the list (existing placement, unchanged).

## SD.1 Sides on a vinyl release [Domain]
- **Given:** a record whose Discogs tracklist positions are A1, A2, B1, B2.
- **When:** the record is read.
- **Then:** its tracks are on side A and side B, numbered from 1 on each side (A1: side A, 1).
- **Never:** "A1" kept as text in the track number.

## SD.2 A side's disc [Domain]
- **Given:** the Discogs format's quantity q ("2× Vinyl": q = 2) and 2 × q letters (A–D).
- **Then:** consecutive pairs: (A, B) disc 1, (C, D) disc 2.
- **Given:** letters other than 2 × q (a 3-sided 2LP: A–C; a one-sided disc).
- **Then:** the letters in order, two per disc, the last disc taking what is left (A, B: 1; C: 2).
- **Given:** no quantity.
- **Then:** pairs, in order.
- **Then:** the disc headings (0.19.1) read Disc 1, Disc 2.
- **Never:** one disc per letter.

## SD.3 A list place's disc [Domain]
- **Then:** a list place's disc is its side's disc (SD.2).

## SD.4 Odd positions [Domain]
- **Given:** positions such as "A", "AA", "A1a", "CD1-3", "1-3", or an index or heading row.
- **Then:** "A" and "AA" are sides A and AA with one track; "A1a" is a sub-track of A1; "CD1-3" and "1-3" are disc 1, track 3;
  heading rows are no tracks.
- **Never:** a heading row counted as a track; never a record refused for an unknown form: its tracks keep the record's order.

## SD.5 Not vinyl [Domain]
- **Given:** a CD release whose Discogs positions are 1…12.
- **Then:** no sides at all.
- **Never:** side letters guessed from the format alone.
