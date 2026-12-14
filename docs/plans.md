# Plans

Big ideas that are not decided and not being built. Each entry gives what it is, why it waits, and the catches known so
far. A plan that is taken up becomes a decision in [decisions](decisions) first, and its entry here points to it.

Most of these wait for the same reason. Cratarr is a **thin client**: the server holds the library, the queues (0033)
and the pages, and the app shows the server's pages, with a native player under them (0031). The app keeps tracks for
offline play (0038), but it only knows what the server tells it. Each plan below asks the phone, or a car, to know
something the server doesn't.

## The runway

What comes next: the one place it is written ([0112](decisions/0112-how-the-runway-is-planned.md) sets how). Only the current
version and the next two carry numbers; each has a file of its own in [versions](versions) holding its detail, and is listed
here one item to a line, with a rough size (S, M, L). After them, themes in rough order, numbered when they move up. A version
has one theme; an item enters it only when it serves that theme. Self-contained page or app items (no server change, nothing
needed from an unreleased version, no other half waiting) ride point releases between versions instead, from the live
release branch (now release/0.18: 0.18.10, 0.18.11), each landed on trunk too. 0.19's page items broke this rule and
stay there, built already (the owner, 2026-12-07); a new item is checked against it as it is placed. The why lives in
[decisions](decisions) and the scenarios; what each release changed is in its What's new; history is in git.

**Shipped:** 0.18.0 to 0.18.9 ([versions/0.18](versions/0.18.md)); production runs 0.18.9.

### Now: 0.19, the foundation: the code's shape ([versions/0.19](versions/0.19.md))

Theme: the code reshaped with no change of behaviour and no outside data moved, then exactly the changes listed
([0113](decisions/0113-code-then-data-then-identity.md): code, then data, then identity).

- First half: crates side by side, id types, the typed contract, the outside sources' interface, reads and writes by type,
  requests apart from jobs, the account by name, one owner per table (SE2's first part, code only: every table claimed and its
  writes marked; each owner's code moved into its own crate goes to 0.20, the owner 2026-12-05) (SCENARIOS-S3). L, under way.
- One rule per shown fact: the original year, genres and styles from the words store, a track's place. M.
- 0.19's changes, server: Cratarr's own work never read as everyone (A3, A4); trackless tracks retired; list values split by
  their library's encoding; "analyse again"; BC-7, SRC-5; the outside sources' paces brought to current practice (SCENARIOS-S3
  PC1-PC4); What's New answered; Incoming's refusal row; orphans out of Missing;
  a record retires with its last track; Basic/Advanced kept; Kodi's renewal; the queue's rules (Add to queue at the end, Play
  is play now). M.
- 0.19's changes, production's memory: filter builds bounded per account; the unnamed ~300 MB found and kept out. M.
- 0.19's changes, page: Settings' bar on a phone, one glass on the right, no empty glass on the left, the crumb; one way to
  match words; global kept, a result already showing, a deep find opening whole; the pill in the page's column, what is in
  front takes the touch, the artist facts' gutter; the Library's types picker (APP-1); the backdrop photo held from step to
  step; the player and docked Visuals over the panel, not in its place (both could ride a point release). S each, most landing.
- One table for every order and column; every type the server sends generated (a ratchet);
  the crates' dependency gate on Rust 1.100; complexity scored per function and ratcheted at 15 (0.19's changes, the owner
  2026-12-06). M.
- Proof as code ([0114](decisions/0114-proof-as-code.md)): one gate in the repository, hermetic, red runs in it; landings a
  scenario set or a slice at a time. M.
- After 0.19 ships: AudioMuse installed again, its import keeping each track's analysis (no feature of 0.19's).

### Next: 0.20, data and state: one owner, one home on disk ([versions/0.20](versions/0.20.md))

Theme: what is kept, kept once, by its one owner, on one migration framework; no behaviour change beyond the listed.

- Derived library data built by jobs, kept in tables with what it was built from; the served index (library.sqlite) the first,
  its copied columns joined or stamped; the device and own index, insights, Home, the crates' selections, then radio and
  similarity onto it (0.19's second half until 2026-12-04; the owner 2026-12-05). Among the first, the reads a request
  makes over the whole catalogue (file facts, holdings, known issues: each over a second with the catalogue held, on
  production 2026-12-06, every other request waiting behind it; the owner, 2026-12-06). L.
- Answers apart from conclusions: what each outside service said in `outside`'s tables under its own ids, Cratarr's
  conclusions in their domain crates, mixed tables split, each owner's code moved into its crate below the store with the
  tables it touches, and every file opened through one checked path, so a raw connection's reads and open-time writes are
  checked too (0.19 declares them; SE2's second part, migration parts M2 and M5; the moves from 0.19, the owner 2026-12-05,
  the raw connections 2026-12-06). L.
- The code moved to its owners by meaning ([0115](decisions/0115-owners-by-meaning-calls-point-down.md)): a typed handle per
  owner, the moves it lists, `import_choices` and `refusals` split by owner; typed tables, the page's typed keys; the page's
  lib by owner, as the server; a flat crate graph, its levels ratcheted down; one decode per file for all background hearing, then the library hearing what it holds,
  flaws in Health, and Find a better copy for a record (moved from 0.19, the owner 2026-12-07). L.
- A crate's panel as the Library: a crate's records in the Library's orders, columns and table (moved from 0.19, the owner
  2026-12-07). M.
- Proof as code, its second part ([0114](decisions/0114-proof-as-code.md)): mutation testing on the pure core; a deterministic
  clock and scheduler for jobs, builds and the engine. M.

- No process-wide globals; one migration framework per store; running state into SQLite; a consistency check in Health. L.
- Accounts apart from the Subsonic adapter: one-way hashes, OpenSubsonic API keys. M.
- Decisions into the pure core; old request columns dropped. M.
- Whole-stack health: `/api/health` failing when a part Cratarr needs is broken. S.
- Identifiers and stored names in American spelling, renamed by an upgrade step on this version's framework, in the same parts as SE2's;
  the served index's `artists` renamed (`artist_index`), so no table name means two things (the owner 2026-12-05); the saved
  column orders' keys with them, the one table's `saved_as` renamed in the same step (0.19's one table). M.

### Then: 0.21, identity ([versions/0.21](versions/0.21.md))

Theme: who and what each thing is, by id.

- A tracklist paired with a record's files by one rule, matching a daily job; tracks numbered by it (RM, TRL-4, TRL-5). L.
- A record with no tracklist naming every source and its next ask (TRL-6). S.
- Records, artists and labels by id: credits by id, one album with its versions, one thing is one thing, the identity rules
  checked daily in Health (CRD-1, RM.5, RM.7, RM.2, REC-9, REC-10, MTC-7, ART-1, ART-2, LBL-1). L.
- A credit read from the files as one credit (Trance Frendz, Ireti). M.
- A label's page as the Library answers (LBL-2): a label filter list with its Type axis, the Library's fields on the rows
  had, the rows not had sorting last. M.
- The card editor's server chips (APP-2's second half): a record's label on the Library's rows; Debug's sources and links,
  catalogue state, how its credit was set, pending jobs. S.
- Not decided (to weigh with the owner): the bare records' fingerprinting job; a player by id; an artist's picture picked
  ([0107](decisions/0107-pictures-are-facts-with-one-picker.md)); matching's leftovers.

### For a point release (from release/0.18)

