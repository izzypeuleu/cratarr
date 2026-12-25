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

## 0.19.6 (2026-12-17)

### Playing

- **A Play makes a new queue:** Play and Shuffle start a new queue, and a New queue toast's Undo takes the old one up
  again. Tracks you added by hand are kept or cleared as a sheet asks (Keep, Clear, "Always do this", also in Settings'
  Player part); where no sheet can show (a car, the lock screen, Home Assistant) they are kept. A row's tap still plays
  the track now and leaves the queue as it was.
- **Every radio replaces the queue** and keeps to its artist, label or crate for as long as it runs, with the same short
  Undo (#7).
- **Choosing This device while it drives a player that plays asks:** "Move music" brings the music here, as before;
  "Decouple music" only takes this device's controls back and leaves that player playing.
- **A track this device cannot play is skipped** with a line naming it, instead of a silent, stuck player.
- **The sleep timer's "End of track"** fires only when a track ends by itself; Next, Previous or a new play keeps the
  timer, which then pauses at the end of the track playing.
- **Radio's tracks are no longer lost** when the playing track's details arrive first.
- **Previous and Next on the mini player:** two rows in Settings › Layout, off until switched on; the swipe stays.

### Cards and the panel

- **The cover has five zones** (its corners and its middle, which draws a larger button) for Play and the heart; a card
  not edited keeps Play upper right and the heart lower left (#9).
- **The card's heart is the icon set's heart:** on the cover a green circle like Play's, in the rows the accent's heart.
- **Chips after the artist** each have " · " before them, and **library dots after the artist** show, with room from the
  name (#9).
- **A full panel has Close** beside Back and Home: it closes every level and leaves the page as it was (#8).
- **A deleted playlist leaves every level of the panel,** as a deleted crate does.
- **A library switched off** reaches an open crate preview and search at once.
- **Crates alike is quick again:** each account's crates are read once and kept until the crates or the library change
  (#5).

### Errors and the log

- **A failure says what failed** in plain words, never a bare status such as "Server returned 500".
- **Every error a page or the app shows is in Cratarr's log,** a request the page gave up on too (#6).
- **The guest page** never shows an answer for words since changed.

### The app (Android)

- **Stay ready comes back after a restart** on Android 15, and **its notification is quiet:** least importance, no dot
  on the icon.
- **Kept items sync from the background** again; a pass that ends is logged.
- **A play from the page starts at the track tapped,** and no longer ends the app when the list it plays is shorter.
- **The queue keeps at most 500 played tracks** behind the playing one, so Repeat all and Autoplay no longer grow it for
  days.
- **Volume keys step a driven player** once per press, also in a quick burst.
- **A play counted while scrobbles go out** no longer waits for them.

### The desktop app

- **A closed window goes to the tray only where one shows;** where none does (GNOME as Debian ships it) the app ends.
- **Every page the app shows keeps to Cratarr's address,** a popup's too; other links open in the computer's browser.
- **The media controls** are given the position only when it changes, so Linux desktops no longer hear four seeks a
  second.

### Files and the server

- **Every change to library files takes the one turn,** and a track's Add, a cover run and "Before adding"'s cover are
  kept as runs with an Undo that puts back only what they wrote. "Before adding"'s cover is kept in Cratarr's store, and
  no file of the copy changes.
- **A data file that cannot be read is set aside,** never written over (the conversion queue's too).
- **A failed library build is built again** at the next check, and one that cannot follow its marks compares every row.
- **Each account's time of day** goes by its own page's clock.
- **Plays, stars and bookmarks follow a song to its new id.**
- **A heart from a player** reaches a favourites crate at once, and **ListenBrainz and Last.fm** switch and disconnect
  from Settings again.
- **Soulseek's folders** are named by the library's naming rules, and **a fetch recognizes a file** on another recording
  of the same release group.
- **The health check** dials the address the server is bound to.

## 0.19.7 (2026-12-19)

### Playing

- **Tapping a track already in the queue plays it there:** the queue moves to it, and tracks you added by hand stay.
  **A track already played starts again as a new entry**, so the queue's past only grows.
- **A Bandcamp record's sheet has Shuffle, Play next and Add to queue,** as its card menu has.
- **The app (Android): a player silenced by another app** (a voice input, for one) shows paused, and one Play plays it
  again.

### The Library

- **The artist page lists and plays every record of the artist,** whatever the libraries' switch says (as New for you
  does).
- **Files with no album or no artist named** are gathered by their folder, so untagged folders no longer run together as
  one "[Unknown Album]"; a record's disc folders stay one record.
- **A Bandcamp album link pasted in search** opens its view.

### Requests

- **Soulseek's sheet no longer fails** when a folder set aside twice was listed twice; it is one entry, with both
  fetches' reasons.

### The desktop app

- **Started again with --player,** the app comes to the front with the full player open over the page.

## 0.19.8 (2026-12-20)

### The Library

- **Search's records come in Best match order while you type,** a record whose name matches the words better first.
- **An artist named in sort form** ("Hawk and a Hacksaw, A") is one artist with the plain name, which is the one shown.
- **A record with no source at all says "No source"**, where it used to say a MusicBrainz id was missing.

### Crates

- **A crate can hold records or tracks by their title:** a title condition, typed and on its own row, read alike on the
  server and on a device's own library.

### Requests

- **The Requests page counts every request,** no longer stopping at 200, and older ones come in as you scroll.

### Records

- **A record's header runs its words around its profile** on a wide panel, then the whole width below it.

### The server

- **Jobs waiting for memory take their turns by one rule,** so checks no longer wait behind one crate-facts build after
  another (issue #12).

## 0.19.9 (2026-12-20)

### Playing

- **A record you don't have plays the tracks its Bandcamp page has,** each row the page's preview; a row the page
  doesn't have stays unplayable.
- **Space types a space in every field,** a name you write in place too, instead of pausing the music.
- **A tap on a row in a full queue plays the track you tapped,** not a moment of another.
- **A page playing music takes a new Cratarr between tracks,** where it kept the old one until it stopped.
- **The playing dots step four times a second,** the same look without keeping the graphics busy every frame.

### The Library

- **An artist field that gives one name two ways shows the plain one** on its songs and its record ("A Hawk and a
  Hacksaw" beside "hawk and a hacksaw, a"), and **a name in sort form alone shows turned round:** "Beatles, The" as
  "The Beatles".
- **An artist every track spells another way is the album's one artist:** "YĪN YĪN" on the tracks and "Yin Yin" on the
  album are one chip.
- **"and" between two artists prints as "&"** everywhere a credit is shown.
- **A sidebar section can stay open** while you pick its links: "Keep the sidebar section open" in Settings → Layout,
  off by default. Thanks to izzypeuleu (PR #13).

### Requests

- **A request says what fetches it,** Lidarr or Soulseek ("Soulseek searches for it" for a Discogs-only Want), or in one
  line why nothing does; Hand over again shows only then.
- **Ask Lidarr again** hands a Want Lidarr didn't take back to it, Soulseek's search left as it is.
- **A Want Lidarr was away for is asked again** once it answers, at the next round.
- **A Want that arrived short says "Arrived short: 9 of 10 tracks",** and **Accept** takes it as delivered, with Undo: for its
  asker, or anyone who answers requests.
- **A download placed for a record with no files is that record's copy,** its missing or extra tracks shown on it, and
  one placed as another edition of it joins it at the next start, its plays and favourites with it.

### Records

- **A record's artist chip names the artist it opens.**
- **A record's genre rows below a short profile run the panel's whole width.**
- **A classical record's card says its artist, then its performers,** never the performers in the artist's place.
- **A record you don't have never flashes "Missing file"** on its rows while it opens.
- **A track row names its artists only where they are others** than the record's.
- **A section says "none" once a source answered with nothing,** and a source that answered quiets no other's failure;
  Discogs' "none" as a catalogue number is no number.

### Crates

- **A title condition is found however it is written:** "record titles starting with …", "whose title", a bare "starts
  with", quotes or none.
- **Two saves of a crate at once both keep,** the later one after the first, and a crate whose name ends in a space no
  longer reads as refused.
- **A row with a long artist line keeps its pane's width,** the line cut short with an ellipsis.

### Health and records

- **Health lists the Wants that arrived short,** each with its Accept.
- **Health counts the Wants Lidarr refused,** with the newest reason, and **the Wants nothing fetches,** each saying why.
- **A record found by a name search confirms itself** when its tracklist matches your files in Music or your own music,
  for Discogs and MusicBrainz alike, and goes back to a guess if the files stop matching. A copy waiting in Incoming
  doesn't count yet. **"That's it" is yours,** and nothing undoes it.

### Settings

- **Cratarr says when it can't write in a library:** what needs to write there isn't offered, a write the disk refuses
  says "Cratarr can't write in {library}" and is not offered again, and Settings shows which library is read-only.
- **Users moves someone's music only where both libraries allow it,** and says how many records can't be moved.
- **A copy into your own music** says when Cratarr can't write there, and why.

### The app (Android)

- **A play scrobbles only past the services' floor:** a track over 30 seconds, heard for half its length or 4 minutes.
  Cratarr's own history still keeps every play.

### The server

- **Your favourites crate fills in by itself** once your music server answers with your favourites, with no reload.
- **Subsonic apps show a playlist's tracks where they are now,** so a Replace that moved a file plays at once.
- **The MCP has a `requests` tool:** your account's requests, each one's state, what fetches it, and whether Accept is
  open.
- **Soulseek's file check no longer holds up the folder pass,** which could stand still for half an hour.

## 0.19.10 (2026-12-24)

### Playing

- **A seek inside an MP3 on the iPhone plays from the place you asked,** where it went silent or on to the next track
  (pull request #15).
- **A track's Favourite comes back by itself** after Cratarr was out of reach for a moment; until then the menu keeps it
  in its place, disabled.

### The Library

- **A placeholder date is no year:** "0001" or "0000" in a file's tags no longer gives a folder, a playlist's row or an
  Incoming card a year. A real old one, such as an opera's 1870, stays.
- **A playlist's row shows its record's year,** the one the record's own page shows.
- **A label you put Out stays Out,** also after its last record left and its music came back.
- **A discography stops asking MusicBrainz for artists it can't know,** those another source named, so the others are read
  sooner (pull request #16).

### Crates

- **A favourite counts for its own account's crates alone.** Where a media server keeps one user's favourites, another
  account's crates see a new one within a minute.

### Your files

- **A tag Cratarr writes reaches the disk before it takes the track's place,** so a power cut leaves the old file or the
  new one. The file keeps its owner where Cratarr may set it, and a write that fails leaves no copy behind.

### The server

- **Less memory after new music:** the library, the crates' facts and the radio are built from fewer copies of the same
  tags. In our test of a busy server the peak went from about 650 MB to about 550.
