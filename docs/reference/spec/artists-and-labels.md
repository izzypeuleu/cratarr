# Artists and labels

The living specification of artists' and labels' identity, credits, relations and pages: what Cratarr does now, one rule at a
time. A rule cites the decision it comes from; a rule not built yet carries its target version ("Planned: 0.20") until it ships.

Not written yet: this area's other rules (artists' relations among them) move here from the decisions and the plan's
scenarios, area by area.

## Artists

An artist is Cratarr's own, with a MusicBrainz id where it has one; its name is that id's (MB-2), and a name set by hand wins.

### ART-1 One artist per MusicBrainz id

Two artists holding one MusicBrainz artist id are one artist: they're joined without asking, with an Activity line and an Undo,
and a credit that named both ("Curren$y & Curren$y") names one. Artists whose names differ only in punctuation or case ("Q-Tip"
and "Q Tip", "Loyle Carner" and "Loyle-Carner") and share no id are offered in Health as one, never joined by themselves.

Why: on 2026-12-03, two artists were two rows each under one MusicBrainz id (Curren$y; YIN YIN and YĪN YĪN), and 14 pairs differed
only in punctuation.

Planned: 0.20.

- **Given:** Curren$y as two artists holding one MusicBrainz id, one of them on Home's Artists to explore.
- **When:** the identity check runs ([REC-10](records-and-copies.md#rec-10-the-identity-rules-are-checked-every-day)).
- **Then:** one Curren$y, with both artists' records, and an Undo in Activity.
- **Never:** a join by name applied by itself; a split made by hand undone by a join.

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md); the owner, 2026-12-03 (night): what is certain by id
is joined by itself ("Join by itself").

Also: ID.2 (the plan's scenarios).

### ART-2 An id on two acts is asked about, once per id

Where one MusicBrainz artist id is on two different acts (a duo and one of its members, as Holden & Zimpel and James Holden),
Health asks which act the id belongs to, and the answer is kept for that id. Until it's answered, neither act's page uses that id
to gather the other's records.

Why: on 2026-12-03, four MusicBrainz ids were on two acts or more, most likely a member's id taken from the files' tags on a joint
credit.

Planned: 0.20.

- **Never:** an id moved by a rule; one act's records shown under the other through the id they share.

From: the owner, 2026-12-03 (night): "Ask me per id".

Also: ID.2.

### ART-3 A bare artist's one exact namesake is offered

An artist with no MusicBrainz id, none of whose records can be linked (REC-11 and REC-12 found nothing, or their offers were
turned down), is looked up as a job in MusicBrainz's artist search by its exact name. Only where exactly one MusicBrainz artist
has exactly that name is it offered in Health, with MusicBrainz's own description of it: "Raphaël Pichon: 'French conductor and
counter-tenor'. Link?" Link gives the artist that id, and with it its picture candidates
([decision 0107](../../decisions/0107-pictures-are-facts-with-one-picker.md)), relations and Discover. Not this one is
remembered. This is the one lookup by name in these rules, and it's only ever offered.

Planned: 0.20.

- **Given:** Raphaël Pichon, an artist with no id, whose records aren't linked.
- **When:** the job runs.
- **Then:** Health offers the one MusicBrainz artist of that name, linked only on a tap.
- **Never:** a folded, prefix or best-scoring name taken for a match; two namesakes offered as one; a joined credit ("A, B & C")
  searched as one artist; an offer for an artist whose record can still be linked (the record's credits give the id, which is
  surer).

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md) (names last, and only offered); the owner, 2026-12-03:
"0.20 step 1, with name offer", offered only for a single exact match.

Also: BR.3.

## Credits

Who a record and its tracks are by. The credit is printed by one rule wherever it shows.

### CRD-1 A record linked to a release is credited as the release credits it

A record had whose files name a MusicBrainz release by id, with no credit set by hand, is credited as that release credits it:
each artist by their MusicBrainz id, with the release's join phrases. The files' credit is kept as the files', for Reset. Each
change is an Activity line with its Undo, and nothing is written to the files. The hand wins, then the id, then the files.

Why: Lidarr writes only the artist it follows into the album-artist tag, so "The Great Escape" by Larry June & The Alchemist
showed as Larry June's alone. A sample of 375 of the 2,620 records naming a release (2026-12-03) put about 28 records library-wide
in that case (95% range 11 to 71).

Planned: 0.20.

- **Given:** "The Great Escape", whose files say "Larry June" and name a release MusicBrainz credits to "Larry June & The
  Alchemist".
- **When:** its record is read.
- **Then:** it's credited to both, each by id, and shows on both artists' pages and in their "More from" rows.
- **Never:** a credit or a split set by hand overridden; a classical release's performers made its main artists (CRD-3); a
  credit taken from a release group alone, or from a name search's guess.

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md); the plan's "a release's artist credit gives each
artist their id" (0.20); the owner, 2026-12-03 (night), on "an album that's missing an artist".

Also: ID.6.

### CRD-2 A track's composer is its linked work's, else its file's

A track's composers are:

