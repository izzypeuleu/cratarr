<script lang="ts">
  // Library (decision 0034): every album of the followed server's used libraries, Music and Incoming, as one list
  // (lib/AlbumShelf), read at once (GET /api/albums). Which libraries show is the filter's library switches. An album's
  // facts show with it: its library as a dot in that library's colour (none for Music, and only while more than one
  // shows), an Incoming album's conversion, or how it relates to Music (an upgrade, a duplicate). Its menu
  // (lib/LibrarySheet) moves it into another library, replaces the album in Music it upgrades, or deletes it. Its
  // records only (the owner, 2026-10-29: Artists and Tracks went, crates being the way to tracks); which kind beside
  // back (lib/RecordsPicker).
  import { lacksLine } from './lib/lacksLine';
  import type { AlbumsSource, ListedAlbum, ShelfSource } from './lib/api';
  import AlbumShelf from './lib/AlbumShelf.svelte';
  import Meter from './lib/Meter.svelte';
  import AlbumMenu from './lib/AlbumMenu.svelte';
  import RecordMenu, { opensRecord } from './lib/sheet/Record.svelte';
  import { library, readLibrary } from './lib/albums.svelte';
  import { whenReadsMove } from './lib/deviceIndex.svelte';
  import PageLoading from './lib/PageLoading.svelte';
  import Notice from './lib/Notice.svelte';
  import { prefs } from './lib/prefs.svelte';
  import { toast } from './lib/toast.svelte';
  import { jobs } from './lib/jobs.svelte';
  import { on, stream } from './lib/events.svelte';
  import { pageView } from './lib/pageView.svelte';
  import { filterBlocked, passing } from './lib/listFilter.svelte';
  import { recordOn } from './lib/copiesRule';
  import { shownIn } from './lib/sources.svelte';
  import { onMount, untrack } from 'svelte';
  import { me } from './lib/me.svelte';
  import ComposerList from './lib/ComposerList.svelte';
  import ComposerWorks from './lib/ComposerWorks.svelte';
  import { can } from './lib/capabilities.svelte';
  import { classical, followAddress } from './lib/classical.svelte';
  import { CLASSICAL } from './lib/recordTypeRules';
  import { classicalListed, typeNow } from './lib/recordTypes.svelte';
  import { LOADER_AFTER_MS } from './lib/loader';
  import { errorWords } from './lib/said';

  let error = $state<string | null>(null);
  const sources = $derived<AlbumsSource[] | null>(library.view?.sources ?? null);
  /** The primary library, by its own name. */

  // An album's menu (lib/AlbumMenu), the same as everywhere.
  // Closing it hides it and keeps its album: what the menu does after it closes (Play, Share, a chosen cover) still
  // reads it.
  let menu = $state<{ source: string; a: ListedAlbum } | null>(null);
  let menuShown = $state(false);

  // A server's list could not be read while albums are shown (they stay): one toast says so, not a line that comes and
  // goes; it goes when the list reads again. With nothing to show, the page says it in place.
  let readError: string | null = null;
  function tellReadError() {
    const now = (sources ?? []).find((s) => s.error && s.albums.length > 0)?.error ?? null;
    if (now && now !== readError) toast.show({ text: now, tone: 'error' });
    if (!now && readError && toast.current?.text === readError) toast.dismiss();
    readError = now;
  }

  async function load(fresh: boolean) {
    try {
      await readLibrary(fresh);
      error = null;
    } catch (e) {
      if (library.view === null) error = errorWords(e, "The library couldn't be read.");
    }
    tellReadError();
  }
  // A list that could not be read may be read now: the device may have it (with one on the page, lib/albums reads it again itself).
  onMount(() => {
    const again = () => void (error && load(true));
    whenReadsMove.add(again);
    return () => whenReadsMove.delete(again);
  });
  // One read for several changes told at once (an action changes Incoming's list and Music's).
  let soon: ReturnType<typeof setTimeout> | null = null;
  const reload = () => {
    soon ??= setTimeout(() => {
      soon = null;
      load(true);
    }, 50);
  };

  // The live channel says when a list changed (albums came, or an action or its Undo went through): read it again.
  $effect(() =>
    on<{ area: string }>('changed', ({ area }) => {
      if (area === 'incoming' || area === 'collection') reload();
    }),
  );
  // Back after it was down: what changed meanwhile was not told.
  let wasConnected = stream.connected;
  $effect(() => {
    if (stream.connected && !wasConnected) reload();
    wasConnected = stream.connected;
  });
  // Without it: a queued album finished, so read the lists again (it is in Music now, or back as it was).
  let seenFinished = jobs.finished;
  $effect(() => {
    if (jobs.finished !== seenFinished) {
      seenFinished = jobs.finished;
      if (!stream.connected) reload();
    }
  });

  // The kept copies first (the service worker's), then the latest; after that only while the live channel is down
  // (it says when a list changes), every 30 s.
  $effect(() => {
    void prefs.source;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    let first = true;
    async function follow() {
      if (first || !stream.connected) await load(true);
      first = false;
      if (!stopped) timer = setTimeout(follow, 30_000);
    }
    load(false).then(follow);
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  });

  // An album's menu.
  function openMenu(shelf: ShelfSource, a: ListedAlbum) {
    const s = sources?.find((x) => x.id === shelf.id);
    if (!s) return;
    menu = { source: s.id, a };
    menuShown = true;
  }
  /** An Incoming copy's stand against the copy that plays its record for most (C37a), and that copy's library by name. */
  const standOf = (a: ListedAlbum) => a.copies?.find((c) => c.against)?.against;
  const nameOf = (shelf: ShelfSource, id: string) => sources?.find((x) => x.id === shelf.id)?.library_info.find((l) => l.id === id)?.name ?? id;
  /** What an Incoming album lacks of what the library requires, to see before Keep (the owner, 2026-10-24). */
  const lacksOf = (a: ListedAlbum) => a.copies?.find((c) => c.lacks.length)?.lacks ?? [];

  // The filter (decisions 0060 and 0061): its own switches (Favourites only, Unplayed only, 4 stars and up) and its
  // conditions (the kind beside back is its Type row), remembered as the Library's; one left on from before goes by
  // nothing. One engine: the server, which holds what each switch means (the owner, 2026-10-29), says which records pass.
  const pass = passing(() => 'library', () => ({ list: { kind: 'library' }, source: prefs.source || undefined }));
  // Classical (0.10): its composers first; a composer's records, the list narrowed to them (lib/classical).
  const inClassical = $derived(typeNow() === CLASSICAL && classicalListed());
  $effect(() => {
    if (inClassical) followAddress();
  });
  const composer = $derived(inClassical ? classical.composer : null);
  const shown = $derived.by<ShelfSource[] | null>(() => {
    const keys = pass.keys;
    // What a filter goes by not in yet: loading, not the albums unfiltered or none (the owner, 2026-10-23).
    if (pass.pending && !keys) return null;
    const of = composer?.records;
    if (!sources || (!keys && !of)) return sources;
    return sources.map((s) => ({ ...s, albums: s.albums.filter((a) => (!keys || keys.has(a.id)) && (!of || of.has(a.id))) }));
  });
  // Another kind of record (the picker, or Back to the one before) replaces the page at once (the owner, 2026-11-02:
  // "When using the picker, the page should really be instantly replaced, and after the regular waiting time, we should
  // show a loading spinner"): the records of the kind before go in the frame the pick shows in, the page blank; the new
  // ones are made only once that frame is drawn (a whole Library takes a moment to lay out, and the picker showed
  // nothing of the tap until it had, the old records with it), and for a type once the server has said which records
  // are of it. The loader after LOADER_AFTER_MS (lib/loader), as a page's swap.
  /** The kind whose records may be made: the one picked, once the frame without the old ones has been drawn. */
  let madeKind = $state(untrack(typeNow));
  /** A pick under way: from it until its records can show. */
  let switching = $state(false);
  let loaderDue = $state(false);
  $effect.pre(() => {
    const k = typeNow();
    if (k === untrack(() => madeKind) && !untrack(() => switching)) return;
    switching = true;
    loaderDue = false;
    let t = 0;
    let frame = requestAnimationFrame(() => {
      frame = 0;
      // After the frame is drawn: a task of its own, not the frame's.
      t = window.setTimeout(() => (madeKind = k));
    });
    const due = setTimeout(() => (loaderDue = true), LOADER_AFTER_MS);
    return () => {
      cancelAnimationFrame(frame);
      clearTimeout(t);
      clearTimeout(due);
    };
  });
  $effect(() => {
    if (switching && madeKind === typeNow() && !pass.pending) switching = false;
  });
  // How many albums the filter lets through, of how many (the Filter sheet's count): of the libraries switched on, as
  // the shelf shows them (it said 605 of 2,861 with Music switched off).
  $effect(() => {
    const count = (l: ShelfSource[] | null) => (l ?? []).reduce((n, s) => n + s.albums.filter((a) => recordOn(a, shownIn(s.id))).length, 0);
    pageView.counted = sources ? { shown: count(shown), total: count(sources), pending: pass.pending } : null;
    return () => (pageView.counted = null);
  });
