# Interface conventions

How Cratarr's pages are built and worded. Every change to the interface follows this; a change that needs an
exception changes this file first. Agreed with the owner on 2026-10-12.

## Structure

- **Pages:** Home, Crates, Playlists, Library (decision 0034: Incoming and Collection as one page; `#/incoming` and
  `#/collection` open it), Discover, in that order (the owner, 0.9.18); Requests, Downloads, Insights, Health and
  Settings apart (at the bottom of the sidebar, in that order; on a phone they follow the others in the same order). One thing lives in one place: no setting, list or action
  appears on two pages. Health lists the library's files that cannot be read properly; playlists are repaired in the
  panel's Repair tab (decision 0025).
- **No page titles.** The navigation shows where you are. A page starts with its toolbar, then its content.
- **Navigation:** from 1024 px a sidebar on the left; below it a bar of pages fixed along the **top** (icon and label,
  up to five, the rest under More).
  - **The sidebar's sections** (the owner, 0.10): Library's kinds and Discover's modes are links under their page's
    name, one section open at a time: the page's own, or one tapped open. A tap on a section's name only opens it (no
    page change; one of its links goes there); folded, the sidebar unfolds for it. One opened by hand folds again on a
    tap or the pointer elsewhere, and a pick of one of its links folds it too (0.18.6: a section is open only for a
    decision). The Advanced switch "Keep the sidebar section open" (Settings → Layout, off by default, wide windows
    only) keeps it open past a pick, the pointer leaving and a page change; a click elsewhere and focus leaving still
    fold it. Where the sidebar scrolls, the section opened by hand stays in sight, else its top for the pages from Home
    to Discover and its bottom for those at its foot.
- **Cratarr | Local** (decision 0052, the owner's picks): in the app, once a local folder is on (Settings → This device
  → Local music), the sidebar's top is the mode switcher (`lib/ModeSwitcher.svelte`, mock B): a bordered button, the
  mark on its 38 px tile, the mode over "● Connected" or this device's name, the up-down chevrons; a tap opens the two
  modes, the current one lit, no icons. On a phone the same in a slim row (34 px) over the tabs (mock C). Without a
  local folder, and in a browser, the top is as it was. While Local plays, a note before the device's name. A switch is
  the whole app: what plays pauses and is put by, the other mode's queue comes back paused, and the page goes to the
  mode's first page. Local's menu: Records, Settings; its page as the Library's (search, no filter),
  its albums in the panel as Cratarr's, with nothing of Cratarr's: no hearts, playlists, crates, radio,
  Insights, track menus beyond Play next, Add to queue, its album and artist.