1. the composers of the MusicBrainz work it's linked to, by id;
2. else its file's composer tag (`composer`, ID3's `TCOM`), as the files spell it, matched to an artist as any files' spelling is
   (one artist of that key; otherwise an artist of that spelling, with no id);
3. else none.

A record's composers are its tracks'. Once MusicBrainz links a track's work, the work's composer wins and the files' spelling
gives way, with an Activity line. This holds for every record, classical or not.

Planned: 0.20.

- **Given:** "Tabula Rasa", not linked, every file saying `composer = Arvo Pärt`; "After Bach", whose tracks are linked to works
  by J.S. Bach and by Brad Mehldau.
- **Then:** "Tabula Rasa" is Arvo Pärt's, under his Works "by the files" (APG-4); "After Bach" keeps MusicBrainz's composers,
  whatever its files say.
- **Never:** the files' tag over a linked work's composer; a composer tag cut on ",", "&" or "/" into several composers (a split
  by hand may); a composer made a main artist of the record by this rule.

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md) (the files only where no link of that kind exists);
the owner, 2026-12-03: "Yes, files where no link".

Also: AR.6.

### CRD-3 A classical record names its performers, by id

A classical record whose MusicBrainz release credits performers by id (soloists, conductor, orchestra, ensemble) names them on its
line and card after the composer: soloists, then the conductor, then the orchestra, at most two names and "+n" ("Brahms ·
Kempff"). A performer with a MusicBrainz id is an artist, whose page lists the records they perform on (APG-1). Nothing is
written to the files. Finding a record by its performers is FIND-1 and FIND-2.

Why: on 2026-12-03, 185 of 227 classical records would go from no performer shown to their performers.

Planned: 0.20.

- **Never:** a performer taken from a name where MusicBrainz gives an id; a performer in the composer's place; a performer joined
  to a namesake by name; a name shown twice ("Johannes Brahms & Emil Gilels" in the album-artist tag, Gilels again as a
  performer).

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md); the owner, 2026-12-03: classical in 0.20, with the
other identity work.

Also: CW.1.

### CRD-4 A joined credit resolves once its record is linked

A record not linked whose credit is one string of several performers (eight names in one artist) keeps it until the record is
linked (REC-11, REC-12). Then its credit is the release's (CRD-1), its performers MusicBrainz's (CRD-3), and a classical record's
composer CRD-2's. The joined artist, crediting nothing any more, leaves the artist lists, and is kept for the record credit's
Reset.

Planned: 0.20.

- **Given:** a Matthäus-Passion whose album artist is its eight performers in one name.
- **When:** it's linked.
- **Then:** Pygmalion, the soloists and Raphaël Pichon are credited each by id, and the joined artist credits nothing.
- **Never:** a joined string cut on "," or "&" before a link; a split by hand overridden.

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md); the owner, 2026-12-03: "0.20 step 1, with name
offer".

Also: BR.4.

## Artist pages

### APG-1 An artist's page by the artist's role

An artist's page has up to four sections, each shown only when it holds something, in this order:

1. **Albums:** records credited to them as album artist that aren't classical;
2. **Works:** as a composer, their work families (WRK-1), each with the records holding it, by MusicBrainz's composer relation by
   id;
3. **Performs:** classical records they play on by MusicBrainz's credits by id (soloist, conductor, orchestra and ensemble
   alike), grouped by composer, the composers ordered by how many records, each with its records;
4. **Appears on:** every other record crediting them.

A record shows once in each section it qualifies for: a record of Brahms, Reger and Schumann is under each composer's Works,
counting only that composer's works there.

Why: the page's two lists came from the files' artist and album-artist tags, so the same kind of record (Brahms coupled with one
Schumann work) sat on either side, and performers had no section: on 2026-12-03, 718 performers were credited by id on the
classical records, 97 of them on two records or more.

Planned: 0.20.

- **Given:** Robert Schumann; Wilhelm Kempff; Herbert von Karajan.
- **Then:** Schumann has no Albums, and his Works lists Kreisleriana, the Piano Sonata no. 2, the Manfred overture and the rest,
  with Richter's and Andsnes's records side by side under the works they hold; Kempff's Performs lists Brahms › opp. 116–119;
  Karajan's Performs is grouped by composer.

From: the owner, 2026-12-03 (night), on sections by role rather than by genre: "Yes, this sounds pretty good, yes"; decided:
Performs grouped by composer, and an orchestra or ensemble a performer like any other.

Also: AR.1.

### APG-2 A composer who records keeps their albums

A composer who is also a recording artist (Max Richter, Nils Frahm, Ólafur Arnalds, Yann Tiersen, or Rachmaninoff playing his own
concertos) keeps their own records in Albums, credited as album artist, whatever the Classical index says; other people's
recordings of their music are under Works, and their own recording of their own work is in both.

Planned: 0.20.

- **Never:** a recording artist's own album moved out of Albums because it's classical.

Also: AR.2.

### APG-3 A classical work on a record that isn't classical is still a work

A jazz record of Chopin, or a soundtrack with a piece by Bach, whose tracks MusicBrainz links to the composer's works by id, is
under that composer's Works with the work, like any recording. The record isn't marked classical. Works lists only composers the
Classical index holds, never anyone MusicBrainz lists works for: a pop songwriter's songs are never Works.

