<script lang="ts">
  // The account's Spotify lists in Discover (decision 0073; the Library's before 2026-10-29; the owner, 2026-10-27: to see what of it is here and ask
  // for what is not, no playing on Spotify): its albums, tracks, playlists or followed artists, as the view menu says,
  // each saying whether it is here, partly, missing or asked for; the Filter leaves out what it is told, the search
  // narrows them. What is here is the library's own: an album's cover plays it and a tap opens it (lib/AlbumCard), a
  // track plays alone, an artist opens their page. What is not: an album its record's page (W9, lib/openRecord: made one
  // by its release group, Want in its header; with none known, its Bandcamp album), Play on its cover its Bandcamp preview
  // where one is found; a track its album so; an artist their page, by their id where Cratarr has them (W10). A playlist opens its tracks here (`?spotify=` in the
  // address, so back returns).
  import { untrack } from 'svelte';
  import { hereWith, wordHere } from './addresses';
  import {
    getSpotifyAlbums,
    getSpotifyArtists,
    getSpotifyPlaylist,
    getSpotifyPlaylists,
    getSpotifyTracks,
    type SpotifyAlbum,
    type SpotifyArtist,
    type SpotifyPlaylist,
    type SpotifyStatus,
    type SpotifyTrack,
  } from './api';
  import AlbumCard from './AlbumCard.svelte';
  import { goToArtist, openNotHad } from './albums.svelte';
  import type { Openable } from './openRecord';
  import { bandcampFailed, bandcampPlay, playOnBandcamp } from './bandcampFound.svelte';
  import { previewPage } from './bandcampPreview';
  import Cover from './Cover.svelte';
  import CoverPlay from './CoverPlay.svelte';
  import type { SpotifyView } from './discoverModes';
  import type { LocalTrack } from './localPlayer.svelte';
  import { choosePlayer, port } from './player/port.svelte';
  import PageLoading from './PageLoading.svelte';
  import { matchesSearch, pageView, searchNone } from './pageView.svelte';
  import ProblemSheet from './ProblemSheet.svelte';
  import { markOf } from './requests.svelte';
  import Row from './Row.svelte';
  import SectionHead from './SectionHead.svelte';
  import { spotifyPasses } from './spotify.svelte';
  import { toast } from './toast.svelte';
  import { errorWords } from './said';
  import { shownLine } from './pageLog';

  let { view }: { view: SpotifyView } = $props();

  let albums = $state<SpotifyAlbum[] | null>(null);
  let tracks = $state<SpotifyTrack[] | null>(null);
  let playlists = $state<SpotifyPlaylist[] | null>(null);
  let artists = $state<SpotifyArtist[] | null>(null);
  let error = $state<string | null>(null);
  const said = (e: unknown) => errorWords(e, 'It could not be read.');
  // Each list read when it shows (again each time: matching and requests move on).
  $effect(() => {
    const v = view;
    error = null;
    untrack(() => {
      const fail = (e: unknown) => void (error = said(e));
      if (v === 'spotify-albums') getSpotifyAlbums().then((r) => (albums = r.albums), fail);
      else if (v === 'spotify-tracks') getSpotifyTracks().then((r) => (tracks = r.tracks), fail);
      else if (v === 'spotify-playlists') getSpotifyPlaylists().then((r) => (playlists = r.playlists), fail);
      else getSpotifyArtists().then((r) => (artists = r.artists), fail);
    });
  });

  // A playlist opened: its tracks, by `?spotify=<id>` in the address.
  const openedId = () => wordHere('spotify');
  let opened = $state<string | null>(openedId());
  let openList = $state<(SpotifyPlaylist & { tracks: SpotifyTrack[] }) | null>(null);
  $effect(() => {
    const on = () => (opened = openedId());
    addEventListener('hashchange', on);
    return () => removeEventListener('hashchange', on);
  });
  $effect(() => {
    const id = view === 'spotify-playlists' ? opened : null;
    openList = null;
    if (id)
      getSpotifyPlaylist(id).then(
        (p) => opened === id && (openList = p),
        (e) => (error = said(e)),
      );
  });
  function openPlaylist(p: SpotifyPlaylist) {
    location.hash = hereWith((w) => w.set('spotify', p.id));
  }

  // What shows: through the Filter's Leave out and the search.
  const keep = <T extends { status: SpotifyStatus }>(list: T[] | null, texts: (x: T) => (string | null | undefined)[]) =>
    list?.filter((x) => spotifyPasses(x.status) && matchesSearch(...texts(x))) ?? null;
  const albumsShown = $derived(keep(albums, (a) => [a.title, a.artist, a.year?.toString()]));
  const tracksShown = $derived(keep(openList?.tracks ?? tracks, (t) => [t.title, t.artist, t.album]));
  const playlistsShown = $derived(keep(playlists, (p) => [p.name, p.owner]));
  const artistsShown = $derived(keep(artists, (a) => [a.name]));
  const all = $derived(view === 'spotify-albums' ? albums : view === 'spotify-tracks' || openList ? (openList?.tracks ?? tracks) : view === 'spotify-playlists' ? playlists : artists);
  const shown = $derived(view === 'spotify-albums' ? albumsShown : view === 'spotify-tracks' || openList ? tracksShown : view === 'spotify-playlists' ? playlistsShown : artistsShown);
  /** The search, not the Filter's Leave out, left none (decision 0095): some pass the filter, none the words. The pill
   *  says so from the magnifier; the list says nothing then. */
  const searchLeft = $derived(!!all?.length && !shown?.length && (all as { status: SpotifyStatus }[]).some((x) => spotifyPasses(x.status)));
  searchNone(
    () =>
      searchLeft && {
        n: (all as { status: SpotifyStatus }[]).filter((x) => spotifyPasses(x.status)).length,
        one: view === 'spotify-albums' ? 'album' : view === 'spotify-tracks' || openList ? 'track' : view === 'spotify-playlists' ? 'playlist' : 'artist',
      },
  );
  // How many the filter lets through, of how many (the Filter sheet's count).
  $effect(() => {
    pageView.counted = all && shown ? { shown: shown.length, total: all.length } : null;
    return () => (pageView.counted = null);
  });

  // Long lists drawn as they come near: so many at first, so many more each time the end shows.
  const STEP = 240;
  let drawn = $state(STEP);
  $effect(() => {
    void view;
    void opened;
    drawn = STEP;
  });
  function more(node: HTMLElement) {
    const watch = new IntersectionObserver((seen) => seen.some((s) => s.isIntersecting) && (drawn += STEP), { rootMargin: '800px' });
    watch.observe(node);
    return () => watch.disconnect();
  }

  // Not here: its record's page, by the record the server names (G2), else made one by its release group as it opens (W9); its
  // Bandcamp preview on its cover.
  let finding = $state<string | null>(null);
  const missingOf = (a: { title: string; artist: string; year?: number | null; release_group: string | null; record?: string | null; preview?: SpotifyAlbum['preview'] }): Openable => ({
    record: a.record ?? null,
    release_group: a.release_group,
    title: a.title,
    artist: a.artist,
    year: a.year ?? null,
    bandcamp: a.preview ? previewPage(a.preview.id) : null,
  });
  async function openMissing(key: string, x: Openable) {
    if (finding) return;
    finding = key;
    try {
      await openNotHad(x);
    } catch (e) {
      toast.fail(e, "It couldn't be opened");
    } finally {
      finding = null;
    }
  }
  let playProblem = $state<{ title: string; text: string; retry: () => void } | null>(null);
  const markFor = (x: { request: SpotifyAlbum['request'] }) => markOf(x.request);

  /** A track's state in its row: what it is here. */
  const trackState = (t: SpotifyTrack) => (t.status === 'requested' ? 'Requested' : t.status === 'missing' ? 'Not here' : null);
  /** A covered track plays alone, now, the queue kept, as a track's Play now (decision 0033 amended; SCENARIOS-HP HP11); a
   *  missing one opens its album. */
  async function tapTrack(t: SpotifyTrack) {
    if (!t.track) return openMissing(t.id, missingOf({ title: t.album, artist: t.artist, release_group: t.release_group }));
    if (!port().holdsQueue) return choosePlayer();
    const source = t.track.source;
    const one: LocalTrack = {
      source,
      id: t.track.id,
      name: t.title,
      artist: t.artist,
      album: t.album,
      album_id: null,
      duration_secs: t.length_ms ? t.length_ms / 1000 : null,
    };
    try {
      await port().playTracks([one], 'now', openList?.name ?? 'Spotify tracks', source);
    } catch (e) {
      toast.fail(e, 'Could not start playing');
    }
  }
  const length = (ms: number | null) => (ms ? `${Math.floor(ms / 60_000)}:${String(Math.round(ms / 1000) % 60).padStart(2, '0')}` : undefined);
  const haveLine = (have: number, of: number, status: SpotifyStatus) =>
    status === 'requested' ? 'Requested' : status === 'missing' ? 'Not here' : status === 'partly' ? `${have} of ${of} here` : 'Here';