- **The player is part of the app shell** (decision 0018, after Finamp), on every page: since Cratarr plays music
  itself (decision 0022) it is a player, not only a remote for adding what plays. Which server a browser follows is
  chosen in the filter sheet (the funnel in the floating pill: a card per server), not on the pages; no choice is
  Cratarr's own source where the server has it.
  - **Mini-player** (`lib/MiniPlayer.svelte`): a bar floating along the bottom, 64 px high, 12 px from the edges,
    corners 12 px: the cover with play/pause on it, the title (scrolling when it does not fit), artist and time, and
    the heart (the player's account's Jellyfin favourite). The bar fills from the left as the track plays, in the
    cover's colour. Tap or swipe up opens the full player; swipe left or right skips; swipe down does nothing.
  - **Full player** (`lib/NowPlaying.svelte`): the cover (library cover, else the album image from the server), the
    active player named in a small floating pill over the title (even when there is only one; tap: the output's sheet,
    the only way there), title, artist · album, the transport controls (shuffle, previous, play/pause as a rounded
    square, next, repeat), progress, and the bottom row (menu, heart, queue with its place under it; the label hangs
    below its icon so the icons line up). The top bar: close at the left; add to playlist (lit while the track is in a
    playlist), the sleep timer (lit while one runs), the visuals (decision 0046: full screen over everything, on
    black; a tap shows the close button and the track for a few seconds; a long press opens their sheet, as the info
    button's Details: they open by themselves after the screen is left alone while music plays, 30 s to 10 min, a
    touch closing them, from a snapshot or as last viewed, fixed or a new look each track; this device's) and beside /
    over the page at the right, icons only. It lays itself out
    for its space (`lib/playerLayout.ts`, a port of Finamp's layout): portrait or landscape, whichever gives the
    larger cover; spare room spreads its three groups (track name; progress and buttons; the actions row);
    when short of height the large gaps, the large play button, the small gaps, the
    title's second line and the progress bar give way, in that order (the row of facts with the small gaps). Under
    the title, the artist's chip and the album's name, which opens the album (decision 0019, amended); then the row:
    the info button and the facts the user picked (Settings → Display → Player row; an Add chip while none are), and a
    circle drawn on the cover, or the info button, shows the cover's overview over the blurred cover. Playing on this device the progress bar is a
    slider (Finamp's): drag the handle and the time follows, the player seeks on release; arrow keys move 5 s. Where
    the track is analysed (decision 0035) the bar is its **waveform**: its loudness along it as bars (against its own
    loudest), what has played in the accent; held, a round lens over it instead of a handle (the owner's, 2026-10-19,
    `lib/WaveLens.svelte`): the waveform under the finger three times as finely, lifted clear of the finger, a stem and
    a line at the point, the time where it will land above it. Elsewhere the thin line. Its background is the cover, blurred under a veil; its accent comes from the cover. On the
    cover: tap plays or pauses, double-tap is the favourite, swipe left or right skips; anywhere (over the page and beside it): swipe up opens the queue, swipe down closes.
    A long press on any heart (2026-10-19: the full and the mini player's, the queue's playing card's, every track
    row's) opens the same sheet (`lib/HeartSheet.svelte`): Favourite (its switch), the crate's Excludes where they
    apply (the players: the crate the queue came from, its own tracks; a crate's rows: that crate; none in the Queue
    sheet), and Exclude globally (decision 0024, amended). Track rows end in a heart before ⋮ everywhere (the panel's
    lists too): a tap its playlists, a long press the sheet. The device's own music (local mode) has no hearts.
    **Car mode** is the one exception this player has, and is set down here first for that reason
    (`lib/carMode.svelte.ts`, `lib/NowPlaying.svelte`): Settings → This device → Playing, a Basic row, off by
    default, this browser's as that part's rows are. On, it keeps the player's own composition (its blurred cover
    behind the veil, its framed cover over the controls column, or side by side on a short wide screen) scaled for a
    glance: the framed cover, the track's name and artist large, the progress line with its two clocks and
    waveform, three large controls only (previous, play/pause and next), and one line of what comes next at the
    foot in the queue's own words. The shapes and finish stay the player's own: soft translucent circles either
    side, and play/pause as the player's rounded square ringed and tinted in the cover's accent (`--art-accent`)
    with its ramp fill inside. Close stays at
    the left where it always is; the rest of the top bar (add to playlist, the sleep timer, the visuals), the
    facts row, the bottom row and the player's bands do not show. While it shows, the page holds its screen
    awake, asking again whenever it comes back (a lock is dropped when it hides): a phone that sleeps drops
    its audio session, and in the car that reads as "nothing plays". It is a switch and not something the page
    works out, because a browser cannot be told where its sound goes: `setSinkId` chooses an output and reads
    none back, `enumerateDevices` lists no outputs, and `navigator.bluetooth` reaches only BLE, not the
    speakers a phone is paired with. The Android app reports its own instead (`output: {type, name}`,
    decision 0033), which is the counterpart that does know.
  - **Where it shows:** with room for it (a content area of 800 × 500 px or more) the full player sits beside the page
    by itself while something plays, resizable at its edge (handle in the middle), the width remembered; its chevron
    folds it to the mini-player until that is tapped. Otherwise the mini-player shows, and opens the full player
    **over everything**, navigation included (slides up, fades out); its chevron, Esc or a swipe down close it, and
    so does changing page. Maximise (beside the page) and back-beside-the-page (over it) are remembered.
  - **Queue** (`lib/QueueSheet.svelte`, as Finamp's queue sheet): a sheet over the player on the blurred cover, a grab
    handle and "Queue" (drag it down to close), and in its row the tools (decided 2026-10-16, as Symfonium's queue):
    search (in place: the row grows into the field, as the pages' search; the rows whose title, artist or album match
    show) and, where the page holds the queue, Clear (what comes next goes; the toast's Undo puts it back); not shuffle
    and repeat, which are the player's (the same twice was one too many). **Requests** (decision 0079): tracks asked
    of this player by someone following it, or a guest, stand where they would go (Play next's lane, or the end) as a
    queue row whose end is the duration, a thumbs up, its ⋮ and a thumbs down; its third line "Asked by Ann", which
    stays once accepted; a thumbs down takes it out at once (the asker is told), a thumbs up makes it a row as any.
    A thumbs-up button in the row shows or hides them, its badge counting them (on by default where others may follow
    you); the queue buttons carry the count too. One's own requests to another show as "Waiting for <name>". **More music** floats over the list's lower
    right corner where the page holds the queue: a pill saying what is on ("Radio · ∞ Same era", else "Off"), lit in
    the cover's accent while either is, opening its sheet (the player's radio button too): Radio, after each of the
    queue's own tracks (Off, Similar to the track, Same artist, Same era; how many after each on a slider, 1 to 10, set when the finger lifts), and Autoplay, when the queue ends (Stop, Similar, Same artist, Same era,
    Random; Queue albums, Restart playlists), and for both Ignore favourites (hearted tracks left out of their picks),
    each a choice of one with round marks as View's order (decision 0036, amended); the previous tracks folded under "Previous
    Tracks" (this device only); the playing track as a card pinned at the top that fills in the cover's colour as it
    plays, with play/pause on its cover, the heart and the track menu; what it plays from as a chip that opens it (its
    album, playlist or crate), or "Playing on …" for the server's player, and "i of n · time left · until 05:09" (when
    it ends on the clock) pinned under it; then what comes next, 70 px rows (60 px cover, title up to two lines, the
    artist and the album, not the album the queue plays, Radio's or Autoplay's mark before them; length, heart, ⋮). A tap plays
    a row; a row's cover held plays its track from a third of the way in until the finger lifts, over what plays,
    which then goes on where it was (decided 2026-10-16; this browser's own stream for now). Playing on this device a row's handle reorders and a swipe left past 65 % removes it,
    with no undo, as Finamp; the server's player takes neither command. Excluding from a crate is not offered here
    (the owner, 2026-10-19: "It makes no sense to have the button there"). A long-press or right-click opens a menu, the
    same everywhere in the sheet: on the playing track's card (it has no ⋯) the playing track's own menu; on a row a
    menu about its place in the queue: Play now and Play next (moving it there on this device; "Play again next", a
    copy, on the server's player), then Add to playlist, the favourite and Remove from queue (this device).
  - **Output** (`lib/OutputSheet.svelte`, decisions 0019 and 0022): the speaker button in the actions row (menu,
    heart, count, output, queue) opens a "Play on" sheet: This device and Cratarr's players (Play On; the media
    server's player went in 0.12, decision 0019 amended), the current one checked; the players of those one may follow, to listen along; at its foot "Let others follow me" and
    each follower's "Always accept" (decision 0079). Choosing the other one moves the music there (the queue and the
    position) and stops the side that played; nothing asks first, the player simply carries on there. **The screen
    follows the music** (the owner, 0.10): when another device takes the music over, the one it left and every screen
    showing that one show the player it went to. The choice is remembered by the browser.
    Whichever side plays, the player looks and works the same; playlists and the heart act on the
    track that plays there. A track this device cannot play is skipped with one error line naming it. In the app,
    under This device while it plays (alone or in a group), its audio output: the one it sounds on by its icon and
    name; a tap opens a step with Automatic and each output, the chosen one ticked (2026-10-19). Automatic is Android's
    own choice, or with "My order" on the first connected output in the user's order: every output seen, dragged by
    its handle, those not connected greyed (a swipe left forgets one); off, the handles go. Following a group the row
    is greyed: the group's player makes the sound.
  Pages never show their own now-playing; they read the shell's shared state (`lib/live.svelte.ts`,
  `lib/remote.svelte.ts`).
- **Swipes on rows** (`lib/swipe.ts`, the owner 2026-10-19): the row follows the finger; past 65 % of its width the
  action runs, else it springs back. Left takes it out of the list it is in: Remove from the queue or one's own
  playlist, Exclude from a crate (decision 0024, amended), with Undo except in the queue; right plays it next (an album's, an artist's, a crate's and a playlist's
  tracks). A way with no action does not move. What it does shows in the strip the row uncovers, growing from the
  edge with the move (`lib/SwipeBehind.svelte`): the action's icon and word, red for removing, the accent for Play
  next, on a light tint of the same colour.
- **Widths:** grids (the playlist chips) use the full width; lists and forms stop at 900 px, left-aligned.
- **A viewed playlist** (decision 0023, `lib/PlaylistView.svelte`): in the panel beside the page, or on a phone a
  full-height layer with the mini-player floating over its end. It shows the tracks; the selection's (one playlist, or
  several ticked with Select) **other views** (decision 0025) are entries of its ⋮ menu since 2026-10-16, no tabs row:
  Info (what Insights knows of it: how focused, its closest playlists), Repair…, Sync…. Each opens as a step
  of its own (back returns to the tracks, as does Esc) under a plain bar: back, the view's name over the playlist's,
  the panel's place; a view with nothing to do says so. Several
  playlists: their covers and count in the header, ✕ alone in the bar, and on Tracks a folding section per playlist
  (read-only). ✕ (and Esc, Back) closes the panel: the player folds to the mini-player rather than showing in its
  place (decision 0025). Its header is Symfonium's album screen (2026-10-15): the cover edge to edge (a playlist's
  mosaic; a crate's band with its icon), under **two floating pills** (back, when the panel has a view before this
  one, and ✕; the filter, View (the tracks' order and direction, as their header's), where it plays, and the panel's
  place; back and ✕ are rounds as tall as the pill), and at the cover's foot the **action bar**, icons only: Play, Resume (an album of Cratarr's own
  library: where it was left), Shuffle, Play next, Add to queue, then the subject's own (the heart; a playlist's pencil
  on Tracks and menu; an album's menu, the one every album has (below); a crate's favourites toggle, pencil
  and Make playlist). Scrolled up to the top the action bar stays there, and the pills float just under it, over the
  list. The pills are the panel's (not the pages'), so the player covers them once open. Under the cover the name large, one line of what it is (an album: length,
  year, format, bitrate; otherwise how many tracks and the length), a line per copy of a record of several (below), an album's artist as a chip, the genres. Over the
  tracks **their order** (the subject's own, or by title, artist, album, length; a playlist's also by album artist, year,
  track number, play count, last played and when an entry was added, for entries added since 2026-10-16; a tap chooses, the arrow turns it
  round), how many, and **select mode** (the icon, decision 0058; a long-press opens the track's menu: circles to tick, and a bar floating over
  the list's end plays, puts next, queues or favours the ticked tracks, and in the app downloads them). An album's rows have no cover: the number,
  the playing one's dots instead; every track's row ends in ⋮ (its menu). **An album ends** as Symfonium's (decided
  2026-10-16): More from the artist (their other albums on that server, newest first, in a row that scrolls sideways;
  a cover opens that album, the heading's › goes to the artist), then About: genres and year as chips, last played and
  date added (date and time), and the media providers (the server, and a chip per library holding the record, each with its dot); after Year its
  rating as five stars, the same as its menu's (a tap rates). Anything not known is left out. The album's artist chip opens the artist too.
  **An artist** (decided 2026-10-16, as Symfonium's) is a subject of the panel like an album. Cratarr's own artist is one
  page by id (0.17, `artist:cratarr/ar-<n>`, `lib/artistIds`), for anyone, with albums here or none, their About, related
  artists and missing albums asked by id. Opened by a name (a track, a credit, the player), the page moves to the id the
  server says once its rows are in. Its title is the name, plain; "Rone (2)" shows only in a list that holds two artists
  of one name. Another server's artist and the device's own music stay by name (`artist:<server>/<name>`). The page:
  their newest album's cover (no artist photos yet), the action bar
  (Play, Shuffle, Play next, Add to queue: all their tracks, album by album, newest first; Start radio on Cratarr's own
  player; the heart), the name and "8 albums • 124 tracks • 7:06:37". Then Albums (theirs, newest first) and Appears
  on (others' albums they are credited on a track of), both as covers three across on a phone, and Top tracks: their
  five most played (by your plays), whose › shows all their tracks most played first (`artist-tracks:`). Their rows say
  album and year rather than artist. Go to artist (an album's or a track's menu, More from's ›, the chip) and a cover
  in these rows open over what the panel views: a step of its own, which back returns from. A list sorted the other
  way round keeps equals in the subject's order. In
  edit mode the cover and the name stay where they are; the action bar's place holds Cancel (a reset arrow, red once
  something changed) against Save (an arrow down to a line on a filled accent round), and the pills keep ✕. Rows as the
  queue's; edit mode as Finamp's playlist edit screen: the title is editable where it is, looking the same (Spoken
  as… is in the playlist's menu); rows with handle and ✕, swipe to
  remove, "Removed tracks" to restore; all written once on Save, a rename last (the panel follows the new name).
- **A record you do not have** (0.17, decision 0100; `lib/recordNotHad`) opens as an album does, `album:cratarr/al-<n>`,
  with nothing of a copy's: no heart, no Resume, no rating, no health lines. Its header has Want, or Requested while its
  request is open, with where it stands under the title (a tap opens Requests). Its Bandcamp preview plays from the
  header where it has one. Had through another record, it says "In your library" and opens that one. A retired record
  says "Was in Music until 3 March 2026". Its rows are its list's, dimmed, playing nothing, never "Missing file". Its menu
  is View, Go to the artist, Share, Web search and Genius search. Every album not in the library opens its record
  (`lib/openRecord`): a missing album, a label's row, Beyond's, Spotify's. One no record holds yet is made one by its
  reference as it opens, with the busy cover meanwhile; a name alone opens nothing.
- **A label** (0.17, `label:la-<n>`, `lib/labelPage`, `LabelBody`) is a subject of the panel as an artist is, with no
  tracks, heart or menu: its name, its first records' covers, how many records, then its records by year, newest first,
  as Find's rows (artist, year, catalogue number, the type where it is not an album; "in your library"; a request's mark
  on the cover). A tap opens the record. The next hundred are read as the list's end comes into view. Rows from Discogs
  say "Data from Discogs". A record's labels in its About are chips ("Warp · WARP123") that open the label.
- **New playlist, New crate** are the panel's edit mode with nothing made yet (decided 2026-10-16: "creating a playlist
  should look like editing one, with regard to everything"), from the + at the end of the page's pill
  (`lib/ContentControls.svelte`, `pageView.usePageAction`): the name editable where it shows ("New playlist", "New crate" until
  typed), the caret in it at once, Cancel and Save (once it has a name) in the action bar's place. A new playlist is
  made by its Save (`?view=playlist-new`); a new crate is the builder, saved with its Save.
- **What a menu holds and how it opens** (decision 0058): in the music lists a long-press, a right-click or ⋮ opens
  the object's menu (Select is the list header's); the entries come in fixed groups (Go to, Feel, Collect, Take away,
  Know, Change, Remove last) with the same names everywhere. The table is code since 2026-10-30
  (`lib/menuTable.ts`, drawn by `lib/MenuTable.svelte`, held to by `tests/menu-table.test.ts`): a new entry goes in the
  table first. The visuals' menus follow this; the rack's long-press selects.
- **A track's menu plays its snippet** (0.12, the owner's mockup A2; `lib/snippet.ts`, `lib/snippetPlayer.svelte.ts`,
  `lib/SnippetStrip.svelte`): 300 ms after it opens (a quick ⋮ and away plays nothing), the track's liveliest 20 s
  (the stored waveform's loudest stretch, past the first and last 8 %, moved onto a stored beat), with the track's
  waveform under the head, that stretch lit and a playhead running, and "Play from 1:52". Music playing on this
  device ducks to 20 % (fades of 300 ms) and comes back; a driven player is left alone; the queue and Play On are
  never touched; in the Android app the app plays it (`{type:'snippet'}` over the bridge). Not for the track that
  plays, nor the device's own music. Only what the server has stored is read (`/waveform`, `/beats?stored=1`):
  without a waveform no strip and a start at 35 %. One at a time; a newer menu cuts the last. Settings → This device
  → Snippets in menus turns the menus' off. **The crate search's rows** have a round button for the same (a ring
  filling as it plays), opening the row on the strip; one row open at a time; always there.
- **Away, a menu offers only what works** (0.12, decision 0085's rule): `WORKS_AWAY` in `lib/menuTable.ts` lists the
  entries that work with Cratarr out of reach (going to what the service worker keeps, the outbox's writes, what is
  on the device, other sites); every other entry, and any new one until it is listed, is left out, and the menu ends
  with one line, "The rest needs Cratarr." Large actions the same (`ACTIONS_NEED_SERVER`). Pages say it in one line
  where a whole thing steps aside ("Grabbing a crate needs Cratarr.", "Discover needs Cratarr.", "This record needs
  Cratarr.", `lib/noticeAway`): a muted line with no Try again, and a part whose page says it already says nothing.
  What is simply not offered away (New playlist) says nothing. Never a refusal after a tap. Reached, a failure keeps its
  Notice and Try again.
- **The moment, away** (decision 0101, point 18; `lib/momentHere`): with Cratarr out of reach Home's moment keeps the albums it
  last gave, under a name and a sky worked out here: from Open-Meteo's weather where This device's "Weather for the moment crate" is
  on and the internet is there, else from the time and day, with "Time and day only" under the name. That switch, in its group
  "Away from Cratarr", is the only way the device's rough place leaves it, and never to Cratarr.
- **The library on this device** (PREVIEW2's D14 and D15; `lib/deviceSync`): This device's "Library on this device" says the date
  it last stood where Cratarr does, or what stands in the way: "Waiting for Wi-Fi", "Paused" where the connection keeps going, and
  "Differs from Cratarr" where the two read other versions; "Waiting for Wi-Fi" and "Differs from Cratarr" can be tapped, to ask again. Fetching it whole on mobile data
  is asked once, on the sheet for a question, and a no waits for Wi-Fi. A page cannot tell where a read came from, and says nothing
  of it.
- **A menu's head and actions** (`lib/MenuSheet.svelte`, decided 2026-10-16, as Symfonium's): a small cover (64 px),
  the title large beside it and what it is under that in one muted line, on the sheet itself (no card); a track's,
  an album's heart at the end. The large actions are icons only (their words on a long-press, as every icon
  button's), Play in a ring of the cover's accent.
- **One menu per album** (`lib/AlbumMenu.svelte`, decided 2026-10-16, after Symfonium's album sheet), wherever it is
  opened (a Library row's ⋮, the select bar's More with one ticked, the album panel's ⋮): the album at the top with
  its heart, the large actions (Play, Resume when it has a resume point, Shuffle, Play next, Add to queue), then
  entries on rounded cards: View (not from the panel showing it), Go to each of its artists (the source's list of
  them, else the credit), Go to its genres (two at most); its rating (five stars, when its server keeps ratings; a tap
  on the rating it has takes it off); Add to playlist, Download…, Sync to this device (in the app), Share; what its copies allow
  (decision 0034; Play from, Add to, Move to, Replace in, Delete, Cancel conversion: below), each question asked in the
  sheet; Change cover on this device (a
  picture kept in this browser, shown wherever the album's cover is; not in Cratarr's own library, where an
  administrator's Change cover is everyone's) and Use the server's cover while such a picture is chosen (no Read the cover
  again since 0.9.7: a cover's address carries its stamp, so a changed cover shows by itself); Remove resume point, Web search, Genius search.
- **A record's copies in its menu** (decision 0101's "how a record's copies behave", `docs/explanation/records-and-copies.md`; the rules
  are `lib/copiesRule`'s): what may be done goes by the copy, so the menu reads the Library's list itself wherever it
  opens, reading it first if nothing has yet. A copy goes by its library's name.
  - **Delete:** a record of one copy says "Delete EP"; of several, an entry per copy the viewer may delete, "Delete from
    Music", "Delete from Your music", even if that is only one of them, as "Delete EP" would read as the whole record.
    The question names the copy too, and one in a main library is asked about once more.
  - **Add to, Move to and Copy to:** each copy's targets in turn. An Incoming copy is added: where it goes by default,
    that entry first, and by an administrator also to a main library or their own music. A kept copy moves between an
    administrator's main libraries. Into or out of someone's own music it is copied (0.17): "Copy to Ann's music", the
    original staying; a departed user's music into a main library still moves. A library already holding a copy is no
    target. Two copies that would say the same each add where from ("Move to Vinyl from Music"), only then.
  - **The question is the preview's** (`moveSentences`, one place for this menu and Several albums): "Copy Two Rooms to
    Ann's music as … (12 files)? The album stays in Music.", then "Copied …", and the record gains the new copy. The tap
    sends what its sheet showed (the folder, the files, the copy), and the server refuses one that changed since.
  - **Replace in:** an administrator's, for a copy whose stand says it replaces (better than the record's copy in a main
    library): an entry per main library holding that copy. An Incoming copy's sheet offers the cover and carrying over.
    A better copy in someone's own music says whose (0.17): "Replace in Music from Your music" for the administrator's
    own, "Replace in Music from Bob's music" for another's, offered even though it is not theirs to delete. Its sheet has
    no cover choice and nothing carried over, and after it the own copy stays on the record.
  - **Cancel conversion:** an administrator's. A copy with a conversion at work is not moved, replaced or deleted; the
    record's other copies offer what they did.
  - **Play from:** an entry per other copy in a library switched on, "Play from Incoming", leading the menu's Library card.
    An Incoming copy counts, as this is how one waiting is heard. No entry for the copy that plays, and none where the
    record has no other copy. It needs no account. A tap closes the menu and starts a new queue of the record from that copy, as its Play does and
    with what Play does to the queue before it, and says nothing. The queue keeps its copy for as long as it lives, over a
    seek, a replay and being left and taken up again; a track added to it afterwards names none. Nothing is remembered:
    the next Play, on any button, is the best copy again, and all the while the card's quality says what Play would give.
  - **Two folders of one library** are one copy here: one entry, which takes the first.
  - **A copy deleted or moved** leaves the record where it is. It leaves the list, and its panel closes, only with its
    last copy.
  - **Several records ticked** (the selection's menu, `lib/SeveralAlbums`): Add to and Move to are an entry per library
    they can go into; a record goes once, by the first of its copies that can, in the order they would play, as one entry
    cannot say which. While none of them has two copies there is one Delete. With one that has, a Delete per library by
    its name ("Delete from Music"), as Move's are, so what goes is said and a record of two copies never loses both. Each
    is asked once for them all, with one Undo, a main library's second question said in that one. No Play from: it starts
    one record's queue.
- **A record's copies in its panel** (the owner, 2026-11-06: "What's the difference!?!"; the rules are `lib/copiesRule`'s):
  a record of several copies has a line per copy under its details, in the order they would play: its library's dot, which
  every copy has here whatever a card's dots leave out, and name, its format and bitrate ("MP3 320", a lossless copy its
  format alone), its size, or "3 of 10" for a copy short of the record's tracks, and "plays" on the one Play would give. Format and bitrate leave the details line then, and the dots before it, as no line says one copy's quality as if
  it were the record's. A tap on another copy's line is its Play from, as the menu's entry. A copy in a library off has no
  line, and the one left on by that keeps its own; a later folder of a library has a line and no tap, as `from` takes the
  first. A record of one copy has no lines. A long library name gives way, never what follows it.
- **An artist's menu** (`lib/ArtistMenu.svelte`, the artist panel's ⋮, decided 2026-10-16) as the album's: the artist
  with their heart, the large actions (Start radio among them, as on a track's and a playlist's), Add to playlist (all
  their tracks), Download…, Share, and their picture on this device. No Instant mix (the owner) and no rating.
- **Sync to this device** (decision 0038's Sync to this device, renamed by the owner 2026-10-24; in the app): a switch
  entry (`MenuEntry`'s `switched`: the entry with a switch at its end) in the album's, the artist's, the playlist's and
  the crate's menu, beside **Download…** (decision 0058, amended 2026-10-30; `lib/DownloadStep`): one entry on
  everything with tracks, never Bandcamp's previews. In the app it asks where: to this device (a one-time copy,
  `lib/DownloadEntry`: the step stays open and the row fills as the tracks come in, "Downloading 3 of 12"; Retry for
  failed tracks, the rest when some are there) or as files (`lib/ExportStep`: the format, MP3 at 320 or V0 among them,
  the layout; one file as itself, several as one zip, saved where the app's user picks); in the browser files only.
- **Add to playlist** (a track's, an album's, an artist's menu; `lib/PlaylistToggles`): the playlists as toggle cards
  with the size buttons beside the heading (decided 2026-10-16): two bare icons, dimmed when they would change
  nothing; one column by default, two when smaller, never three on a phone (three only on a wider sheet; a name wraps
  to two lines); over them the lists' header (Name, Tracks, Ticked first, either way round; Ticked first by default).
  Size and order are remembered apart from the Playlists page's; the orders are the page's (one function).
- **Share** (track, album, one playlist): the item in words ("Artist – Title") and its link here, through the
  phone's share sheet (the app's in the app), else copied.
- **A favourite album's cover** carries a small heart in its upper right corner, in the Library's rows and tiles.
- **A missing cover** (the owner, 2026-10-19 for 70: "if they don't exist, we need a better way to show up than a broken
  component"; stand-in A from the mocks) is the same everywhere: our record mark, faint (the text colour at
  28 %, 45 % of the tile), on a tile a step lighter than the page (`--tile`), with the corners of the cover it stands
  in for. No other icon, also where a crate, playlist, artist or snapshot used to show its own. Every cover is
  `lib/Cover.svelte`, which shows it when there is no address or the image fails to load; a failed address is
  remembered, so the same album shows the stand-in at once everywhere. The players and the queue's card show it only
  when there is no cover to load, not while one loads. Blurred backdrops simply leave out a cover that fails. A list's
  or a grid's cover is asked at the size its box shows, in the device's pixels (`lib/coverSize`, finding 86); the
  players and a panel's own cover ask for it whole (`whole`).
- **Downloads** (in the app) is the Library's list of what is on this device (decided 2026-10-16: "a special case of
  the library page"): the same rows or covers, order, size, search and select, each album as the Library lists it
  (else as its download says), the count with the space they take ("3 albums · 225 MB"). A cover plays what is on the
  device, so the page plays without a connection; an album still coming shows how far ("Downloading 6 of 10"), one
  partly here "3 of 8 on this device". The select bar plays or removes; the menu is the album's one menu, with Remove
  from this device (and Download for the rest), as everywhere an album is downloaded. A kept list that cannot be read
  says so, "Kept list can't be read", with Start again (the owner, 2026-11-07): what was kept in step starts over and
  the downloads stay, in the app and in the installed page alike.
- **Crates** (decision 0024, between Incoming and Playlists): the permanent crate (Unlisted) and one's own as **big
  cards** (decided 2026-10-16, `lib/CrateCard`; one across a phone): its picture on the left (its own, else a mosaic of
  its albums' covers), then its name, tracks and length with the favourites setting's small heart, its top three
  genres, "312 unplayed" and "+12 new" (this week's) as badges, and along its foot how much of it was played (the
  explored bar). Tinted as the playlist chips, the viewed one bordered. The same picture is the crate's cover in the
  panel. Its edit mode has Change image (and Remove image) in the middle of the cover, set with Save as the rest. A
  crate is viewed in the panel as a
  playlist does, without the statistics and editing, with Play, Shuffle and its favourites toggle (No favourites,
  Only favourites, All tracks; decision 0024, amended) as its actions; its rows come in pages, newest first; the arrow-into-a-box icon
  (where a playlist has the pencil) makes a playlist of it, which is then viewed. "New crate" (and the pencil on one's own
  crate) opens the crate's **edit mode** in its own panel, as a playlist's: the name editable in place (the pencil
  beside it), the count under it, and the **crate editor** where the tracks were: conditions as cards (the axis, an
  is/NOT toggle, its values as chips, a range as two numbers, a yes/no axis as just its name; negated cards tinted
  red), "Add condition" offering the server's axes, and below the first tracks. The bar: Delete (one's own crate; a
  second tap confirms), Cancel in the pencil's place, the favourites toggle, Save. The draft is kept in the browser
  until Save or Cancel. A genre (a track's Go to genre, a genre on top of a list) opens as a crate of that one genre.
  **Records or Tracks** (the owner, 0.10), in a crate's View sheet, remembered per crate: Records are its tracks by
  album ("3 of 10 tracks"), in the crate's order of each album's first track, or the album orders; a record opens to
  its crate tracks, its menu acting on them. New for you and Grave digging open as Records, the others as Tracks; the
  view never switches by itself, and Play and Shuffle play the crate's tracks in its order either way.
- **Grab a crate** (0.12, the owner's picks: the sentence, B with A's curve; the field a line, 3a; `lib/QuickCrate.svelte`,
  `lib/quickCrate.ts`): at the top of Crates a field with no box, the sentence's 22 px type on a 2 px accent line
  (3 px with focus); until a word is typed Crates is its usual page and nothing else shows. The line is read whole
  (years and decades by rule, then the longest names that fit), and the crate reads as a sentence: terms in full
  weight underlined (a "like" term in the accent), the words between them muted ("from the 1990s", "that sounds
  like", "on", "by"), "or" within a kind; typing goes on after "and…". A term's tap opens its sheet (Sounds like / By,
  their own tracks, other readings, Another word for this, Remove); Backspace in the empty field opens the last.
  Under it the closeness curve (a "like" term), the count, Save, Shuffle and Play (while typed words wait to be read,
  one button, Pick, which reads them as Enter does), ⋮ (Edit, Start over), and the first
  tracks. Unsaved crates matching the words show under the line once typing starts. Reached also from global
  search (its crate card, when the words read as two kinds or more; else the Grab a crate row), "Sounds like this" in
  a track's, album's or artist's menu, and "Grab a crate" in a genre's or label's.
- **Excluding an artist** (decision 0083): from the artist's menu (and a track's, for its artist), "Exclude
  everywhere" (out of every crate, Radio, Autoplay, Discover and Home's shelves, for this account) and, opened from a
  crate, "Not in this crate" (an "Artist is not" condition of that crate's own). Any credit counts. Both are listed in
  Settings → Listening, each to take back, and search shows them as left out.
- **Playlists' two modes** (the owner, 0.9.18): Normal, the playlists only open; **Quick add**, a double check left of
  New playlist in the pill, lit while on, each chip's circle adding or taking out the playing track, as below. Each
  device remembers its mode.
- **Playlist chips** (the Playlists page, medium rows: see Rows; in Quick add) look like Finamp's add-to-playlist entries: tinted in the accent, 10 % when
  the playing track is not in the playlist and 30 % when it is; the name (two lines at most), its marks, the count, a
  divider and Finamp's plus circle or filled check circle. A tap on the circle adds or removes the playing track; a
  tap on the label views the playlist (decision 0023). **Select** (decision 0025, in the toolbar) makes a tap on the
  label tick the playlist instead (the panel shows the ticked ones beside the page; on a phone View N, an icon);
  the circle keeps adding or removing the playing track; with playlists ticked, a ⋮ at the pill's end (where
  + New playlist is otherwise) is the playlist menu for them (a long-press opens a playlist's own menu, decision 0058; for
  several without Spoken as…, Rename and Share). A ticked playlist has the border of the one viewed in the
  panel: one state, one look. A favourite playlist has a small red heart (Finamp's list mark)
  above the problems' dot, in the dot's place, so the chip gets no wider. The playlist viewed in the panel has a border
  in the accent and no extra fill: fill means "holds the playing track", the border "is shown in the panel". When the playing
  track cannot go in playlists (its library is not in use, or no Music library is set up), the chips it is not in are
  quieter and their plus circle is dashed (Finamp's mark for a playlist it cannot add to); a tap says why.
- **Pinned playlists** (the playlist menu: Pin to top / Unpin) come first on the Playlists page, in the order they
  were pinned, marked with a small pin after the name; "✓ first" applies within the pinned and within the rest. Pins
  are remembered by the browser, like the sort order and size; a rename keeps the pin.
- **A page's floating row** (2026-10-15, `App.svelte`, `lib/ContentControls.svelte`): back on the left (a round as tall as the
  pill; nothing there while there is nowhere to go back to: no mark in its place, 2026-10-16), and on a page with something to
  play the pill on the right: **search** (a magnifier that opens into a field over the row, the whole row on a phone, at
  most 520 px on a wide page; ✕ empties and folds it, Esc folds it, the magnifier stays in the accent while a search
  applies; each page starts with it empty), the **filter** sheet, **View** (the list's order and direction, as its
  header's; a playlist's size; albums' rows or covers and size), and where it plays when nothing else leads there.
  Last in the pill the page's own button where it has one: a + where it makes something (New playlist, New crate),
  (what is ticked has the select bar, lib/SelectBar). The floating controls (the pill, back, ✕, the select bars)
  share one surface: the mini-player's unplayed colour (the playing cover's), a little see-through, blurring what is
  under them (`--float-bg`, `--float-blur`). The mark (the sidebar's) is only its circle,
  never on a tile; so are the web app's icons, but for the ones the platform cuts to shape (maskable, iOS, Android's
  launcher).
- **Filters** (the filter sheet, from the funnel in a floating pill; decided 2026-10-16): only the **server** a
  browser follows, with its **libraries**, is remembered, and it holds everywhere (every page, the panel, what plays);
  its cards come last in every filter sheet. On the followed server's card the libraries are switches on
  the Library, every used one (elsewhere a chip only shows a library's use), so a library is switched where its effect
  shows; the last one on stays on, so a page never filters down to nothing; and
  while one is off the funnel is lit (as the magnifier is while a search applies), the remembered filter's only trace. Every other filter lasts only for the list it was set on and is not remembered, first in the
  sheet: Playlists' Favourites only and the Library's Favourites only, Not played yet and 4 stars and up (decided
  2026-10-16, by your plays and ratings)
  (each off again on leaving the page), the panel's Hide missing tracks (off again when
  the panel shows something else), and any still to come (a tag, a genre). While any is on, the funnel is lit too.
  Under the Library's switches, while there are any, **Excluded (N)**: Cratarr's global exclusions, a row that opens
  their own sheet to put them back (decision 0024; the owner moved it there from the top of the page, 2026-10-19).
- **Icon buttons carry no text**, on any width (decided 2026-10-16): no label that shows only when there is room. A
  long-press (touch) or right-click (desktop) on one shows its label in a small tip beside it (`lib/labels.svelte.ts`,
  one listener for the whole page: any button or link whose only content is an icon, named by its title or
  aria-label). A row's long-press (select, its menu) does not start on an icon button inside the row, and a button
  with its own long-press keeps that.
- **Over the page or beside it** (decision 0018): the player's top-right button is in every panel's top-right corner
  too (a playlist, a crate, the builder; `lib/PanelPlace.svelte`), on a window with room beside the page: beside the
  page "Over the page" (⤢), over it "Beside the page" (sidebar), always in that corner. It only changes the place:
  the player stays folded to the mini-player.
- **Controls sit next to what they change.** Sort order and size of the playlist grid are in the Playlists toolbar,
  not in Settings. Where music plays is chosen at the player (its output button), not in Settings.
- **Views of one page are tabs**: a segmented control at the start of its toolbar, remembered by the browser
  (Insights: Statistics, Related). On Related, its filters (shared tracks, genre, artists) are a filter section under the toolbar, shown or hidden by the filter button beside the views, as on Playlists.
- **Insights → Related and the panel** (decision 0023): selecting a point shows "View <playlist>" at the graph's top
  right, which views it in the shell's panel (`?view=`); while a playlist is viewed the graph's selection and the panel
  follow each other. The **Legend** button is always in the graph's bottom-right corner; it opens the legend as a sheet
  (lines, points, and the colour groups named by their most common genres).
- **Settings** is a list of its parts (decided 2026-10-16 as cards; rows since 2026-10-19, the owner: "just make it
  so"): two groups under small muted headings, **Personal** (each user's own) and **Server** (its administrators' only,
  decision 0051), each group's rows in one rounded block with a line between them. A part is a row: its icon, its
  name, what it is set to in a line (a list too long for one is counted: "10 players"), and ›. A tap opens the part in
  the panel (`?view=settings:<part>`, lib/SettingsPanel).
  - **On a roomy window the list sits beside a part, always** (the owner, 2026-10-19: "just force the panel open on
    the settings page"). The list is a column of 400 px; the panel is beside it whatever the place chosen elsewhere,
    and takes the rest of the width. It shows the part last open in this browser, or else the first. The part opens
    without a step in the history, so Back leaves the page. Its row is tinted in the accent. There is no ✕ and no
    place to choose, and the edge is a plain line, not a handle.
  - **On a phone, or a window without room,** the list is alone. A part opens over it as a playlist does, and ✕ goes
    back to the list.
  - **A part belongs to the Settings page.** Going to another page leaves it closed (`keepViewed` does not carry it).
  - **Asked as the app starts** (the owner, 2026-11-07: "a shortcut to the existing controls"; `lib/askAtStart`): where Android may
    stop the app, one sheet asks once, "Keep playing in the background?", its Allow opening Android's own dialog as This device's
    Background row does. Answered or closed it is not asked again, and that row stays the place for it. Notifications are
    Android's own dialog, asked once too.
  - **The parts, in this order:**
    - This device (its name in the row's line; in the app also its player, Stay ready, what is downloaded);
    - Network and Sync (in the app only);
    - Account (who is signed in, the app password, devices and sign-ins);
    - Display (theme, progress bar);
    - then the server's:
      - Connections (servers: address, key, status; Lidarr the same way, shown only when an Incoming library is set;
        under Discovery and metadata, an administrator's Bandcamp row, "Off" or "Held until 14:05", opening its "Use
        Bandcamp" switch, and "Pause background reading" last);
      - Libraries (one row per server library: its use, Main library, Incoming or Not used, and the folder Cratarr sees its
        files in, or a warning when it can't; then the names, the trash, the catalogue status and tag splitting; Own
        music with a switch per account, on until switched off; Disk space, the floor in GB, with the free space);
      - Players;
      - Users (every account, decision 0051, amended 2026-10-19: Cratarr's own, added here with "+ Add user", and a
        directory's, read-only; each with its own page; a user's Room row, "40 of 100 GB", opening its GB);
      - Authentication (decided 2026-10-16, not "Subsonic": the sign-in requirement and the directory; API keys are
        with what uses them, Home Assistant's under Connections, 2026-10-24);
      - Import (plays, favourites, ratings and added dates from a server);
      - Diagnostics.
  - **About** (version, running since, the app's version, licence and source, thanks) is not a part: it is a sheet
    opened from the info button, the own button of the page's floating pill, after its search (lib/AboutSheet; the
    search, lib/settingsSearch, finds the parts holding a row by its name; 2026-10-24).
  - **A group with an order** (Home's Sections, Display's Player and Content) has a reset at the right of its heading
    (lib/settings/OrderReset, the owner 2026-10-24): the order back to its default, Undo in the toast; dimmed while it
    is the default.
  - **One editor.** Each part is its own file (lib/settings/*Part) over one editor (lib/settings/editor), so what is
    changed in one part shows the Save bar in all of them and survives going from one to another.
  - **Saving.** What a part edits is saved with the Save bar at its foot. A part opens on the settings last read
    (reading them checks every connection, which takes seconds) and takes the fresh ones unless something was edited
    meanwhile.
  - Technical details go to About or nowhere. A use is set only there (decision 0009).
- **Settings as Finamp presents them** (the owner, 2026-10-17: "we learn from the way Finamp presents settings and
  deeper settings"; chosen: these three, not a quick-settings card):
  - **One short line, the rest behind an (i).** A setting shows its name and at most one short line; a longer
    explanation opens from an (i) beside it, in a sheet with the setting's name (`lib/MoreInfo`; `more` on
    `lib/Switch`, `lib/SettingRow` and `lib/settings/Item`), as Finamp's subtitle with a more-info dialog. The (i) is
    never inside another control (a switch's row, a field's label): beside it.
  - **Deeper only while it applies.** A setting that only matters while another is on shows only then, and keeps its
    value meanwhile (Network's local address under Prefer local network; Diagnostics' areas under More detail;
    Libraries' format and dot under a used library), as Finamp shows the bitrate only while transcoding is on.
  - **Reset per part.** A part that holds preferences has a Reset in the panel's bar (`lib/settings/reset`): after a
    confirm naming what goes back, its preferences return to their defaults. Never servers, accounts, keys, folders,
    addresses, the sign-in requirement or what was imported: Connections, Libraries, Players, Authentication and its
    Directory have none.
- **A part is groups of rows** (the settings' North Star, the owner 2026-10-19: "a bit of a mess. No streamlined
  style or layout", then "build it"). Every setting is a row; every thing is a row that opens its own page; rows sit
  in plainly titled groups, and nothing else.
  - **The group** (`lib/settings/Group`): a small muted heading, an (i) when it has more to say, then its rows in one
    rounded block with a line between them. Never a card inside a card.
    - What every row of a group shares is said once, in the heading (Players: Speaker delay over each player's row).
    - Where a part's settings are kept is its group's heading ("This browser", "This device"), not a sentence.
  - **The row** (`lib/settings/Item`): its name, at most one short line, and one thing at its end:
    - the switch, the whole row being it;
    - a value and ›, which opens the value's sheet: `lib/settings/ValueSheet` to type it (from the top), or the one-of
      sheet to choose (`lib/settings/ChoiceRow`, any choice of two or more: a row never carries a pill);
    - › alone, which opens a thing's own page;
    - a control of its own: one small button (Check, Remove, Sign out, Revoke);
    - or the row is the act itself: "+ Add …" in the accent, the last row of its group; "Remove …" in red, last on a
      thing's own page, asked again in `lib/settings/ConfirmSheet`.
  - **A thing** (a server, Lidarr, a library, a Kodi, a user) is a row with a dot and its state in the line. It opens
    its own page in the panel (`settings:<part>/<thing>`, a step Back returns from), with back in place of ✕ and its
    name as the title. The page is made the same way.
  - **State** is a dot (on, off, warn, bad) and a line, everywhere: a server's connection, a player online, a key
    shown once.
  - **Fields that go together** (a new password with the current one, a new key) are typed in one sheet
    (`lib/settings/FormSheet`).
  - **Saving is unchanged.** A value taken in its sheet goes into the editor, and the Save bar saves it
    (`lib/settings/SaveBar`). Kodi keeps its own, as it is saved apart. What acts at once still does.

- **Shared pieces, not each page's own layout** (decided 2026-10-16): a sheet's or a setting's card is `lib/Card`
  (its title and a muted note, then what it holds); a setting's row is `lib/SettingRow` (its name at the start, its
  control at the end; where both do not fit, the control goes under the name: the row wraps, no page rule decides it);
  a choice of one as rows is `lib/ChoiceList`; on/off `lib/Switch`. View, More music, Settings' Display and Libraries
  are made of them.
- **Choices: one row, its end says what kind** (the owner, 2026-11-02, 0.14; mockups "Choice sheet mockups"): every
  choice in a sheet, a dropdown or a list is the same row, an icon or cover at its start where it has one, its words
  and a line, and at its end (`lib/ChoiceMark`): a round mark for one of many (a sheet closes on it; the glass
  dropdowns too), a rounded square for several of many (the sheet stays open; select mode, Add to playlist), a switch
  for one setting on or off, a value and › for what opens. The pill (`lib/Seg`) lives only inside a sheet (Download's
  two halves, View, a filter's or an editor's own fields); a row never carries one. Special cases stay special: the
  theme and backdrop pictures, colour swatches, filter chips, ordered on/off lists.
- **Phone check** (`npm run check:phone`, decided 2026-10-16): every page, every part of the settings and an album in
  the panel at 390 px must not scroll sideways (the page, or any box that scrolls up and down); run it after a layout
  change.
- **Scrolling to a thing** (0.13; the owner, 2026-10-30): every scroll the app makes to a thing goes through
  `lib/reveal` (scrollIntoView), and every box that scrolls up and down keeps what is drawn over it as its
  scroll-padding (app.css `html`: the bar, the mini-player and the glass; PlaylistView's `.scroll`: those and a sticky
  action bar), from the same properties its room is made with. So a thing stops whole in sight, never under the chrome;
  no place counts its own offset. A link for one of a list's tracks (a track's Go to album, a track found by global
  search, the player's album) opens the list with `viewFor`: it scrolls to the track, in the middle, and marks it as
  the viewed one is (a border). Beside the panel, the page's list (records, crates, playlists: `data-subject`) brings
  what the panel opened into sight; a list that makes only what is near (lib/nearBlocks) says where with `nearFor`.
- **The glass moves as one** (0.13; the owner, 2026-11-01: "a bottom up guarantee it will always animate smoothly"):
  the floating controls (`lib/NavigationControls`, `lib/ContentControls`) and the bar of pages are glass parts
  (`lib/glassMotion`): a box drawing nothing itself, its `.glass` layer (the blur and colour) and `.shade` (ring and
  shadow) under its children. Whatever changes in one is laid out once, as it ends; then only clip-path, opacity,
  transform and translate move: its glass from the old outline to the new, its children moved, faded in, or a copy of
  one that went faded out, each clipped to the outline. A glass part never animates a size or a place (no `slide`, no
  transition of top, width, padding…); the row follows the bar by `translate`. A blur inside a clipped box sees only
  that box, so no child is clipped by an ancestor: each gets its own clip. `tests/glass-motion` holds it.

## Rows

Every list of things is built from one row (decision 0027, `lib/Row.svelte`), so a playlist, a crate, a file, a track
or a sync target looks and behaves as one kind of thing wherever it is listed.
- **One layout, three sizes.** Left to right: an optional lead (a track's cover, a checkbox), the title (two lines at
  most) with its marks after it and an optional muted line under it, its count and flags at the end of the text, and
  the action on the right. **Medium** on the pages (Playlists, Crates) and **small** in the panel's Export tab are
  Finamp's add-to-playlist tile (tinted in the accent, a divider before the action); **large** in the panel's Tracks,
  Info, Repair and Sync tabs, the crate builder's preview and Health's files is Finamp's list tile (plain, 64 px, a
  60 px cover or a control in front). A track is a large row with its cover (`lib/TrackCover.svelte`).
- **States are the row's:** viewed in the panel or ticked: a border in the accent; holding what plays: a stronger tint;
  not usable now (a missing file, a record with nothing of it on this device with Cratarr away): its contents dimmed (the row
  stays opaque), and it still opens.
- **What is listed has its own row on top of it,** the same wherever it shows: `lib/PlaylistItem.svelte` (the name, the
  pin and own-account marks, the count, a favourite's heart over the problems' dot), `lib/FileItem.svelte` (the file,
  and under it its album folder and what is wrong, or "→ the file a repair points it at"). Where it is decides only
  the size, the second line and the action.
- **A large row's controls may go under its text** when the panel is narrow (Sync's settings, Repair's buttons): a
  row never scrolls sideways.
- **The Library** (decision 0034, `Library.svelte` over `lib/AlbumShelf.svelte`, decision 0028): every record of the
  followed server's used libraries as one list, one of Cratarr's own listed once with every copy in it and showing while
  any copy is in a library switched on (an Incoming copy too), the libraries switched in the filter; the order (Artist,
  Title, Year, Added; Added newest first at first; and by how you used them, decided 2026-10-16: Plays, Last played,
  Rating, most first when chosen, Length, the longest first, the value on a tile's corner pill), Rows, Covers or a
  Table (its columns, Length among them, each also an order), and Size, in columns as the playlist chips are. The
  kinds (Records, Albums, EPs, Singles, Compilations, Classical, Other) are the filter's Type row, chosen beside back
  and in the sidebar; each record in its own kind only, unless the filter's switch says otherwise. Classical opens on
  its composers, each opening their records, its performers the records' second line.
  Rows are extra large rows (the cover, the year after the title, the artist, tracks, the format of the copy that plays
  and when it was added, and an Incoming album's lines: its conversion and how it relates to the kept libraries; a
  record has a dot in its library's colour after its title for each library holding it that is on and foreign to home,
  or for all of them on a card reached with none on (Home's crates, a search). Home is the first kept library in the
  libraries' order, main or own music alike, on or off (the owner, 2026-11-06): it has a dot only beside another kept
  library, so a duplicate shows both. Every other kept library has its dot, so a record only there says where it lies,
  and so has every Incoming one, beside a kept copy too. A server of one library has none, as `lib/copiesRule` says); its menu is the album's one
  menu (above); Covers are tiles (the dot before the title). A row ends in ⋮ (its menu). **Covers** (the owner,
  2026-10-27; `lib/CoverPlay`, `lib/CoverWait`, `lib/PlayingDots`): a tap on a cover opens its album, never plays it;
  a cover that plays has **Play in its upper right corner**, which alone plays, its ring turning while it starts;
  the album that plays has its one playing sign there instead (dots in a wave, as a list's playing track; a tap
  pauses); opening slow (300 ms), the cover dims with everything on it and the ring turns over it, only on the
  cover opened; a cover's picture loading never moves; no heart on a cover. **Select** as on every list: the
  header's icon or a long-press ticks albums (a row lighter edge to edge, a tile bordered, the tick at a row's end or
  over a tile's corner), and the select bar plays, puts next, queues, favours (in the app downloads) the ticked ones,
  one album after another, or opens the menu of one (a tile's menu is this way). Layout and
  size are one choice for every album list, remembered by the browser.
- **One table head** (0.12, `lib/columnHead.ts`): every list with columns has the same head row (Row's head, the same
  height, cover and end space as its rows). A tap on a column's name orders by it, a second turns it round; an arrow
  shows the order, before a number's name and after a word's. Names that are no order stay plain. The list's head
  above (ListHead) keeps the orders that are no column, the count and Select.
- **Tiles** (`lib/Tile.svelte`): Row's sibling for things shown by their picture: the square picture on top, as wide
  as the column the page's Size makes, the title and muted lines under it (an album: its artist only, and the page's
  own lines), what sits over the picture (`over`: an album's Play in its upper right corner, the wait of its
  opening), the action (a tick while selecting) over its lower right corner, and over its upper left one a pill with what
  the list is ordered by when the lines do not say it already (an album list by Year or Added; decided 2026-10-16).
  The album lists' View also has **Dates**: Relative ("3 days ago") or Absolute ("14 Oct"), remembered. Its states are the row's: a border when viewed, a tint when it holds what plays, dimmed when it cannot be used now.
- **A list's sections** (`lib/Section.svelte`): a heading with its count that folds the list, and while open one line
  on what the list is. A selection's Tracks (a section per playlist), the Repair tab's kinds of repair, the Info tab
  for several playlists, Health's kinds of problem (folded at first).

## Gestures

- **Tap does the page's main action** on an item: on Playlists in Quick add, add or remove the playing track (the
  circle; the name views the playlist, in Select ticks it); on the Library view the album in the panel
  (its cover's play icon plays it); on Insights' graph highlight the playlist and its closest playlists.
- **Long-press (right-click with a mouse) opens the item's menu** when the item has more than one other action. Every
  menu is a **bottom sheet like Finamp's track menu** (decision 0021, `lib/MenuSheet.svelte` + `lib/MenuEntry.svelte`),
  the same component on every page: at most 500 px wide, rising from the bottom, a drag handle; the item on a card at
  its top (its image: a cover, or a playlist's mosaic of its first four albums; its title; small chips; for a track
  the heart); its playback actions as a row of large icons with small labels; then the other entries as rows with an
  icon in the accent colour. The sheet takes its look from the item's image (blurred behind it, its accent).
  Which entries a menu has, in which group and order, is one table, `lib/menuTable.ts` (decision 0058, amended
  2026-10-30), for every kind of thing: a track, an album, an artist, a playlist, a crate, a genre, the queue, a
  selection, a Bandcamp preview; a menu decides only which of its entries show. What a menu opened from the
  panel's own rows would show again is left out (an album's track's View album, a genre's track's Go to it). The
  entries come in the table's groups: where the item leads, how one feels about it, collecting it, taking it away
  (Download…, Sync to this device, Share), knowing more, changing it, removing it last.
  **One icon per action** in every menu and bar: Add to queue a list with a plus, Add to playlist the playlists'. A new
  playlist from the queue is the queue's own (its header). In the app (not a browser) a track's, an album's and a viewed playlist's
  menus also have **Download** (an arrow down to a line): its tracks onto the phone, shown on Downloads. **View** (the square with an arrow out of its corner) is every menu's entry
  that shows the item in the panel: a playlist, an album, a track's album (View album). A tap on the backdrop, Esc, Back or dragging the sheet down closes it. With a single
  other action, the long-press does that action directly.
- Inside the sheet: destructive entries last and in red. Spoken as…, Rename, the playlists for a track and
  the delete confirmation are steps inside the same sheet (it grows or shrinks to fit, a back arrow returns), not a
  separate dialog.
- A long-press never also triggers the tap, and suppresses the browser's own menu and text selection.
- **In the panel's track list a long-press starts select mode** (Symfonium's), with that track ticked; the track's menu
  is its ⋮. Several playlists' sections, which have no select mode, keep the long-press menu.

## Words

- Plain words, sentence case ("Add to queue", not "Add To Queue"). No internal terms on screen: not "source",
  "placement", "root", "entry", "line", "sync".
- **Vocabulary:**
  - *track*, *album*, *playlist*.
  - *Main library*, *Incoming*, *Own music* and *Not used*: the library uses, named exactly as in Settings. A library goes
    by its own name ("Delete from Vinyl"), the viewer's own music as "Your music".
  - *copy*: one folder's files of a record, said by its library's name.
  - *missing track*: a playlist line whose file is gone.
  - *player*: an app on a device, written "Finamp on Lenovo Tab".
  - *server*: Jellyfin and the like (not "source").
- **Where a request stands** is the server's `state`, said in one set of words everywhere (0.17, `lib/requestState`):
  the Requests page's rows, Discover's cards, a cover's mark and a record you do not have. Waiting, "Waits for room ·
  101 of 100 GB", "Waits: the server is short of space", Being fetched, Found on Soulseek, Arrived, "Partly there (3 of
  10)", In the library, "Delivered · <when>", Declined, Taken back, Rejected. A card never says a fetcher's own words.
  Requested on a Want comes from the server, by record, never by names. Out of reach a Want says "Wanting needs
  Cratarr." A user takes back her own Wants, waiting ones too; those who answer requests take back anyone's.
- **An Incoming copy's badge** says how it stands against the kept copy (0.17): "Upgrade" where it is better, else
  "In Music", naming the kept copy's library, with why ("lossless, yours is 320 kbps").
- **Counts say what they count:** "in 3 playlists", "12 tracks", "92 missing tracks".
- **Buttons are verbs** saying what happens: "Fix 92 missing tracks", "Delete playlist", not "OK" or "Submit".
- **Help text** is one short line under the thing it explains, only where the label is not enough; more goes behind
  an (i) (Settings as Finamp presents them, above).

## Feedback

- **Writes wait on the device** (0.12, the outbox, `lib/later.svelte.ts`): a favourite, a rating, a playlist change, an
  exclusion or a play is shown at once and kept on the device before it is sent; while Cratarr is out of reach the
  connection line says "N to send", and they go in order when it answers. No notice when they arrive.
- **The queue outlasts the page and the app** (decision 0101, points 14 and 19; `lib/localPlayer`, the app's `QueueKept`): the
  queue that plays is kept on the device, each account's and mode's, the place going on with it, a Play from queue's copy too.
  Cratarr gives its own back as the player connects, with its word on playing on, so the device's is taken up, paused where it
  was, where it cannot be: Cratarr out of reach, or a queue that went on meanwhile, which then reaches Play On with the next report.
- **Cratarr gone while it plays** (the owner, 2026-11-06; `lib/player/holdOn`, the app's `Holding`): what has come of the music
  plays out and the player stops at the place reached, the queue whole, shown as not sounding yet, with nothing said and nothing
  skipped. It asks again, every few seconds at first and at most every half minute, at once when Cratarr answers, and goes
  on by itself; paused, it stays paused. A track on the device plays in its turn; one that is not holds the queue there, whatever
  lies after it, and a tap on a row plays that row.
- **What an action did, or why it failed, is a toast** (`lib/toast.svelte.ts`): one at a time, floating above the
  mini-player, or the bottom edge without it (beside the sidebar from 1024 px), never moving the page. Neutral for done ("Deleted Chill."), amber for
  warnings, red for errors. Done and warnings go after a few seconds; errors stay until dismissed, replaced, or the
  page changes (not when the panel's view comes or goes). Errors say what failed in plain words, never a bare status code.
  A sync asked for by hand (Downloads' Sync now and Retry) always ends in one, whatever it came to (the owner,
  2026-10-24): "Synced", "Up to date", "Synced · 3 failed", "Not synced: waiting for Wi-Fi".
- **Undo is in the toast right after the action, and only there** (decision 0026, `lib/undo.svelte.ts`): every change
  to playlists, crates or Incoming says what it did with Undo (`withUndo`); Undo says "Undone." with Redo; Redo says
  the action's words again, with Undo. A refused undo says why ("It changed since; nothing was undone."). What one tap
  undoes by tapping again (a track into a playlist, a heart, a pin) has no Undo. A move that waits for its files'
  conversion is told when it ends, with its Undo, to the account whose page asked for it (0.17, `lib/jobsTold`); an
  administrator is told of every one. Another's Undo is refused in the server's words ("That isn't yours to undo.").
- **A page's own state stays in place** (`lib/Notice.svelte`): the page could not load *and has nothing to show*, a
  field's question (the Keep year), empty and loading states. Nothing temporary sits in the page: a reload or update
  that fails while the page shows its content is a toast (once, gone when the server answers again), and so is the
  answer to a check (Check connection: connected or why not).
- **Waiting:** a thin bar along the top while something the user asked for loads (`lib/ProgressBar.svelte`): only
  after 300 ms, so quick answers show nothing. Background polling and actions shown at once (the player, playlist
  taps, the favourite) never show it (`quietly` in `api.ts`). The button that was tapped shows a spinner in place of
  its label (`aria-busy` with `disabled`) until the answer.
- **Leaving a panel** (the owner, 2026-10-24: Back the same everywhere). A panel that shows full screen (a phone; a
  window without room beside the page: a playlist, an album, an artist, a crate) has, top left and always there, Back
  and then Home: Back goes to the view before, and from the first one closes the panel; Home goes to Home as the
  navigation does, which the panel covers. Beside the page: ✕, and Back where there is a view before this one; never
  Home. Every mode and view of the panel (Make playlist, Info, Export, Repair, Sync) leaves the same way, in the same
  place.
- **Progress** (the owner, 2026-10-24: one way, not one per page). Work that can count shows one line, "Verb · n of
  N" ("Reading scrobbles · 12,400 of 79,000", "Converting 3 of 12"), with the thin bar under it (`lib/Meter.svelte`;
  a settings row takes it as `progress`). Nothing to count: the line alone ("Matching"), no bar and no percentage. A
  button the work was started from may fill as it goes, with the same words (a download, the menu's Download). Work
  on the server longer than a page should wait for is a task (`app::tasks`, `lib/tasks.svelte.ts`): it starts at once,
  goes on when the page is left, says how far it is on the live channel, and its result waits on its page for an hour.
  The waiting bar and the button's spinner above stay for answers that take seconds.
- **Search: the page finds, the panel narrows** (the owner, 2026-10-25; the pattern for every search to come, a global
  one included). One query, in the pill: the page shows everything that matches, searching deep (a playlist by its
  name or by its tracks, a problem by its items); the item opened in the panel shows what of it matches the same words
  (a playlist's or an album's tracks, a list's rows). Side by side the search field is the page's alone; where the
  panel covers its page (a phone), the panel's pill carries it. Never two search fields for one query.
  Every search reads the words one way and answers in one shape, deep from the server by kind (decision 0072): the
  global search puts the pages' together.
- **A page's work in its pill** (the owner, 2026-10-24: as the search). The page's own button (Look again, Sync now)
  has a ring of the work's progress while it runs. A tap on it unfolds the pill leftwards into the one line and bar
  (above), for four seconds, and folds it again (at once when the work ends); a tap while it shows folds it, and a tap
  while the work runs folded unfolds it again, never starting the work twice. The page shows no line of its own at the top. The search unfolds the same way: its
  field right of the magnifier, inside the pill. Either keeps the pill as it is (its glass, its colours, the other
  buttons in place), and one unfolds at a time: the search button hides while the progress shows, the page's button
  while the search is open.
- **Destructive actions** ask in place, naming what goes ("Delete Chill?"); nothing destructive happens on one tap.
- **Loading** (0.13; the owner, 2026-10-31: "Keep, then spinner at 300 ms"; `lib/loader`, `lib/keepWhile`): one rule for
  every list and place. While what replaces its content is on its way, what it showed stays as it was, not blanked and
  not dimmed, for 300 ms. A quicker answer just takes its place; a slower one finds the loader there, the mark in motion
  (`lib/MarkLoader`, through `lib/Asking` for a list or a sheet's step and `lib/PageLoading` for a whole page or panel),
  large on a page, small in a panel or a sheet, and only those two hold a mark of their own. Under the mark one line
  says what it waits for (`lib/waiting`): the library on this device opening, or a busy Cratarr that answers its health
  and not yet what was asked ("Waiting for Cratarr"). Words typed on keep what was shown and start the 300 ms again. With
  nothing to keep, the loader comes after the same 300 ms, in room kept for it. "None found" never comes before the
  answer. A page or a panel going to something else keeps nothing of the last (`lib/Hold`; the owner, 2026-10-27: never
  old content on navigation): its own background, the same sign after the same 300 ms, then the new content whole.
  **Where the mark sits** (the owner, 2026-11-19): in the middle of its own room, from its top (or what can be seen's)
  to the bottom of what can be seen, as much room above it as below, measured again when what is above it settles.
  The line of what it waits for hangs under the mark without moving it: its room holds both from the start. A list
  that is a page's or a panel's whole content waits as a page does (`lib/Asking` `room="page"`). A section that is
  always one horizontal row has the small mark at its start and its words to the right (`lib/PageLoading` `row`).
  Every loader says what it waits for: where the wait is its own, in its own words ("Reading more tracks: 120 of
  340"). A part of a page that waits (a section, a record's track list) never holds the whole page.
- **Empty:** say why and what to do ("Nothing incoming." / "No Music library is set. Choose one in Settings →
  Libraries.").

## Checking

- Every interface change is looked at on a phone width (390 px) and a desktop width before release, with real
  data, and checked against this file.
