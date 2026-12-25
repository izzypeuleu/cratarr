<script lang="ts" module>
  /** A track the menu is for, when it is not the playing one (a queue row, a playlist row; decision 0023). */
  /** `has_versions`: the library holds other recordings of its work (0.10); absent where the list does not say. */
  export type MenuTrack = {
    source: string;
    id: string;
    name: string;
    artist: string | null;
    album: string | null;
    album_id: string | null;
    has_versions?: boolean;
    duration_secs?: number | null;
    /** Its record's type, as the answer it was built from sends it (GOTO.2): its Go to names it. */
    album_type?: string | null;
    album_secondary?: string[];
  };
  /** Where a queue row's track is: `upcoming` (what comes next, 0 = the next) or `previous` (this device's played ones). */
  export type QueuePlace = { list: 'upcoming' | 'previous'; at: number };
</script>

<script lang="ts">
  // A track's menu (decisions 0019, 0021, 0023): the playing track's (the menu button in the player, a right-click on
  // its cover) or any other's (a long-press on a row). A sheet as Finamp's track menu: the track on the card (with the
  // heart), Play next, Add to queue and Start radio as the large actions, then in the album menu's order: Go to album,
  // Go to its artist and genres, the favourite, Add to playlist (the playlists as toggle cards, a tap adds or removes),
  // Download…, Share, Info, Web search, in the table's order (lib/menuTable). No tempo step (SCENARIOS-DC1b TK7: quiet until 0.19).
  // One track sheet (SCENARIOS-DC1b TK1, TK2): a Cratarr track's entries are its entity's (`GET /api/tracks/{source}/{id}`, from its
  // opener's place; a line with no playable file its line's, TK8), each drawn only where it is sent, in its words (lib/subjectSheet);
  // away, only those the server marked `away` (TK12). The device's own music, another server's mode and a Bandcamp preview are drawn
  // here as before (DOMAIN-CORE §14), and the player's 0.19 entries (the queue's, the Ask's, Always accept). A heart's long-press opens
  // it at its Feel step (`start: 'feel'`): Favourite, the place's crate Excludes, and Exclude this track everywhere as a switch.
  // A Bandcamp preview queues as any track (0.10) and is never downloaded (decision 0071).
  // From a queue row (`queue`) it is about that place in the queue: Play now and Play next (moving it there on this
  // device; again, as a copy, on the server's player, which takes no reorder) as the large actions, and Remove from
  // queue last (this device, as the row's swipe).
  import { addToServerPlaylist, isServerSource, serverStar, serverTrackMenuState } from './serverMode.svelte';
  import { openRadio } from './radioAsk.svelte';
  import { can, findsTracks } from './capabilities.svelte';
  import ReplaceTrackSheet from './ReplaceTrackSheet.svelte';
  import TrackEdit from './TrackEdit.svelte';
  import { leavePlayer } from './navStep.svelte';
  import { port } from './player/port.svelte';
  import {
    coverUrl,
    albumCoverUrl,
    queueTrack,
    setTrackFavorite,
    setTrackMember,
    trackFile,
    trackState,
    getTrackVersions,
    type TrackFile,
    type TrackStateView,
    type TrackVersions,
  } from './api';
  import { openLabelByRef } from './api';
  import { recordOf } from './cache.svelte';
  import { labelOpenLink, labelSubject } from './labelPage';
  import { playCollection } from './play.svelte';
  import MenuCards from './MenuCards.svelte';
  import MenuGroup from './MenuGroup.svelte';
  import { BANDCAMP, previewPage } from './bandcampPreview';
  import DiscoverEntries from './DiscoverEntries.svelte';
  import DownloadEntry from './DownloadEntry.svelte';
  import { heardOf } from './waveforms.svelte';
  import { withHeard } from './trackFacts.svelte';
  import type { IconName } from './Icon.svelte';
  import Asking from './Asking.svelte';
  import Notice from './Notice.svelte';
  import { goToArtist as showArtist, mainArtist } from './albums.svelte';
  import { player, refresh } from './live.svelte';
  import { excludedGloballyOf, loadExcludedIds, setExcludedGlobally } from './exclusions.svelte';
  import DownloadStep from './DownloadStep.svelte';
  import MenuTable from './MenuTable.svelte';
  import { goToName, ICON_OF, inOrder, type EntryId } from './menuTable';
  import MenuEntry from './MenuEntry.svelte';
  import SnippetStrip from './SnippetStrip.svelte';
  import { endSnippet, fromLabel, heardShare, snippetable, snippetOn, startOf, toggleSnippet, type SnippetTrack } from './snippetPlayer.svelte';
  import SnippetMark from './SnippetMark.svelte';
  import { prefs } from './prefs.svelte';
  import PlaylistToggles from './PlaylistToggles.svelte';
  import MenuSheet from './MenuSheet.svelte';
  import { shownCover, favorite, favoriteUnread, pending, playing, toggleFavorite } from './remote.svelte';
  import { enqueue, moveUpcoming, removeUpcoming, tapQueue } from './localPlayer.svelte';
  import { playUpcoming } from './remote.svelte';
  import { setPlayingMember, shownPlaylists } from './output.svelte';
  import { setFavorite } from './favourites.svelte';
  import { toast } from './toast.svelte';
  import { tickWords } from './playlistUndo';
  import { withUndo } from './undo.svelte';
  import { albumSubject, artistOf, panel, viewFor, viewOver } from './panel.svelte';
  import { linkTo } from './addresses';
  import { share } from './share';
  import { crateOf, genreOf, viewGenre } from './crates.svelte';
  import { likeChip } from './quickCrate';
  import { grabCrate } from './quickCrates.svelte';
  import { lineEntity, trackEntity, type TrackEntity } from './api';
  import { reach } from './reach.svelte';
  import { asksServer, awayOffered, heartEntry, offered, opensOf, sends, trackQuery, type Offer, type TrackPlace } from './subjectSheet';
  import { CRATE } from './crates.svelte';
  import { openTab, viewPlaylist } from './panel.svelte';
  import { askFor, followingNow } from './following.svelte';
  import { mine, setAutoAccept } from './mySettings.svelte';
  import { creditsOf } from './artistCredits';
  import { excludedArtists, excludedEverywhere, loadCrateArtists, loadExcludedArtists, notInThisCrate, setExcludedEverywhere, setNotInCrate } from './excludedArtists.svelte';
  import { errorWords } from './said';

  let {
    onclose,
    track = null,
    start = 'menu',
    queue: place = null,
    onplaylists = null,
    outs = [],
    crate = null,
    asker = null,
    opened = null,
    line = null,
    feelOuts = [],
    startHere = null,
  }: {
    onclose: () => void;
    track?: MenuTrack | null;
    /** `versions`: its Other versions at once (an album's row's mark, lib/PlaylistView). */
    start?: 'menu' | 'lists' | 'versions' | 'feel';
    queue?: QueuePlace | null;
    /** Opened from a component over the whole page (the full player): its playlists' step offers the Playlists page. */
    onplaylists?: (() => void) | null;
    /** Opened on a list one can take it out of: Remove from a playlist, Exclude from a crate (the track, its album), as
     *  a swipe left does there (the owner, 2026-10-19). */
    outs?: { label: string; icon: IconName; run: () => void }[];
    /** A track asked for of one's own player (0.10): the user who asked, whose tracks may be accepted at once. */
    asker?: string | null;
    /** Opened in a crate (its id): its artists Not in this crate (0.10, decision 0083). */
    crate?: string | null;
    /** Where it opens from, as its opener says it (SCENARIOS-DC1b TK2's `from` and `in`). None: what plays and a queue row from the
     *  player, a crate's row from its crate, else as a search's. */
    opened?: TrackPlace | null;
    /** A playlist's line with no playable file (TK8): its sheet is its line's, by the line's own id. */
    line?: { playlist: string; entry: string } | null;
    /** A heart's sheet (TK1): the Excludes of the place it was pressed in, its Feel step's only. */
    feelOuts?: { label: string; icon: IconName; run: () => void }[];
    /** Opened from a list: that list played from this track, its Play from here (SCENARIOS-HP HP12; a row's tap plays the
     *  track alone). None elsewhere. */
    startHere?: (() => void) | null;
  } = $props();
  function fromHere() {
    const play = startHere;
    onclose();
    play?.();
  }
  // Its artists left out everywhere or of the crate it is opened in (0.10, decision 0083): read as the menu opens.
  loadExcludedArtists();
  $effect(() => {
    if (crate) loadCrateArtists(crate);
  });
  // The track's own, from its source's list of tracks excluded everywhere (its switch, the owner 2026-10-31).
  $effect(() => {
    const source = t?.source;
    if (source && source !== 'device') loadExcludedIds(source);
  });
  /** Following someone (0.10): Play next and Add to queue ask them instead. */
  const followed = $derived(followingNow());
  async function ask(how: 'next' | 'last') {
    const tr = t;
    if (!tr) return;
    onclose();
    try {
      await askFor([{ source: tr.source, id: tr.id, name: tr.name, artist: tr.artist, album: tr.album, album_id: tr.album_id }], how);
    } catch (e) {
      toast.fail(e, "It couldn't be asked for");
    }
  }

  const np = $derived(playing());
  /** The menu is for what plays (no track given, or the given one plays); a queue row is always its own place. */
  const forPlaying = $derived(!place && (!track || (!!np && np.source === track.source && np.id === track.id)));
  const t = $derived<MenuTrack | null>(forPlaying ? np : track);
  /** Its record's one entity (Cratarr's own), read through the one cache: its labels' Go to (LBL.4), one per label, by the
   *  record's own links (never by name). */
  const trackRecord = recordOf(() => (t?.source === 'cratarr' && t.album_id ? { id: t.album_id, place: { from: 'library' } } : null));
  const labelLinks = $derived(trackRecord.shown?.entity?.links.filter((l) => l.name === 'go_label') ?? []);
  /** Find a better copy open (lib/ReplaceTrackSheet), in the menu's place. */
  let betterOpen = $state(false);
  let editOpen = $state(false);

  /** One of the device's own (local mode, decision 0052): none of Cratarr's (hearts, playlists, downloads, share,
   *  details); Play next, Add to queue, its album and artist, the web search. */
  /** A server's track in its mode (decision 0098): as the device's own, nothing of Cratarr's; its heart its star
   *  there, Add to playlist that server's. */
  const onServer = $derived(isServerSource(t?.source));
  const onDevice = $derived(t?.source === 'device' || onServer);
  // Another track's playlists and heart, asked for when its menu opens.
  let other = $state<TrackStateView | null>(null);
  let otherFailed = $state(false);
  $effect(() => {
    if (forPlaying || !track || track.source === 'device' || line) return;
    const { source, id } = track;
    (isServerSource(source) ? serverTrackMenuState(source, id) : trackState(source, id)).then(
      (v) => (other = v),
      (e) => {
        otherFailed = true;
        toast.fail(e, "This track's playlists couldn't be loaded");
      },
    );
  });
  /** Opened at its playlists (a row's mark): their place holds the wait, never "0 playlists" before the answer. */
  const listsWait = $derived(!forPlaying && !!track && track.source !== 'device' && !other && !otherFailed);

  // Its entity (TK2, TK8): the server's sheet for this viewer from this place; Cratarr's own tracks only (§14).
  const server = $derived(!!line || (!!t && asksServer(t.source, isServerSource)));
  const at = $derived<TrackPlace>(opened ?? (forPlaying || place ? { from: 'player' } : crate ? { from: 'crate', in: crate } : { from: 'search' }));
  const entityKey = $derived(line ? `line\n${line.playlist}\n${line.entry}` :server && t ? `track\n${t.source}\n${t.id}\n${trackQuery(at)}` : null);
  let entity = $state<TrackEntity | null>(null);
  $effect(() => {
    const k = entityKey;
    entity = null;
    if (!k) return;
    const [kind, a, b, q] = k.split('\n');
    let gone = false;
    const asked = kind === 'line' ? lineEntity(a, b) : trackEntity(a, b, Object.fromEntries(new URLSearchParams(q)) as TrackPlace);
    asked.then(
      (e) => !gone && (entity = e),
      (e) => !gone && toast.fail(e, "This track's sheet couldn't be read"),
    );
    return () => (gone = true);
  });
  /** What its entity offers for entry `e` (lib/subjectSheet), and whether it sends action `name`. */
  const offers = (e: EntryId) => offered(entity, e);
  // Drawn by its entity once read, and while it is asked with Cratarr in reach. Away with none read (no kept entity yet: DC1b.4's
  // `/api/kept` half), the page draws today's away set (lib/menuTable DEVICE_AWAY), so nothing that works away today goes.
  const byServer = $derived(server && (entity !== null || !reach.away));
  const large = (name: string) => !byServer || !!sends(entity, name);
  /** An artist's name an entry acts on: the name its action carries. */
  const nameIn = (o: Offer) => ('fields' in o && o.fields?.name) || o.title;
  /** A link followed: a record, an artist by its id, a genre's or another crate, Sounds like this, an outside search. */
  function go(o: Offer) {
    const to = opensOf(o.href);
    const tr = t;
    if (o.name === 'sounds_like') return goToLike();
    onclose();
    if (to?.kind === 'outside') return void window.open(to.url, '_blank', 'noopener');
    // From the full-screen player: it closes once what it opens shows, or it would cover it.
    leavePlayer();
    if (to?.kind === 'album') viewFor(albumSubject(to.source, to.id), tr?.id ?? '');
    else if (to?.kind === 'artist') showArtist(to.source, to.id);
    else if (to?.kind === 'crate') {
      const g = genreOf(to.id);
      if (g !== null) viewGenre(g);
      else viewPlaylist(CRATE + to.id);
    }
  }
  const GO_ICON: Partial<Record<EntryId, IconName>> = { goAlbum: ICON_OF.album, goArtist: ICON_OF.artist, goGenre: ICON_OF.genre, soundsLike: ICON_OF.soundsLike, webSearch: 'search', geniusSearch: 'search' };
  /** A line's Repair… (TK8): its playlist's Repair tab. */
  function repair() {
    const l = line;
    onclose();
    if (l) openTab([l.playlist], 'repair');
  }

  const src = $derived(
    forPlaying ? shownCover() : track ? (track.album_id ? albumCoverUrl(track.source, track.album_id) : coverUrl(track)) : null,
  );
  const addable = $derived(forPlaying ? !!np?.addable : !!other?.addable);
  /** The track's album, for Go to album: as the track came, else as the server says. */
  const albumId = $derived(t?.album_id ?? (forPlaying ? null : (other?.album_id ?? null)));
  // Opened from a row of what the panel shows (a playlist's, an album's, a genre's, an artist's): what it shows already
  // is not offered again (from the player or the queue it is: they cover the panel).
  const fromPanel = $derived(!!track && !place && !forPlaying);
  const viewedArtist = $derived(artistOf(panel.viewed));
  const viewedGenre = $derived(genreOf(crateOf(panel.viewed)));
  function viewAlbum() {
    if (!t || !albumId) return;
    const subject = albumSubject(t.source, albumId);
    onclose();
    // From the full-screen player: it closes once the album shows (lib/navStep), or it would cover it.
    leavePlayer();
    viewFor(subject, t.id);
  }
  const heartOn = $derived(forPlaying ? favorite() : !!other?.favorite);
  /** Its favourite is still being read, or asked for again: the entry waits in its place, disabled. */
  const heartUnread = $derived(forPlaying ? favoriteUnread() : server && !line && !other && !otherFailed);
  const heartShown = $derived(heartEntry(forPlaying ? np?.favorite : other?.favorite, heartUnread) !== null);
  const busy = $derived(forPlaying ? pending() : !other);
  const heartBusy = $derived(busy || heartUnread);
  // Playlists holding the track first, then the rest by name.
  // In the order its Add to playlist's header says (lib/PlaylistToggles).
  const playlists = $derived(forPlaying ? shownPlaylists() : (other?.playlists ?? []));

  // The step it opens on; later steps are the sheet's own.
  // svelte-ignore state_referenced_locally
  let step = $state<'menu' | 'lists' | 'details' | 'download' | 'versions' | 'feel'>(start);
  // Other versions (0.10): the library's other recordings of its work (MusicBrainz's work links), asked as the menu
  // opens where the list says there are some, or does not say (a server without them answers 404: none shown).
  let versions = $state<TrackVersions | null>(null);
  // Answered (with none, or failed): what a sheet opened at its versions says then; failed, why, never "No other
  // versions found." (the owner, 2026-11-02: errors are never shown as nothing).
  let versionsAnswered = $state(false);
  let versionsError = $state<string | null>(null);
  let versionsAgain = $state(0);
  // Asked again only for another track, as `details` below (the playing track's view is new at every report).
  const versionsOf = $derived(t && !line && t.source === 'cratarr' && t.has_versions !== false && can('other_versions') !== false ? `${t.source}\n${t.id}` : null);
  $effect(() => {
    const key = versionsOf;
    void versionsAgain;
    versions = null;
    versionsAnswered = false;
    versionsError = null;
    if (!key) return void (versionsAnswered = true);
    const [source, id] = key.split('\n');
    let gone = false;
    getTrackVersions(source, id).then(
      (v) => {
        if (gone) return;
        if (v?.versions?.length) versions = v;
        versionsAnswered = true;
      },
      (e) => !gone && ((versionsError = errorWords(e, "Other versions couldn't be read.")), (versionsAnswered = true)),
    );
    return () => (gone = true);
  });
  /** A version tapped: it plays now. */
  function playVersion(v: TrackVersions['versions'][number]) {
    onclose();
    playCollection({ kind: 'tracks', source: v.source, ids: [v.id] }, 'play', v.title).catch((e) => toast.fail(e, 'Could not start playing'));
  }

  // Go to artist: the artist's panel (lib/albums goToArtist). A "feat." credit is left out: the albums are under the
  // main artist.
  const artistName = $derived(mainArtist(t?.artist));
  /** The artists its credit names, each on its own (feat., &, with…: decision 0083's split). */
  const credited = $derived(creditsOf(t?.artist));
  function goToArtist() {
    // Read before closing, as every action here: the opener drops the menu's track on close.
    const name = artistName;
    const source = t?.source;
    if (!name || !source) return;
    onclose();
    showArtist(source, name);
  }

  // Share: the track in words, and its album's link here (a track has no page of its own; lib/share.ts).
  function shareIt() {
    if (!t) return;
    const { source, name, artist, album_id } = t;
    onclose();
    // A Bandcamp preview's link is its album's page there, not one of Cratarr's (the owner, 2026-10-25).
    const url = bandcampPage ?? (album_id ? linkTo('library', albumSubject(source, album_id)) : null);
    share(name, [artist, name].filter(Boolean).join(' – '), url);
  }

  // A Bandcamp preview (decision 0071): its album's page, for its Discover group (lib/DiscoverEntries) and Share.
  const bandcampPage = $derived(t?.source === BANDCAMP ? previewPage(t.id) : null);

  // Web search: the track's artist and title, in a new tab (the app opens it outside).
  function webSearch() {
    if (!t) return;
    const words = [t.artist, t.name].filter(Boolean).join(' ');
    window.open(`https://duckduckgo.com/?q=${encodeURIComponent(words)}`, '_blank', 'noopener');
    onclose();
  }
  function geniusSearch() {
    if (!t) return;
    const words = [t.artist, t.name].filter(Boolean).join(' ');
    window.open(`https://genius.com/search?q=${encodeURIComponent(words)}`, '_blank', 'noopener');
    onclose();
  }

  // The file as it is, read as the menu opens: its genres for Go to genre, and Details.
  let details = $state<TrackFile | null>(null);
  // Failed: why, in its words (the server's, or what failed), in a Notice that says it to the log; Try again asks again.
  let detailsFailed = $state<string | null>(null);
  let detailsAgain = $state(0);
  // Read again only for another track: the playing track's view is made anew at every report of the player (its
  // position), and reading on each made the genres' entries come and go (and asked the server again and again).
  // Of the copy that streams, the playing track's Play from (the owner, testing 0.16.0: the main copy's were shown).
  const fileOf = $derived(t && !line ? `${t.source}\n${t.id}\n${(forPlaying && np?.from) || ''}` : null);
  $effect(() => {
    const key = fileOf;
    void detailsAgain;
    details = null;
    detailsFailed = null;
    if (!key) return;
    const [source, id, from] = key.split('\n');
    trackFile(source, id, from || undefined).then(
      (d) => {
        if (fileOf === key) details = d;
      },
      (e) => {
        if (fileOf === key) detailsFailed = errorWords(e, "The file's details couldn't be read.");
      },
    );
  });
  // Its snippet (0.12, lib/snippetPlayer; Settings › This device › Snippets in menus): not the playing track's, nor the
  // device's own music; its length as listed, else as its file says. Heard only from Play snippet (the owner,
  // 2026-10-31: the menu plays nothing by itself), ended as the menu closes or shows another track.
  const snip = $derived.by((): SnippetTrack | null => {
    if (!t || line || forPlaying || !prefs.snippetsInMenus || !snippetable(t) || !large('snippet')) return null;
    const duration_secs = t.duration_secs ?? (details?.duration_ms ? details.duration_ms / 1000 : null);
    return { source: t.source, id: t.id, name: t.name, duration_secs };
  });
  const snipKey = $derived(snip ? `${snip.source}/${snip.id}/${snip.duration_secs ?? ''}` : null);
  $effect(() => {
    if (!snipKey) return;
    return () => endSnippet();
  });
  function showDetails() {
    step = 'details';
  }
  /** Go to genre: the track's first genres, each opening in the panel. */
  const genres = $derived((details?.genres ?? []).slice(0, 2));
  /** A label's page (LBL.4): by its id; one the record names by a reference alone, found or made by it first. */
  function goToLabel(l: { href: string; title: string }) {
    onclose();
    leavePlayer();
    const byRef = labelOpenLink(l);
    if (!byRef) return void viewOver(l.href);
    openLabelByRef(byRef).then(
      ({ id }) => viewOver(labelSubject(id)),
      (e) => toast.fail(e, "It couldn't be opened"),
    );
  }
  function goToGenre(name: string) {
    onclose();
    // From the full-screen player: it closes once the genre shows, or it would cover it.
    leavePlayer();
    viewGenre(name);
  }
  /** Sounds like it: the panel's builder, its sentence with the track as its "like" term (0.12; the owner: one way to make a
   *  crate), to refine or save; Cratarr's own, which AudioMuse hears. */
  function goToLike() {
    // Read before closing: closing lets go of the track.
    const chip = likeChip('track', t!.id, t!.name);
    onclose();
    leavePlayer();
    grabCrate([chip]);
  }
  const plays = $derived(forPlaying ? (np?.info?.play_count ?? null) : (other?.info?.play_count ?? null));
  const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
  const day = (s: number) => new Date(s * 1000).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
  function facts(file: TrackFile): [string, string][] {
    const d = (t && withHeard(file, heardOf(t.source, t.id))) || file;
    const channels = d.channels === 1 ? 'mono' : d.channels === 2 ? 'stereo' : d.channels ? `${d.channels} channels` : null;
    const audio = [
      d.format,
      d.bit_depth ? `${d.bit_depth}-bit` : null,
      d.sample_rate_hz ? `${+(d.sample_rate_hz / 1000).toFixed(1)} kHz` : null,
      d.bitrate_kbps ? `${d.bitrate_kbps} kbps` : null,
      channels,
    ].filter(Boolean);
    const out: [string, string][] = [];
    if (audio.length) out.push(['Audio', audio.join(' · ')]);
    if (d.duration_ms) out.push(['Length', clock(d.duration_ms / 1000)]);
    if (d.bpm) out.push(['Tempo', `${d.bpm} BPM`]);
    if (d.size) out.push(['Size', `${(d.size / 1e6).toFixed(1)} MB`]);
    if (plays !== null) out.push(['Plays', String(plays)]);
    if (d.added) out.push(['Added', day(d.added)]);
    // A Bandcamp preview has no file of Cratarr's: its page there (decision 0071).
    out.push(t?.source === BANDCAMP ? ['Bandcamp', d.path] : ['File', d.folder ? `${d.folder}/${d.path}` : d.path]);
    for (const tag of d.tags) out.push([tag.name, tag.value]);
    return out;
  }
  let working = $state(false);

  async function heart() {
    if (forPlaying) return toggleFavorite();
    if (!track || !other || other.favorite === null) return;
    if (isServerSource(track.source)) {
      const [source, id, on] = [track.source, track.id, !other.favorite];
      return serverStar(source, 'track', id, on).then(
        () => other && (other = { ...other, favorite: on }),
        (e) => toast.fail(e, "The favourite didn't change"),
      );
    }
    try {
      other = await setTrackFavorite(track.source, track.id, !other.favorite);
      // The rows' hearts show it too.
      if (other.favorite !== null) setFavorite(track.source, track.id, other.favorite);
      refresh();
    } catch (e) {
      toast.fail(e, "The favourite didn't change");
    }
  }

  // A queue row's actions.
  // The queue's own rows move where the page holds it.
  const here = $derived(port().queue() !== null);
  // Each action reads what it is for before closing: the opener drops the menu's track and place on close.
  async function playNow() {
    const at = place;
    if (!at) return;
    onclose();
    try {
      if (at.list === 'previous') tapQueue(at.at);
      else await playUpcoming(at.at);
    } catch (e) {
      toast.fail(e, "The player didn't go to that track");
    }
  }
  async function playNextFromQueue() {
    const at = place;
    if (!at) return;
    // On this device an upcoming track moves to be next; otherwise (a played one, the server's player) a copy goes next.
    if (here && at.list === 'upcoming') {
      onclose();
      moveUpcoming(at.at, 0);
      return;
    }
    await queue('next');
  }
  function removeFromQueue() {
    const at = place;
    if (!at || !here || at.list !== 'upcoming') return;
    onclose();
    removeUpcoming(at.at);
  }
  const movesHere = $derived(!!place && here && place.list === 'upcoming');

  /** Radio from this track (decision 0036): tracks like it play, and the radio goes on. Cratarr's own tracks only. */
  const radioFrom = $derived(port().radio && t?.source === 'cratarr');
  async function radio() {
    const tr = t;
    if (!tr) return;
    onclose();
    try {
      openRadio({ name: tr.name, kind: 'track', within: null, seed: async () => [tr.id] });
    } finally {
      working = false;
    }
  }

  async function queue(how: 'next' | 'last') {
    const tr = t;
    if (!tr) return;
    working = true;
    onclose();
    try {
      await port().enqueueOne({ source: tr.source, id: tr.id, name: tr.name, artist: tr.artist, album: tr.album, album_id: tr.album_id }, how);
      toast.show({ text: how === 'next' ? 'Plays next.' : 'Added to the queue.', tone: 'done' });
      setTimeout(refresh, 700);
    } catch (e) {
      toast.fail(e, how === 'next' ? "It couldn't be put next" : "It couldn't be added to the queue");
    } finally {
      working = false;
    }
  }

  async function toggle(id: string, member: boolean) {
    if (!t || busy) return;
    try {
      if (forPlaying) await setPlayingMember(id, !member);
      else if (track) {
        other = await setTrackMember(track.source, track.id, id, !member);
        // Its Undo (TK5).
        withUndo(tickWords(other.playlists.find((p) => p.id === id)?.name ?? 'the playlist', !member), [other.undo]);
        refresh();
      }
    } catch (e) {
      toast.fail(e, member ? "It couldn't be taken out" : "It couldn't be added");
    }
  }