</script>

{#snippet trackRows(list: SpotifyTrack[])}
  <ul class="rows">
    {#each list.slice(0, drawn) as t (t.id)}
      <li>
        <Row size="medium" title={t.title} sub={[t.artist, t.album, trackState(t)].filter(Boolean).join(' · ')} count={length(t.length_ms)} off={!t.track} onclick={() => tapTrack(t)} />
      </li>
    {/each}
  </ul>
  {#if list.length > drawn}<span class="more" {@attach more}></span>{/if}
{/snippet}

{#if error}
  <p class="error" role="alert" {@attach shownLine(error, 'SpotifyLibrary')}>{error}</p>
{:else if shown === null}
  <PageLoading />
{:else if view === 'spotify-albums' && albumsShown}
  <ul class="grid">
    {#each albumsShown.slice(0, drawn) as a (a.id)}
      <li class="album">
        {#if a.album}
          <AlbumCard source={a.album.source} album={{ id: a.album.id, title: a.title, year: a.year, artist: a.artist }} lines={[a.artist, ...(a.status === 'partly' ? [haveLine(a.have, a.of, a.status)] : [])]} />
        {:else}
          {@const m = missingOf(a)}
          <AlbumCard source="spotify" album={{ id: a.id, title: a.title, year: a.year }} cover={a.cover} busy={finding === a.id} request={markFor(a)} lines={[a.artist]} onopen={() => openMissing(a.id, m)} />
          <!-- On Bandcamp: Play on its cover, as every missing album's (lib/ArtistBody). -->
          {#if m.bandcamp}
            {@const page = m.bandcamp}
            <CoverPlay
              bandcamp
              label={a.title}
              busy={bandcampPlay.key === a.id}
              problem={bandcampFailed[a.id] ?? null}
              onplay={() => playOnBandcamp(a.id, page, a.title)}
              onproblem={() => (playProblem = { title: `${a.title} did not play`, text: bandcampFailed[a.id], retry: () => playOnBandcamp(a.id, page, a.title) })}
            />
          {/if}
        {/if}
      </li>
    {/each}
  </ul>
  {#if albumsShown.length > drawn}<span class="more" {@attach more}></span>{/if}
  {#if !albumsShown.length && !searchLeft}<p class="empty">No albums.</p>{/if}
{:else if openList && tracksShown}
  <SectionHead title={openList.name} />
  {@render trackRows(tracksShown)}
  {#if !tracksShown.length && !searchLeft}<p class="empty">No tracks.</p>{/if}
{:else if view === 'spotify-tracks' && tracksShown}
  {@render trackRows(tracksShown)}
  {#if !tracksShown.length && !searchLeft}<p class="empty">No tracks.</p>{/if}
{:else if view === 'spotify-playlists' && playlistsShown}
  {#if opened}
    <PageLoading />
  {:else}
    <ul class="rows">
      {#each playlistsShown as p (p.id)}
        <li>
          <Row size="large" title={p.name} sub={[p.owner, haveLine(p.have, p.of, p.status)].filter(Boolean).join(' · ')} count={p.of} onclick={() => openPlaylist(p)}>
            {#snippet lead()}<span class="art"><Cover src={p.cover} /></span>{/snippet}
          </Row>
        </li>
      {/each}
    </ul>
    {#if !playlistsShown.length && !searchLeft}<p class="empty">No playlists.</p>{/if}
  {/if}
{:else if artistsShown}
  <ul class="rows">
    {#each artistsShown.slice(0, drawn) as a (a.id)}
      <li>
        <Row
          size="medium"
          title={a.name}
          sub={a.status === 'missing' ? 'Not here' : `${a.have} ${a.have === 1 ? 'album' : 'albums'} here`}
          off={!a.artist}
          onclick={() => goToArtist('cratarr', a.artist?.id ?? a.name)}
        >
          {#snippet lead()}<span class="face"><Cover src={a.photo} /></span>{/snippet}
        </Row>
      </li>
    {/each}
  </ul>
  {#if artistsShown.length > drawn}<span class="more" {@attach more}></span>{/if}
  {#if !artistsShown.length && !searchLeft}<p class="empty">No artists.</p>{/if}
{/if}

{#if playProblem}{@const x = playProblem}<ProblemSheet title={x.title} text={x.text} retry={x.retry} onclose={() => (playProblem = null)} />{/if}

<style>
  /* As an artist's albums (lib/ArtistBody): as many columns as fit. */
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 20px 12px;
    margin: 0;
    padding: 4px 0 0;
    list-style: none;
  }

  /* A missing album's card with Play over its cover (lib/CoverPlay is placed by it). */
  .album {
    position: relative;
  }

  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .art,
  .face {
    display: block;
    width: 48px;
    height: 48px;
    overflow: hidden;
    border-radius: 6px;
  }

  .face {
    width: 40px;
    height: 40px;
    border-radius: 50%;
  }

  .more {
    display: block;
    height: 1px;
  }

  .empty {
    color: var(--muted);
    font-size: 0.9rem;
  }

  .error {
    color: var(--danger-ink);
  }
</style>
