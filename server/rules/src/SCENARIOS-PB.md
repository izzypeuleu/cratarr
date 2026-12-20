# SCENARIOS-PB: a Play button replaces, a row plays now

**The owner, 2026-12-14, by question (0.19.6):** [0033](../../../docs/decisions/0033-cratarr-holds-the-queues.md)'s amendment
of 2026-12-14. Pressing a Play button and tapping a row are two different asks: Play and Shuffle start a new list, with a
short Undo; a row's tap plays that track now and keeps the queue. This replaces "Play is play now" (2026-12-04) for the
buttons.
**Rule:** the rules crate decides it for every player, as `add_place` does (pure; vectors in `rules/tests/vectors.rs`): the
page (through WebAssembly), the Android app, Cratarr's players and Play On's own commands. None keeps a copy.
**Out of scope:** Play next and Add to queue (unchanged, `add_place`); a jump within the queue sheet (`jump_place`,
unchanged); shuffle as a one-time reorder of what is queued (0059, unchanged); the queues history's own "Play from here"
(it takes a kept queue up whole).

In these scenarios, the queue plays record A's track 3 of 10 (A1 and A2 played before it, A4 to A10 to come), Autoplay's tail
after them, "Playing from" A. Record B has 8 tracks.

## PB.1 Play replaces the queue [Rules]
- **Given:** the queue above.
- **When:** Play on record B (its button, or the Play entry of its menu sheet).
- **Then:** the queue is B's tracks in their order, B1 starts, and "Playing from" names B. Autoplay's tail is chosen again,
  seeded by B. A's tracks are no longer in it: those to come (A4 to A10) and those played (A1 to A3) alike, so Back has
  nothing before B1.
- **Never:** B's tracks put in after A3 with A4 to A10 kept after them (2026-12-04's "Play is play now"); never B1 to B8
  added after the queue.

## PB.2 Every Play and Shuffle button [Rules]
- **Then:** PB.1 holds for every Play and Shuffle: on a record, a playlist, a crate, a card (Home's and the lists'), a
  ticked selection, an artist, a work, and the Play and Shuffle entries of their menu sheets.