</script>

{#snippet entry(e: EntryId)}
  {#if !t}
    <!-- Nothing to show. -->
  {:else if byServer && e !== 'alwaysAccept' && e !== 'removeFromQueue'}
    <!-- The server's sheet (TK2): each entry only where its entity sends it, in its words. -->
    {#if e === 'goAlbum' || e === 'goArtist' || e === 'goGenre' || e === 'soundsLike' || e === 'webSearch' || e === 'geniusSearch'}
      {#each offers(e) as o (o.title)}<MenuEntry icon={GO_ICON[e] ?? 'search'} label={o.title} onclick={() => go(o)} />{/each}
    {:else if e === 'otherVersions'}
      {#if versions && offers(e).length}<MenuEntry icon={ICON_OF.versions} label={offers(e)[0].title} onclick={() => (step = 'versions')} />{/if}
    {:else if e === 'favourite'}
      {#if offers(e).length && heartShown}<MenuEntry icon="heart" label={offers(e)[0].title} switched={heartOn} disabled={heartBusy} onclick={heart} />{/if}
    {:else if e === 'excludeEverywhere'}
      {#if offers(e).length && excludedGloballyOf(t.source, t.id) !== null}
        {@const out = !!excludedGloballyOf(t.source, t.id)}
        <MenuEntry icon="ban" label={offers(e)[0].title} switched={out} onclick={() => setExcludedGlobally(t.source, t.id, !out)} />
      {/if}
    {:else if e === 'excludeArtist'}
      {#if excludedArtists.everywhere !== null}
        {#each offers(e) as o (o.title)}
          {@const a = nameIn(o)}
          {@const on = excludedEverywhere(a)}
          <MenuEntry icon="ban" label={o.title} switched={on} onclick={() => setExcludedEverywhere(a, !on)} />
        {/each}
      {/if}
    {:else if e === 'notInCrate'}
      {#if crate && excludedArtists.crates[crate]}
        {#each offers(e) as o (o.title)}
          {@const a = nameIn(o)}
          {@const out = notInThisCrate(crate, a)}
          <MenuEntry icon="crateOut" label={o.title} switched={out} onclick={() => setNotInCrate(crate, a, !out)} />
        {/each}
      {/if}
    {:else if e === 'addToPlaylist'}
      {#if offers(e).length}<MenuEntry icon="playlists" label={offers(e)[0].title} onclick={() => (step = 'lists')} />{/if}
    {:else if e === 'download'}
      {#if offers(e).length}<MenuEntry icon="arrowDownToLine" label={offers(e)[0].title} onclick={() => (step = 'download')} />{/if}
    {:else if e === 'share'}
      {#if offers(e).length}<MenuEntry icon="share" label={offers(e)[0].title} onclick={shareIt} />{/if}
    {:else if e === 'info'}
      {#if offers(e).length}<MenuEntry icon="info" label={offers(e)[0].title} onclick={showDetails} />{/if}
    {:else if e === 'edit'}
      {#if offers(e).length && t.album_id}<MenuEntry icon="pencil" label={offers(e)[0].title} onclick={() => (editOpen = true)} />{/if}
    {:else if e === 'betterCopy'}
      {#if offers(e).length && t.album_id && findsTracks()}<MenuEntry icon="search" label={offers(e)[0].title} onclick={() => (betterOpen = true)} />{/if}
    {:else if e === 'repair'}
      {#if offers(e).length && line}<MenuEntry icon="repairs" label={offers(e)[0].title} onclick={repair} />{/if}
    {:else if e === 'removeFromList'}
      <!-- Its place's own (TK2's context): what the opener takes it out with, where the server offers it. -->
      {#if offers(e).length}
        {#each outs as o (o.label)}
          <MenuEntry
            icon={o.icon}
            label={o.label}
            danger
            onclick={() => {
              o.run();
              onclose();
            }}
          />
        {/each}
      {/if}
    {/if}
  {:else if e === 'goAlbum'}
    {#if albumId && !(fromPanel && panel.viewed === albumSubject(t.source, albumId))}
      <MenuEntry icon={ICON_OF.album} label={goToName(t.album_type, t.album_secondary)} onclick={viewAlbum} />
    {/if}
  {:else if e === 'goArtist'}
    {#if artistName && !(fromPanel && viewedArtist?.source === t.source && viewedArtist?.name === artistName)}
      <MenuEntry icon={ICON_OF.artist} label="Go to {artistName}" onclick={goToArtist} />
    {/if}
  {:else if e === 'goLabel'}
    {#each labelLinks as l (l.href)}<MenuEntry icon={ICON_OF.label} label={l.title} onclick={() => goToLabel(l)} />{/each}
  {:else if e === 'goGenre'}
    {#each genres.filter((g) => !(fromPanel && g === viewedGenre)) as g (g)}
      <MenuEntry icon={ICON_OF.genre} label="Go to {g}" onclick={() => goToGenre(g)} />
    {/each}
  {:else if e === 'soundsLike'}
    {#if t.source === 'cratarr'}<MenuEntry icon={ICON_OF.soundsLike} label="Sounds like this" onclick={goToLike} />{/if}
  {:else if e === 'otherVersions'}
    {#if versions}<MenuEntry icon={ICON_OF.versions} label="Other versions" onclick={() => (step = 'versions')} />{/if}
  {:else if e === 'discover'}
    <!-- A preview's Want is its album's, by the album's own artist as its page says it (W12): never the track's. -->
    {#if !onServer}<DiscoverEntries page={bandcampPage} {onclose} />{/if}
  {:else if e === 'favourite'}
    {#if heartShown}<MenuEntry icon="heart" label="Favourite" switched={heartOn} disabled={heartBusy} onclick={heart} />{/if}
  {:else if e === 'excludeEverywhere'}
    <!-- Feel (decision 0058): this track out everywhere, a switch beside its artists' (the owner, 2026-10-31), shown once
         its source's list says which way it stands. -->
    {#if !onDevice && excludedGloballyOf(t.source, t.id) !== null}
      {@const out = !!excludedGloballyOf(t.source, t.id)}
      <MenuEntry icon="ban" label="Exclude this track everywhere" switched={out} onclick={() => setExcludedGlobally(t.source, t.id, !out)} />
    {/if}
  {:else if e === 'excludeArtist'}
    {#if !onDevice && t.source !== BANDCAMP && excludedArtists.everywhere !== null}
      {#each credited as a (a)}
        {@const on = excludedEverywhere(a)}
        <MenuEntry icon="ban" label="Exclude {a} everywhere" switched={on} onclick={() => setExcludedEverywhere(a, !on)} />
      {/each}
    {/if}
  {:else if e === 'notInCrate'}
    {#if crate && excludedArtists.crates[crate]}
      {#each credited as a (a)}
        {@const out = notInThisCrate(crate, a)}
        <MenuEntry icon="crateOut" label="{a} not in this crate" switched={out} onclick={() => setNotInCrate(crate, a, !out)} />
      {/each}
    {/if}
  {:else if e === 'addToPlaylist'}
    {#if addable}<MenuEntry icon="playlists" label="Add to playlist" onclick={() => (step = 'lists')} />{/if}
  {:else if e === 'download'}
    {#if onServer}
      <!-- A server's track (decision 0098): downloaded from that server, kept for its mode. -->
      <DownloadEntry tracks={[{ source: t.source, id: t.id, name: t.name, artist: t.artist, album: t.album, album_id: t.album_id ?? null }]} />
    {:else if !onDevice && t.source !== BANDCAMP}<MenuEntry icon="arrowDownToLine" label="Download…" onclick={() => (step = 'download')} />{/if}
  {:else if e === 'share'}
    {#if !onDevice}<MenuEntry icon="share" label="Share" onclick={shareIt} />{/if}
  {:else if e === 'info'}
    {#if !onDevice}<MenuEntry icon="info" label="Info" onclick={showDetails} />{/if}
  {:else if e === 'webSearch'}
    <MenuEntry icon="search" label="Web search" onclick={webSearch} />
  {:else if e === 'geniusSearch'}
    <MenuEntry icon="search" label="Genius search" onclick={geniusSearch} />
  {:else if e === 'alwaysAccept'}
    {#if asker}
      {@const on = mine.autoAccept.includes(asker)}
      <MenuEntry icon="thumbsUp" label={`Always accept from ${asker}`} switched={on} onclick={() => void setAutoAccept(asker, !on)} />
    {/if}
  {:else if e === 'removeFromQueue'}
    {#if movesHere && !forPlaying}<MenuEntry icon="trash" label="Remove from queue" danger onclick={removeFromQueue} />{/if}
  {:else if e === 'removeFromList'}
    {#each outs as o (o.label)}
      <MenuEntry
        icon={o.icon}
        label={o.label}
        danger
        onclick={() => {
          o.run();
          onclose();
        }}
      />
    {/each}
  {/if}
{/snippet}

{#if t && betterOpen && t.album_id}
  <!-- A better copy of it (0.9.8, lib/ReplaceTrackSheet): the menu gives way to it. -->
  <ReplaceTrackSheet source={t.source} album={{ id: t.album_id, title: t.album ?? '' }} replace={{ source: t.source, id: t.id }} {onclose} />
{:else if t && editOpen && t.album_id}
  <!-- Its own words (decision 0097, lib/TrackEdit): the menu gives way to it. -->
  <TrackEdit source={t.source} id={t.id} album={t.album_id} title={t.name} artist={t.artist} {onclose} />
{:else if t}
  <MenuSheet
    label={t.name}
    {onclose}
    images={src ? [src] : []}
    title={t.name}
  item={{ title: t.name, by: t.artist }}
    chips={line && entity?.state.words ? [entity.state.words] : [t.artist, t.album].filter((c): c is string => !!c)}
    heart={heartShown ? { on: heartOn, disabled: heartBusy, toggle: heart } : null}
    actions={step === 'download' || step === 'feel'
      ? []
      : step === 'lists' && onplaylists
      ? [
          {
            icon: 'playlists',
            label: 'Playlists',
            onclick: () => {
              onplaylists();
              onclose();
            },
          },
        ]
      : step !== 'menu'
        ? []
        : place && !forPlaying
        ? inOrder('track', [
            { icon: 'play', label: 'Play now', onclick: playNow, disabled: working },
            { icon: 'playNext', label: movesHere ? 'Play next' : 'Play again next', onclick: playNextFromQueue, disabled: working },
            ...(radioFrom ? [{ icon: 'radio' as const, label: 'Start radio', onclick: radio, disabled: working }] : []),
          ])
        : followed
        ? inOrder('track', [
            { icon: 'playNext', label: 'Ask to play next', onclick: () => ask('next'), disabled: working },
            { icon: 'listAdd', label: 'Ask to add to queue', onclick: () => ask('last'), disabled: working },
          ])
        : inOrder('track', [
            ...(startHere ? [{ icon: 'play' as const, label: 'Play from here', onclick: fromHere, disabled: working }] : []),
            ...(large('play_next') ? [{ icon: 'playNext' as const, label: 'Play next', onclick: () => queue('next'), disabled: working }] : []),
            ...(large('add_to_queue') ? [{ icon: 'listAdd' as const, label: 'Add to queue', onclick: () => queue('last'), disabled: working }] : []),
            ...(radioFrom && large('start_radio') ? [{ icon: 'radio' as const, label: 'Start radio', onclick: radio, disabled: working }] : []),
          ])}
    onback={step === 'menu' || step === 'feel' ? null : () => (step = 'menu')}
    {step}
  >
    {#if step === 'feel'}
      <!-- A heart's long-press (TK1, decision 0024): Favourite, the crate Excludes of where it was pressed (none from the Queue
           sheet's heart), and this track out everywhere as the switch it is in the menu. -->
      <MenuCards>
        <MenuGroup>
          {#if heartShown}<MenuEntry icon="heart" label="Favourite" switched={heartOn} disabled={heartBusy} onclick={heart} />{/if}
          {#each feelOuts as o (o.label)}
            <MenuEntry
              icon={o.icon}
              label={o.label}
              danger
              onclick={() => {
                o.run();
                onclose();
              }}
            />
          {/each}
          {#if !onDevice && excludedGloballyOf(t.source, t.id) !== null && (!byServer || offers('excludeEverywhere').length)}
            {@const out = !!excludedGloballyOf(t.source, t.id)}
            <MenuEntry icon="ban" label="Exclude this track everywhere" switched={out} onclick={() => setExcludedGlobally(t.source, t.id, !out)} />
          {/if}
        </MenuGroup>
      </MenuCards>
    {:else if step === 'menu'}
      {#if snip}
        <!-- Its snippet (0.12, the owner's mockup A2): its place in the track, and Play snippet from there (again, it
             stops). -->
        <SnippetStrip track={snip} />
        <!-- Its mark as every snippet's button (the owner, 2026-11-02): the circle fading, its progress as it sounds. -->
        <MenuEntry label={fromLabel(startOf(snip))} onclick={() => toggleSnippet(snip)}>
          {#snippet mark()}<SnippetMark open={snippetOn(snip)} share={snippetOn(snip) ? heardShare() : 0} size={24} />{/snippet}
        </MenuEntry>
      {/if}
      <!-- The shared groups, in the table's order (decision 0058, lib/menuTable). -->
      <MenuTable kind="track" {entry} marks={byServer ? (e) => awayOffered(entity, e) : undefined} />
    {:else if step === 'download'}
      <DownloadStep what={{ kind: 'tracks', name: t.name, tracks: [{ source: t.source, id: t.id }] }} tracks={[t]} {onclose} />
    {:else if step === 'lists'}
      {#if listsWait}
        <Asking />
      {:else if onServer && track}
        {@const tr = track}
        <!-- A server's playlists (decision 0098): added to there; which hold it is not known, so no ticks. -->
        <PlaylistToggles title="Add to playlist" {playlists} ticked={() => false}>
          {#snippet entry(p)}<MenuEntry
              icon="playlists"
              label={p.name}
              onclick={() => {
                onclose();
                addToServerPlaylist(tr.source, p.id, tr.id).catch((e) => toast.fail(e, "It wasn't added"));
              }}
            />{/snippet}
        </PlaylistToggles>
      {:else}
      <PlaylistToggles title="Add to / remove from playlists" {playlists} ticked={(p) => p.member}>
        {#snippet entry(p)}<MenuEntry label={p.name} checked={p.member} disabled={busy} onclick={() => toggle(p.id, p.member)} />{/snippet}
      </PlaylistToggles>
      {/if}
    {:else if step === 'versions' && !versions}
      {#if versionsError}<Notice text={versionsError} onretry={() => versionsAgain++} />{:else if versionsAnswered}<p class="failed">No other versions found.</p>{:else}<Asking />{/if}
    {:else if step === 'versions' && versions}
      {@const v = versions}
      <p class="work">{v.work.title}{#if v.composers.length} · {v.composers.map((c) => c.name).join(', ')}{/if}</p>
      <MenuCards>
        <MenuGroup label="Other versions">
          {#each v.versions as o (o.source + o.id)}
            <MenuEntry
              icon="play"
              label={o.performers?.length ? o.performers.join(' · ') : (o.artist ?? o.title)}
              sub={[o.title, o.album, o.year ? String(o.year) : null].filter(Boolean).join(' · ')}
              onclick={() => playVersion(o)}
            />
          {/each}
        </MenuGroup>
      </MenuCards>
    {:else if step === 'details'}
      {#if details}
        <dl class="facts">
          {#each facts(details) as [name, value], i (i)}
            <dt>{name}</dt>
            <dd>{value}</dd>
          {/each}
        </dl>
      {:else if detailsFailed}
        <Notice text={detailsFailed} onretry={() => detailsAgain++} />
      {:else}
        <Asking />
      {/if}
    {/if}
  </MenuSheet>
{/if}

<style>
  /* Details: name and value per line, the names muted; a long value (a path, a list) wraps. */
  .facts {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 16px;
    margin: 0;
    padding: 0 16px 12px;
    font-size: 0.9rem;
  }

  .facts dt {
    color: var(--muted);
  }

  .facts dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .failed {
    padding: 0 16px 12px;
    color: var(--danger-ink);
  }

  /* The work Other versions are of, and its composers, over them. */
  .work {
    margin: 0 4px 10px;
    color: var(--muted);
  }
</style>
