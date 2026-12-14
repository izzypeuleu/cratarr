# Library

The living specification of the music folders, their files, the files' tags and words, genres, classical works, and search: what
Cratarr does now, one rule at a time. A rule cites the decision it comes from; a rule not built yet carries its target version
("Planned: 0.20") until it ships.

## Names

A track, an artist or a work linked by id carries that entity's name. A description (a tracklist, a version, words) doesn't:
there no source wins by itself (SRC-4). Names set by hand win over both.

### NM-1 A movement is named by its work

A track of a classical record, linked by MusicBrainz id to exactly one work whose title Cratarr has read, shows that work's
title wherever it stands alone: the player, the mini-player, the queue, the notification and lock screen, the car, the desktop
app's media controls, Subsonic clients, and the plays sent to Last.fm and ListenBrainz. The title is the work's whole title on one
line ("Concerto for Piano and Orchestra no. 2 in B-flat major, op. 83: III. Andante – Più adagio").

Why: the track is linked to one work, and that work has one name. Naming it by the link isn't ranking MusicBrainz above the
file: the link is the track's identity.

How: one pure rule (`shown_title`) chooses the title. One job (`work-titles`) works out which tracks a work names, from the
classical index, and keeps them as a stored fact. The library's read model takes that fact like any other and writes the chosen
title into the song's row, the one place every view reads.

- **Given:** a classical record's track whose file is titled "Piano Concerto no. 2 in B-flat major, op. 83: III. Andante",
  linked to MusicBrainz's work "Concerto for Piano and Orchestra no. 2 in B-flat major, op. 83: III. Andante – Più adagio".
- **When:** it plays, is queued, is scrobbled, or a Subsonic client lists it.
- **Then:** every one of them says the work's title.
- **Never:** a file written; a view choosing a source of its own; a track without a single work renamed.

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md).

Also: MN.1, MN.3, MN.5 (the plan's scenarios).

### NM-2 Every other track is named by its recording

A track that isn't a classical record's movement, and a classical medley (a track linked to two works or more), shows the name
of the MusicBrainz recording it's linked to. Through the same rule and the same stored fact as NM-1: no second rule.

Planned: 0.20. Until then those tracks show their file's title.

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md).

### NM-3 The file names a track only without a link

A track shows its file's title where no single link of the right kind exists: no recording id; on a classical record, neither one
work nor a recording; or a linked name not read yet. Files are never written: a copy Cratarr makes that leaves the server (an Opus
copy, an MP3 or CD FLAC export) carries the shown title over its file's (one rule per shown fact); a file sent as it is keeps its own tags.

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md).

Also: MN.6.

### NM-4 Under a work's heading, the movement alone

On a record's page, a track under its work's heading is named by the part MusicBrainz links it to, with the work's name taken off
("III. Andante – Più adagio" under "Concerto for Piano and Orchestra no. 2 in B-flat major, op. 83"), never by its file's tag. The
tag names it only where it has no part.

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md).

Also: MN.2.

## Works