- **Then:** Shuffle makes the new list shuffled once (0059): B's tracks in a mixed order, the first of them starting.
- **Then:** a list of one track (a single's Play, one ticked track) is a Play like any other: a new queue of that one track,
  with the Undo (the owner, 2026-12-14, by question: 2026-11-02's "a list of one plays now and the queue stays" ends).
- **Never:** a Shuffle that mixes B's tracks into A's queue; never a one-track Play that keeps A's queue.

## PB.3 The Undo [Page, App]
- **Given:** PB.1, with a track current in the queue (playing or paused).
- **Then:** a short notice says the queue is new ("New queue"), with Undo (2026-11-02's rule, kept).
- **When:** Undo, while the notice shows.
- **Then:** A's queue as it stood: its tracks in their order, A3 current at the moment it was at, "Playing from" A, Autoplay
  and repeat as they were. Playing if it was playing.
- **Given:** nothing in the queue (no track current).
- **Then:** no Undo: there is nothing to bring back.
- **Then:** after PB.8's sheet too, whichever was chosen: A's queue whole, the tracks added by hand in their places.
- **Never:** an Undo that brings A back from its first track, or without its played tracks.

## PB.4 A row's tap plays now and keeps the queue [Rules]
- **Given:** the queue above.
- **When:** a tap on record C's track 5 in any list of tracks (a record, a playlist, a crate, search results), or its menu's
  Play now.
- **Then:** C5 goes in right after A3 and starts; A4 to A10 stay after it, in their order, and "Playing from" and Autoplay
  stay (2026-11-02's rule, kept). A4 to A10 are still A's: none of them is a track added by hand (PB.8).
- **Never:** the queue replaced by C, and no "New queue" notice.

## PB.5 Play next and Add to queue [Rules]
- **Then:** unchanged: `add_place` decides where they go (the 2026-12-04 amendment).

## PB.6 One rule for every player [Rules, Page, App, Server]
- **Then:** the page's own player, the Android app, Cratarr's players and Play On (a Play from Home Assistant or a voice ask
  included) take the same queue from the same rule for the same ask.
- **Never:** a player that merges a Play into its queue while another replaces it.

## PB.7 Play from here replaces [Rules]
- **Given:** the queue above.
- **When:** "Play from here" in the menu sheet of record B's track 4 (its list played from that track on).
- **Then:** a Play (PB.1): the queue is B4 to B8, B4 starts, "Playing from" names B, with the Undo; B1 to B3 are left out
  (the history holds only what played, 2026-12-04).
- **Never:** B4 to B8 put in after A3 with A's rest kept after them.
- (The owner, 2026-12-14, by question: an explicit "Play from here" replaces; a tap on the track's row plays it at once and
  keeps the queue, PB.4.)

## PB.8 Tracks added by hand still waiting: a sheet asks [Rules, Page, App]
- **Given:** the queue above, with X1 and X2 added by Play next (right after A3, X2 the newest first) and Y1 added by Add to
  queue (after A10), none of them played yet.
- **When:** Play (or Shuffle, or Play from here) on record B.
- **Then:** before anything changes, a sheet asks whether to keep the 3 tracks added: Keep, Clear, and "Always do this".
  Closed without a choice, nothing plays and the queue stays as it was.
- **When:** Keep.
- **Then:** each goes back to its own place, as if added again now (`add_place`): X2 and X1 right after B1 (Play next's,
  newest first), then B2 to B8, then Y1 (Add to queue's), then Autoplay's tail.
- **When:** Clear.
- **Then:** PB.1's queue: B's tracks alone.
- **Then:** either way, PB.3's Undo brings A's queue back whole.
- **Given:** no track added by hand is waiting (none added, or all of them played).
- **Then:** no sheet: PB.1 at once.
- **Then:** "tracks added by hand" are those added by Play next or Add to queue (an asked-for one, by a guest's ask, too),
  not a queue's own tracks moved on by a row's tap (PB.4). Each keeps which it was: Play next's and Add to queue's each
  have a lane of their own (the owner, 2026-12-14, by question).
- **Given:** A10 playing, the album's last track, with X added by Play next and then Y by Add to queue: A10, X, Y.
- **When:** Play on record B, and Keep.
- **Then:** B1, X, B2 to B8, Y: X right after B1, Y after B.
- **Never:** a track added by hand dropped without the sheet asking (or the setting saying so, PB.9).
- (The owner, 2026-12-14, by question: "show a sheet"; kept tracks each in their own place.)

## PB.9 The choice remembered [Page, App]
- **When:** "Always do this" with Keep (or Clear) in PB.8's sheet.
- **Then:** later replacing Plays keep (or clear) the tracks added by hand at once, with no sheet.
- **Then:** Settings' Player part holds the choice: Ask (until changed), Keep, or Clear; Ask brings the sheet back.
- **Then:** the choice is the account's, kept on the server with its other preferences: the page and the app read the same
  one.
- (The owner, 2026-12-14, by question, after Apple Music's "Keep or Clear" prompt, asked every time and dropped as a nuisance;
  per account, in the Player part, the owner through a peer the same day.)

## PB.10 Where no sheet can show: kept [Server]
- **Given:** PB.8's queue on a player of Play On.
- **When:** a Play that replaces comes from where no sheet can show: Home Assistant, a voice ask, a Subsonic app, Play On's own
  commands.
- **Then:** the tracks added by hand are kept, each in its own place (PB.8's Keep), whatever the remembered choice.
- **Never:** a track added by hand dropped without anyone asked.
- (The owner, 2026-12-14, by question: keep, over following the setting.)

## PB.11 A row's tap of a track already in the queue: the queue moves to it [Rules]
One rules function decides it for every player: the page through WebAssembly, Play On in the server's queue, the Android app
through rules-ffi. It gives the new head and the entries taken out; each player applies it by entry, and none keeps a copy.

The queue's past, above the playing track, only ever grows, as Apple's history and Spotify's do: a played track tapped plays
again as a new entry, and the head never moves back to it (the owner, 2026-12-18, by question: "Past only grows", after "history
should really always be true"). Back and Repeat all still step through the queue (the same day, by question: Back steps back).

In PB.11's scenarios record A's track 3 of 10 plays: A1 and A2 played before it, A4 to A10 are to come, Autoplay's tail T1 T2
T3 is after them, and "Playing from" is A.

### PB.11a Queued ahead
- **Given:** the queue above.
- **When:** a tap on A7's row in any list of tracks (record A's page, a playlist holding A7, search results), or A7's Play now.
- **Then:** A7 starts where it is. A4, A5 and A6 are taken out of the queue, which reads A1 A2 A3 A7 A8 A9 A10 T1 T2 T3. Next
  plays A8, and Back plays A3.
- **Then:** "Playing from" and Autoplay stay. No "New queue" notice and no Undo (PB.4).
- **Then:** the history holds only what played: A1, A2, A3. A4 to A6 never appear in it.
- **Never:** a copy of A7 put in after A3 with A4 to A10 kept after it (2026-11-02's detour). Never the queue replaced by A7
  alone.
- (The owner, 2026-12-17, by question: the head moves to the entry already queued, so Next works through a record queued
  from its panel; the tracks passed are taken out.)

### PB.11b The next track
- **When:** a tap on A4.
- **Then:** A4 starts where it is, and nothing is taken out. A3 is told as PB.12 says, not as a skip.

### PB.11c Queued only behind the head: a new entry
- **When:** a tap on A1's row, or its Play now.
- **Then:** a new entry of A1 goes in right after A3 and starts. The queue reads A1 A2 A3 A1 A4 … A10 T1 T2 T3. Next plays A4;
  Back plays A3.
- **Then:** the past stays exactly as it played: A1, A2, A3, and now the new A1.
- **Then:** the new entry is the queue's own (PB.4's), not added by hand, so PB.8's sheet does not count it. "Playing from" and
  Autoplay stay. No "New queue" notice, no Undo.
- **Never:** the head moving back to the first A1. Never A2 or A3 made "to come" again. Never the first A1's entry moved or
  taken out.
- (The owner, 2026-12-18, by question: "Past only grows", over 2026-12-17's "the head moves back".)

### PB.11d The playing track
- **When:** a tap on A3 while it plays, or while it is paused.
- **Then:** A3 starts again from 0:00, in its place. Nothing moves and nothing is taken out.
- **Never:** a second A3 put in after it.
- (The owner, 2026-12-18, by question: restart it, over doing nothing.)

### PB.11e Queued both behind and ahead
- **Given:** a playlist queue P Q R S P T, with S playing. The first P played; the second P is to come.
- **When:** a tap on P.
- **Then:** the P still ahead wins and starts. Nothing lay between S and it, so nothing is taken out, and T is next.
- **Never:** the head moving back to the first P.

### PB.11f Queued twice ahead, or twice behind
- **Then:** of the entries ahead, the nearest to the head wins, which takes out the fewest.
- **Then:** with none ahead, PB.11c: a new entry, however many times it played before.

### PB.11g Matching
- **Then:** an entry matches by its track's source and id together.
- **Never:** a match by name, or by artist and title. Never a match across sources: the same recording from two sources is
  two tracks.

### PB.11h Radio's inserts and Autoplay's tail
- **Given:** Radio on, one Radio track after each own track: A3 R3 A4 R4 A5 R5 A6 R6 …, Autoplay's tail at the end.
- **When:** a tap on A6.
- **Then:** R3, A4, R4, A5 and R5 are taken out: what lay between, whatever its lane, except tracks added by hand (PB.11i).
  R6 stays after A6, and Radio stays on.
- **When:** a tap on R4 instead.
- **Then:** the same as an own track: R3 and A4 are taken out, and R4 starts.
- **Given:** the queue above, Radio off.
- **When:** a tap on T2 in Autoplay's tail.
- **Then:** A4 to A10 and T1 are taken out, and T2 starts. T3 stays, and Autoplay goes on choosing after it, in its mode and
  with its seed. "Playing from" stays A.

### PB.11i Tracks added by hand in between: kept
- **Given:** the queue above, with X added by Play next (A3 X A4 …) and Y added by Add to queue (after A10, before T1).
- **When:** a tap on A7.
- **Then:** A4 to A6 are taken out. X is kept where a Play next would put it now, right after A7: the queue reads A3 A7 X A8
  A9 A10 Y T1 T2 T3. Y was not between, and stays where it is.
- **When:** a tap on T2 instead.
- **Then:** A4 to A10 and T1 are taken out. X and Y are kept, each where it would go if added again now (PB.8's Keep):
  A3 T2 X Y T3.
- **Then:** "added by hand" is PB.8's: Play next's lane and Add to queue's lane, a guest's asked-for track included.
- **Never:** a track added by hand taken out by a row's tap.
- (The owner, 2026-12-18, by question: keep them, over taking them out; a row's tap has no sheet and no Undo.)

### PB.11j A queue that ended
- **Given:** A's queue played to its end, Autoplay off: A10 is current and finished, and nothing is to come.
- **When:** a tap on A4.
- **Then:** it is queued only behind (PB.11c): a new entry of A4 goes in after A10 and starts; A1 to A10 stay above it.
- **When:** a tap instead on C5, a track not in the queue.
- **Then:** PB.4 with A10 as the head: C5 goes in after A10 and starts, and A1 to A10 stay above it. "Playing from" stays A.
- **Never:** a queue of the tapped track alone that drops A1 to A10.

### PB.11k Nothing playing
- **Given:** no current track.
- **When:** a tap on A7.
- **Then:** as before: A7 plays alone, a queue of its own. With no head there is no ahead or behind.

## PB.12 What a row's tap tells as played or skipped [Page, App, Server]
- **Then:** the track a tap cuts short (A3 in PB.11a, b, c, e, h, i and j) is told as played for the time it got, when that
  was at least 1 s, not as a skip (2026-11-02's rule, kept).
- **Then:** in PB.11d, A3's first hearing is told that way too; the restart is a new hearing.
- **Then:** the tracks taken out are told as nothing, neither played nor skipped: they never started.
- **Then:** tracks that come again after PB.11c or PB.11j are told again each time they play; their earlier plays stay told.
- **Then:** a PB.11c or PB.14 new entry is a new hearing, told when it plays (finished, stopped, or skipped as any track); the
  first hearing stays told as it was.
- **Never:** a skip told for the cut track. Never a skip told for each track taken out. Never a new entry's play folded into
  the first hearing, or the first told again.

## PB.13 One rule for every player [Rules, Page, App, Server]
- **Given:** PB.11a on a player of Play On (the page handing over, Home Assistant, a Cratarr player), or in the Android app.
- **Then:** the same queue from the same rules function: A1 A2 A3 A7 A8 ….
- **Then:** on Play On the server takes out and keeps by entry, then jumps to the tapped entry by entry, as Move and Jump do.
  Every client's queue sheet shows the same queue.
- **Never:** a copy added on one player while another moves its head. Never entries taken out by place from a stale view of
  the queue.

## PB.14 The queue sheet's tap of a played entry [Rules, Page, App, Server]
- **Given:** PB.11's queue, with the queue sheet open: A1 and A2 in its played part, A3 playing.
- **When:** a tap on A1 there.
- **Then:** PB.11c: a new entry of A1 right after A3 starts. The played part keeps A1, A2 and A3, and the new A1 shows as
  playing.
- **When:** a tap on A3, the playing one.
- **Then:** PB.11d: it restarts in place.
- **When:** a tap on an entry to come (A7).
- **Then:** as before (jump_place, SCENARIOS-HP HP2): it moves to right after A3 and starts, A4 to A6 staying to come. Not
  PB.11a: the sheet jumps within the queue; a row's tap takes out.
- **Then:** the same on every player: the page's own, a Play On player (by entry), a Kodi player, the Android app's queue (a
  car's or a controller's queue tap too), and Cratarr's queue view on the server, where a track that has only played is found
  rather than refused.
- **Then:** Back, Previous and Repeat all's wrap still step back through the queue, as before.
- **Never:** a tap that puts the head back on a played entry. Never the played part losing or reordering an entry.
