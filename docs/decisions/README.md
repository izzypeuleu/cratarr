# Decisions

Each record here is one decision about Cratarr: what was decided, why, and what follows from it (Status, Date, Context,
Decision, Consequences). A decision that changes later is amended in its own record, below the decision, or superseded
by a later record that says so in its header. A new decision takes the next number (`NNNN-slug.md`) and a line here.

- [0001: Scope and stack for version one](0001-stack-and-scope.md): accepted. Version one lists every playlist with the
  playing track's memberships marked and adds or removes that track; a Rust server with the Svelte page built into it,
  playlists kept in Jellyfin.
- [0002: Playlists are `.m3u` files; Jellyfin supplies what is playing](0002-playlists-are-m3u-files.md): accepted
  (supersedes the playlist handling in 0001). The `.m3u` files beside the music are the truth, read and edited in place
  with a backup; what plays comes from Jellyfin's activity log.
- [0003: Album covers are read from the album folder](0003-album-cover-endpoint.md): accepted. The playing track's cover
  is served from the image file in its album folder, cached by the browser, never from a path in the request.
- [0004: Connection settings can be changed from the page](0004-settings-page.md): accepted; the file format and the
  per-key overrides superseded by 0005. The connection settings are saved from the page into a file in the data folder,
  which wins over the environment, and only after the new connection is checked.
- [0005: Music sources are plugins; libraries are chosen, paths are found](0005-pluggable-sources.md): accepted; library
  roles revised by 0009; amended. Each music server is a source plugin compiled in that declares its own settings form;
  the core owns the playlist files and finds where each source's folders are.
- [0006: Players are their own concept, chosen per browser](0006-players.md): accepted. A player is a concept of its own
  across sources, and each browser chooses the player it follows (or Automatic), with no server-wide default.
- [0007: Playlists are exported on demand, as a download](0007-playlist-export.md): accepted; amended. Ticked playlists
  download as plain `.m3u`, optionally with their tracks, in one folder or combined into one playlist.
- [0008: A local catalogue of the music Cratarr can see](0008-catalogue.md): accepted; extra folders superseded by 0009.
  Cratarr keeps its own SQLite catalogue of every audio file and its tags, read from the disk, with each source's ids
  matched in the background.
