# What's new in 0.19

Since 0.18.12. The foundation: the server's code reshaped so that each part owns its own data and every route has one
typed contract, from which the page's client is generated. Most of 0.19 changes nothing you see; what it does change is
below.

**At the first start** 0.19's step moves 0.18's data into its new places, once. Keep a copy of the data folder from before
the upgrade: going back to 0.18 means restoring it.

## The Library

- **The types picker shows what it leaves out:** a type left out (a long-press, or a right-click or Ctrl-click with a
  mouse; or a "Type is not" row in the filter) is struck through, and the picker's label says so: "Records excluding
  classical", shortened to fit.
- **The Library keeps its type** when a panel closes.
- **One year per record:** the original one, the earliest of the files' and the release group's first release. The
  edition's year is in the record's details.
- **Genres and styles come from one store,** so every surface shows the same words; a list field's values (genres, moods,
  styles, artists) are split by their library's own encoding, never shown as one joined chip.

## Health and records

- **A record whose last track is gone retires with it,** wherever that track went.
- **Health's Missing no longer lists empty leftovers** with no title, artist, album or file.
- **An arrival's refusal goes when its record leaves Incoming.**

## Settings

- **Basic or Advanced** opens a sheet saying what each shows; the button is lit while on Advanced.
- **The top bar is one glass on every page,** its buttons in one order, and a Settings part on a phone shows its crumb.

## The server

- **Lower memory:** the filter's builds are bounded per account, a newer one cancelling the older.
- **Kodi's renewal** signs a link the server still admits.
- **Cratarr's own background work** is no longer read as everyone's: what it does on an account's behalf is that account's.

## 0.19.1 (2026-12-09)

**At the first start** about 3,400 files whose tags name an artist twice are read again in the background, a hundred at a
time, and artists that were split by a spelling are joined (each a change in the journal you can undo).

- **One band, one artist:** a file's main tag counts first, so a second tag's spelling no longer makes a second artist; names
  that differ only by accents, case or punctuation in one credit are one artist.
- **Artists perhaps one** in Health: names that may be one artist, each with Keep (join them) or Keep apart.
- **An artist's MusicBrainz id** stands only beside its own name: a joint credit or a compilation no longer lends it to a
  member.
- **A rock record is not classical:** the Classical page follows the genres the record shows.
- **An artist's discography** shows one card for the versions of one title, kind and date.
- **A record's tracks by disc,** and a vinyl record's sides ("Disc 1 · Side A").
- **Delete and Undo show at once.**
- **Global search** works the same from every page.
- **Basic or Advanced** is kept per device, for the page and the panel apart.
- **The player's full screen** is its own: leaving it puts back what was there.
- **A track's cover** answers as its record's at any size.
- **An artist's real name** is hidden when it only lists the members.
- **The desktop app** finds its server again.
- **Soulseek:** a release split into discs fetches each disc to its own folder, and a track's length is judged by one rule.
- **Soulseek's queue moves on:** a record waiting for its list to be chosen is set aside as "choose a list" (in Requests
  and Health), and a record whose copy is partly there no longer leads every round.
- **The MCP tools** see the libraries the key's account has switched on.
- **Dependencies with known security advisories** updated (zip, SQLite, the beat model's runtime, the FLAC encoder).

## 0.19.2 (2026-12-10)

- **Each list in a panel has its own Filter:** a label's records had and not had, an artist's records and those they
  appear on, a crate's and a playlist's tracks. It works on that list, offers only the conditions its records can answer,
  and is forgotten when the panel closes (Back brings it back). A record's panel has none.
- **A record you don't have** answers a Filter from its own facts: its year, type, label and artists.
- **A label's and an artist's records not had** are read on Cratarr's own library, whichever server you look from.
- **A loader draws only where it can be seen:** a long crate's foot, out of sight under its first page, no longer moves
  for as long as its panel is open (about half a core); it moves only while more of the crate is read.
- **A crate searched or filtered reads on** while its foot stays in view, until the view fills or the crate ends: it no
  longer stops after its first page.
- **A crate deleted** right after its save closes every view of it: Back never reopens its empty builder.
- **A record's view with no record** is never opened.
- **A Kodi left on an expired link** is stopped within a minute, its playlist kept, and Health names it: it no longer asks
  for the link all night.
- **The desktop app:** hidden to the tray (or minimized, on Linux), its page draws nothing (less CPU and heat), and a
  start from rest or a handover still sounds on time; its setup connects to every current server again; it runs on
  Electron 45.7.0.

## 0.19.3 (2026-12-11)

A security release.

- **A key of an account that is gone** lets no one in.
- **Only an administrator's key** reaches the MCP health tool, and only an administrator starts a library scan.
- **A change asked from another site's page** is refused.
- **The app trusts its home address** only once that address proves it is this Cratarr, by signing a challenge; the
  proof answers on the home network only.
- **Tracking switched off on another device** stops this device's scrobbles too.
- **One listen ListenBrainz refuses** no longer drops the batch it came in.
- **A track from a server** shows its cover where it's published, without a sign-in.

## 0.19.4 (2026-12-11)

- **Listeners are named by their source:** a record's and Discover's listener counts now say whose they are
  ("on ListenBrainz").
- **Discover's New artists** holds only artists you don't have yet.
- **A Discover card opens its record**, also when it has no Bandcamp preview, and **one album shows as one card**.
- **A panel beneath a covering player** is no longer drawn, so its buttons don't show through, and its ✕ is never a dead one.
- **A Bandcamp album's artist** is found on MusicBrainz by its link, else its name. Its chip opens who was found, a
  candidate you pick is kept, and the artist's About says how Bandcamp found them, in a few words.
- **A Bandcamp album's Want and Requested** are one state in every view, and every open page hears when your requests or
  a Bandcamp lookup change.
- **Artists listed in one tag** are read as separate people: a role tag's "A/B", an ID3v2.3 list joined by "/", and "|".
- **Every sheet's head copies its item**, the same way everywhere.
- **The globe is a step of the history** (Back closes it), and Home undoes a search.
- **A settings read that failed** recovers as soon as the server answers again.
- **A crate's and the Filter sheet's counts** say what the other conditions leave: each condition's values are counted
  over the tracks or records the rest of the filter holds, its own left out, sorted by that count, so the styles of Hip
  Hop are first when Genre is Hip Hop.

## 0.19.5 (2026-12-12)

- **A stop lets its music go:** after a stop (Away stopping a player, say), a resume, a toggle or the media controls'
  play no longer starts the stopped track again while the page says nothing plays, and the track leaves the system's media
  controls.
- **Closing the full player leaves the record** you opened from a search: the search no longer comes back over it.
