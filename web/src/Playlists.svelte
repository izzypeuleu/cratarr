<script lang="ts">
  import { playlistLayoutShown } from './lib/layouts';
  import { port } from './lib/player/port.svelte';
  import { askIfMany } from './lib/many.svelte';
  import { plural } from './lib/insights.svelte';
  import ListHead from './lib/ListHead.svelte';
  import { matchesSearch, PLAYLIST_ORDERS, PLAYLIST_WIDTHS, howMany, pageView, playlistBy, searchNone, usePageAction, usePageMode } from './lib/pageView.svelte';
  import { passing } from './lib/listFilter.svelte';
  import type { Playlist, PlayMode } from './lib/api';
  import { deepMatches } from './lib/deepSearch.svelte';
  import { prefs } from './lib/prefs.svelte';
  import { live, queueTap, refresh } from './lib/live.svelte';
  import Notice from './lib/Notice.svelte';
  import Asking from './lib/Asking.svelte';
  import { keepWhile } from './lib/keepWhile.svelte';
  import { BY_FACTS } from './lib/playlistOrder';
  import { listShows } from './lib/search';
  import { toast } from './lib/toast.svelte';
  import PlaylistMenu from './lib/PlaylistMenu.svelte';
  import SelectBar from './lib/SelectBar.svelte';
  import Icon from './lib/Icon.svelte';
  import Seg from './lib/Seg.svelte';
  import SizeControl from './lib/SizeControl.svelte';
  import { setPlayingMember, shownPlaylists, startPlaylists } from './lib/output.svelte';
  import { pending, playing } from './lib/remote.svelte';
  import { longpress } from './lib/longpress';
  import { fromAction } from 'svelte/attachments';
  import PageLoading from './lib/PageLoading.svelte';
  import PlaylistItem from './lib/PlaylistItem.svelte';
  import { NEW_PLAYLIST, serverPlaylistSubject, viewPlaylist, panel } from './lib/panel.svelte';
  import { createServerPlaylist, serverMode, serverPlaylists, serverSource } from './lib/serverMode.svelte';
  import ValueSheet from './lib/settings/ValueSheet.svelte';
  import type { ServerPlaylist } from './lib/servers/server';

  // A server's mode (decision 0098): that server's playlists, each viewed in the panel from that server.
  const server = serverMode();
  const serverSrc = server ? serverSource(server.id) : '';
  let fromServer = $state<{ list: ServerPlaylist[]; error: string | null } | null>(null);
  const readServer = () =>
    serverPlaylists(serverSrc).then(
      (list) => (fromServer = { list, error: null }),
      (e) => (fromServer = { list: [], error: errorWords(e, "Can't reach the server") }),
    );
  if (server) readServer();
  /** New playlist on that server: its name, then it is made there (empty) and viewed. */
  let naming = $state(false);
  async function makeOnServer(name: string) {
    const id = await createServerPlaylist(serverSrc, name);
    await readServer();
    viewPlaylist(serverPlaylistSubject(serverSrc, id));
  }
  import { isPlaylistFavorite, loadPlaylistFavorites, setPlaylistFavorites } from './lib/favourites.svelte';
  import { endSelect, pickWhich, viewPicked, select, showsPicked, startSelect, tick } from './lib/select.svelte';
  import SelectSheet from './lib/SelectSheet.svelte';
  import Row, { type Cell } from './lib/Row.svelte';
  import { headCells, headSort, type Order } from './lib/columnHead';
  import type { PlaylistOrderKey } from './lib/generated/PlaylistOrderKey';
  import { columnOrder, fit } from './lib/columns.svelte';
  import { playlistStats, type PlaylistStats } from './lib/api';
  import { addedOn } from './lib/albums.svelte';
  import { reach } from './lib/reach.svelte';
  import { clockText } from './lib/remote.svelte';
  import { errorWords } from './lib/said';

  // What is playing and the playlists come from the shell's poll (live.svelte.ts).
  const view = $derived(live.view);
  // The favourites' hearts on the chips (decision 0023).
  $effect(() => void loadPlaylistFavorites());
  const error = $derived(live.error);
  /** The filter section's Favourites toggle: only favourite playlists. */
  // Size = chip width, which sets how many columns fit; one width per step in prefs.ZOOM_STEPS.
  let gridWidth = $state(0);
  $effect(() => {
    pageView.width = gridWidth;
  });
  // Taps flip the chip at once; the server's answer replaces this guess.
  let optimistic = $state<Record<string, boolean>>({});
  let busy = $state<Record<string, boolean>>({});

  // The open menu (a sheet, decision 0021): a playlist's (lib/PlaylistMenu), the "New playlist" one, or the ticked
  // playlists' (Select's ⋮, decision 0025).
  type Menu = { kind: 'selection' } | { kind: 'one'; id: string };
  let menu = $state<Menu | null>(null);

  const np = $derived(playing());
  // Its filter (decisions 0060 and 0061): its switches (Favourites only, Mine only) and its conditions, any or all of
  // their tracks; the server says which playlists pass (the owner, 2026-10-29: one filter, one engine).
  const pass = passing(() => 'playlists', () => ({ list: { kind: 'playlists' }, source: prefs.source || undefined }));
  /** What a filter goes by is not in yet: the page loads rather than show them all, or none (the owner, 2026-10-23). */
  const waiting = $derived(pass.pending && !pass.keys);
  // The playlists the server finds by their tracks, with why (the owner, 2026-10-25: "Gardner" found none of those
  // holding his tracks).
  const deepOf = deepMatches('playlist', 'playlist:');
  // Their facts (length, genres, last played…; GET /api/playlists/stats): asked for while the table shows or the order goes
  // by one (Length, Last played), again when the playlists change; `statsIn` once answered (or failed: none, by name).
  let stats = $state<Record<string, PlaylistStats>>({});
  let statsIn = $state(false);
  const byFacts = $derived(BY_FACTS.includes(prefs.playlistOrder));
  const items = $derived.by(() => {
    let list = shownPlaylists().map((p) => {
      const member = optimistic[p.id] ?? p.member;
      return { ...p, member, count: p.count + (member === p.member ? 0 : member ? 1 : -1) };
    });
    // As every search reads (lib/search, decision 0072), and by its tracks (the server's deep search).
    list = list.filter((p) => matchesSearch(p.name) || !!deepOf(p.id));
    const keys = pass.keys;
    if (keys) list = list.filter((p) => keys.has(p.id));
    // Pinned ones first, in the order pinned; the rest in the list's order (its header, or View), either way round.
    const pin = (id: string) => {
      const i = prefs.pinned.indexOf(id);
      return i < 0 ? Infinity : i;
    };
    const by = playlistBy<Playlist>(prefs.playlistOrder, prefs.playlistDown, (p) => p.member, (p) => stats[p.id]);
    return [...list].sort((a, b) => {
      const [pa, pb] = [pin(a.id), pin(b.id)];
      if ((pa === Infinity) !== (pb === Infinity)) return pa === Infinity ? 1 : -1;
      return pa === Infinity ? by(a, b) : pa - pb;
    });
  });
  const shows = $derived(listShows(items.length, pageView.query, deepOf.answeredFor(), deepOf.failedFor()));
  // None by name and the server's finds not in, or an order by facts not in yet (lib/loader, the one rule): the list as it
  // was, then the loader; opened by such an order, nothing to keep: the loader's wait, then it.
  const factsWait = $derived(byFacts && !statsIn);
  const kept = keepWhile(
    () => (factsWait ? { shows: 'asking' as const, list: [] } : { shows, list: items }),
    () => shows === 'asking' || factsWait,
    () => `${pageView.query.trim()}
${prefs.playlistOrder}`,
  );
  const listed = $derived(kept.loader ? { shows: 'asking' as const, list: [] } : kept.value);
  // Its words leave none: the pill says so, from its magnifier (pageView searchNone); never before the playlists are read.
  searchNone(() => !!view && listed.shows === 'empty' && { n: shownPlaylists().filter((p) => !pass.keys || pass.keys.has(p.id)).length, one: 'playlist' });

  // How many the filter lets through, of how many (the Filter sheet's count).
  $effect(() => {
    if (waiting) return;
    pageView.counted = { shown: items.length, total: shownPlaylists().length, pending: pass.pending };
    return () => (pageView.counted = null);
  });

  const memberCount = $derived(shownPlaylists().filter((p) => optimistic[p.id] ?? p.member).length);
  // Every library's tracks can go in playlists (2026-10-15); not where none is set up as Music or its library is not in
  // use (the owner, 2026-11-02: it said "Not in your Music", untrue of Incoming).
  const NOT_MUSIC = "Can't go in playlists: its library isn't in use, or no Music library is set up.";

  async function tap(p: Playlist) {
    if (busy[p.id]) return;
    if (!np) {
      toast.show({ text: 'Nothing is playing. Start a track to add it to playlists.', tone: 'warn' });
      return;
    }
    if (!np.addable && !p.member) {
      toast.show({ text: NOT_MUSIC, tone: 'warn' });
      return;
    }
    // The server's player is moving to another track: the tap waits for it (live.svelte.ts). The local track's
    // playlists are a moment away: the tap is not taken.
    if (pending()) {
      if (!port().holdsQueue) queueTap(p.id);
      return;
    }
    busy[p.id] = true;
    optimistic[p.id] = !p.member;
    try {
      await setPlayingMember(p.id, !p.member);
    } catch (e) {
      toast.fail(e, 'Something went wrong');
    } finally {
      delete optimistic[p.id];
      delete busy[p.id];
    }
  }

  const missing = (n: number) => `${n} missing ${n === 1 ? 'track' : 'tracks'}`;

  // The table (decision 0042): a playlist a line, its facts in columns, as many as the page's width allows in the
  // owner's order (View). The facts are asked for while the table shows, again when the playlists change.
  /** As chosen in View, as it can be here (lib/layouts: chips on a phone's screen); the table while the page's search
   *  has words, a phone's too. */
  const table = $derived(playlistLayoutShown() === 'table');
  const cols = $derived(table ? fit('playlists', gridWidth) : []);
  // Its head orders by Name and Tracks on a tap, and by Length, Last played and Missing (lib/playlistOrder), as every
  // table's (lib/columnHead); Genres, Changed and Unplayed are not orders.
  const now = $derived<Order<PlaylistOrderKey>>({ key: prefs.playlistOrder, down: prefs.playlistDown });
  const setOrder = (o: Order<PlaylistOrderKey>) => ((prefs.playlistOrder = o.key), (prefs.playlistDown = o.down));
  // The table's columns that order it, by the order each stands for (the one table's).
  const orderOfColumn = (id: string) => columnOrder<PlaylistOrderKey>('playlists', id);
  const heads = $derived({ title: headSort<PlaylistOrderKey>('name', now, PLAYLIST_ORDERS, setOrder), count: headSort<PlaylistOrderKey>('tracks', now, PLAYLIST_ORDERS, setOrder) });
  const listsKey = $derived(shownPlaylists().map((p) => `${p.id}:${p.count}`).join('|'));
  $effect(() => {
    if (!(table && cols.length) && !byFacts) return;
    void listsKey;
    let current = true;
    playlistStats().then(
      (s) => current && ((stats = s), (statsIn = true)),
      () => current && (statsIn = true),
    );
    return () => (current = false);
  });
  function cellText(id: string, p: Playlist, st: PlaylistStats | undefined): string {
    // Its missing entries: on a line only where it has some.
    if (id === 'missing') return p.dead ? p.dead.toLocaleString() : '';
    if (!st) return '';
    if (id === 'length') return st.seconds ? clockText(st.seconds) : '';
    if (id === 'genres') return st.genres.join(', ');
    if (id === 'lastPlayed') return st.last_played ? addedOn(st.last_played) : '';
    if (id === 'changed') return st.changed ? addedOn(st.changed) : '';
    if (id === 'unplayed') return st.unplayed ? st.unplayed.toLocaleString() : '';
    return '';
  }
  const cellsOf = (p: Playlist): Cell[] | undefined => (cols.length ? cols.map((c) => ({ ...c, text: cellText(c.id, p, stats[p.id]) })) : undefined);

  // The pill's last button (lib/ContentControls): New playlist, the panel's edit mode with no playlist yet. What is ticked has
  // the select bar.
  // Out of reach none (decision 0085): a new playlist is Cratarr's to make, not an outbox change. Nothing says so while the list shows
  // (0.17, the owner: not "New playlists need Cratarr"): those this device holds are browsed and played as ever.
  usePageAction(() =>
    server ? { icon: 'plus', label: 'New playlist', run: () => (naming = true) } : reach.away ? null : { icon: 'plus', label: 'New playlist', run: () => viewPlaylist(NEW_PLAYLIST) },
  );
  // Its two modes (0.9.18; the owner, 2026-10-29): Normal, the playlists only open; Quick add, each one's circle adds or
  // takes out the playing track. The mode's button is left of New playlist, a double check (the plus is New playlist's).
  const quick = $derived(prefs.playlistQuickAdd);
  const toggleQuick = () => (prefs.playlistQuickAdd = !prefs.playlistQuickAdd);
  usePageMode(() => ({ icon: 'checkCheck', label: 'Quick add', on: quick, toggle: toggleQuick }));

  // The select bar's actions on the ticked playlists (one after another, each track once), as the panel's on its
  // ticked tracks: Select ends after each.
  const ticked = $derived(select.picked.filter((id) => shownPlaylists().some((x) => x.id === id)));
  // In Select a long-press asks what to tick: all, none or the others.
  let selectSheet = $state(false);
  const tickedFav = $derived(ticked.length > 0 && ticked.every((id) => isPlaylistFavorite(id)));
  async function playTicked(mode: PlayMode) {
    const ids = [...ticked];
    if (!ids.length) return;
    navigator.vibrate?.(8);
    endSelect();
    try {
      await startPlaylists(ids, mode);
    } catch (e) {
      toast.fail(e, 'Could not start playing');
    }
  }
  // Many ask first (lib/many), the selection kept on Cancel.
  function favouriteTicked() {
    const [list, on] = [[...ticked], !tickedFav];
    const n = plural(list.length, 'playlist');
    askIfMany(list.length, { title: on ? `Favourite ${n}?` : `Unfavourite ${n}?`, label: on ? `Favourite ${n}` : `Unfavourite ${n}`, icon: 'heart' }, () => {
      navigator.vibrate?.(8);
      setPlaylistFavorites(list, on);
      endSelect();
    });
  }
