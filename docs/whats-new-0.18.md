# What's new in 0.18

Since 0.17.0-p1. The data model: the server split into small crates by domain
([0106](decisions/0106-the-server-crate-split.md)), and records, tracks, playlists, crates, artists and labels each one
object whose rules decide what anyone may do and what the page shows ([0104](decisions/0104-the-domain-core.md)). Credits,
genres, pictures and versions are facts with sources, none ranked above another
([0105](decisions/0105-no-source-ranks-above-another.md), [0107](decisions/0107-pictures-are-facts-with-one-picker.md)).
Every outside lookup is a job, and reads never wait on writes. Then the patch releases 0.18.1 to 0.18.9, below.

**At the first start** 0.18's step moves 0.17's data into its new places, once: the playlists' sync rows by id, the
stored filters, artists kept by id, the artists' lists into their own store, and the visuals' analysis detail into a file
of its own (`signals.sqlite`). Keep a copy of the data folder from before the upgrade: going back to 0.17 means restoring
it.

## Records, artists and labels

- **Each record, artist and label is one thing with one id,** and its menu offers only what you may do with it. No
  menu offers an action that is then refused.
- **A record's artists by hand:** Split into artists and Change artist on each main artist, and Reset artists on a credit
  set by hand. The record's sheet shows the server's own offers.
- **An artist's picture** is one picture on every surface, kept on the artist's id, never replaced by a stale one.
- **An artist's relations** are read once, kept by source on ids, and shown to every account.
- **A label's sheet** offers what you may do: add its records to a playlist, favorite it, a radio within the label, or
  put it out everywhere, with Undo. A label put out leaves out its records on a device as on the server.
- **An artist kept by its name** is kept by the id Cratarr found for it, its files staying where they are.

## Sources as equals

- **The hand, then the files, then the services as equals:** no outside source's answer wins by its order
  ([0105](decisions/0105-no-source-ranks-above-another.md)). Where sources disagree, each version names its sources.
- **What waits shows, not only what runs:** Activity lists the reads waiting their turn, and a record's sheet and its
  References show its own pending reads.
- **An artist or label list says when its read ends,** found nothing or failed, so nothing waits on a poll.

## Playing

- **Radio and Autoplay say when they find nothing,** and why: "Radio found nothing like this track", or in red, "Radio
  can't choose offline on this device". Once, and in the log.
- **Radio asks again** for a track whose answer came late, and for every track of a new queue.
- **Levelling is one rule** for the page and the app: a track's level is set at its start and held to its end, with one
  number shown. A level that could not be read is asked again at the next start.

## Requests and Health

- **No approval step:** a Want goes ahead, and Discover's request row says "On its way".
- **Settings › Connections** shows each service's state in one word, the same word Health uses.
- **A record's issues** are decided in one place, so Health, the record and its rows say the same.
- **Each library keeps the path the page opened it with,** and the page's own errors reach the server's log.

## Speed

- **The server stays responsive at its memory limit:** reads go through readers and never wait on a write, one
  whole-library build runs at a time, and big answers are compressed.
- **A crate's rows say "preparing"** while they are worked out, instead of making the page wait. The same crate is worked
  out once, however many ask for it at the same time.

## 0.18.1 (2026-12-02)

- **No stall when many pages ask for missing albums at once:** the list is made one at a time, and once after a start.
  A page asking meanwhile gets the list kept before.

## 0.18.2 (2026-12-02)

- **Discover's Bandcamp look takes MusicBrainz's link alone,** never a search by name. What Discover's search kept before
  is no longer read.

## 0.18.3 (2026-12-02)

- **An artist's records not had and Discover's missing list** show the server's names, and a row that no record holds
  still opens.

## 0.18.4 (2026-12-02)

- **A record's page opens it:** viewing it starts its due reads, a library album's Discogs link among them.
- **A file's genres are split** by its library's encoding wherever they are read: an album's, a track's sheet, the tempo
  analysis. A record's About shows its Genres and Styles as its header does.
- **A page's request marks never wait on Lidarr.**
- **The crates' facts build** waits at most 15 minutes for room, then goes once it fits.
- **A cover's image is new with each address,** so a changed cover shows at once.

## 0.18.5 (2026-12-02)

- **One spelling per style:** "Drum n Bass" is "Drum & Bass", and lowercase words are capitalized, on every page.
- **A crate shown as records** is grouped on the server, paged by record and counted whole.
- **A record not in the library can't be edited:** no Split, Change or Reset of its artists.

## 0.18.6 (2026-12-02)

- **Files read again:** an MP3 with padding after its tag is read as 0.17 read it, and the files that failed are read
  again at the next start, only they.
- **The record types' menu** groups its types by layer, its Records row says All, and while several types are ticked a
  tap takes one in or out with the menu staying open.
- **The Filter sheet** shows the last conditions at once while they are counted again.
- **A sidebar section** opens only on a tap of its name, and folds after a pick or a tap elsewhere.

## 0.18.7 (2026-12-03)

- **A classical movement is named by its work** everywhere it plays, is queued, scrobbled or listed by an app
  ([0110](decisions/0110-linked-by-id-is-named-by-it.md)).
- **A classical record is found by its performer,** in search and in an artist shelf's filter.
- **Credits by id,** never by the credit's line of text.
- **Last.fm without Pro** stops gracefully, and ListenBrainz takes its place for Discover, listeners and loved tracks.
- **One rule for lossless,** and one wording on every line that shows quality.

## 0.18.8 (2026-12-03)

- **Kodi keeps playing:** a signed link carries its signature in its path, as Kodi drops a link's query, and Kodi's
  playlist is signed anew when Cratarr reconnects ([0043](decisions/0043-sign-in-everywhere.md), amended).
- **Only a folder inside the one fetched is a disc folder,** so a Soulseek batch folder named like a disc is no disc.
- **An album built again after a restart** keeps its artists' ids, and a cover's Undo after a restart works.

## 0.18.9

- **A source's pause holds every AcoustID check:** a single track's fetch and the bulk queue wait too.
- **An arrival's search refused during MusicBrainz's pause** is asked again after it, not at the next restart.
- **The signed links' secret is never replaced** when reading it fails, so links keep working.
- **Play On's warning no longer logs Home Assistant's webhook address.**
- **A comma in a credit takes no space before it:** "Rowan Fell, Oda Brenn".