Planned: 0.20.

Also: AR.3.

### APG-4 Arrangers, and records without MusicBrainz works

An arrangement or orchestration (Dvořák's orchestration of Brahms's Hungarian Dances nos. 17–21) is under the original
composer's Works, in its family (WRK-1); the arranger's page lists it under Appears on, its role said ("arranged by"), never
under Works.

A record whose tracks MusicBrainz doesn't link to works, where the files name the composer (CRD-2), is under that composer's Works
"by the files", below the families. It moves into its family once MusicBrainz links it, and it may be offered for a join by
catalog number (WRK-2), never joined by name.

Planned: 0.20.

- **Never:** a record dropped from a composer's page because MusicBrainz lacks its works.

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md) (no link of the right kind: the files); the owner,
2026-12-03 (night): records known only by their files go under Works, below the families, marked "by the files".

Also: AR.4.

### APG-5 One list for a composer, wherever it shows

A composer's list is one rule in the core, read by their page's Works and by Library › Classical alike, so the two can't differ.
The page's filter (whatever a record's line shows, its words find: FIND-2) and Out of an artist cover all four sections, and a
section's count never counts a record twice.

Planned: 0.20.

- **Never:** a second list built in the page.

Also: AR.5.

### APG-6 Every way to a composer opens their artist's page

Every way to a composer (Library › Classical's list of composers, search, a record's credit, a work's composer) opens their
artist's page in the panel, over what was there, as a step back returns from. There is no composer page apart from it: Library ›
Classical stays a list of composers, each a way in. A composer is found by MusicBrainz id where their key is one, else by the name
key the catalog holds. An old address (`#/library?composer=<key>`) opens the same page, following a key that moved. For a
composer, Works comes first, sectioned by forces over 12 families (WRK-3).

Planned: 0.20.

- **Never:** a composer page apart from the artist's page; a key that's only a name resolved to an artist by a loose match; an
  old link that leads nowhere.

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md) (names last); the owner, 2026-12-03 (night):
"probably composers do not deserve a page"; decided: no composer page, every way in opens the artist's page.

Also: WP.1.

## Labels

### LBL-1 A label's page shows an album once

A label's page lists an album once, however many sources list it. Rows join by four rules, each one rule in the core:

1. **The catalog number, within one label,** case and punctuation aside: "5025" is "ALC-5025" where one is digits only and the
   label's other numbers carry the prefix.
2. **MusicBrainz's links:** a MusicBrainz row and a Discogs row join where the release group's releases link that Discogs
   release, id to id.
3. **The credit as a set of artists, for display only:** two rows of one title on one label join where their credits name the
   same artists, with order, "x", "&", ",", "/", "feat.", "The", Discogs' "\*" and "(n)" aside, accents and dots folded, and
   "Various" read as "Various Artists". It's never stored, never applied across labels, never identity.
4. **One type per joined row,** by the usual order of sources, never "album" on one row and "EP" on another.

A joined row keeps each source's catalog numbers and editions.

Why: ALC Records showed "Spiral Staircases" four times and "The Good Book III" three times. Across 27 labels, about 65 to 82 rows
repeated an album on 2026-12-03; after these rules about 22 remain, most of them different records of one title (a single and
its album, a reissue and its original).

Planned: 0.20.

- **Given:** ALC Records' list; Smallville's "Thirtyfive Ways", credited "Various" by one source and "Various Artists" by
  another; Mo Wax's three "Headz 2 Sampler" parts.
- **Then:** "Spiral Staircases" is one row (ALC-5025, ALC-5059, its editions) and so is "The Good Book III" (ALC-5024);
  "Thirtyfive Ways" is one row; the three "Headz 2" parts stay three rows.
- **Never:** a record had merged into another by a display join (that is
  [REC-9](records-and-copies.md#rec-9-two-records-of-one-release-are-one-one-group-or-master-is-offered)'s, by release id); two
  release groups or two Discogs masters joined; a join by title alone.

From: the owner, 2026-12-03 (night), on a label's duplicated rows: "Yes, due diligence and proceed ASAP".

Also: ID.7.

### LBL-2 A label's page has the Library's types picker and sort

A label's page takes the Library's own types picker and its sort, the same controls with the same rules, over the label's list
(its records had and not had). An artist's page keeps its words filter alone.

Why: on 0.18.8 a label's page could neither be narrowed by type nor sorted (Leaf: 22 records).

Planned: 0.20.

- **Never:** a picker or sort of the label page's own; an artist's page with them.

From: the owner, 2026-12-03 (evening): "Label pages have no way to filter types, and they have no way to sort the list."

## History

The rules above came from these, kept as they were:

- [Decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md) (linked by id is named by it; names last, only offered).
- The plan's scenarios SCENARIOS-AR (AR.1 to AR.6), SCENARIOS-ID (ID.2, ID.6, ID.7), SCENARIOS-BR (BR.3, BR.4), SCENARIOS-CW
  (CW.1) and SCENARIOS-WP (WP.1) of 2026-12-03, as the owner decided them that night and morning.
