# Specification

What Cratarr does now, one file an area: the one place to look up a rule. Each rule cites the decision it comes from. A rule not
built yet is written here too, marked with its target version ("Planned: 0.20"), and the mark goes when it ships: there are no
separate scenario files. Older scenarios and amendments are history, linked from each area, never the place to look a rule up.

- [Library](library.md): the music folders, their files, the files' tags and words, genres, names, classical works, search.
- [Records and copies](records-and-copies.md): records and their copies, versions, matching, Incoming, writing into files.
- [Artists and labels](artists-and-labels.md): artists' and labels' identity, credits, relations, their pages.
- [Crates and playlists](crates-and-playlists.md): crates and playlists.
- [Playing](playing.md): the players, Play On, the queue, the tape engine, Snapcast.
- [Listening history](listening.md): the listening history and scrobbling.
- [Discover](discover.md): Discover and its suggestions.
- [Requests and fetching](requests.md): requests, fetching through Soulseek, the bulk queue.
- [Outside sources](outside-sources.md): MusicBrainz, Discogs, Bandcamp, YouTube, AcoustID, Spotify, Last.fm, Wikidata: what
  Cratarr asks of each, when, and how.
- [Accounts and access](accounts.md): accounts, sign-in and sessions, the directory (LDAP), rights.
- [Interface text](interface-text.md): the text Cratarr shows people, its catalogs and the server's message keys.
- [Health](health.md): Health: its findings and its fixes.
- [Settings](settings.md): the settings and what each changes.
- [The server](server.md): the runner and its jobs, the stores, upgrades and their steps.
- [Apps and devices](apps.md): the Android app, the desktop app, the page in a browser, a device's own library.
- [Visuals](visuals.md): the visuals.
- [Home Assistant](home-assistant.md): Home Assistant: Cratarr's integration and what it offers.

## Rule ids

A rule's id is its topic's code and a number: `BC-2` is Bandcamp's second rule. A new code keeps clear of the plan's scenario sets
(DC1, DC3, LK…), so Discogs is DSC, not DC. An id never changes and is never reused: a new
rule takes its topic's next number, a rule that goes stays listed as retired, and a rule moved to another page keeps its id.

A rule lists the ids it replaced ("Also: ENT.15"): the plan's scenario ids, which code may cite until its comments are cleaned. A
check makes sure every id cited leads to a rule. An old id can look like a new one: YT01 is YT-3's old id, not YT-1; the hyphen
tells them apart.

| Code | Topic | Page |
| ---- | ----- | ---- |
| DRV | Derived data | [The server](server.md#derived-data) |
| ACT | Who acts | [The server](server.md#who-acts) |
| SRV | The server as a whole | [The server](server.md#the-server-as-a-whole) |
| NM | Names | [Library](library.md#names) |
| WRK | Works | [Library](library.md#works) |
| FIND | Search | [Library](library.md#search) |
| REC | Records | [Records and copies](records-and-copies.md#records) |
| CPY | Copies | [Records and copies](records-and-copies.md#copies) |
| MTC | Matching | [Records and copies](records-and-copies.md#matching) |
| INC | Incoming | [Records and copies](records-and-copies.md#incoming) |
| TRL | Tracklists | [Records and copies](records-and-copies.md#tracklists) |
| WRT | Writing into files | [Records and copies](records-and-copies.md#writing-into-files) |
| ART | Artists | [Artists and labels](artists-and-labels.md#artists) |
| CRD | Credits | [Artists and labels](artists-and-labels.md#credits) |
| APG | Artist pages | [Artists and labels](artists-and-labels.md#artist-pages) |
| LBL | Labels | [Artists and labels](artists-and-labels.md#labels) |
| CRT | Crates | [Crates and playlists](crates-and-playlists.md#crates) |
| PLS | Playlists | [Crates and playlists](crates-and-playlists.md#playlists) |
| WNT | Want | [Requests and fetching](requests.md#want) |
| SRC | Every outside source | [Outside sources](outside-sources.md#every-source) |
| MB | MusicBrainz | [Outside sources](outside-sources.md#musicbrainz) |
| DSC | Discogs | [Outside sources](outside-sources.md#discogs) |
| BC | Bandcamp | [Outside sources](outside-sources.md#bandcamp) |
| YT | YouTube | [Outside sources](outside-sources.md#youtube) |
| AID | AcoustID | [Outside sources](outside-sources.md#acoustid) |
| SPOT | Spotify | [Outside sources](outside-sources.md#spotify) |
| LFM | Last.fm and ListenBrainz | [Outside sources](outside-sources.md#lastfm-and-listenbrainz) |
| WD | Wikidata | [Outside sources](outside-sources.md#wikidata) |
| APP | The page and the apps | [Apps and devices](apps.md#rules) |
| TX | Interface text | [Interface text](interface-text.md) |