Cut only on the owner's word, every ready item at once ([0112](decisions/0112-how-the-runway-is-planned.md)'s amendment).
After 0.18.11 and until 0.19's staging day, a point release only for a regression (the owner, 2026-12-07: the lanes prove
0.19 meanwhile). A lane with nothing
from the current version takes the next item here as spare work, written on trunk, red first; the version's work comes
first whenever it arrives (the owner, 2026-12-04).

**0.18.11** (assembled 2026-12-07, its gate run again): a play that does not start, a source's hold in plain words, a record
placed but not yet read, and several records as one (listed below until it ships); with them, 0.18.12's six small fixes
(the crate item, Soulseek's last whys, "Shared", new music read first, a record not had answers "none", the relation
chips), so one gate proves them all (the owner, 2026-12-07); the rest marked 0.18.12 below stays 0.18.12's. **0.18.12** (the point-release lane): the crate item, an artist's relations as chips that open,
Soulseek's last whys, "Shared", Find more in global search, announcements on the page, the card editor, one offline mode,
new music read first and a record not had answers "none": every item on the list (the owner, 2026-12-07), each marked below. 0.18.10
shipped Soulseek's set-asides (SKR1-3), a record's Bandcamp page through its release group, and the bulk intake's first copy.

- **0.18.12** (the owner, 2026-12-07). Announcements on the page's player (the owner, 2026-12-04, fast-tracked: Home Assistant cannot announce on the desktop
  app): the page plays an announce clip over its ducked music on an element of its own (not through the tape engine's
  graph) and reports it as the app does; cratarr-ha offers announcing for browser players too. The server already sends it.
  S.
- **0.18.12** (the owner, 2026-12-07: the whole list). The View sheet's card editor (APP-2): Basic and Advanced, the live card with its drop targets, the tray, cards per layout
  with Reset, every chip the Library's rows carry today; on svelte-dnd-action (the owner's go, 2026-12-04). M.
- **0.18.12** (the owner, 2026-12-07: the whole list). One offline mode and one way of waiting (from testing 0.16): Home and Playlists answer from the device already; first
  checked on a device for what is left (one loader with one line saying what it waits for; every page answering from the
  device where it can, one line where it cannot). S.
- **0.18.12** (the owner, 2026-12-07). Find more music folded into global search (the owner, 2026-12-04): Beyond's heading shows it whole in place, as every
  group's does (0076), more as it scrolls; with nothing found in Cratarr, Beyond first and no button; the Find page and
  `#/find` gone. S.
- **0.18.12** (the owner, 2026-12-07, a screenshot of Mantaray's page: "the artist names that have their own pages
  clickable, like Susumu Yokota"). An artist's Members, In and "Also as" from its relations (REL.2, REL.3, REL.6's page half;
  "Also as" the owner's of 2026-12-04, Luke Vibert's page): its members, the groups it is in, MusicBrainz's performance names
  and Discogs' aliases, as the server already sends them (`relations`, each resolved to an artist here where one is it), every
  row by one rule, each a chip that opens: the artist here by its id; one not here by its MusicBrainz id through the open
  related artists use (an administrator's, else by name, Z8); one Discogs alone names, by name. Today the three rows are
  Discogs' facts, names only, opening nothing. An artist chip is bright when its artist has records in the library and dimmed
  only when it has none yet (the owner, 2026-12-07), nothing else dimming it: today a former member or group is dimmed; a
  former one is struck through instead (the owner, 2026-12-07), its brightness still by its records. The server says it: each related artist here carries whether it has
  records (`had`). Reds first: a page test over an artist whose member is here with records, one here without, one not here. S.

- **0.18.12** (the owner, 2026-12-07: a regression since an earlier 0.18 point release). A crate edited, made and
  deleted as the page means (found on the owner's tablet, 2026-12-06; also on trunk): an edited
  crate saved again (0.18's server asks the rev its editor read, which 0.18's page never sends: trunk's 4a2f6c0eb, and the
  crate head's change carrying its rev too, so the words typed in a crate's sentence are kept); the builder shown at all (every
  start, New crate, Start a crate from it, the filter's crate, Grab a crate, and words typed in a crate's sentence, keeps a
  draft with no libraries left out, and the editor's `bind:off={undefined}` throws before it shows, since the 0.18 point
  release that added a crate's libraries: a draft's libraries made required by type); Delete asking first and closing
  every view of the crate after, as a playlist's does (today the menu deletes at once and the edit bar's trash arms, and both
  leave the panel on "That crate is gone."); and a view's error never kills the panel (each panel view in an error boundary that
  shows the error and logs it: on the tablet one such throw left every crate opened after it on its loading mark, gray).
  Reds first: one browser test grabbing, saving, typing in the sentence, saving, deleting, then opening a new crate. With it
  (the owner, 2026-12-07, split from 0.19's crate panel): the page's list of crates reads its own writes (a save, a rename, a
  delete puts its result in at once) and the newest answer wins (on 2026-12-06 a 5.3 s list answer landed after the save's
  own and the new crate showed its id, with no Edit); a crate the page cannot place shows no id. Reds first: a slow list
  after a save, a list answered by the device after a save. S.

- A play that does not start says so (found on the owner's tablet away from home, 2026-12-06; the owner put it here the same
  day): in the app, with the server answering in 1 to 8 seconds, records spun and stopped with no word on the screen and no
  failed play, stream or file request on the server (only the record page's own reads were refused), so the play stopped on
  the device. Scenarios SCENARIOS-PF. Every way a play can fail to start (its record or tracks refused, the stream not reached or timing out, the player's
  own error) shows one line saying it could not start and why, and is logged with the record and its reason (every error a
  person sees is in the log, 2026-11-22), on the app and the page alike. A red first; on release/0.18 and trunk. S.
- A source's hold in plain words (the owner, 2026-12-06, a screenshot: slskd restarted on its own bug, slskd/slskd#1891, and a
  record's Soulseek line showed reqwest's whole chain, its URL and "os error 111", with "again within the hour" for a
  5-minute wait): a hold says its source's name and the kind of trouble ("Soulseek could not be reached"), the chain only in
  the log line it already has; a wait under an hour counts minutes ("again in 5 minutes"). One rule for every source's
  hold. On release/0.18 and trunk. S. With it (the owner, 2026-12-07): a failure's shown why by the same rule (no chain on
  the page, the log keeps it), and the page says Soulseek everywhere it names the source ("Soulseek is switched off",
  Health's and Settings' label); only Settings' address field says it is slskd's address.
- A record placed but not yet read says so (the owner, 2026-12-06 23:38, Prism's Fallen Angel: placed in Incoming at 23:33,
  its files read only at ~23:55 behind the crate facts job): a tracklist version's line names its sources ("11 tracks ·
  MusicBrainz", "11 tracks · Discogs": the record had both lists, equal in count, and the page dropped the sources the view
  sends; the owner 2026-12-07, two named lines, none chosen for them), and it says that it is in Incoming, being read, never "Not in your library" with the waiting clock while its files are there. S.
