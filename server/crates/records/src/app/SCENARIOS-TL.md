# SCENARIOS-TL: Track lists kept wherever a runner already holds them

**The owner, 0.19.10:** a record's track lists are kept wherever a runner already holds one, with no new question asked of
any source: the works pass's answer, Discogs' index rows, and the open's read of a release group or a master. A list that
was not read is said in the log as a warning.
**Rules today:** one kept row per reference, in place of what it gave before (VR6 (c)); a list kept under the reference it
was read by, on the record that reference belongs to now (VR7 (b), F1.10); a guess's list never read nor kept (VR8);
a list picked by hand counts (VR5, C51a).
**Out of scope:** which list counts and how folders are judged by it (C51a, R33: unchanged); new questions to any source;
lists kept already, which stay as they are until read again.

## TL.1 The works pass keeps the release's list [Records]
- **Given:** the works pass asks MusicBrainz for release R (the question it asks already, with R's recordings) and gets
  R's media and tracks, and record A holds R as a reference that is no guess (by hand, by its files, by a link, a search
  confirmed).
- **When:** the answer is kept.
- **Then:** A keeps R's list under R, as the open's read would have kept it (each track's disc, place, title, length and
  recording), at the time of the answer; R's facts, works and credits kept as before.
- **Then:** no other question asked for it, and nothing asked again sooner for it.
- **Given:** a list kept under R already (by the open's read, or an earlier pass).
- **Then:** R's row becomes the newer answer's list (VR6 (c); the owner, 0.19.10: replaced, not kept only where none is).
- **Never:** a list read from the works pass kept under another reference than R (not R's release group, not another
  release of the same source), nor for a record holding only R's release group (the owner, 0.19.10: a group's list comes
  from TL.8's read alone).

## TL.2 A list picked by hand [Records]
- **Given:** A's counting list is R's, picked by hand (C51a), and R's list is kept already.
- **When:** the works pass reads R again.
- **Then:** R's row is the new answer's list (VR6 (c)) and still the one that counts; the hand's pick unchanged.
- **Given:** A's pick by hand is R2, another release of the same source, and the works pass reads R.
- **Then:** R's list kept under R, R2's row and the pick untouched.
- **Never:** a works pass's read changing which list counts.

## TL.3 A guess [Records]
- **Given:** A holds R only as a guess (a search by name, never confirmed: VR8).
- **When:** the works pass reads R (a held release of another record, or the library's).
- **Then:** nothing is kept for A from it, and nothing of A's kept lists changes.
- **Never:** a guess's list kept, nor a guess's list taken for the record's because it came free.

## TL.4 A record merged meanwhile [Records]
- **Given:** the works pass asked for R while A held it, and before the answer is kept A is merged into B (F1.10).
- **Then:** the list is kept for B, under R, as any list kept for A after its merge is.
- **Given:** B holds R already, by another way (by hand on B, R by its files on A).
- **Then:** one row under R for B, the new answer's.
- **Never:** a row kept for A once A is merged.

## TL.5 Several records hold the release [Records]
- **Given:** records A and C both hold R, A by its files and C as a guess.
- **Then:** A keeps R's list (TL.1); C keeps nothing (TL.3).

## TL.6 An empty or failed answer [Records]
- **Given:** MusicBrainz answers R with no media or no tracks; or "no such release"; or the question refused and asked
  again plainly (`INC_PLAIN`) and answered with no tracks; or MusicBrainz out of reach.
- **Then:** no list kept, and the list kept under R before, if any, stays as it was.
- **Never:** a kept list emptied or deleted by an answer without tracks.

## TL.7 Discogs' index rows [Records]
- **Given:** a Discogs release whose tracklist has an index row ("Symphony No. 5", type `index`) with sub-tracks
  ("I. Allegro con brio", "II. Andante con moto", …), headings, and plain tracks.
- **When:** its list is read (`list_of_discogs`, through `list_places`).
- **Then:** each sub-track is a track of the list, in the tracklist's order, with its own title and length, placed by
  its own position as SCENARIOS-SD places a track's (where it has none, it follows the one before it on its disc);
  the index row itself no track; a heading none; the list as long as the release counts its tracks
  (`tracklist_size`: an index row's parts each one).
- **Given:** an index row with no sub-tracks.
- **Then:** the index row is one track, as `tracklist_size` counts it.
- **Then:** credits placed by position (`positions_of`) find the sub-tracks' positions too.
- **Never:** a classical release kept with an empty list because its tracks sit under index rows.
- **Note:** SD.4's "an index or heading row" reads "a heading row, or an index row with sub-tracks" with it.

## TL.8 The open's read of a release group or a master [Records]
- **Given:** A's main MusicBrainz reference (`main_ref`) is a release group G (no release of that source held), not a
  guess, and no list kept under G.
- **When:** A is opened and its references read (`read_references`).
- **Then:** G's list is its one release's, chosen as a counting list's read chooses it (`read_reference`: the first
  official release with tracks, else the first with tracks), kept under G (VR7 (b)).
- **Given:** A's main Discogs reference is a master M, as above.
- **Then:** M's main release's list, kept under M.
- **Given:** the group has no release with tracks, or the master no main release.
- **Then:** nothing kept, nothing said against the record.
- **Never:** a question the open did not ask before but this one (the group's or the master's releases); never the chosen
  release kept as a reference of A's by this read.

## TL.9 A list not read is said [Records]
- **Given:** the open's read of a source's list fails (out of reach, refused, an answer not understood).
- **Then:** the log says it at warn, with the source and the record's album: "references: <source> of <album> not read:
  <why>".
- **Given:** the source is switched off.
- **Then:** nothing said at warn: switched off is no failure (X3).
- **Never:** such a failure said at debug only.