</script>

<main>
  {#if server}
    {#if fromServer?.error}
      <Notice text={fromServer.error} onretry={readServer} />
    {:else if !fromServer}
      <PageLoading />
    {:else if !fromServer.list.length}
      <p class="empty">No playlists on this server.</p>
    {:else}
      <ul class="grid" style:--min="{PLAYLIST_WIDTHS[prefs.zoom]}px">
        {#each fromServer.list as sp (sp.id)}
          {@const subject = serverPlaylistSubject(serverSrc, sp.id)}
          <li data-subject={subject}>
            <PlaylistItem p={{ id: subject, name: sp.name, count: sp.tracks }} size="medium" class="chip" active={panel.selection.includes(subject)} label={`View ${sp.name}`} onclick={() => viewPlaylist(subject)} />
          </li>
        {/each}
      </ul>
    {/if}
  {:else}
  <!-- The search, size, favourites-only and New playlist are the pill's (lib/ContentControls), the order the list's header,
       what is ticked the select bar's (decided 2026-10-15/16). -->
  <!-- Out of reach the list is this device's (lib/live, through the read door); where it holds none, one line, never "Cannot reach …
       Try again" (0.17, the owner: one offline mode). Reached, a failure says so with Try again, as ever. -->
  {#if error}
    <Notice text={error} onretry={refresh} away={view ? '' : 'Playlists need Cratarr.'} />
  {/if}

  {#if error && !view}
    <!-- Not read: the Notice alone, never "No playlists match." under it (the owner, 2026-11-02). -->
  {:else if !view || waiting}
    <PageLoading />
  {:else if listed.shows === 'asking'}
    <!-- None by name yet, the server's finds by their tracks not in: nothing said before the answer (lib/search listShows). -->
    <Asking now={kept.loader} room="page" />
  {:else if listed.shows === 'failed'}
    <!-- None by name, the server's search failed: said so, never "No playlists match." (lib/search listShows). -->
    <Notice text={deepOf.error() ?? "The playlists couldn't be searched."} onretry={deepOf.again} away="Searching their tracks needs Cratarr." />
  {:else if listed.shows === 'empty'}
    <!-- None left (the search or the filter): no header over an empty list, as the Library (the owner, 2026-10-25). -->
    {#if !pageView.none}<p class="empty">No playlists match.</p>{/if}
  {:else}
    <!-- The list's header (lib/ListHead): its order, how many, and Select (decision 0025: on, a chip's name ticks it; the
         ticked ones are the select bar's: played, favoured, viewed in the panel, their menu). -->
    <ListHead
      fields={PLAYLIST_ORDERS}
      bind:value={prefs.playlistOrder}
      bind:down={prefs.playlistDown}
      count={howMany(listed.list.length, 'playlist')}
      selecting={select.on}
      onselect={() => (select.on ? endSelect() : startSelect())}
    />
    {#if table && cols.length}
      <!-- The table's column names, a row of the same shape so they line up. -->
      <div class="table-head">
        {#snippet room()}<span></span>{/snippet}
        <Row size="large" as="div" head title="Name" count="Tracks" cells={headCells(cols, orderOfColumn, now, PLAYLIST_ORDERS, setOrder)} sorts={heads} action={quick ? room : undefined} />
      </div>
    {/if}
    <ul class="grid" class:table class:pending={quick && pending()} style:--min="{PLAYLIST_WIDTHS[prefs.zoom]}px" bind:clientWidth={gridWidth}>
      {#each listed.list as p (p.id)}
        <li data-subject={p.id}>
          <!-- Quick add's circle: adds or takes out the playing track. -->
          {#snippet addTo()}
            <button
              class="icon"
              aria-pressed={p.member}
              aria-label={p.member ? `Take the playing track out of ${p.name}` : `Add the playing track to ${p.name}`}
              onclick={() => tap(p)}
              ><Icon name={p.member ? 'circleCheck' : np && !np.addable ? 'circleDashedPlus' : 'circlePlus'} size={26} /></button
            >
          {/snippet}
          <!-- The label views the playlist (decision 0023), in Select ticks it (decision 0025); Quick add's circle adds or
               removes the playing track. The border: in the panel's selection (or ticked). -->
          <PlaylistItem
            {p}
            sub={deepOf(p.id)}
            size={table ? 'large' : 'medium'}
            cells={table ? cellsOf(p) : undefined}
            class={quick ? ['chip', busy[p.id] && 'busy', live.queued.includes(p.id) && 'queued', !np && 'idle', !!np && !np.addable && !p.member && 'blocked'].filter(Boolean).join(' ') : 'chip'}
            strong={quick && p.member}
            action={quick ? addTo : undefined}
            active={select.on ? select.picked.includes(p.id) : panel.selection.includes(p.id)}
            label={select.on ? `${select.picked.includes(p.id) ? 'Untick' : 'Tick'} ${p.name}` : `View ${p.name}`}
            onclick={() => (select.on ? tick(p.id) : viewPlaylist(p.id))}
            attach={fromAction(longpress, () => () => {
              // In Select it asks what to tick (lib/SelectSheet); else the playlist's menu (decision 0058).
              if (select.on) return void (selectSheet = true);
              menu = { kind: 'one', id: p.id };
            })}
          />
        </li>
      {/each}
    </ul>
  {/if}
  {#if select.on}
    <!-- The panel's select bar (lib/SelectBar): play, put next, queue or favour the ticked playlists, view them in the
         panel (unless it shows them), their menu. -->
    {@const viewLabel = ticked.length === 1 ? 'View 1 playlist' : `View ${ticked.length} playlists`}
    <SelectBar label="Selected playlists" count="{ticked.length}/{items.length}" onclose={endSelect} place="page" every={{ all: !!items.length && ticked.length === items.length, onall: () => pickWhich(items.map((p) => p.id), 'all'), onnone: () => pickWhich(items.map((p) => p.id), 'none') }}>
      <button aria-label="Play" title="Play" disabled={!ticked.length} onclick={() => playTicked('play')}><Icon name="play" size={24} /></button>
      <button class:fav={tickedFav} aria-pressed={tickedFav} aria-label="Favourite" title="Favourite" disabled={!ticked.length} onclick={favouriteTicked}
        ><Icon name="heart" size={24} /></button
      >
      {#if !showsPicked()}
        <button aria-label={viewLabel} title={viewLabel} disabled={!ticked.length} onclick={viewPicked}><Icon name="squareArrowOutUpRight" size={24} /></button>
      {/if}
      <button aria-label="Menu of the ticked playlists" title="More" disabled={!ticked.length} onclick={() => (menu = { kind: 'selection' })}
        ><Icon name="moreVert" size={24} /></button
      >
    </SelectBar>
  {/if}
  {/if}
</main>
{#if naming}
  <ValueSheet title="New playlist" value="" allowEmpty={false} onsave={(v) => makeOnServer(v.trim()).catch((e) => toast.fail(e, "The playlist wasn't made"))} onclose={() => (naming = false)} />
{/if}

{#if menu?.kind === 'selection'}
  <!-- The menu of what is ticked. -->
  <PlaylistMenu playlists={select.picked.flatMap((id) => shownPlaylists().filter((x) => x.id === id))} onclose={() => (menu = null)} />
{:else if menu?.kind === 'one'}
  <!-- A playlist's own menu (its long-press). -->
  {@const id = menu.id}
  <PlaylistMenu playlists={shownPlaylists().filter((x) => x.id === id)} onclose={() => (menu = null)} />
{/if}

{#if selectSheet}
  <SelectSheet
    onall={() => pickWhich(items.map((p) => p.id), 'all')}
    onnone={() => pickWhich(items.map((p) => p.id), 'none')}
    onothers={() => pickWhich(items.map((p) => p.id), 'others')}
    onclose={() => (selectSheet = false)}
  />
{/if}

<style>
  /* The page answers to its own width (beside the player or not), not the window's: a container. */
  main {
    position: relative;
    /* As the Library's: its list's header as near the glass (the owner, 2026-10-26: the headers alike). */
    padding: 6px clamp(12px, 2vw, 32px) 48px;
    container-type: inline-size;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(var(--min, 170px), 1fr));
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* A table (decision 0042): a playlist a line, the lines touching, lower than a track's (no cover). */
  .grid.table {
    display: block;
  }

  .grid.table :global(.row.large) {
    min-height: 48px;
  }

  /* The chips are medium rows (lib/Row.svelte, Finamp's add-to-playlist tile); what is the page's own is how adding
     the playing track stands. Nothing playing: the chips only view, so they look quieter. */
  .grid :global(.chip.idle) {
    opacity: 0.6;
  }

  .grid :global(.chip.busy) {
    opacity: 0.7;
  }

  /* The player is moving to another track: its playlists are not known yet, so the chips are dimmed, and a tapped one
     pulses until the tap goes through (live.svelte.ts). */
  .grid.pending :global(.chip:not(.queued)) {
    opacity: 0.45;
  }

  .grid :global(.chip.queued) {
    outline: 1.5px solid var(--accent);
    animation: waiting 1s ease-in-out infinite alternate;
  }

  @keyframes waiting {
    from {
      opacity: 1;
    }
    to {
      opacity: 0.55;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .grid :global(.chip.queued) {
      animation: none;
    }
  }

  /* Animations off on this device (Display): the same as the system's reduced motion. */
  :global(:root[data-motion='off']) .grid :global(.chip.queued) {
    animation: none;
  }

  /* Track outside Music: adding is refused, so the add chips are quieter and their plus circle dashed (Finamp's mark
     for a playlist it cannot add to); tapping explains why. */
  .grid :global(.chip.blocked) {
    opacity: 0.6;
  }

  .empty {
    margin-top: 32px;
    text-align: center;
    color: var(--muted);
  }

</style>
