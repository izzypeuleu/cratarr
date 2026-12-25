# SCENARIOS-DM: A record not had joins the had record of its Discogs master

**The owner, 0.19.10:** decision 0100 point 4's consolidation, part (a): a record not had joins the had record holding the
same Discogs master, as MATCH.13 joins one holding the same MusicBrainz release group, with the same refusals, and the
records already apart are joined once at a start. MusicBrainz's link crosswalks, the artist, title and tracklist match,
and what each account sees are 0.21's.
**Rules today:** MATCH.13 (`join_not_had_in`): a record not had and the had record of one release group are one record,
at once; the had record keeps its id, and the other's references, lists, credits, placements and user data follow it
(`merge_records_in`, F15.5). Never two had records (F11.1 joins those by their files), never where two release groups or two
masters say two (`albums_differ`), never by a name, never a record the hand set (a hand reference or a hand credit).
**Out of scope:** joining two had records; which list counts after a join (C51a, unchanged); merging artists or labels.

## DM.1 One master, one had record [Records]
- **Given:** record A not had, holding Discogs master M; record H had (tracks not retired), holding M; each holding M by its
  files, a link or by hand, or by a search since confirmed (DM.4); neither set by hand, and no release group or master of
  theirs says they are two.
- **When:** a reference of A or of H is read and kept (where MATCH.13 runs today), or the start's join (DM.7) runs.
- **Then:** A joins H at once: H keeps its id; A's references, lists, credits and placements follow onto H; what the user
  data names A by (a heart, a rating, its words, a request) follows it as a merge does; A's id answers by H's.
- **Then:** the log says the join as MATCH.13's does.
- **Production:** master 1912332 (A al-16946, master alone; H al-18970, its release group by its files): joins.

## DM.2 The same refusals as MATCH.13 [Records]
- **Given:** A not had and H had, both holding master M, and one of: A holds a hand reference or a hand credit; A and H
  each hold a MusicBrainz release group and none in common; A and H each hold a master and none in common (M besides).
- **Then:** no join; both stay as they are, nothing said against either.
- **Given:** a merge its references refuse (`merge_records_in` failing, as MATCH.13's can).
- **Then:** left undone, said in the log ("a record not had of a had record's master: not joined"), as MATCH.13's.
- **Never:** a join by a name, a title or a list: only a master both hold, neither by a guess (DM.4).

## DM.3 Never two had records [Records]
- **Given:** A not had holding master M, and two had records H1 and H2 both holding M (a CD and a vinyl copy, kept apart).
- **Then:** A joins neither; H1 and H2 stay two.
- **Given:** A and H both had, holding M.
- **Then:** no join by this rule (F11.1's is the files' way).

## DM.4 A master from a search is a guess [Records]
- **Given:** H had, holding M only as a search's guess (how `search`, never confirmed: Discogs' masters by names, its first
  hit, a guess until paired); A not had, holding M by a link. Or the same with A's M the guess.
- **Then:** no join: A stays apart, nothing said against either and no error logged (the owner, 0.19.10: "links, files or
  hand only"; decision 0100 merges never by a name alone).
- **Given:** that guess later paired: confirmed, or kept again by a link, its files or by hand.
- **Then:** it counts from then: the read that pairs it joins A and H (DM.1), by DM.1 to DM.3's rules.
- **Then:** MATCH.13's release groups are unchanged by this: theirs rest on the matched tracks (`release_match`).
- **Production:** masters 2507 (A al-19265; H al-19266 by search), 43577 (A al-10878; H al-3179 by search) and 53406 (A
  al-19247; H al-19261 by search): all three stay apart, waiting for 0.21's artist, title and tracklist match.

## DM.5 Two Discogs releases of one master [Records]
- **Given:** A not had, holding master M and Discogs release R1; H had, holding M and release R2.
- **Then:** A joins H; H holds both releases, R2 still the one its copy came from; neither release's list is lost.
- **Production:** master 568671 (A al-19243, release 24642119; H al-115, release 1534906); 3985888 (A al-11763, its release
  group and Bandcamp album too; H al-3159, a Discogs release): join, and H gains A's release group and Bandcamp album.

## DM.6 A request sees its arrival [Requests]
- **Given:** an approved request on A (its record A), and H's copy came after it was asked; A joins H.
- **Then:** the request's record is H (by the merge); it reads as arrived (W4, `arrived_for`: its record, or the one holding
  it, the copy's), its Lidarr part told as an arrival's is, and Soulseek searches no more for it.
- **Given:** H's copy came before the request was asked.
- **Then:** it reads as had when asked (R26), as a request on a had record does.
- **Never:** a request left looking for a record now had.
- **Given:** A refused the join (DM.2 to DM.4).
- **Then:** its request stays as it is, looking.
- **Production:** requests 82 (al-11763 → al-3159) and 569 (al-16946 → al-18970), each asked before its copy came, arrive
  once joined. Requests 47 (al-10878, master 43577), 719 (al-19247, 53406) and 729 (al-19265, 2507) stay looking until
  0.21: their had records' masters are guesses (DM.4).

## DM.7 The records already apart, at a start [Records]
- **Given:** a catalogue holding pairs as DM.1 to DM.5 describe, made before this rule.
- **When:** the server starts for the first time on this version.
- **Then:** each record not had holding a master that one had record holds joins it, by DM.1 to DM.5's rules, once, in one
  pass; the log says how many joined and how many were refused, by reason.
- **Then:** a start after it joins nothing more by itself: the rule runs where references are read (DM.1).
- **Never:** a merge undone, nor a record joined twice; never a had record joined into another.