A classical work as MusicBrainz knows it, by id: its parts, its versions and its composers. How a work's track is named is
[Names](#names) (NM-1, NM-4); who composed a track is
[CRD-2](artists-and-labels.md#crd-2-a-tracks-composer-is-its-linked-works-else-its-files); where a composer's works show is
[APG-1](artists-and-labels.md#apg-1-an-artists-page-by-the-artists-role).

### WRK-1 A work and its versions are one family, by MusicBrainz's ids

A work's arrangements, orchestrations, revisions and other versions, as MusicBrainz links them to it by id, are one family with
it. The works list shows a family as one row, named by the original, its recordings counted together ("Hungarian Dances, WoO 1 ·
11 recordings"); its versions are on the work's own page (WRK-5), with the records of each.

The relations come with the release a record is read by, and are kept beside the work's parent with the kind of each part
("movement", "act", "part of collection"). A parent's own parent is read as a job, through MusicBrainz's turn (SRC-2), up to the
top or to a "part of collection" link. A set's members stay works of their own, under the set as a heading: the set is never a
row that swallows them. "Based on" (a theme by another composer) is kept as a fact ("on a theme by Handel"), never as a join.

Why: on 2026-12-03, Brahms's works list had 134 rows. By MusicBrainz's own links they are 98 families, and Abbado's record of
the Hungarian Dances and the Haydn Variations sits on 2 rows, not 8.

Planned: 0.20.

- **Given:** Brahms's Haydn Variations, op. 56a and op. 56b, which MusicBrainz links as versions of one work; his two string
  quartets op. 51 nos. 1 and 2, each "part of collection" of "2 String Quartets, op. 51".
- **When:** the works list is built.
- **Then:** one row for the Haydn Variations, with both versions' recordings; two rows for the quartets, under op. 51's heading.
- **Never:** a family joined by a title or a catalog number alone; "based on" joining two composers' works; a recording counted
  twice in one family; a page's read that asks MusicBrainz.

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md); the owner, 2026-12-03 (night): the unit of a work is
a family joined by MusicBrainz's ids, and a set's members stay works under the set's heading.

Also: CW.2, CW.3 (the plan's scenarios).

### WRK-2 What ids can't join is offered, never joined

Two families of one composer whose titles carry the same full catalog number, its sub-number included ("op. 8", "WoO 1",
"op. 120 no. 1"), with no id linking them, are offered in Health: "Looks like one work: op. 8 (2)", with the rows and their
records. Join is one Change, with its Undo; Not the same is remembered for the pair. A join by hand is the owner's, and stays
below any MusicBrainz link that later says otherwise; Health then says so. "Anh." and "op. posth." are read as catalog numbers.

Planned: 0.20.

- **Given:** Brahms's Piano Trio op. 8 and an id of its 1889 version that MusicBrainz doesn't link to it; two single Hungarian
  Dances that MusicBrainz links to nothing.
- **When:** the works list is built.
- **Then:** Health offers op. 8's pair; the two dances are offered under the Hungarian Dances by their "WoO 1, Book 1, no. n".
- **Never:** "op. 120" matched to "op. 120 no. 1"; a catalog number matched across composers; an offer applied by itself.

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md); the owner, 2026-12-03: "name matching is always a
last resort", and "I do want to adhere to recommended standard best practices".

Also: CW.4.

### WRK-3 A long works list is sectioned by forces

A composer's works list of more than 12 families is grouped into Orchestral, Concertos, Chamber, Piano, Organ, Vocal and choral,
and Other, each heading with its count. A family's section is its original's forces, read in this order:

1. Wikidata's instrumentation, through MusicBrainz's link to it
   ([WD-1](outside-sources.md#wd-1-asked-only-through-a-musicbrainz-link));
2. MusicBrainz's work type;
3. last, the forces and form words in MusicBrainz's title ("for Organ", "String Quintet"), as a placement offered once per family
   for the owner to confirm.

A family placed nowhere is listed under Other until it's placed. A record whose works fall in two sections shows in both, with its
works there. Sections show the music; they never decide what a cleanup keeps (WRK-4).

Why: by ids alone, 71 of Brahms's 98 families are placed; the title's words would place most of the other 27.

Planned: 0.20.

- **Never:** headings over a list of 12 families or fewer; a section taken from a genre tag; a record placed whole.

From: the owner, 2026-12-03 (night): sections when a list holds more than 12 families; the seven sections, Other last.

Also: CW.5.

### WRK-4 Catalog order, and a cleanup counts recordings

Within a section, works sort by catalog order (opus, then WoO, then Anh.), else by title. A classical cleanup counts recordings
per family, never plays, and what it keeps is a plain list of records: there is no mark for one's own recording of a work.
Most-played lists stay as they are, classical in them like everything else.

Planned: 0.20.

- **Never:** a cleanup that weighs plays; a "my recording" mark or table.

From: the owner, 2026-12-03 (night): play counts don't count for a classical cleanup; no "my recording of a work" ("Don't want
this at all?!"); most-played lists: "Leave as it is".

Also: CW.6.

### WRK-5 A work is a subject of the panel

A work opens in the panel by its own MusicBrainz id (`work:musicbrainz/<id>`), over what was there, as an album or an artist does:
it's in the address, back returns from it, and its link can be opened elsewhere. A link to op. 56b opens op. 56b, inside the
Haydn Variations' family. It replaces the work sheet everywhere: the artist's page's Works, search, a record's work heading, and a
work's menu. It shows:

- the name, the composer as a chip ([APG-6](artists-and-labels.md#apg-6-every-way-to-a-composer-opens-their-artists-page)),
  the catalog number and the key;
- the movements in order, as MusicBrainz numbers its parts;
- the versions (WRK-1's family), this one marked, each a tap to its own work;
- the recordings held, each with its performers
  ([CRD-3](artists-and-labels.md#crd-3-a-classical-record-names-its-performers-by-id)), year, length and sound format (FLAC
  24/96, FLAC 16/44.1, MP3 320…), sound first: lossless hi-res, then lossless, then lossy, newest first within each.

A tap on a recording plays that recording's movements of this work, in order, replacing the queue as an album's Play does. Its
menu (⋮, a long-press, a right-click) is the record's sheet, and its Go to the record opens the record as a step (WRK-6).

A work with no recording held (reached by a version, a set or a link) shows all the rest, and its Recordings says "None in your
library"; a version or member that is held is one tap away, and a set lists its members with how many recordings each has.

Planned: 0.20.

- **Never:** a sheet for a work; a tap that opens the record instead of playing; the record's other works playing with it; an
  empty page; a Play that plays nothing; recordings ordered by plays; a lookup started by the page's read (a work's facts are
  read as a job, WRK-1).

From: the owner, 2026-12-03 (night): "for a work, we should consider its own panel and not only a sheet"; decided: the work's
page replaces the work sheet everywhere, a tap on a recording plays it and its menu opens the record; the address names the
work's own id; recordings sound first.

Also: WP.2, WP.3, WP.5.

### WRK-6 One step at a time

A page opened from another is a step of its own. From Library › Classical, a tap on Brahms, then on op. 118, then Go to the record
on Rudy's recording opens Brahms's artist page, the work's page and the record's page, each over the last. Back returns record,
work, artist, list, one step each, and at each step the address holds that subject alone. A composer chip, a version or another
work opened from a work's page is one step over it too.

Planned: 0.20.

- **Never:** back skipping a step (from the record to the artist); a sheet over a page standing for a step; two subjects in the
  address.

From: the owner, 2026-12-03 (night): no two-layer jumps.

Also: WP.4.

## Search

### FIND-1 A classical record is found by its performer

Whatever a classical record's line shows, its words find. A classical record is found by the name of any of its performers as
MusicBrainz names them (soloist, conductor, orchestra or ensemble), whoever its album artist is. The match line says
"Performer: Wilhelm Kempff". It ranks just below a composer's records, and a record found already (by its name, its artist or
its composer) isn't listed twice. A record that isn't classical keeps no performers for this, so its credits are never searched
this way.

- **Given:** a record by Wilhelm Kempff of Brahms's opp. 116–119, whose only album artist is Johannes Brahms.
- **When:** someone searches "Kempff".
- **Then:** the record is an album hit, "Performer: Wilhelm Kempff".
- **Never:** a performer counted as a composer; a rock record found by a name its credits share.

Also: PF.1, PF.2, PF.3, PF.4.

### FIND-2 An artist's shelf keeps a record by its performers

On an artist's page, the shelf's filter matches a record's artist, title, composers and performers: what the record's line shows.

- **Given:** Johannes Brahms's shelf, holding Mutter / Orkis, whose line shows "Anne-Sophie Mutter · Lambert Orkis".
- **When:** someone types "Orkis" in the filter.
- **Then:** the record stays.

Also: PF.5.

### FIND-3 A track is found by either title

A track named by its work (NM-1) is found by its file title's words and by its shown title's words. Its match line shows the
shown title.

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md).

Also: MN.4.

## History

The rules above came from these, kept as they were:

- [Decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md), which scopes
  [decision 0105](../../decisions/0105-no-source-ranks-above-another.md) to descriptions.
- The plan's scenarios SCENARIOS-MN (MN.1 to MN.6) and SCENARIOS-PF (PF.1 to PF.5).
- The plan's scenarios SCENARIOS-CW (CW.2 to CW.6) and SCENARIOS-WP (WP.2 to WP.5) of 2026-12-03, as the owner
  decided them that night.