- [0009: Uses are set once, on the server's libraries; the folders behind them are found](0009-library-uses.md):
  accepted. Each server library is Music, Incoming or Not used, set in one place; Cratarr finds the mounted folder
  behind it and says when it cannot see one (replacing a default of 0005 and 0008's extra folders).
- [0010: One writable mount; Cratarr tests where it can write](0010-writable-libraries.md): accepted; amended
  2026-10-13. One writable mount holds the music libraries; Cratarr writes only playlists and moved albums in Music and
  its trash and conversions in Incoming, making folders with their parent's permissions.
- [0011: Feature modules around a functional core; ports where things vary; events between
  features](0011-architecture.md): accepted. A modular monolith cut by feature: decisions as pure functions, ports where
  things vary, events and a journal between features.
- [0012: Playlists become the user's own Jellyfin playlists, kept in step with the .m3u files both
  ways](0012-own-jellyfin-playlists.md): accepted; its one switch and the move out of Music replaced by 0014's sync
  links. Each playlist is kept both as an `.m3u` file and as the chosen user's Jellyfin playlist, merged three-way in
  both directions.
- [0013: Keep and Replace: Incoming albums into Music](0013-keep-and-replace.md): accepted. Keep moves a new album from
  Incoming into Music, named by the library's template; Replace puts an upgrade in the place of the album it improves,
  track by track.
- [0014: Sync links: one playlist, the targets it is kept in](0014-sync-links.md): accepted; amended by 0025 and twice
  on 2026-10-15. Every playlist is one `.m3u` file, kept in step with the targets linked to it: a shared copy for
  everyone or an account's own Jellyfin playlist.
- [0015: Playlists by spoken name: Cratarr answers, the assistant plays](0015-playlists-by-spoken-name.md): accepted. A
  voice assistant asks Cratarr for a playlist by its spoken name, matched loosely but never guessed, and plays the
  tracks it gets back itself.
- [0016: Music's layout: one folder per album-artist credit, never a Lidarr root](0016-music-layout.md): accepted. Music
  is nested as album-artist credit, then album, compilations under `Various Artists/`, and is never one of Lidarr's root
  folders.
- [0017: Telling the media server about moved albums, and noticing when it stops
  listening](0017-telling-the-media-server.md): accepted. Moves are announced per album folder and the receiving library
  asked to look at once; a playing album is stopped and resumed around its move; a media server that stopped processing
  changes is noticed.
- [0018: The full-screen player fits itself to every size](0018-responsive-player.md): accepted; amended. The
  full-screen player measures its own controls and gives way in a fixed order, the cover negotiating its size, so it
  fits every screen.
- [0019: What the remote takes from Finamp's player](0019-remote-features-from-finamps-player.md): accepted; amended.
  From Finamp's player the remote takes info chips, a track menu, a queue view and the choice of output, local or
  remote.
- [0020: An album goes into the folder Music already has, whatever its capitals and accents](0020-artist-spelling.md):
  accepted. Keep and Replace follow Music's existing spelling of a folder whose name differs only in capitals and
  accents, so no case twins.
- [0021: Menus are bottom sheets, like Finamp's track menu](0021-menus-are-finamp-style-sheets.md): accepted. Every menu
  is one bottom-sheet component (`MenuSheet`) with the item at its top, modelled on Finamp's track menu.
- [0022: The local player](0022-the-local-player.md): accepted. The browser plays by itself, gapless through one
  continuous MSE stream of the original files, served by Cratarr without transcoding.
- [0023: One panel: the player and playlists](0023-one-panel-player-and-playlists.md): accepted; superseded in part by
  0025; amended. One panel shows the player or an opened playlist, stacked, with the mini-player standing in while the
  player is covered.
- [0024: Crates](0024-crates.md): accepted; amended. A crate is a dynamic playlist, a cross-section of the library
  worked out when looked at; Favourites and Unlisted are always there.
- [0025: The panel: a subject in tabs](0025-the-panel-a-subject-in-tabs.md): accepted; amended. The panel shows a
  subject: the playing track, or a selection of playlists in tabs (Tracks, Info, Export, Repair, Sync); an album or a
  crate too.
- [0026: One undo journal](0026-one-undo-journal.md): accepted. Every change to playlists, crates and Incoming goes
  through one journal and returns an undo token, replacing the older undos.
- [0027: One row in three sizes](0027-one-row-in-three-sizes.md): accepted. One row primitive in three sizes and one
  component per kind of thing, so a playlist, a file or a track looks the same in every list.
- [0028: Collection, and one album list](0028-collection-and-album-lists.md): accepted. A Collection page of the Music
  library's albums beside Incoming, both on one album list in rows or cover tiles.
- [0029: The AGPL licence](0029-agpl-licence.md): accepted; amended. Cratarr is AGPL-3.0-or-later, so GPL-3 and AGPL-3
  code may be used with its notices; the Android app stays GPL-2.0, as the Jellyfin app it came from.
- [0030: Cratarr serves the OpenSubsonic API](0030-cratarr-serves-opensubsonic.md): accepted; amended. Cratarr serves
  OpenSubsonic at `/rest` from a library database built from its catalogue, with code and patterns taken from Navidrome,
  gonic and others under their notices.
- [0031: The Android app and Play On](0031-android-app-and-play-on.md): accepted; amended. Cratarr's Android app, made
  from Jellyfin's, shows the pages in a WebView and plays natively; Play On lets Cratarr and Home Assistant command its
  players.
- [0032: Cratarr is its own source](0032-cratarr-is-its-own-source.md): accepted. A built-in `cratarr` source answers
  from Cratarr's own library, user data and players, so music needs no media server.
- [0033: Cratarr holds the queues](0033-cratarr-holds-the-queues.md): accepted; amended. Cratarr holds every player's
  queue as entries with ids and a version; edits name entries, not places; a player holds its own only while it cannot
  reach Cratarr.
- [0034: One Library page, and moving albums between libraries](0034-one-library-page-and-moves.md): accepted; amended.
  Incoming and Collection become one Library page showing each album's facts; Move to a library replaces Keep, and
  Delete uses each library's own trash.
- [0035: Audio analysis: waveform, tempo and loudness, worked out once on the server](0035-audio-analysis.md): accepted;
  amended. One low-priority background pass decodes each track once for its waveform, tempo and loudness, later its
  beats, bands and the visuals' signals.
- [0036: Radio: the music goes on, from the owner's own library](0036-radio.md): accepted (built 2026-10-16); amended.
  Radio is a setting of the queue that keeps the music going from the owner's library when the queue runs out; Radio and
  Autoplay were later split.
- [0037: Sync play: one queue on several of Cratarr's players at once](0037-sync-play.md): accepted (built over
  Snapcast); amended. A group of players plays one queue in time, its commands the group's, volume each player's own.
- [0038: Kept on this device: playlists, crates, albums and artists that stay in step
  offline](0038-kept-on-this-device.md): accepted; amended. Keep on this device is a switch on a playlist, crate, album
  or artist that the app then follows offline; Download stays in the menu as a snapshot.
- [0039: Cratarr's own sign-in page and sessions](0039-sign-in-page-and-sessions.md): accepted. Cratarr has its own
  sign-in page and per-device sessions, as OWASP advises, in place of HTTP Basic at the proxy; the app keeps no
  password.
- [0040: A directory (LDAP) asked first at sign-in](0040-directory-sign-in.md): accepted. Sign-in asks an LDAP directory
  first, when one is set, and Cratarr's own accounts after; the directory is the operator's to set, read-only in
  Settings.
- [0041: The tempo spread](0041-tempo-spread.md): accepted; amended. A tempo spread, tracks per 5-BPM band from 60 to
  180, shown in a playlist's Info and as the tempo filter's selector.
- [0042: Columns where there is room, and a sidebar that folds](0042-columns-and-a-folding-sidebar.md): accepted. Lists
  show columns in an order of priority as their own width allows, the order the user's; the navigation folds to a strip
  of icons.
- [0043: Sign-in everywhere](0043-sign-in-everywhere.md): accepted; amended. Cratarr requires a sign-in on every
  request, from anywhere: a session, an API key or a signed link, and nothing else.
- [0044: Folders, chosen and shown](0044-folders.md): accepted. Settings › Libraries is one list of chosen folders with
  their use and status; Add folder browses what Cratarr can see, and found folders are only suggested.
- [0045: Diagnostics: what happened, kept by Cratarr itself](0045-diagnostics.md): accepted; amended. Cratarr keeps a
  diagnostics log of its own (connections, refusals, sync play, imports, the app's log), to be read and downloaded.
- [0046: Visuals: each track's own fractal flame, full screen](0046-visuals.md): accepted; amended. A full-screen
  visuals mode in which each track has its own fractal flame driven by the music, grown by many amendments (bands,
  routes, sliders, snapshots, sync groups).
- [0047: Visuals: the flame's light in a fluid](0047-fluid.md): accepted; amended. The flame's light can be carried by a
  fluid the music stirs (stable fluids), from none, as before, to all, on one Fluid setting.
- [0048: Visuals: a complete randomisation, kept watchable](0048-governor.md): accepted. The dice roll a whole recipe
  from a seed, behaviour as well as looks, and measured flashes and motion keep the result watchable.
- [0049: The visuals' beat, downbeat and tempo from a local pulse](0049-pulse.md): accepted, amended 2026-10-19. The
  visuals' beats and downbeats come from Beat This!, run over the library, with the Tempo row faded by the pulse's
  strength meanwhile.
- [0050: Visuals 65: band envelopes, fewer sliders, an effects stage, Facets](0050-effects-stage.md): accepted; amended.
  Visuals 65: band envelopes and Presence, one Quality and one Haze in place of several sliders, a stage of picture
  effects, and Facets.
- [0051: Several users](0051-several-users.md): accepted; amended. Every member of the directory's music group gets an
  account with their own favourites, history, queues and settings; playlists are personal with a share option.
- [0052: Local mode, the device's own music](0052-local-library.md): accepted. The app plays either Cratarr or the
  device's own music from Android's media index, never mixed, each mode with its own queue.
- [0053: Covers inside the files, and next to them](0053-covers-inside-the-files.md): accepted. A cover lives inside
  every track and as an image file beside them; Keep and Replace bring new albums there; a stand-in shows where there is
  none.
- [0054: AudioMuse's analysis, taken in](0054-audiomuse-import.md): accepted. A task on the PC exports AudioMuse's
  energy, key, style, moods and similarity, which Cratarr takes in whole and shows, sorts and filters on.
- [0055: Android Auto, designed and waiting for a car that runs it](0055-android-auto.md): accepted as a design, not
  built. The player service becomes a media library service with four tabs (Crates, Playlists, Favourites, Queues),
  built when a car with Android Auto comes.
- [0056: The visuals as a patch: layers, modules, modulators and cables, morphing all the way](0056-patch.md): accepted;
  amended. The visuals become a patch: layers of modules, modulators cabled to any knob, every change morphed; it
  replaces how 0046's routes and settings are shown and kept.
- [0057: One engine: everything that changes the picture is a module or a cable you can see](0057-one-engine.md):
  accepted. One engine over typed ports: everything that changes the picture is a module, a cable or a macro shown in
  the graph and the rack, the Cratarr look a chain of them.
- [0058: One menu system: every object's menu opened the same way, its entries in the same
  groups](0058-one-menu-system.md): accepted. Every object's menu opens the same way and groups its entries the same
  way; the music app's menus are the reference for the visuals' too.
- [0059: One set of play rules, run where the library and the queue are](0059-one-set-of-play-rules.md): accepted. What
  a play queues, shuffle and the radio's lanes are decided by one pure Rust crate (`cratarr-rules`), run on the server
  and in the page alike.
- [0060: One set of sorts and filters per kind of item](0060-one-set-of-sorts-and-filters.md): accepted; amended. Order
  and direction in the list's bar, the look in View, every filter in the Filter sheet; one name per fact and one set of
  sorts and filters per kind of item.
- [0061: A filter is an unsaved crate on the list in view, any or all of its
  tracks](0061-filters-are-unsaved-crates.md): accepted. A filter is a crate's conditions, unsaved, on the list in view,
  with Any or All for items that hold tracks, remembered like sort.
- [0062: The app owns where its controls point; sounding here means controls
  here](0062-the-app-owns-where-its-controls-point.md): accepted. In the app, only the player service keeps where this
  device's controls point, and whatever starts sounding here brings the controls here.
- [0063: One health report, every domain's checks; the Health page shows it all, System status what matters
  most](0063-one-health-report.md): accepted. Every domain's checks give findings to one health report; the Health page
  shows it all, Home's System status the most important.
- [0064: One listening history: a log of every track heard](0064-one-listening-history.md): accepted; amended. A log of
  every track an account heard, with skips, kept forever and written through one function; the time before it filled
  from ListenBrainz.
- [0065: Insights: Collection · Listening · Map](0065-insights-collection-listening-map.md): accepted; amended
  2026-10-24. Insights in three views named for their question (Collection, Listening, Map); since 0.8 a page of views
  that open in the panel.
- [0066: One palette for both themes: a green, a red and an amber that hold on either
  page](0066-one-palette-for-both-themes.md): accepted. One green, one red (coral) and one amber (honey) for both
  themes, each holding at least 3 : 1 on both pages.
- [0067: One import: what you did elsewhere, from any source, matched once, previewed, undone](0067-one-import.md):
  accepted. One import for listening history, counts, favourites, ratings and playlists from any source, matched once,
  previewed and undoable.
- [0068: One way in for listening: written first, then told](0068-one-way-in-for-listening.md): accepted; amended. Every
  live play goes through `app::listening`: written first in one transaction with an outbox for the scrobbling services,
  then told on one channel.
- [0069: Discover: music outside the library, from what you listen to](0069-discover.md): accepted; amended. A Discover
  page of albums outside the library, from the account's ListenBrainz and Last.fm, each with why it is suggested.
- [0070: Requests: Want for everyone, in a queue Cratarr keeps](0070-requests.md): accepted. Want files a request in a
  queue Cratarr keeps, each with its status; an approved one is handed to a fetcher such as Lidarr.
- [0071: Listening before Want: Bandcamp previews in Cratarr's own player](0071-listening-before-want.md): accepted;
  amended. A Discover suggestion on Bandcamp plays as a preview in Cratarr's own player, found through MusicBrainz or
  Bandcamp's search, never downloaded.
- [0072: One search, structured: the pages', the panel's and the global one](0072-search.md): accepted. One search
  contract for the pages, the panel and the global search: the query read one way everywhere, and deep search within
  sets.
- [0073: Spotify as a Library source: what you keep there, what Cratarr has of it, and asking for the
  rest](0073-spotify-library.md): accepted. Each account's Spotify lists, from its own Spotify app or a data export, are
  kept by Cratarr and marked with what the library has; the rest can be requested, nothing plays on Spotify.
- [0074: Winding: the track heard backwards and forwards at speed, as a tape deck winds](0074-winding.md): accepted.
  Winding is the track's own stream backwards or forwards at speed, rendered by the server, each player adding its vinyl
  ramp; holding Previous or Next winds.
- [0075: One tape engine: a playhead with a signed speed, anything interrupting anything](0075-one-tape-engine.md):
  accepted as the North Star. Each player has one tape engine, a playhead with a signed speed; every control sets a
  target speed, so anything interrupts anything.
- [0076: Global search in three tiers: the library, what is known elsewhere, and
  beyond](0076-search-three-universes.md): accepted. Global search looks in the library, then in what Cratarr knows from
  elsewhere, then in MusicBrainz and Discogs live, each thing once.
- [0077: Macros are the rack's face; the dice play the face](0077-macros-the-racks-face.md): accepted. Every level of a
  rack has a few macros that reach one level down, and the dice roll macros only; supersedes 0057's Track Look.
- [0078: A desktop app: Cratarr's pages in a window of their own, Linux first](0078-a-desktop-app.md): accepted. A thin
  Electron app shows the server's pages in a window of its own, Linux first as a .deb; amended 2026-11-04: it carries
  its own copy of the page, and is built and installed locally, never published.
- [0079: Listening along: following another listener, asking for a track, and a guest
  page](0079-follow-and-queue-requests.md): accepted. One may follow another user's player, opted in, from anywhere,
  kept in step by Cratarr; followers and guests at home ask for tracks the leader accepts or declines.
- [0080: Single-track intake: one track into an album, checked before it goes in](0080-single-track-intake.md):
  accepted; amended 2026-10-30 and 2026-10-31. A track from a Soulseek search or, since 0.9.19, a file in Cratarr's
  slskd folder, gated by a whole decode, the recording's length and AcoustID, then added to the album with Undo; since
  0.13 searched in bulk and approved many at once, nothing taken in without a tick.
- [0081: Release types: MusicBrainz's release group, else the Discogs release that is the album](0081-release-types.md):
  accepted; amended 2026-10-30 and 2026-10-31. What MusicBrainz's release group, else the Discogs release that fits
  the album, says is read by the owner's rule: an album found missing tracks is Incomplete; the name's "EP" or "LP"
  wins; seven tracks or more, or over 45 minutes, an Album; four to six an EP; one to three an EP when long, else a
  Single; a Single said is an EP at most. Various Artists is a Compilation besides.
- [0082: Classical as a kind of record, and a track's Other versions](0082-classical-and-other-versions.md): accepted.
  A record is classical by a genre gate and one confirmation (MusicBrainz works with performers, a composer confirmed
  elsewhere, or a mark); composers by MusicBrainz artist; each record in its primary kind by default; a track's other
  recordings of its work.
- [0083: Excluding an artist: not in this crate, or everywhere](0083-excluding-an-artist.md): accepted;
  amended 2026-10-30. Not in this crate adds "Artist is not" to the crate's own filter (a fixed crate's added
  conditions, per account); Exclude everywhere is one list per account that every pick reads, by any credit, as the
  Artist filter itself now matches; Discover's Not interested stays Discover's.
- [0084: Each user's own music](0084-each-users-own-music.md): accepted as a plan, for 0.13. Music, Lidarr's
  Incoming and each user's own music; wants and uploads go straight into one's own music within a GB allocation
  (shared-block copies free) and a disk floor; every library and Incoming switchable per user; export as a read-only
  network drive of one's own music and favourites (from outside too, per account).
- [0085: Offline first, in five steps](0085-offline-first.md): accepted as a plan, beside 0.11 to 0.14. The apps
  carry their own pages; Downloads an offline shelf; nothing done offline lost; the whole library's index on the
  device; crates and the queue on the device, through the shared Rust core. The merge rules are the owner's to set.
- [0086: Classical's works and movements](0086-classical-works-and-movements.md): accepted, for 0.12. A
  composer's works first, then their records; a work opens its recordings, each playable; an album's movements under
  their work's heading. Works in global search wait for the server's search kind.
- [0087: Offline writes: ids, times and the change log](0087-offline-writes.md): accepted, for 0.12. A change's time
  in `X-Cratarr-At`, favourites and ratings the last change winning; `Idempotency-Key` and play ids kept 30 days; one
  change log per server (`/api/changes`); playlist edits as operations on entry ids, merged as a set, the last move
  winning.
- [0088: One crate, two views; and or or](0088-one-crate-two-views.md): accepted, for 0.13. Every crate opens with a
  Sentence / Conditions switch over the same conditions, names for ids from the server; Sounds like blended or near
  any one seed, genre, style, mood and tag any or all of their values.
- [0089: A record's facts set by hand](0089-facts-set-by-hand.md): accepted, for 0.13. A record's type, secondary
  types, year, genres and classical can be set by hand, household-wide by Music-form id, winning until reset; one call
  for one record or a selection; the classical marks are its `classical`; a file's own words stay in its tags.
- [0090: Cratarr as an MCP server](0090-mcp-server.md): accepted, for 0.13. `/mcp` in the server (the MCP Rust SDK's
  streamable HTTP), for API keys only and read only: search, records with their type and classical and why, one record,
  classical composers and works, the health findings, the account's crates.
- [0091: Scrobbling from the device](0091-scrobbling-from-the-device.md): accepted, for 0.13. Each user's choice:
  from each device (the start: the player that sounds a track tells the services, its sign-ins its own, the server
  holding no keys) or through one Cratarr server (sign in once, other servers' plays handed to it; amended: a
  "This server scrobbles for me" switch per other server); Subsonic apps and Kodi
  follow it; a play told once, by its id.
- [0092: One way to change files](0092-one-way-to-change-files.md): accepted, for 0.13. Every change to the library's
  files is a plan (what changes, why), gated by an administrator's yes (a switch never writes by itself), applied one
  album at a time through the checked copy or all-or-none moves, recorded as one journal entry with one Undo, and told
  in one shape; Health shows each kind of difference in one line with its action. Amends 0089: types into files
  follow Cratarr.
- [0093: Test and development data](0093-test-and-development-data.md): accepted, for 0.13. A fixture library of small
  generated albums made by the server; one end-to-end suite starting the real server on a throwaway copy of it; an
  optional development instance with its own data and music, fenced off from the world. How developers work, and
  where a maintainer tries a preview, are not directed.
- [0094: Taste in sequences and lists](0094-taste-in-sequences-and-lists.md): accepted, for 0.14. One taste per
  account, its source switches on the server and read by every use; taste chosen, never mixed in unseen: Best match on
  every list, Your taste as a radio mode; skips keep tracks away gently; one radio sheet wherever radio starts (where,
  how, whole records); a list's own order named by what it is. Amends 0036 and 0060.
- [0095: One way to say nothing](0095-one-way-to-say-nothing.md): accepted, for 0.14. Every list passes through the
  same states: loading keeps what shows, an error says so with Try again, nothing caused here is the popover on its
  cause with its reasons as chips, nothing truly is plain text in place; reasons are data, the server's where it
  decides them; one component each.
- [0096: Libraries equal; playlists in Cratarr; Incoming a library's setting](0096-libraries-equal.md): accepted, to be
  built in 0.15/0.16. Playlists in Cratarr's database, .m3u an export; any number of main libraries, each with its own
  name, colour, naming and format; Incoming one library per fetcher, its records the only new ones, Keep into a chosen
  main library; Health over every library; each user's own music a main library with an owner. Amends 0009, 0034 and
  0084.
- [0098: Modes per server](0098-modes-per-server.md): accepted, for 0.15. A Jellyfin or a Subsonic server in the app,
  as Local: the app signs in and streams itself, on this device only; added in Settings › This device › Servers; its
  library, search, playlists (edited on that server), Home (its lists) and Radio (its own mix); no crates, Discover,
  Insights or Requests. No second Cratarr server in 0.15.
- [0099: Soulseek in Cratarr](0099-soulseek-in-cratarr.md): accepted, for 0.15; soularr goes, Lidarr stays. Lidarr's
  Wanted searched on a ladder, each folder judged by its release (every track by title and length), fetched only with
  a tick, the next folder when a user fails, every file gated and a folder that fails set aside whole; into its own
  Incoming library (the fetcher "soulseek"), kept on disk.
  Amended 2026-11-03: Lidarr and Soulseek siblings; Soulseek takes only Cratarr's approved Requests.
  Amended 2026-11-19: automatic when certain; nothing uncertain is fetched without a tick.
- [0100: Cratarr's own records, artists and labels](0100-cratarrs-own-records-artists-labels.md): accepted, for 0.16;
  a master record, artist and label, owned or not, each mapped to MusicBrainz, Discogs and Bandcamp, none required;
  the reference that fits counts; artist pages for anyone, label pages with the whole catalogue, search's "beyond"
  opening Cratarr's own pages; Soulseek judged by any reference, never a MusicBrainz id required.
  Amended 2026-11-18: built in 0.17's first preview; merging by `same_listing`, records not had forgotten after six
  quiet months, label pages from MusicBrainz and Discogs, one artist page by id.
- [0101: 0.16 — each user's own music, one track id, and the library on the device](0101-own-music-one-track-id-library-on-the-device.md):
  accepted, for 0.16; libraries in list order, requests through Incoming into one's own music, the catalogue's track id
  served once switched, downloads with a holder per account and caches hidden at sign-out, the whole index with vectors
  and fits offline, Radio's picker in the rules crate; one migration at first start, rehearsed; two previews. Where it
  met 0084, 0085 and 0091, settled by the owner 2026-11-04.
  Amended 2026-11-03: 0102's tape engine joins 0.16 and the rules crate's move.
  Amended 2026-11-18: what 0.17's first preview built: no approval per request, room counted from arrivals, the disk's
  floor, copies (Copy to, a Want's copy, Replace from someone's own music), the backup's list; uploads in its second
  preview.
- [0102: The tape engine on the device](0102-the-tape-engine-on-the-device.md): accepted, for 0.16; every wind's sound
  made where it is heard, from the track decoded in memory (the playing track only), the engine's arithmetic in the
  rules crate (0101); a streamed track's file fetched whole as it starts; the app and the page together; the server's
  wind, rewind and brake streams retired.
- [0103: Cratarr peers](0103-cratarr-peers.md): accepted, step 1 for 0.18; a friend's Cratarr as a library of your own
  server through a peer account and its key, its catalogue mirrored with its analysis, its streams relayed; read-only,
  dimmed while away, your plays and favourites kept by your own ids. Reverses "modes only" for Cratarr peers; Jellyfin
  and Navidrome stay modes. Then playlists, offline, a bounded cache and a record shown once; iroh after a trial.
- [0104: The domain core](0104-the-domain-core.md): accepted, for 0.18; amended. One home per object; the request, the Soulseek
  item and the arrival each move by one pure `next()`; facts keep their sources; one `can()` on the server; one view per
  object with its actions and a version; one sheet per object kind, its state deciding the sections and the opening
  place adding only its context; one command path with one Undo; one identity matcher; live updates per object;
  every outside lookup a job; every error shown is in the log; a pure core.
- [0105: No source ranks above another](0105-no-source-ranks-above-another.md): accepted, 0.17 in part; amended. The counting
  order only says who is asked first; a busy source is passed over, never an answer; disagreeing sources are versions,
  none chosen; the hand, then the files, then the services as equals; Bandcamp only through links, never by a name;
  an artist's name from its own id; Cratarr's own data never depending on tags it wrote.
- [0106: The server crate split](0106-the-server-crate-split.md): accepted, 0.18's first change. Nine crates in a graph
  with no cycles, moves only, each step green with the same test counts; `app` cut by area with the domain core.
- [0107: Pictures are facts, with one picker](0107-pictures-are-facts-with-one-picker.md): accepted, for 0.18. Covers,
  artists' photos and lists' pictures keep every source's candidate; the hand's pick wins, kept by the object's id, with
  one Undo; one picker for every kind.
- [0108: A request loop never reaches the server](0108-a-request-loop-never-reaches-the-server.md): accepted, 0.17.
  One guard holds back a GET sent over 60 times in 10 s, for as long as a loop keeps asking; a page test fails a new
  effect that reads and writes one state; a failure is never read as "nothing".
- [0109: The Bandcamp rule](0109-the-bandcamp-rule.md): accepted, 2026-11-21. Bandcamp is reached only through a link, never by
  its own search; a web search's hit, its tracklist matching, is a link (2026-12-03). Its text lives in 0105's amendment of
  2026-11-27.
- [0110: Linked by id = named by it](0110-linked-by-id-is-named-by-it.md): accepted, 0.18.7. A track, artist or work linked by id
  carries that entity's name in every view (classical: the work; else the recording); 0105 governs descriptions; the hand beats
  both.
- [0111: Each area owns its search](0111-each-area-owns-its-search.md): accepted, its version with navigation's. The page and the panel each own their
  words and scope, one pill per area showing (two on a wide window, one on a phone); global its own layer; long lists filter,
  all else finds and marks ("2 of 7"); nothing to find, global only; each area's words in its own history. Amends 0072.
- [0112: How the runway is planned](0112-how-the-runway-is-planned.md): accepted. Only the current version and the next two
  numbered, each with its file in docs/versions; the runway one line per item; one theme per version; self-contained page or
  app items in point releases; no unplaced bin.
- [0113: Code, then data, then identity](0113-code-then-data-then-identity.md): accepted. 0.19 moves no outside data; 0.20 holds
  derived data as jobs, answers apart from conclusions and state on disk; identity is 0.21.
- [0114: Proof as code](0114-proof-as-code.md): accepted. Invariants into types; one hermetic gate in the repository and smaller
  landings in 0.19; mutation testing and a deterministic clock and scheduler in 0.20.
- [0115: Owners by meaning; every call points down](0115-owners-by-meaning-calls-point-down.md): accepted. A typed handle per
  owner over shared files; open steps and cross-owner writes at the top; an upward call fixed by moving code or claim to its
  meaning's owner, never by who calls it.
- [0116: Discovery looks wider, and ranks on the account's own taste](0116-discovery-looks-wider-and-on-taste.md): accepted.
  A look reads 100 discographies (it was 25); an artist shows at most 5 cards, the others filling the page; each card's score
  moves by the library's own genres (an ordering, never a filter).