</script>

<main>
  {#if error}
    <!-- The device answering nothing either (no copy of the library here yet): out of reach its one line (lib/noticeAway). -->
    <Notice text={error} onretry={() => load(true)} away="The Library needs Cratarr." />
  {:else if switching}
    {#if loaderDue}<PageLoading />{/if}
  {:else if shown === null}
    <PageLoading />
  {:else if shown.length === 0}
    <p class="empty">No server with a Music or Incoming library is connected.</p>
  {:else if inClassical && !composer}
    <ComposerList />
  {:else}
    {#if composer}<h2 class="composer">{composer.name}</h2>{/if}
    <!-- Their works first, then their records (0.12, decision 0086), where the server knows works. -->
    {#if composer && can('works') === true}<ComposerWorks composer={composer.key} />{/if}
    <AlbumShelf
      sources={shown}
      unfiltered={sources?.map((x) => ({ ...x, albums: x.albums.filter((a) => !composer?.records || composer.records.has(a.id)) })) ?? null}
      explain={() => filterBlocked('library', { kind: 'library' }, prefs.source || undefined)}
      empty="No records."
      onmenu={openMenu}
      bind:order={prefs.libraryOrder}
      bind:down={prefs.libraryDown}
      place="library"
    >
      {#snippet extra(s: ShelfSource, a: ListedAlbum)}
        {#if jobs.of(s.id, a.id)}
          {@const job = jobs.of(s.id, a.id)!}
          <Meter
            label={job.state === 'waiting' ? 'Waiting to convert' : `Converting ${job.done} of ${job.total}`}
            value={(job.done + job.part) / Math.max(job.total, 1)}
          />
        {:else if me.admin && standOf(a)}
          {@const v = standOf(a)!}
          <span class="verdict" class:upgrade={v.better} title={v.dir}>
            <span class="badge">{v.better ? 'Upgrade' : `In ${nameOf(s, v.library)}`}</span>
            {v.why}
          </span>
        {/if}
        {#if me.admin && lacksOf(a).length}<span class="lacks">{lacksLine(lacksOf(a))}</span>{/if}
      {/snippet}
    </AlbumShelf>
  {/if}
</main>

{#if menuShown && menu}
  {@const m = menu}
  {#if opensRecord(m.source)}<RecordMenu id={m.a.id} from="library" title={m.a.title} credit={m.a.artist} onclose={() => (menuShown = false)} onundone={reload} />
  {:else}<AlbumMenu source={m.source} album={m.a} onclose={() => (menuShown = false)} />{/if}
{/if}


<style>
  /* As wide as the page, as Playlists: the albums take as many columns as fit. */
  main {
    /* Its side gutter, which Flow's covers reach past to the page's edges (lib/AlbumShelf). */
    --gutter: clamp(12px, 2vw, 32px);
    padding: 6px var(--gutter) 48px;
  }

  .empty {
    color: var(--muted);
    font-size: 0.9rem;
  }

  /* A composer's records: their name over them. */
  .composer {
    margin: 4px 0 8px;
    font-size: 1.1rem;
  }

  .verdict {
    display: block;
    margin-top: 3px;
    color: var(--muted);
    font-size: 0.8rem;
  }

  .verdict .badge {
    margin-right: 6px;
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text);
    font-weight: 600;
  }

  /* What an Incoming album lacks: a warning, as Health's. */
  .lacks {
    display: block;
    margin-top: 3px;
    color: var(--warn-ink);
    font-size: 0.8rem;
  }

  .verdict.upgrade .badge {
    border-color: var(--accent);
    color: var(--accent-ink);
  }
</style>