- **0.18.12** (the owner, 2026-12-07). Soulseek's last whys by 0.18.11's rule (found handing 0.18.11 back, 2026-12-07): a
  set-aside file's why and a search listing's whys, the two Soulseek places 0.18.11's brief did not name, say the source and
  the kind of trouble as every other shown why does (one rule, `turn::said`'s), the chain only in the log. A red first: each
  with a reqwest error beneath, its shown words without the chain; on release/0.18 and trunk. S.
- **0.18.12** (the owner, 2026-12-07). "Shared", never "household", on the page (the owner, 2026-12-06): "Shared tags" for the tags' source, "Main library: the
  music everyone here shares" in Settings' Libraries, "the shared tags" in a file's words. A page test pinning the three
  first; on release/0.18 and trunk. The stored WordSource value `household` is renamed with 0.20's stored names. S.
- **0.18.12** (the owner, 2026-12-07: the whole list). New music is read first (the owner, 2026-12-07: Prism's Fallen Angel, placed at 23:33, in the library at 23:44).
  Production's log, read the same night, corrected the first reading (a wait behind the crate facts job: that job's wait
  holds no turn, and blocked nothing): Soulseek's placing never wakes the folder pass (`soulseek.rs`'s "placed in Incoming"
  calls no `catalogue.poke()`, where a fetched track, Incoming's moves and its replaces do), so its folders wait for the 5-minute timer, and
  the pass logs no start, end or length, so the rest of the 11 minutes cannot be split. So: a placing wakes the pass, as
  every arrival does (red first); the pass logs each round (start, length, folders and files read) at info.
  The crate facts job's 15 minutes is no build (it builds in 6 s): it is the memory gate's whole wait, every time ([0.19](versions/0.19.md)'s memory item). On release/0.18 and trunk (moved from 0.19, the owner 2026-12-07).
- **0.18.12** (the owner, 2026-12-07: the whole list). A record not had answers "none", not an error (the owner, 2026-12-06, from 0.18.10's log: 25 record pages opened, each
  refused in the background, nothing shown): its resume point is `{"track": null}`, not "no such album" (404); its own
  list's filter is the empty list, not "The server could not read this album." (409). A record had whose tracks will not
  read logs a warning with the record's id and the cause (today a debug line production drops). Red first. On release/0.18 and trunk (moved from 0.19, the owner 2026-12-07).
- An artist's entity counts by the viewer's switched-on libraries (found proving 0.18.11's relation chips, 2026-12-07): the
  entity route (`artist_entity`) gets no `without`, as the lists' requests do, so its own count and each related artist's
  `had` count every library; a related artist whose records sit only in a library the viewer switched off shows bright,
  and its page lists nothing. The entity GET carries `without` as the lists do, and one count per folder serves both
  (the libraries switched-on rule: every count). Red first: a related artist with records only in a switched-off library
  reads had: false. S.
- Several records as one (found on the owner's tablet, 2026-12-06; the owner put it here the same day): with several cards
  ticked in the Library, the selection's menu offers every move one record's menu offers (Move to Music and the rest), from
  the server's answer for them (RS15: today several take theirs from the list's own fields, which the Records list does not
  carry, so no move shows); and closing the menu keeps the selection, which only Clear, or an action done to them, ends.
  Reds first: a browser test ticking records of the Records list, finding Move to Music, closing the menu with them still
  ticked; on release/0.18 and trunk. S.

### Later, in rough order (numbered when they move up)

- **Kodi on Cratarr's stream** (the owner, 2026-12-04): a lone Kodi announces Home Assistant's speech with the music ducked
  by it. A stock Kodi 21 applies one master volume to every stream and lets nothing outside reach the music's own
  (xbmc Omega: ActiveAE.cpp's Deamplify, PAPlayer::SetVolume empty), so Cratarr's server mixes music and speech (Android's
  Mixer, on the server) and the Kodi plays one continuous stream from it. First a test on the box: which Kodi player takes
  a live stream, its delay, what it shows. Server-side. L.
- **Navigation and motion:** how areas open, move and step back, designed once. Each area owns its search
  ([0111](decisions/0111-each-area-owns-its-search.md)); one change, one movement: whatever a tap changes moves together on
  one clock and curve, every change of place at once (the page's edge glides with the panel, replacing lib/panelMotion's
  "narrows or widens at once"), likely on the browser's View Transitions, reduced motion instant; the Android app's
  navigation with it, predictive back included. Page and app only.
- **Discover and Want:** Fresh and Discover's reasons; Want whatever the version; Bandcamp and YouTube links; Uploads; other
  versions not in the library, shown with Discover (their detail in [versions/0.21](versions/0.21.md) until numbered).
- **Interface text:** message catalogs for the page, the app and the desktop app (a missing message failing the build), the
  server sending message keys and values, never worded text; no second language yet (detail in
  [versions/0.20](versions/0.20.md) until numbered).
- **Classical by its works:** an artist page's sections by role, a composer's page, a work its own panel, a track's composer
  its linked work's (WRK-1 to WRK-6, WD-1, MB-3, APG-1 to APG-6, CRD-2, CRD-3); versions matched by title and composer where
  MusicBrainz has no work.
- **The tape engine on every device** ([0075](decisions/0075-one-tape-engine.md),
  [0102](decisions/0102-the-tape-engine-on-the-device.md)): its start on its own branch, a native switch per device.
- **Your own files.** Files only (Cratarr reading nothing but the files), the library's sound check, the app's rules moves
  with one device session, and the artist page's relation sections (a person's groups, a group's members, credits).
  *Proposed, not decided:* one player machine for the page and the app, a refactor with today's behaviour pinned.
- **Home Assistant for any account, and the player's objects.** Any account connects its own Home Assistant, several
  people per Home Assistant; the Play On target, the queue and Ask as objects, one player model; "Playing from" following the
  playing track's lane (Play inserting and keeping the queue, and Add to queue at the end, came in 0.19).
- **0.18's polish and outside services.** What 0.18 left: Soulseek's Cancel and "Take it anyway", the gate's runs as
  jobs, the rest of the credits and covers; Soulseek's search ladder, the update notice, AcoustID voting, Discogs' videos.
  And the labels' outside half (D2: a label's Bandcamp account and albums, search's Labels from the sources, Discover's
  "an artist you have"), rebuilt from SCENARIOS-DC3's LBA, SLB and LIB and their reds on D2's own branch, its unfinished green
  kept there as a reference only (the owner 2026-12-01).
- **Cratarr across devices and machines.** Cratarr peers ([0103](decisions/0103-cratarr-peers.md)), pairing by QR code,
  the MCP server ([0090](decisions/0090-mcp-server.md)), worker processes on other machines; downloads wholly the device's own, so
  another server's behave as Cratarr's.
- **Writing to files.** Writeback of what Cratarr knows into the files, and new outside sources behind 0.19's interface.
  Its comparison of a file's words with Cratarr's splits by the library's encoding, not `flat`'s ";" alone (the owner 2026-12-02:
  "Dub, Reggae" would read as differing from Dub and Reggae).
- **Audiobooks.**

## Soulseek in Cratarr, not through Lidarr (explored 2026-10-31)

The owner: "I want to explore whether it's time we left SoulSeek in the hands of Cratarr altogether instead of using
Lidarr. But I'm not sure about this." Decided 2026-11-02: the first way below, *Cratarr does Soulseek, Lidarr stays*,
in 0.15. Only the bulk intake of missing
tracks below is being built (the owner, 2026-10-31: "Bulk search, you approve").

**What happens now.** Lidarr keeps the wanted list (its monitored artists and albums, Cratarr's Requests among them)
and grabs through qBittorrent and, via soularr, through slskd. soularr picks a whole folder from one Soulseek user by
its name and hands it to Lidarr, which imports what lands, unchecked. Its 72 hours to 2026-10-31: about 40 albums
imported; 34 albums failed outright after retries (half of them Brahms: "Ein deutsches Requiem op. 45" and "A German
Requiem" are one work under many names), 6,869 enqueues and 945 folder looks refused by users gone or unwilling, 109
downloads broken off. Cratarr's own Requests did fine: all 82 approved arrived, within six days.

**What Cratarr would do instead.** Search by MusicBrainz release, recording by recording, as single-track intake
(0080) does now: a folder chosen because its files are the release's tracks (title and length), not because its name
looks right; every file gated (decoded whole, the recording's length, AcoustID at 0.9); into Incoming (0034), where
the owner keeps it, never straight into Music. The administrator approves what is fetched, many at once (the bulk
intake below), so March 2026's unattended batches cannot happen again.

**Two ways.**

- *Cratarr does Soulseek, Lidarr stays.* soularr goes. Cratarr takes Lidarr's wanted albums (Lidarr's API) and its own
  Requests, and fetches them from Soulseek its way. Lidarr keeps watching artists for new releases and grabbing
  torrents. The smaller step, and the same engine as the bulk intake of missing tracks.
- *Cratarr replaces Lidarr.* Cratarr also watches artists (MusicBrainz's new releases) and grabs torrents. Lidarr and
  soularr go. Several versions of work; Lidarr does those two things well.

**Catches.**

- Soulseek manners: one search at a time, paced; never a chat room (the owner's rule); slskd's own limits (its 409s
  when searches pile up).
- AcoustID's rate (three lookups a second) paces the gate on a big batch.
- Lidarr's own folder (`lidarr-music`, 813 albums) is not in Health's checks or the missing-tracks pass, which look
  at Music only; if Cratarr fetches, where its albums land decides what Health sees.
- Found while looking: Cratarr's analysis says "no sound" for Roll the Dice (2010), whose MP3s play fine (−15 dB);
  the decoder gets no frames from them (a large cover in the tag, perhaps). To be fixed on its own.

**Next after 0.13 (the owner, 2026-11-01: "Yes this comes next, first we move to release").** Searching Soulseek
needs no MusicBrainz; judging what was found does: a reference says which tracks and lengths the release has.

- *Three references, in turn:* MusicBrainz, then Discogs (its track lists, not only its genres), then Bandcamp (an
  album page's own track list and lengths, as Cratarr already reads it for playing, 0071; strong for independent,
  electronic and digital-only releases). One that agrees on the track count and each length is the target. Bandcamp
  is found through its search box's answers only, so a match counts only where the tracks agree; Cratarr keeps its
  own link to the page.
- *Checked without a reference:* each file decoded whole, lossless where it says so, no clicks or clipping; track
  numbers without gaps or doubles; one album, album artist and year in every file; the folder's name as the tags
  say; every track from one Soulseek user's folder (a mix was March 2026's mark); AcoustID per track (the right
  recording under its title); already in the library or not.
- *The hand check, where no reference agrees:* one intake card per arrival on the review sheet's pattern (0092):
  cover, where it came from, format, the tracks with their lengths, each check green, amber or red with its one
  sentence, and per track a small waveform and play buttons for its start, middle and end (seconds per album, not
  a whole listen). Keep, Replace or Delete; nothing moves or is written before that yes. All green with AcoustID
  agreeing: offered with Keep ticked; amber or red: left open with its reason. A record checked by hand is its own
  reference for its type and year after.
- *One Health item for the references of every indexer* (the owner, 2026-11-01): "References", across MusicBrainz,
  Discogs, Bandcamp and AcoustID, never one item a source. Its entries: a record no reference agrees with (its
  type, year and completeness rest on its files alone; paste a link, or "checked by hand", the record then its own
  reference); references that disagree (track count, lengths, year side by side; the owner picks the one that
  counts); a reference found by guessing (Bandcamp's search box, MusicBrainz without an id in the files), shown
  once to confirm. Open, a record shows a row a source, agreeing, missing or differing, and what each says. What
  would change the files goes through the review sheet (0092).
- *CLAP, maybe, never with certainty* (the owner, 2026-11-01: "possibly but not with any certainty"): not a reference
  (it knows a sound, not a track list), at most an amber hint where AcoustID knows nothing: a track that sounds
  unlike its album, a "Classical" that sounds like house. Never red, never blocking; only if AcoustID turns out to
  miss too much. AudioMuse runs after import, so in Health, not on the intake card.
- Mockups of the intake card first, then the server's checks and references.
- *All of it in 0.14* (the owner, 2026-11-02): Discogs' and Bandcamp's track lists and lengths as references, not only
  MusicBrainz's; a record checked by hand its own reference for its type and year; references that disagree side by
  side, and one found by guessing confirmed once; where a record came from for Lidarr and Bandcamp too.

**From SoulSync and DroppedNeedle (reviewed 2026-11-02).** The owner's rule:
0.14 stays light, only truly helpful bug fixes; the rest into 0.15 or 0.16, 0.17 only for a very good reason. Never
anything in without the owner's tick (0080); never a chat room.

- *0.14: nothing.* gapfill's two bugs are not Cratarr's: a refused enqueue fails the item at once (slskd's status, its
  failures, no batch: `slskd::fetch`), and a transfer slskd dropped fails it at the next read, every 2 s (the batch
  gone or empty is an error in `track_fetch::follow`), not after the 45 minutes. What gapfill guards, Cratarr's add
  already does: never overwriting (a file there already refuses), decoding whole, the length measured on the file
  against the recording's, AcoustID, copied in under a hidden name then renamed (no move across filesystems half
  done), a replaced track to the trash first and an Undo.
- *0.15, with the bulk intake (0096: a library's fetcher is a setting):* on to the next candidate when a peer refuses,
  errs or keeps it queued too long (its own queued limit, now one 30 minutes); a read of slskd that fails once is not
  the end of a fetch (today it refuses it and leaves slskd's download running, its file in slskd's folder); the
  intake's state on disk (in memory today: a restart forgets it); the peers that failed remembered per record; a
  ladder of searches (record and year, the title stripped, the main artist only, wildcards for artists Soulseek's
  server filters, none twice); a ladder of retries for missing tracks (none after 0 or 1 failures, 4 hours after 2, a
  day after 3, a week after 4 and more; never given up; Search now overrides; a time that cannot be read counts as
  due); each file set aside with why.
- *0.16, with each user's own music (0084):* the intake per library, each user's own and their room. Maybe a whole
  track's spectrum beside the 16 kHz gate (SoulSync's own detector is too crude to copy).
- *Not planned:* other sources (Usenet, streaming).
- To read again when building: DroppedNeedle's thin slskd client (429: one search or enqueue at a time; a circuit
  breaker; a test that keeps Soulseek's protocol out of the app) and SoulSync's retry backoff and quarantine (a JSON
  note beside each set-aside file).

## External library

Taken up for 0.12 as modes per server (the runway above). What follows is the plan as it stood. A friend's Cratarr is
the exception since 2026-11-04: a library of your own server, shape A below ([0103](decisions/0103-cratarr-peers.md)).

Another music server's library played in Cratarr's app directly: an OpenSubsonic server, a Jellyfin, through the same
kind of adapters Cratarr's own sources use (0005).

- Waits for: the thin-client model. Today another server's music reaches the app only through Cratarr's server, as one
  of its sources.
- Catches:
  - The app would need its own adapters, its own sign-in for each server, and a library view that isn't a server page.
  - Queues, Play On and the history are held by Cratarr's server (0033). A track that only the phone can reach can't be
    handed over to another player, and its plays are not counted where the rest are.
  - Crates, playlists and analysis (0024, 0002, 0035) work on what the server catalogues. An external track would have
    no tempo, loudness or waveform unless the phone analysed it.
- What is new about it (2026-10-28): Cratarr's server already reads Jellyfin and Subsonic sources (0005, 0032), but
  those name files Cratarr sees on its own disks. An external library is music Cratarr cannot see as files, such as a
  friend's Navidrome, or one's own Jellyfin in another house.
- Two shapes (the owner, 2026-10-28: "just exploring for now", nothing chosen):
  - **A. Through Cratarr's server.** The other server is a remote source. The server reads its catalogue through its
    API and relays its streams (Subsonic `stream`, Jellyfin's universal audio). Everything that needs the server keeps
    working: mixed queues, Play On, Home Assistant, the history and scrobbles, crates over its tags, downloads, Radio
    and Autoplay. Waveforms, tempo and loudness could come from streaming each track once (opt-in, it costs bandwidth).
    The cost is two trips for the music (the other server to the NAS, then to the device), which matters on mobile data
    away from home. It keeps the thin-client model ("server first").
  - **B. In the app directly** (the plan as first written). The app has its own adapters and a sign-in per server,
    in a mode of its own, as local mode (0052) is. It works where only the phone reaches that server. It loses what
    local mode loses: Play On handover, Cratarr's history, crates, analysis, Home Assistant. It also needs library
    views that are not the server's pages.
- Settled (the owner, 2026-10-28): "because of our heavy feature set, we will offer extra servers only as modes". No
  combined library across servers, ever: each extra server is a mode of its own.
- The owner's lean before that (the same day, after "what fundamentally blocks one combined library?"): **different modes**, each
  server its own mode beside Cratarr's and Local, never mixed. That avoids matching one album across servers, mixing
  each server's user data, and queues holding tracks the next player cannot reach. Still open: whether a mode goes
  through Cratarr's server (shape A, with its queues, Play On, history and Home Assistant) or only through the app
  (shape B).
- Many servers, each its own mode (the owner, 2026-10-28): "possibly 2 Cratarr servers, 1 Jellyfin and also 1 local
  (never more than 1 local)", each separate.
  - The app holds the list, with a sign-in per server, and the mode switcher shows it (as Cratarr / Local now):
    in that example four entries, switched between as the two are now.
  - A Cratarr server's mode is that server's own pages, with its queues, Play On, history and Home Assistant. Each is
    its own origin, so their kept copies and storage never mix.
  - One queue per mode, and one mode sounds at a time: switching pauses the other, as Local does. Downloads are kept
    per server.
  - Catches:
    - A Jellyfin has no Cratarr pages. Its mode needs the app's own copy of the page with an adapter (shape B), which
      also lets the app work with no Cratarr server at all.
    - Two Cratarr servers may run different versions: the app's bridge must hold with either.
    - Settings split: the device's own (output, Start and stop, the tape, levelling) shared; Home, appearance per
      server.
    - The app is a Play On player on each Cratarr server: a play started from one switches to its mode.
    - Android Auto browses the current mode, or offers the modes as top folders.
    - The installed PWA stays one server's: it cannot switch origins or read the device's files.
- Open either way:
  - Whose favourites and plays they are: Cratarr's user data, the other server's stars mirrored (as Jellyfin's), or
    both.
  - Playlists are `.m3u` files of paths: an external track needs an entry form of its own.
  - Tags: only what the other server's API gives (genres, year, sometimes BPM).

### All servers in one library, on the device (explored 2026-10-31)

The owner, 2026-10-31, on the settled "modes only": the point of a merged library is one person with several unrelated
servers (a friend's Navidrome, one's own Jellyfin elsewhere, a Cratarr), merged on their own device, where no one
server can reach the others. Not decided; written down as the step after modes.

- How: the app signs in to each server and keeps each library's index on the device (a Cratarr server's by its change
  log, 0085's third step; a Jellyfin's or a Subsonic server's by their APIs). "All servers" is one more mode, the union
  of the modes' indexes, each record marked with its server's dot. Search, the filter and crates run on the device
  over it (the shared Rust core, the matcher); the queue is the device's (0085's fourth step); each track streams from
  its own server, and what is done to it (a favourite, a rating, a play, a playlist edit) goes back to its server.
- Graceful degradation (the owner's rule: nothing shown that cannot be consumed, nothing offered that cannot be
  upheld): each track carries what its server can do; its menu offers that, and a selection across servers what all
  of them can.
- What a track from another server goes without:
  - handing over: Play On, groups, Home Assistant, a server's queue for Android Auto hold only a Cratarr server's own
    tracks; a queue that mixes servers plays on this device, and offers no Play On;
  - the sound: Sounds like, Radio, Autoplay, the similar lists, AudioMuse's facts and the tempo; crates on those match
    only analysed tracks. Within its own server, that server's mix can stand in (Subsonic's similar songs, Jellyfin's
    Instant Mix), never across servers;
  - waveforms, snippets and the tape's own view until it has played here (the device can draw them as it plays);
  - one history: each play goes to its own server, so Cratarr's Insights, its week and its graves see Cratarr's tracks;
  - playlists across servers: no server holds one, so those are the device's alone;
  - one copy: an album on two servers shows twice, folded into one where both give its MusicBrainz release;
  - the library's care: Health, Discover, Requests, release types, Classical and its works, the Edit sheet.
- Only in the apps (Android, desktop): a browser page holds one origin's sign-in.
- It ends the thin client in that mode: the app answers the page's library itself, from its indexes.
- Order: modes per server first (each needs its adapter, its sign-in and its index on the device); then All servers
  as a view over them, after the device index and beside the queue moving to the device.

**Scrobbling from the device** (the owner, 2026-10-31: "scrobbling should indeed move to the device! This also makes
more sense privacy wise"): the device that plays a track tells ListenBrainz and Last.fm itself, its own queue of them
kept while offline (Last.fm takes them up to 14 days late, ListenBrainz any time). So it works the same for every
server's tracks, and the server never sends anyone's listening out nor holds the services' keys. Today the server
does it (0068's outbox, Connections). Settled the same day (the owner, question set), for 0.13 with modes:
- Each user's choice: **from each device** (the start) or **through the server**, to sign in to a service once and
  have it everywhere. Through the server, the devices hand it their plays of every server's tracks (the track's
  artist, title, album and when), which it scrobbles as now.
- Subsonic apps and Kodi, which play from Cratarr without Cratarr's app, follow the user's choice: through the server,
  it scrobbles them as now; from each device, the server holds no keys, and those apps scrobble themselves.
- Catches: from each device, a sign-in to each service on each one; a play told once, by the player that sounded it (a
  group's leader, not its followers); the switch between the two neither losing a play nor telling one twice.

## Local library

The phone's own music files, played in Cratarr's app beside the server's.

- Taken up (2026-10-19) as [0052](decisions/0052-local-library.md): a local mode of the app, never mixed with Cratarr's
  music. What follows is the plan as it stood.

- Waits for: the thin-client model, as above.
- Catches:
  - Reading the phone's files needs Android's media permission and an index of its own on the phone.
  - The same split as the external library: queues, Play On, history and crates live on the server, the files on the
    phone. Mixing both in one queue means a queue the server can't fully play elsewhere.
  - Not the same as kept tracks (0038): those are the server's tracks copied to the phone, and stay the server's.

## CarPlay

Cratarr's player in the car, on an iPhone.

- Waits for: an app on iOS. Cratarr has an Android app only (0031).
- Catches:
  - CarPlay shows an audio app through Apple's own list and now-playing templates, not a web page. The thin client's
    pages can't be its face in the car: the browsing would be native.
  - An audio app on CarPlay needs Apple's CarPlay entitlement for it, asked for and granted per app.
  - Android Auto, the counterpart on Android, was taken out of the app with the rest of Jellyfin's extras (0031).
    It is designed again and waits for a car or head unit that runs it (0055: the owner's tabs, voice and start; the
    car's JVC unit does not), and would come before iOS: Android Auto browses through a media library service
    (Media3), the kind of service the app's player already runs in.

## A chosen output while following a group

This device's chosen output (0033, amended 2026-10-19) applies when it plays alone or leads a group, not when it follows
one: then Snapcast's own player makes the sound, and the Snapdroid build Cratarr ships (v0.29.0.2) opens its Oboe stream
without a device. The owner (2026-10-19): "for later, if ever".

- What it would take, as looked at then:
  - The change is small: snapcast's `client/player/oboe_player.cpp` (v0.29.0) builds its stream with no `setDeviceId`;
    passing the `--soundcard` option's index there (and the app giving it the chosen output's id, restarting the player
    when the choice changes, as it does for a group change) is about ten lines.
  - The work is building snapclient ourselves instead of taking Snapdroid's: its build is Gradle with CMake 3.22.1 and
    NDK 27.2, snapcast as a submodule, and eight prebuilt dependency AARs from badaix/snapcast-deps v0.29.0 (boost,
    flac, oboe, ogg, opus, soxr, tremor, vorbis). Building arm64-v8a only would do for the tablet and the phone.
- Catches: GPL-3.0, so the patch stays in the repo with the source offer; our own build to keep up with Snapcast (or the
  patch offered upstream); a test by ear on a device following a group.

## One similarity for playlists and crates

Radio, Autoplay and "more like this" each found similar music their own way from a playlist, a crate or a track
(0036's profile: shared playlists, artists, genres, tags, era and AudioMuse's sound, 0054). The owner (2026-10-23): "we
should consolidate playlist and crate similarity into a unified module or path later on. We'll handle this after all
AudioMuse analysis is done."

- Done in 74.x (2026-10-23): one path, `similarity` (signals, rarity, middle and spread, the listener's Similar by),
  for the radio, Sounds like (a track's, an album's, your week's), and the similar albums, playlists and crates at a
  list's foot; the radio and the crates read a track from the same facts (`crates::Facts::like`).
- Left, and no longer waiting: AudioMuse's analysis of the whole library (with CLAP) finished on 2026-10-29 and is in
  Cratarr (31,687 tracks): weighing the signals (all equal now, or the listener's order), CLAP text search (the owner:
  "Yes, later", a design talk first), steering the radio by mood and energy, the closeness graph last.
- Seen so far: a crate's Start radio seeds from 300 of its tracks (drawn by the server since 73.2) and leaves the seed
  out; a broad crate (Unlisted, 16,000 tracks) makes a blurry profile. Play as radio (only the crate's tracks) is a
  different path again.

## AudioMuse-AI inside Cratarr, for bigger servers

AudioMuse-AI's analysis (0054) comes from separate software: its own containers and Postgres on a stronger computer,
its results handed over as a file. The owner (2026-10-24): having Beat This! and AudioMuse "opt in integrated would be
nice though for people running bigger servers". Beat This! has that now (`CRATARR_BEAT_THIS=on`, 0049's amendment of
2026-10-24). AudioMuse-AI is a larger step.

- What it would take: its models (MusiCNN for style and the sounds-like vector, CLAP for moods) run by the server
  itself, through tract or an ONNX runtime as Beat This! is, a file at a time behind the analysis' single turn, and
  only when asked for (an environment setting, off by default).
- Why it waits: CLAP alone needs far more memory and time per track than the NAS can give (a 768 MB server already
  could not hold Beat This!'s 650 MB); the models' licences and sizes have to be checked; the separate route works.
- The catch: the results must match the separate route's, so a library analysed one way and new music the other way
  stay comparable.

## Home offline, and Home in local mode

Home's sections are the server's (the owner, 2026-10-24: chosen there under one set of rules, no album without a cover,
no artist without a biography). Two cases are left without one, and the owner accepts the experience differing where
the limits are real, as long as it degrades gracefully:

- **Offline, with a server:** the app keeps the last Home it was given and shows it without a connection, what is not
  on the device marked and not playable. One implementation, the server's; the device only remembers.
- **Local mode (0052):** a different library, the phone's own, which the server never sees, so nothing it said
  applies. A smaller Home of its own, worked out on the device from what the device knows: the newest by date added,
  what was played here, favourites. The moment, Grave digging, Sounds like your week and Artists to explore need the
  analysis, the listening history or biographies, which only the server has: left out. In Settings › Home they show
  unavailable there, not switched off (the owner, 2026-10-24): greyed, "Needs your server", not to be switched on in
  local mode, and the account's own choice for them kept, so with the server again Home is as it was chosen.

## Requests: Want for everyone, in a queue (0.9)

Discover's Want sends an album to Lidarr (0069). The owner (2026-10-24): for someone not an administrator it should not
reach Lidarr directly, but go into a queue "the way Seer works"; to come in 0.9. Until then Want is an administrator's
(the server refuses anyone else's), shown unavailable to others.

Overseerr's and Jellyseerr's model (MIT; their code is TypeScript for films and series through Radarr and Sonarr, so
the design is taken, not the code, and they are credited): permissions per account (Request, Auto-approve, Manage
requests); a request's own status (pending, approved, declined with a reason) beside the album's (requested, being
fetched, partly there, in the library), which the requester sees on the album; the administrators' queue (approve,
decline, many at once), "3 requests waiting" in Health; limits per account if wanted (so many a week).

The owner, the same day, for 0.9 too: "surface the monitor of Lidarr in Cratarr to see what is currently being
monitored". Lidarr keeps the monitored albums it has not found yet (its Wanted, `/api/v1/wanted/missing`) and what it
is fetching now (`/api/v1/queue`): shown in Cratarr beside the requests ("Lidarr is looking for these"), each with how
far it is, so the queue and Lidarr's own watch read as one.

What Lidarr is for Cratarr (the owner, 2026-10-24): an acquisition engine, a want list on MusicBrainz plus a
search-and-import pipeline that drops albums into Incoming; Cratarr is already the curator around it (the library,
Incoming's Keep, Delete and Replace, upgrades, covers, Discover deciding what is wanted). Music also comes from other
sources than Soulseek, so Lidarr stays. The owner liked the intermediate step: in 0.9 **Cratarr keeps the want list and
each request's status itself, and Lidarr is one way of carrying a request out**, behind an interface another could take
(slskd directly, say) without the requests, their queue or their statuses changing.

## Listening before Want: Bandcamp

The owner, 2026-10-24, after first deciding against it and then reading GitHub's rules (no rule against software
using another service's public pages; Bandcamp's streams carry no copy protection; NewPipe, Bandcamp support
included, has long been on GitHub): "I do want to include this. Most definitely." A Discover suggestion on Bandcamp
plays as a preview in Cratarr's own player, never counted as plays nor scrobbled: each album page lists its tracks'
streams (NewPipeExtractor's Bandcamp part, GPL-3.0-or-later, ported to the server with its notice; a browser may not
read the pages, the server can). A decision (0071) to be written first.

## Genre territories on Insights' Map

The owner, 2026-10-24, from a ChatGPT conversation they shared: the playlists' map (Insights › Map, decision 0065)
gets genre territories, like a political map. Each genre is an area drawn around the playlists where that genre makes
up much of the music, so islands, holes and enclaves (a pocket of electronic inside rock) come out by themselves. A
mock-up was made (artifact UJ4zeUZEZPw2pcUie2D25B; geometry from scratchpad `territories/geo.py`: each genre's outline
is the 0.5 contour, by marching squares, of a Gaussian field weighted by the genre's share in each playlist, only
playlists with a share of 0.25 or more counting). The owner: "Yes, it looks fine." Built in 0.9.8 (2026-10-26,
lib/territories; the per-playlist `shares`): the Map's points no longer move (the owner: "no node movement, a real
map"; pan and zoom stay), the six genres follow the Map's filters, a legend tap shows one, a tap inside one highlights
its playlists, and the Map fills its page with nothing to scroll.

Decided (the owner, 2026-10-24): a playlist's genres come from its tracks' genre tags (counted per playlist; not
MusicBrainz's genres, not AudioMuse's styles); the territories are a switch on the Map, off until turned on; the top
six genres are drawn, each its own colour (the palette's categorical order), the rest no territory.

## The track map (explored 2026-11-04)

The owner, 2026-11-04, after a screenshot of Kima Hub's vibe map: "I really like this concept." Every track in the
library drawn as a point, close to the tracks it sounds and feels like, so the library can be seen and walked through.
Insights › Map (0065) draws the playlists today, with genre territories (0.9.8); `plans.md`'s "One similarity" entry
already names "the closeness graph" as what is left. Not decided and not being built: each step below becomes a
decision when the owner takes it up. When: first "probably 0.17 work" (the owner, 2026-11-04), then, the same night,
"the least important" of the ideas: 0.17 took others (the runway above), and the map comes later.

**Learned from Kima Hub** (github.com/Chevron7Locked/kima-hub, GPL-3.0, read 2026-11-04;
`backend/src/services/matching/map.ts`, `mapLayout.ts`, `mapCompute.ts`): the map's neighbours are its similar-tracks
formula's own (15 per track), laid out by UMAP in 3-D from a start on the data's main axes with a fixed seed; the
library is laid out once, when its analysis has settled; after that each new track is placed among the others by
umap-learn's transform rule and nothing that has a place moves; a full layout again only when the formula's version
changes. Colour comes from turning the map onto calm–energetic and sad–happy, averaged over each track's 50 nearest.
Its weak spot: it never lays out again for growth, so a library that changes a lot drifts away from its first layout.

### What holds the map together

- **One similarity.** The map's neighbours come from `similarity` (server/src/similarity.rs), the radio's and Sounds
  like's own signals, so tracks drawn together are tracks the radio would play together.
- **A real map** (the owner, 2026-10-26, of the playlists' map: "no node movement, a real map"). Positions are stored
  on the server. Nothing moves except in a redraw the owner asks for, and a redraw is turned to fit the last one, so
  places stay where they were remembered (the "mental map", Misue et al. 1995).
- **The map is for looking, the similarity for choosing.** Distances across a UMAP map are not reliable (Chari &
  Pachter 2023; Distill's "How to Use t-SNE Effectively"): what plays (Song Path, Blend, a region's crate) is chosen by
  the similarity, with the map only saying where to look.
- **The server works it out, the page only draws it** (as Kima, as the playlists' map).

### Steps, each useful on its own

**0. Spike, nothing for the page.** On the dev instance, from production's data (0093):
- The 15 nearest neighbours of each track with a sound vector (AudioMuse's 200 numbers, 0054, plus feel and genres
  as `similarity` weighs them). Time and memory measured on the server (one core, lowest priority) and on a desktop
  beside AudioMuse. Scoring every pair of 30,000 tracks is about 450 million pairs; if it is too slow, an approximate
  index (HNSW, Malkov & Yashunin) or NN-descent (Dong et al. 2011, what umap-learn uses).
- UMAP layouts in 2-D and 3-D, written to a file and drawn as still pictures, with the genre territories over them,
  beside AudioMuse's own map (`app_map.py`) as a baseline. The owner looks at them.
- How stable it is: the same layout with five seeds, and with 2 % of the tracks taken out, each turned onto the first
  (orthogonal Procrustes, Schönemann 1966). Two numbers: how many of each track's 15 neighbours on the map stay the
  same, and how far points move after turning. They decide whether turning is enough or a redraw must start from the
  old places (below).
- The layout code: umap-learn's method (McInnes et al. 2018) step for step, as Kima did in about 600 lines; a Rust
  crate if one is sound and deterministic. Kima's code may be adapted with credit (GPL-3.0 into AGPL-3.0, 0029).

**1. The map, stored.** Server only.
- The catalogue keeps each track's place (x, y, and z if 3-D), whether it was laid out or placed, and the layout it
  belongs to; a layout keeps its version, seed, date, size and colour frame. `MAP_VERSION` is raised when the
  arithmetic changes, as `READER_VERSION` is for tags.
- First layout once the analysis has settled. A new track with a sound vector is placed at once: it starts at the mean
  of its neighbours' places and is settled among them, the others fixed (umap-learn's *Transforming new data*).
- A track with no sound vector yet (new music before AudioMuse's next pass) gets a provisional place near its
  album's and artist's tracks, marked as such, and moves to its real place once AudioMuse has heard it.
- A gone track keeps its place until the owner has reviewed it in Health (the owner, 2026-11-04: missing tracks are
  for manual review only).
- **Redraw, only when asked.** Health says how much of the map was placed since it was drawn ("4,100 of 35,800 tracks
  placed since the map was drawn"), and offers Redraw once 20 % of it was placed after the layout. A redraw starts
  from the old places (the idea of umap-learn's *AlignedUMAP*; Kobak & Linderman 2021: the start decides the big
  shape), is turned onto the old layout, and the old layout is kept for Undo (0026).
- `GET /api/map`: places, colour and the few fields a point needs, compact.

**2. Tracks on Insights › Map.** Tracks beside Playlists. 2-D first, drawn in WebGL (the visuals' engine, 0057) so
30,000+ points stay smooth on a tablet; 3-D later.
- Colour by feel (Kima's turn onto calm–energetic and sad–happy), by genre territories (lib/territories, drawn around
  tracks instead of playlists), by energy, era, or listening.
- Each mood's or genre's name at its densest pocket. Search flies to a track; the playing track is marked; tap opens
  the track's card.

**3. Tools on the map**, each its own step. First Song Path and Layers; the others after:
- **A region is a crate.** Drawn around part of the map, it is an unsaved crate (0061), and can be kept; a kept one
  keeps the region, so new tracks placed inside it join.
- **Every queue on the map.** Cratarr holds the queues (0033): each player's queue drawn as a line from track to track
  (Kima draws only its own), so listening along (0079) and sync play's groups can be seen.
- **Song Path.** Two tracks, and a path of tracks between them: evenly spaced steps along the way, each filled by the
  closest unplayed track by the similarity, an artist never twice in a row; as a queue, a playlist or a crate. Cratarr's
  own tempo and key could keep the steps smooth.
- **Blend.** "Like these, not like those": 0088's Sounds like seeds with a "not like" side, as a crate rule.
- **Layers.** What was played over the period; parts of the library never visited; Incoming albums placed where they
  would land, before Keep; each user's own music (0084).
- **Words.** CLAP text search lighting up a region (already "Yes, later", design talk first). Needs CLAP's text model:
  on a desktop with AudioMuse, or on the server within its memory (to measure).
- **A visual.** A module that flies the map to the playing track.

### Not taken

- Downloading music for the map or for Discover (nothing reaches the library without being heard first: Incoming, 0013).
- A redraw nobody asked for.
- Map distances choosing music.

### Decided (the owner, 2026-11-04)

- **2-D first**, 3-D later. The spike still makes a 3-D layout to look at.
- **A provisional place** for a track with no sound vector yet: near its album's and artist's tracks, marked
  provisional, moved to its real place once AudioMuse has heard it.
- **Redraw offered at 20 %**: once a fifth of the map's tracks were placed after its layout. Never by itself.
- **A region crate keeps the region**: new tracks placed inside it join.
- **First tools: Song Path and Layers.** Region crates, queues on the map, Blend, words and the visual wait.
- **Where the neighbour pass runs: measured first.** The spike times it on the server and on a desktop; the server
  if it fits at lowest priority within its memory limit, else the desktop beside AudioMuse.

### Sources

- McInnes, Healy & Melville, *UMAP* (arXiv 1802.03426); umap-learn's documentation: *Transforming new data*,
  *AlignedUMAP*, *Parametric UMAP*, *Reproducibility*.
- Kobak & Linderman, *Initialization is critical for preserving global data structure in both t-SNE and UMAP* (Nature
  Biotechnology, 2021).
- Schönemann, *A generalized solution of the orthogonal Procrustes problem* (Psychometrika, 1966).
- Misue, Eades, Lai & Sugiyama, *Layout adjustment and the mental map* (1995).
- Chari & Pachter, *The specious art of single-cell genomics* (PLOS Comp. Biol., 2023); Wattenberg, Viégas & Johnson,
  *How to Use t-SNE Effectively* (Distill, 2016).
- Dong, Charikar & Li, *NN-Descent* (WWW 2011); Malkov & Yashunin, *HNSW* (arXiv 1603.09320).
- Pampalk, *Islands of Music* (2001): the classic music-library map.
- Kima Hub's map code (above); AudioMuse-AI's `app_map.py`.

## One index for the whole library (explored 2026-11-07)

A server browsed on a library of 34,000 tracks holds about 490 MB, and 262 MB of that has a name: the crates' facts,
Spotify's matcher, radio's index, the alike list and the words. Each keeps its own copy of the whole library, an entry a
track, however few rows a page shows, so paging changes nothing here. At this size the trouble is not how fast a search
is, it is holding the library several times over. The figures below are estimates: each step is measured when it is built.

The steps, the biggest first:

- **One index.** Built once per library build and read by crates, radio, similarity and matching. Each keeps ids into it,
  not rows of its own.
- **Compact rows.** Words and names as integer ids from one table, the rows in one block rather than many small
  allocations, bitmaps for "the tracks with this tag". Fewer small allocations may also be what lets the allocator give
  memory back.
- **The bulky parts on disk.** The sound vectors in a flat, memory-mapped file: the system caches it and can drop it under
  pressure, so it counts far less against a memory limit. As 8-bit values, about a quarter of the size.
- **What SQLite can answer stays in SQLite.** Filters and text search, from its indexes and FTS.
- **Letting go.** What has gone quiet is dropped after some minutes, and one whole-library read runs at a time.
- **A budget.** A target for resident memory after browsing a library of a given size, checked on every preview. A setting
  for the quiet minutes only if a small server needs one.

Not taken: an approximate vector index such as HNSW, which adds memory where a plain scan of 34,000 vectors should take
milliseconds; a separate search engine; paging.

## Decisions out of the app (2026-11-07)

The app's Kotlin holds no decisions (`docs/explanation/architecture.md`), and today it still holds some. Each moves to the rules crate when
other work touches it, not as a project of its own: refactoring as part of the work, old and new side by side until the old goes.
Before a decision moves, shared cases pin what it does now, and both sides must answer them alike. One at a time. From now on
nothing new is decided in Kotlin, so the list only shrinks.

| When | What moves | Why then |
|---|---|---|
| 0.16, preview 2 | The rules in every app build, then `Radio.kt`'s top-up and inserts and `Repeat.kt`'s next round | Offline Radio and Autoplay need them in the rules crate anyway |
| When the tape engine's gate passes | `StartStop.kt` retires for `deck.rs` | It can't go before the engine has proved itself: the two stand side by side until then |
| 0.17 | `Levelling.kt` | Small, and it belongs with the Sound door once the engine is settled |
| 0.17 | The storage budget in `Kept.kt` and `Downloads.kt`, and scrobbling held against the page's | They go with the "no mobile data" setting, which touches the same logic |

## The References door (2026-11-07)

In 0.17, with the references work: MusicBrainz, Discogs, Bandcamp and AcoustID behind one door, as `docs/explanation/architecture.md` has it.
Today only MusicBrainz's turn goes through one, and the services are mostly called one by one.

## Parked

- **Deezer for artists' pictures** (the owner, 2026-11-19): an option much further down the line, noted only.
- **Slugs: names, not ids, where a person reads them** (the owner, 2026-12-03 ~23:45: "possibly unimportant and good much
  later"). The address shows an id (`#/library?view=album:cratarr/al-123`, `crate:7`), and so do shares. A slug per
  record, artist and crate, kept unique, the id only where two share a name, every old address still opening. First a
  survey of every place an id shows where a name belongs (addresses, shares, notices, the log's words, Health, exports),
  then one rule for how a subject is named, used everywhere.

Liked, not taken up:

- The visuals' VJ ideas: fused passes, a blur pyramid, the loop at a lower resolution, layers at half rate, an A/B
  crossfade between racks, ISF shaders, a meter of each module's cost.
- Discover's Weekly (a handful of records each week) and a pick of the day.
- A measured seek ("beat jump"): a seek snaps to its place in the measure, only where the beat grid (0049) passed its
  confidence gate, with bars from the downbeats and the time signature. Elsewhere, a plain seek.
- An equalizer behind the auto-gain button.
- The full-screen player's spacing: on some devices the waveform sits too close to the play row, so the cover gets
  smaller, with care.
- Giving back to MusicBrainz, very far down the line: a record Cratarr knows that has no entry there is offered back
  through MusicBrainz's own form, filled in for a person to check and send. Nothing writes to it unattended.
- The visuals' touch work, for their next round: a cable picked by touch (the canvas does not pan, and the one picked shows
  a finger-sized grip), a module's view listing its outputs and where each cable goes, and a line on a snapshot saying
  what it is. Begun on a branch of 2026-10-20.

Shelved by the owner: a live DJ mix between tracks (Auto DJ), and an MCP server in the desktop app.
