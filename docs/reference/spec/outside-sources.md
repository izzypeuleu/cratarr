# Outside sources

What Cratarr asks of the services outside it (MusicBrainz, Discogs, Bandcamp, YouTube, AcoustID, Spotify, Last.fm, Wikidata),
when it asks, and what it does with the answers. One rule at a time, each with its id (see [rule ids](README.md#rule-ids)) and
the decision it comes from. A rule not built yet carries its target version ("Planned: 0.20") and the scenario it is built
against, until it ships.

## Every source

### SRC-1 A lookup is a job, never part of a page's read

What a page reads shows only what Cratarr has kept, and asks no outside source. Every lookup of an outside source is a job on
Cratarr's runner, started when a person opens a record, an artist or a label, or by a schedule. So the runner's pace, pause and
limits hold for every lookup.

From: [decision 0104](../../decisions/0104-the-domain-core.md) (amended 2026-11-27).

### SRC-2 Each source at its own pace

Each music source is asked through one turn of its own, server-wide, never faster than it allows. Settings shows each one's pace
as it is now.

| Source | At most | Open at once | When it says to slow down |
| ------ | ------- | ------------ | ------------------------- |
| MusicBrainz | one question every 1.1 seconds | 1 | 5 seconds, doubling to a minute |
| Discogs | one every 2.45 seconds, until its replies say its limit | 1 | a minute, doubling to a quarter hour |
| AcoustID | just under three a second (350 ms apart) | 3 | a minute, doubling to a quarter hour |
| Bandcamp | a page a second | 1 | a minute; a day after its bot check |
| Last.fm | four a second | 4 | a minute |
| ListenBrainz | as its replies say | 1 | a minute, doubling to a quarter hour |
| Wikimedia | no gap | 1 | a minute, doubling to a quarter hour |
| Cover Art Archive | no gap | 4 | a minute, doubling to a quarter hour |
| TheAudioDB | one every 2 seconds (its free key's 30 a minute) | 1 | a minute, doubling to a quarter hour |
| Spotify | as its replies say | 2 | a minute, doubling to a quarter hour |

- A source's own word comes first. Its Retry-After is waited out, up to an hour (Bandcamp and Spotify: a day). The quota its
  replies give (`RateLimit`, `X-RateLimit-*`) is never exceeded within its window, and a spent quota holds it for that window.
- After a "slow down", a source eases back. Its gap widens with each one, up to 32 times its pace, and narrows a step with each
  answer. The next hold starts a rung below the last, not at its first.
- A hold's end, and the rounds of the schedules that ask sources, are moved on by a little of their own, so they don't all fall
  together.

A source out of reach is tried again later; its silence is never taken for an answer.

From: each source's published limits; the runner's turns; Picard's and Lidarr's rate control; the IETF RateLimit header fields
draft.

Also: O4, O5, O6, PC1-PC4 (the plan's scenarios).

### SRC-3 Switched off, a source is asked nothing

An administrator can switch every source the server asks off one by one, and Soulseek: off, Cratarr asks it nothing of its own,
and what it already kept stays shown. A person's own account's questions go on (their Last.fm and ListenBrainz scrobbles and
imports, their own Spotify), so Spotify, asked only for those who connected it, has no switch. Each source is a row in Settings ›
Connections with its own page: its switch, its state and its pace. "Pause background reading" stops everything Cratarr reads on its own (lists, years, artist
facts, Spotify's looks, a fetch's checks) at its next question; what a person opens is still read.

Not yet held: a fetch's single-track and bulk AcoustID checks go on through a pause (the audit of 0.18.8, 2026-12-03); fixed in
0.18.9.

Also: Y7, EQ1, EQ2 (the plan's scenarios).

### SRC-4 No source ranks above another

The order sources are asked in only says who is asked first, never whose answer wins. Sources that agree make one list, naming
every source; sources that disagree are versions, none chosen: an administrator may pick one. A person's own hand wins, then the
files, then the sources as equals. No source is required.

From: [decision 0105](../../decisions/0105-no-source-ranks-above-another.md);
[decision 0100](../../decisions/0100-cratarrs-own-records-artists-labels.md).

### SRC-5 A record's links are read from its own references alone

Every link Cratarr shows or follows for a record is one of the record's own stored references. The artist page's "Not in your
library", Discover's cards, a record's play mark, About's Sources row, the record's own Play and its Open/Copy sheet all read
the same references, so they can never disagree. A list row no record holds yet shows only what the record it opens as will
hold. A source's answer about something larger than the record, such as a release group with several editions, becomes a
record's reference only through the rule for that source (for Bandcamp,
[BC-7](#bc-7-a-release-groups-bandcamp-link-belongs-to-one-edition)).

Why: one home per fact. A link worked out again beside the record's own drifts from it. The play mark then plays a page that
About does not show, or the wrong edition's page.

Planned: 0.19.

- **Given:** an artist whose discography lists a record not had; the record holds a Discogs reference and a Bandcamp album
  reference.
- **When:** the person opens the artist's page, then the record from "Not in your library".
- **Then:** the artist page's play mark, About's Sources row and the Open/Copy sheet show the same Bandcamp page, the record's
  reference.
- **Never:** a page, a card or a play mark showing a link the record does not hold. A source scan of the server's production
  code finds no view that builds a link from anything but a record's references (`references_of`).

From: the owner, 2026-12-02 ("what's read in multiple places where it shouldn't"); [decision
0105](../../decisions/0105-no-source-ranks-above-another.md).

## MusicBrainz

### MB-1 Never required

A record, an artist or a label is Cratarr's own, with MusicBrainz as one of its references where it knows it. Nothing waits on
MusicBrainz: a record found only on Discogs or Bandcamp is a record like any other, and can be requested and fetched.

From: [decision 0100](../../decisions/0100-cratarrs-own-records-artists-labels.md).

### MB-2 An artist's name comes from its own id

Where an artist holds a MusicBrainz id, the name shown is MusicBrainz's for that id; the files' name counts only beside the id it
belongs to. A name set by hand is a fact of the hand's, with Reset.

From: [decision 0105](../../decisions/0105-no-source-ranks-above-another.md) (amended 2026-11-27).

### MB-3 Cratarr names itself as MusicBrainz asks

Every request to MusicBrainz names Cratarr in the form MusicBrainz documents,
`Cratarr/<version> ( https://github.com/ozdeboz/cratarr )`. Wikidata is sent the same (WD-1).

Planned: 0.20.

From: the owner, 2026-12-03: "I do want to adhere to recommended standard best practices"; decided (night): MusicBrainz's
documented form, reused by any Wikidata client.

## Discogs

### DSC-1 Asked with the server's own key

Discogs is asked with the key and secret an administrator saves in Settings, read at each request, so a key changed applies to the
next one. Without that key, an artist's facts and relations and the album search are never asked of Discogs; the rest is asked
anonymously, at its slower pace.

From: the server's own Discogs key, read at each request (0.18).

Also: REL.8 (the plan's scenarios).

## Bandcamp

Bandcamp has no API for this. Cratarr reads Bandcamp's public pages, as the person's browser would, and holds itself to the rules
below, because Bandcamp's terms forbid scraping by automated means and its `robots.txt` closes its search to bots.

### BC-1 Only on someone's behalf

Cratarr reads Bandcamp only for something a person does: opening a record, an artist, a label or a request; playing or
previewing; Discover; radio with Bandcamp on. No job reads Bandcamp on its own: a request's job uses what is kept.

From: [decision 0105](../../decisions/0105-no-source-ranks-above-another.md) (amended 2026-11-27).

Also: LK.D1, LK.P3 (the plan's scenarios).

### BC-2 Through a link, never Bandcamp's own search

Cratarr reaches a Bandcamp page only through a link, never by asking Bandcamp's own search for a name. A general web search
isn't Bandcamp's search: a page it finds becomes a link once its tracklist matches (BC-8). A link comes from:

- a record's own reference;
- the Bandcamp link MusicBrainz lists for a release group, a release or an artist;
- a label's account, as an album page names it;
- a link a person pasted;
- a web search's hit, kept only once its tracklist matches the record's
  ([BC-8](#bc-8-a-web-search-hit-kept-only-when-its-tracklist-matches)).

Why: a name match is only a guess, and Bandcamp's own search can trip its bot check, which pauses every Bandcamp read for a day.
A web search never touches Bandcamp, and the tracklist check turns its guess into a match.

- **Given:** a Discover suggestion whose release group has no Bandcamp link at MusicBrainz.
- **When:** Discover's look runs.
- **Then:** the card has no Bandcamp page; Bandcamp is asked nothing.
- **Never:** Bandcamp's search asked by any name, anywhere. A source scan of the server's production code finds no caller.

From: [decision 0109](../../decisions/0109-the-bandcamp-rule.md), its text in
[decision 0105](../../decisions/0105-no-source-ranks-above-another.md) (amended 2026-11-27 and 2026-12-02); the owner,
2026-12-03 (a web search is not Bandcamp's search).

Also: ENT.15, ENT.16 (the plan's scenarios).

### BC-3 Each page at most once a day

A page is read at most once a day and its facts are kept. A stream played and a cover shown are not page reads. A bot check
pauses every Bandcamp read for a day. There is no daily budget beyond that, and no job rechecks the stored links: a page is
read again only when someone opens what it belongs to and its facts are a day old.

From: [decision 0105](../../decisions/0105-no-source-ranks-above-another.md) (amended 2026-11-27); no bulk recheck, the owner,
2026-12-02.

### BC-4 Switched off, nothing is read

With Bandcamp switched off, nothing is read from it. What is kept stays shown, and its links open in the person's browser.

From: [decision 0105](../../decisions/0105-no-source-ranks-above-another.md) (amended 2026-11-27).

### BC-5 A preview plays in Cratarr's own player

A Discover suggestion on Bandcamp plays as a preview in Cratarr's own player, from the stream Bandcamp's own player uses. A
preview never counts as a play and is never scrobbled.

From: [decision 0071](../../decisions/0071-listening-before-want.md).

### BC-6 More links, and the person's own search

Planned: 0.20.

More of Bandcamp is reached through links other providers already hold, and where none is known, the person searches Bandcamp
themselves:

- a Discover card's album page through MusicBrainz's release group and its releases, then the artist's page through the artist's
  MusicBrainz and Discogs links;
- a `bandcamp.com` album link written in a Discogs release's notes is kept as the record's link;
- a label's Bandcamp account from the label's Discogs links;
- with no link at all, "Search Bandcamp" in the Open/Copy sheet opens Bandcamp's search in the person's own browser.

What Discover's search found before 0.18.2 (its kept memory) is read by nothing and goes.

- **Given:** a Discover suggestion with no Bandcamp link at MusicBrainz for its release group or its releases; its artist's
  Discogs page lists `artist.bandcamp.com`; another suggestion with no link anywhere; a Discogs release whose notes hold
  `artist.bandcamp.com/album/x`.
- **When:** Discover's look runs; the person opens each card's Open/Copy sheet; the record of that release is read.
- **Then:** the first card links the artist's Bandcamp page; the second offers "Search Bandcamp", opening
  `bandcamp.com/search` in the person's browser; the record keeps `artist.bandcamp.com/album/x` as its link.
- **Never:** Cratarr itself asks Bandcamp's search; a Bandcamp page taken from a name match.

From: the owner, 2026-12-02 (decision 0105's amendment of that day).

### BC-7 A release group's Bandcamp link belongs to one edition

A Bandcamp album page that MusicBrainz lists on a release becomes the reference of the record of that release, never of another
edition's record. A Bandcamp link at the release-group level (the group's own, or gathered from its releases) becomes a record's
reference only where the group holds exactly one Bandcamp album page; with two or more, each stays with its own release, and a
record whose release lists none has no Bandcamp link. Nothing is chosen between them.

Why: editions of one album often have their own Bandcamp pages (an original and a deluxe edition). A group-level pick plays and
links the wrong edition.

Planned: 0.19.

- **Given:** a release group with two releases: the 2012 release links `artist.bandcamp.com/album/when-can`, the 2024 release
  links `artist.bandcamp.com/album/when-can-deluxe-edition`. The 2012 record is not had, and the 2024 one is in the library.
- **When:** the artist's discography is read and the person opens the 2012 record from "Not in your library".
- **Then:** the 2012 record holds `…/album/when-can` and plays it; the 2024 record holds `…/album/when-can-deluxe-edition`.
  Each record's play mark, Sources row and Open/Copy sheet show its own page.
- **And:** a group with one release linking `artist.bandcamp.com/album/x` and others linking none gives every record of the
  group `…/album/x`.
- **Never:** the 2012 record's play mark or Sources showing the deluxe page; a link chosen between two of a group's pages.

From: the owner, 2026-12-02 (one home per fact); [BC-2](#bc-2-through-a-link-never-bandcamps-own-search).

### BC-8 A web search hit, kept only when its tracklist matches

Where a record has no Bandcamp link, Cratarr may look for its album page with a web search. The search runs on a web search
service the administrator sets in Settings (an OpenSERP address; empty means off), never on Bandcamp's own search. A hit is a
guess until it is checked: Cratarr reads the candidate page once (BC-3) and keeps it only when its tracklist is the record's.
A kept hit becomes the record's Bandcamp reference, marked as found by a web search, and shows everywhere the record's links
show (SRC-5). The person can remove it in the record's References sheet, and a removed hit is never searched for again.

- **When:** a person opens a record not had with no Bandcamp reference (BC-1), as a job (SRC-1). At most once per record in
  30 days when nothing is kept.
- **The search:** the record's artist and title, limited to `bandcamp.com`, through DuckDuckGo; only album pages
  (`…/album/…`) count, the first five of them.
- **The check, on each candidate in turn, at most three pages read:** the same number of tracks; each track's title the
  record's in the same position after the usual folding (case, punctuation, "feat." parts); each length within three seconds
  where both are known. The first candidate that passes is kept. A candidate that fails is never kept for this record.
- **Switched off:** with the address empty, or Bandcamp switched off (BC-4), nothing is searched.

Why: many small releases have a Bandcamp page that no provider links, while a web search finds it at once. The tracklist turns
the guess into a match, and the search never touches Bandcamp's own search, so its bot check is not tripped.

Planned: 0.20 (a feature: none joins 0.19).

- **Given:** a record not had, "Speakers Speak" by Kanka, 14 tracks, no Bandcamp reference; the web search answers
  `kanka-dub.bandcamp.com/album/speakers-speak` first, whose page lists the same 14 tracks.
- **When:** the person opens the record.
- **Then:** the record keeps that page as its Bandcamp reference, found by a web search; its Sources row, play mark and
  Open/Copy sheet show it; it plays as a preview (BC-5).
- **And:** for "When Can" (2012, 11 tracks) the search answers the deluxe edition's page first (13 tracks), then
  `…/album/when-can`: the deluxe page fails the count, `…/album/when-can` passes and is kept.
- **And:** a record whose candidates all fail keeps nothing, shows "Search Bandcamp" (BC-6), and is not searched again for
  30 days.
- **Never:** a hit kept without its tracklist matching; Bandcamp's own search asked; a search with the address empty or
  Bandcamp switched off; a removed hit kept again.

From: the owner, 2026-12-02 (web search through browser-based results accepted; OpenSERP on the server's host) and
2026-12-03 (a web search is not Bandcamp's search, so BC-2 allows it); [decision 0109](../../decisions/0109-the-bandcamp-rule.md).

### BC-9 A Bandcamp album link opens as its record

A link to a Bandcamp album page, pasted into search or shared to Cratarr on Android, opens as that page's record
([REC-6](records-and-copies.md#rec-6-a-bandcamp-page-makes-a-record-as-any-reference-does)). Search shows one row, "Open this
Bandcamp album", above any results for words; on Android, Cratarr is in the share sheet for a `bandcamp.com` link. The page is
read at that open, on the person's behalf, through their link: that's the page's read for the day (BC-3), and another open within
the day uses what was kept. The record's page is every record's
([REC-7](records-and-copies.md#rec-7-every-album-opens-as-its-record-never-as-a-sources)): its Play, Shuffle, Play next and Add
to queue play the preview, and Want is in its row. A link with a query (`?from=discover`) is the same page without it.

Planned: 0.20.

- **Given:** a Bandcamp-only album's link, `herbyrecords.bandcamp.com/album/manhattan-powerhouse-war-dance`.
- **When:** it's pasted into search.
- **Then:** one row opens its record, with Want; Want makes the request.
- **Never:** an address off `bandcamp.com` read or opened (it says "Not a Bandcamp page"); a link searched as words; a read on no
  one's behalf; two reads of one page in a day.

From: [decision 0109](../../decisions/0109-the-bandcamp-rule.md); the owner, 2026-12-03 (night): a pasted or shared Bandcamp album
link opens as that record's page, with Want on it; in 0.20, with REC-6, not before.

Also: BU.1.

### BC-10 A track link opens its album

A link to a Bandcamp track page is read once. Where the page names its album, that album's page is the record opened, read once
in turn (each read counted for its own page), with the track marked; Want wants the album, as a track's Want always does. A track
that names no album is a record of its own: one track, its page the reference.

How: the track page's data names its album's page (believed to be its `album_url`; to be confirmed on a live page before it's
built).

Planned: 0.20.

- **Never:** the album found by its name, or by Bandcamp's search; a track page read as a one-track album when it names an album.

From: [decision 0109](../../decisions/0109-the-bandcamp-rule.md); the owner, 2026-12-03 (night).

Also: BU.2.

### BC-11 An account's home page lists its albums

A link to an artist's or a label's Bandcamp home page (`x.bandcamp.com/`, `/music`) is read once, through the link, and lists the
account's albums in its order, each a link that opens as BC-9 does when it's tapped. Nothing is made until one is opened, and
there's no Want for them all: each is a choice.

Planned: 0.20.

- **Never:** an account's albums read without a link; every album made a record by the listing.

From: [decision 0109](../../decisions/0109-the-bandcamp-rule.md); the owner, 2026-12-03 (night): an account's albums listed, each
opening as its record.

Also: BU.3.

### BC-12 Any other Bandcamp link is refused unread

A Bandcamp link to anything else (merchandise, a fan's collection, a search page, an article, a malformed address) says "Not an
album or a track on Bandcamp", and nothing is read.

Planned: 0.20.

- **Never:** a read to find out what a link is.

Also: BU.5.

### BC-13 A record names the Bandcamp account it's on

A record made from a Bandcamp page names the account it's on ("on brahms-xk2p.bandcamp.com"), not only the page's artist. That
artist is a name, as Bandcamp gives no id, so it's linked to none of Cratarr's artists except as an offered guess: an account that
uploads other people's recordings under a composer's name never joins that composer's Works by name. Cratarr says nothing about
whether an account is genuine.

Planned: 0.20.

- **Never:** a verdict on an account by a rule; an upload by such an account counted as the composer's own record.

From: [decision 0110](../../decisions/0110-linked-by-id-is-named-by-it.md); the owner, 2026-12-03 (night): neutral, with the
account's address shown, and matched to no artist except as an offered guess.

Also: BU.6.

## YouTube

### YT-1 A link out, never played

Cratarr never plays YouTube: no embedded player, no audio taken from it, nothing downloaded. YouTube is always a link that opens
YouTube. Why: YouTube's terms allow linking out and their own player, nothing else.

From: the owner, 2026-12-02 (the previews plan in [decision 0071](../../decisions/0071-listening-before-want.md) removed);
YT01, 2026-11-19.

### YT-2 Discover's cards link YouTube

A Discover card links the album's YouTube page where MusicBrainz lists one, else "Search YouTube" in the Open/Copy sheet,
opened in the person's own browser.

From: [decision 0069](../../decisions/0069-discover.md).

### YT-3 A track's YouTube link

Planned: 0.20 (YT01).

On a record not had, a track gets a small "YouTube" link from:

- its recording's own YouTube link at MusicBrainz;
- a Discogs release's videos, each with its title and length, matched to one track of that release by title and length, a few
  seconds apart at most. A video as long as the whole release is the record's link, not a track's. The release's other videos
  form one "Videos" row in About.

A track with no link offers "Search YouTube" in the Open/Copy sheet. A link is shown only where the match is clear; otherwise
none. YouTube's own search is not asked: there is no YouTube key or search in Cratarr.

- **Given:** a record not had; its Discogs release lists a video "Artist - Two" of 3:24, its track "Two" is 3:21, and a video of
  48:10 as long as the release; its track "Four" has a YouTube link at MusicBrainz; its track "Five" has neither.
- **When:** the record's page is read.
- **Then:** "Two" links its video; the 48:10 video is the record's link; "Four" links MusicBrainz's; "Five" offers "Search
  YouTube"; the release's other videos are one "Videos" row in About.
- **Never:** a video played inside Cratarr; a link from a guess (a title alone, or lengths far apart).

From: YT01 (the owner, 2026-11-19); MusicBrainz recordings and the search fallback, the owner, 2026-12-02.

Also: YT01 (the plan's amendment of 2026-11-19).

## AcoustID

AcoustID is asked in two places only: a fetched file's check (AID-1) and the card of a record waiting in Incoming (AID-2). It
needs the server's key (Settings › Server). From 0.20, a held record with no link is fingerprinted too
([REC-11](records-and-copies.md#rec-11-a-record-with-no-link-is-fingerprinted-and-its-release-offered)).

### AID-1 A fetched file is named by its sound

A file fetched from Soulseek, or taken from a folder on the server for a single track, is decoded whole, to hear its faults, and
fingerprinted (Chromaprint, over its first two minutes). AcoustID is asked which MusicBrainz recordings that sound is, in the
file's check: for a record fetched whole, before it arrives in Incoming; for a single track or the bulk queue's tracks, before
it's added to its album. It's asked only once the file's sound has passed, and only for a track whose list names a MusicBrainz
recording: Discogs' and Bandcamp's lists name none, so their files pass on their sound and length. The file passes when AcoustID
knows it as that recording at a score of 0.9 or more, and is refused when AcoustID knows it only as another recording; a file
AcoustID knows nothing of passes on its title and length, by which its folder was found. Where AcoustID can't be asked (away, at
its limit, or, for a record fetched whole, while background reading is paused), the file isn't judged: a record fetched whole and
the bulk queue's tracks hold at their check, with nothing set aside and nobody blamed, and ask again later; a single track's fetch
stops and says why.

- **Never:** AcoustID asked before a file's sound has passed; a file judged by AcoustID's silence.

From: single-track fetch (0.9.8) and the owner's gate of 2026-10-26 (a score of 0.9); the references door (0.17).

### AID-2 A record in Incoming is heard when its card is opened

When an administrator opens a record waiting in Incoming, a job hears its copy, once: each track decoded whole for its faults, and
AcoustID asked which recordings each one is, those it is at least 0.9 sure of kept with the copy. The card's AcoustID check then
counts the tracks AcoustID knows as the release the card names, or as any recording where it names none ("AcoustID knows 9 of 9
recordings as the release has them"): green for all of them, amber for half or more, red for fewer. Without the server's key the
check is amber: "AcoustID is not set up: Settings › Server". Until the job is done, the card's checks say "Being heard". Cratarr
suggests Keep only where every check is green and AcoustID agrees.

- **Never:** AcoustID asked when a record is read or matched, or about a record in a main library.

From: the intake card (0.14, the owner, 2026-11-02); the references door (0.17).

Also: LK.B1 (the plan's scenarios).

## Spotify

### SPOT-1 An account's own Spotify library, never played

Each account's Spotify library (saved albums and tracks, its playlists, followed artists) is kept by Cratarr per account, from a
live connection with the account's own Spotify app (a Premium account) or from Spotify's data export. Cratarr says per item what
it has of it, and the rest can be requested. Cratarr never plays Spotify. The app's Client ID and sign-in are the account's own:
never logged, never sent to a page.

From: [decision 0073](../../decisions/0073-spotify-library.md).

## Last.fm and ListenBrainz

### LFM-1 Scrobbling, each person's choice

Each person chooses in Connections how their plays reach Last.fm and ListenBrainz: from each device, where the player that sounds
a track tells the services itself and keeps its own queue while offline; or through the server, signing in once for every
device. Through the server, a play is written and queued for sending in one step, so none is lost between them. Last.fm takes the
person's own API key and secret, then its sign-in; ListenBrainz takes the person's token.

From: [decision 0068](../../decisions/0068-one-way-in-for-listening.md),
[decision 0091](../../decisions/0091-scrobbling-from-the-device.md).

### LFM-2 Listening history in

A person can bring their listening history in from Last.fm, from ListenBrainz or from a file of theirs: shown first as a preview
that writes nothing, and undone in one step. Plays brought in never count as plays made in Cratarr.

From: [decision 0067](../../decisions/0067-one-import.md).

### LFM-3 Last.fm without Pro: a refused key reads nothing more

Since December 2026, Last.fm refuses API reads from a key whose account has no Pro subscription ("Pro Required"). Scrobbling is
exempt. The first such answer, by any path, stops every read with that key: from then on no read with it asks Last.fm at all.
Another key, an account's own with Pro, is read as before. Scrobbling never passes the gate.

Health says it once, as a Connections row: "Last.fm reads need a Pro account. Scrobbling still works." Discover goes on with its
other sources and never shows Last.fm's raw words. The words harvested from Last.fm before stay, one source's words among the
others. A daily job (`lastfm:pro`) asks one read with each refused key: an answer clears the refusal and the Health row; "Pro
Required" keeps it until tomorrow.

- **Given:** the server's Last.fm key without Pro.
- **When:** Discover, the word harvest or a history import asks Last.fm.
- **Then:** one request is refused; none follows with that key until the daily job finds it answered.
- **Never:** a read asked while refused; a scrobble held back; a kept Last.fm word dropped because Last.fm stopped answering;
  asked again more than once a day, or while Last.fm is switched off or background reading is paused.

From: [decision 0105](../../decisions/0105-no-source-ranks-above-another.md) (no source ranks above another).

Also: LF.1, LF.2, LF.3, LF.4, LF.9 (the plan's scenarios).

### LFM-4 Similar artists from ListenBrainz

Discover's Alike and New artists come from ListenBrainz's similar artists, by MusicBrainz id, through the reader the artist pages
use (kept a month per artist). Its seeds: the account's 25 most played library artists with an id, then, where the account has a
ListenBrainz user, their top artists of the last six months. A key with Pro still adds Last.fm's, ranked equal: an album both find
is one card with both sources.

From: [decision 0105](../../decisions/0105-no-source-ranks-above-another.md).

Also: LF.5, LF.6.

### LFM-5 Listeners from ListenBrainz

A Discover card's listeners ("12k listeners") are ListenBrainz's count of users for the release group, asked for 100 release
groups at a time. Last.fm is no longer asked for listeners, and a record's track count comes from MusicBrainz.

Also: LF.7.

### LFM-6 A Last.fm history through ListenBrainz

Without a Pro key, a Last.fm history comes in through ListenBrainz: the person connects Last.fm in ListenBrainz, which imports
their scrobbles and loved tracks, and Cratarr's ListenBrainz import brings them in (LFM-2). Loved tracks become stars, kept as
that import's and undone with it. With a Pro key, Last.fm's own import works as before. Both imports turn loves into stars the
same way.

From: [decision 0067](../../decisions/0067-one-import.md).

Also: LF.8.

## Wikidata

### WD-1 Asked only through a MusicBrainz link

Wikidata is asked about a work only where MusicBrainz links that work to it, by that link's id, never by a name: its
instrumentation places the work's family in its section
([WRK-3](library.md#wrk-3-a-long-works-list-is-sectioned-by-forces)). It's asked as a job, one question at a time, through a turn
of its own (SRC-2), naming Cratarr as MusicBrainz is named (MB-3).

Planned: 0.20.

- **Never:** a Wikidata search by a title or a name; a page's read that asks Wikidata.

From: the owner, 2026-12-03 (night): the sections by forces; "name matching is always a last resort".

Also: CW.5.

## History

The rules above came from these, kept as they were:

- [Decision 0105](../../decisions/0105-no-source-ranks-above-another.md), its amendments of 2026-11-27 and 2026-12-02.
- [Decision 0071](../../decisions/0071-listening-before-want.md) (Bandcamp previews) and
  [decision 0069](../../decisions/0069-discover.md) (Discover's links).
- [Decision 0104](../../decisions/0104-the-domain-core.md), its amendment of 2026-11-27 (lookups are jobs).
- [Decision 0100](../../decisions/0100-cratarrs-own-records-artists-labels.md) (Cratarr's own records, artists and labels).
- [Decision 0073](../../decisions/0073-spotify-library.md) (Spotify),
  [decision 0067](../../decisions/0067-one-import.md) (import),
  [decision 0068](../../decisions/0068-one-way-in-for-listening.md) and
  [decision 0091](../../decisions/0091-scrobbling-from-the-device.md) (scrobbling).
- The plan's scenarios DC3 ENT.15 and ENT.16, LOOKUPS LK.D1 and LK.P3, O4 to O6 and Y7, and the amendment YT01 (2026-11-19).
- The plan's SCENARIOS-LF (LF.1 to LF.9), from Last.fm's Pro requirement of December 2026.
- The plan's scenarios SCENARIOS-BU (BU.1 to BU.3, BU.5, BU.6) of 2026-12-03, as the owner decided them that
  night. Its BU.4, sending a Bandcamp album to another player, is held and not a rule: the owner, 2026-12-03 (night): "don't pin
  me down on [the] design just yet".
- SCENARIOS-CW's CW.5 (Wikidata, by MusicBrainz's link) and its decided User-Agent (Q-CW-f), 2026-12-03.
- AID-1 and AID-2 as 0.18.8's code does them, corrected on 2026-12-03: single-track fetch (0.9.8), the intake card (0.14)
  and the references door (0.17).
